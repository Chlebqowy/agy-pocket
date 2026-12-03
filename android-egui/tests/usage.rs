use orbit_egui::backdrop::Agent;
use orbit_egui::settings::ThemeMode;
use orbit_egui::style::Palette;
use orbit_egui::usage::{
    AUTO_REFRESH_INTERVAL, SWITCH_REFRESH_DEBOUNCE, UsageAutoRefresh, UsageLevel, blend_windows,
    describe_usage, usage_colour,
};
use orbit_proto::Backend;
use orbit_proto::types::{Limits, Usage};
use std::time::{Duration, Instant};

#[test]
fn usage_view_formats_exact_windows_and_notices() {
    let limits = Limits {
        pct5h: Some(0.92),
        pct7d: Some(0.41),
        exact: true,
        resets5h_at: Some(3_600_000.0),
        ..Default::default()
    };
    let usage = Usage {
        total_input_tokens: 1200,
        total_output_tokens: 300,
        input_tokens: 500,
        context_window: Some(1000),
        context_tokens: Some(500),
        turns: 2,
        ..Default::default()
    };
    let view = describe_usage(Backend::Claude, "Claude Code", Some(&limits), Some(&usage), 0.0);
    let pill = view.pill.as_deref().unwrap();
    assert!(pill.contains("5h 92% · 7d 41%"), "{pill}");
    assert!(pill.contains("1.5k tok"), "{pill}");
    assert!(pill.contains("ctx 50%"), "{pill}");
    assert!(!view.has_approx);
    assert_eq!(view.notice.as_ref().unwrap().level, UsageLevel::Warn);
    assert!(view.notice.as_ref().unwrap().title.contains("92%"));
    let f = view.fraction.unwrap();
    assert!(f < 0.92 && f > 0.85, "{f}: leans on the fuller window");
    assert_eq!(blend_windows(1.0, 0.0), 1.0);
    assert_eq!(blend_windows(0.4, 0.4), 0.4);
    assert!(blend_windows(0.5, 0.1) > blend_windows(0.3, 0.3) && blend_windows(0.5, 0.1) < 0.5);
}

#[test]
fn claude_without_exact_quota_shows_na_even_against_older_bridge() {
    let legacy = Limits {
        pct5h: Some(0.04),
        pct7d: Some(0.95),
        tokens5h: Some(80_000),
        tokens7d: Some(2_400_000),
        exact: false,
        ..Default::default()
    };
    let view = describe_usage(Backend::Claude, "Claude Code", Some(&legacy), None, 0.0);
    assert_eq!(view.pill.as_deref(), Some("Quota N/A"));
    assert_eq!(view.fraction, None);
    assert!(view.notice.is_none());
    assert!(!view.has_approx);
    assert!(view.tooltip.contains("5-hour window: N/A"));
    assert!(view.tooltip.contains("Local transcripts: 5h 80.0k, 7d 2.4M weighted tokens."));
}

#[test]
fn claude_partial_exact_shows_exact_window_and_na_for_other() {
    let partial = Limits {
        pct5h: Some(0.42),
        pct7d: None,
        exact: false,
        exact5h: Some(true),
        exact7d: Some(false),
        ..Default::default()
    };
    let view = describe_usage(Backend::Claude, "Claude Code", Some(&partial), None, 0.0);
    assert_eq!(view.pill.as_deref(), Some("5h 42% · 7d N/A"));
    assert_eq!(view.fraction, Some(0.42));
    assert!(!view.has_approx);
}

#[test]
fn agy_approx_estimate_marks_approx_and_auto_update_hint() {
    let approx = Limits {
        pct5h: Some(0.18),
        pct7d: Some(0.06),
        tokens5h: Some(2_700_000),
        tokens7d: Some(7_200_000),
        exact: false,
        calibrated: true,
        ..Default::default()
    };
    let view = describe_usage(Backend::Agy, "Antigravity CLI", Some(&approx), None, 0.0);
    assert_eq!(view.pill.as_deref(), Some("5h ~18% · 7d ~6%"));
    assert!(view.has_approx);
    assert!(view.tooltip.contains("calibrated"));
    assert!(view.tooltip.contains("Auto-updates while approximate"));
}

#[test]
fn auto_refresh_polls_when_approx_expired_missing_or_streaming() {
    let mut ar = UsageAutoRefresh::default();
    let t0 = Instant::now();
    let exact = Limits {
        pct5h: Some(0.3),
        pct7d: Some(0.2),
        exact: true,
        resets5h_at: Some(9_999_999.0),
        ..Default::default()
    };
    let approx = Limits { pct5h: Some(0.3), pct7d: Some(0.2), exact: false, ..Default::default() };

    // Exact & idle -> no poll.
    assert!(!ar.poll(true, Backend::Claude, Some(&exact), false, t0, 1000.0).send_now);

    // Approx (`~`) -> sends immediately, then waits AUTO_REFRESH_INTERVAL.
    let d1 = ar.poll(true, Backend::Agy, Some(&approx), false, t0, 1000.0);
    assert!(d1.send_now);
    let d2 = ar.poll(true, Backend::Agy, Some(&approx), false, t0 + Duration::from_secs(5), 6000.0);
    assert!(!d2.send_now);
    assert!(d2.next_check_after.is_some());
    let d3 = ar.poll(true, Backend::Agy, Some(&approx), false, t0 + AUTO_REFRESH_INTERVAL, 16_000.0);
    assert!(d3.send_now);

    // Expired reset timestamp triggers refresh after SWITCH_REFRESH_DEBOUNCE.
    let expired = Limits { pct5h: Some(0.3), exact: true, resets5h_at: Some(500.0), ..Default::default() };
    assert!(!ar.poll(true, Backend::Claude, Some(&expired), false, t0 + AUTO_REFRESH_INTERVAL + Duration::from_secs(1), 17_000.0).send_now);
    assert!(ar.poll(true, Backend::Claude, Some(&expired), false, t0 + AUTO_REFRESH_INTERVAL + SWITCH_REFRESH_DEBOUNCE, 19_000.0).send_now);
}

#[test]
fn usage_colour_is_smooth() {
    let pal = Palette::of(ThemeMode::Dark, Agent::Agy, &Default::default());
    let step = |a: egui::Color32, b: egui::Color32| {
        (a.r() as i32 - b.r() as i32)
            .abs()
            .max((a.g() as i32 - b.g() as i32).abs())
            .max((a.b() as i32 - b.b() as i32).abs())
    };
    for i in 0..1000 {
        let (a, b) = (usage_colour(&pal, i as f32 / 1000.0), usage_colour(&pal, (i + 1) as f32 / 1000.0));
        assert!(step(a, b) <= 3, "jump at {i}: {a:?} -> {b:?}");
    }
}
