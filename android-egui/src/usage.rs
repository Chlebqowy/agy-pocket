//! Quota & token usage presentation plus automatic refresh scheduling for approximate (`~`)
//! estimates.

use crate::style::Palette;
use crate::theme::hex;
use egui::Color32;
use orbit_proto::Backend;
use orbit_proto::types::{Limits, Usage};
use std::time::{Duration, Instant};

pub const USAGE_WARN_AT: f64 = 0.9;
/// Cadence for silent background refreshes while a displayed quota has `~` or a turn is streaming.
pub const AUTO_REFRESH_INTERVAL: Duration = Duration::from_secs(15);
/// Minimum gap before re-refreshing on an agent switch or expired reset timestamp.
pub const SWITCH_REFRESH_DEBOUNCE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageLevel {
    Warn,
    Limit,
}

#[derive(Debug, Clone)]
pub struct UsageNotice {
    pub level: UsageLevel,
    pub key: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct UsageView {
    pub pill: Option<String>,
    pub tooltip: String,
    pub notice: Option<UsageNotice>,
    /// The fullest quota window, 0..=1 (1 at the limit); `None` without quota information.
    pub fraction: Option<f64>,
    /// Whether the displayed quota includes any approximate (`~`) estimate.
    pub has_approx: bool,
}

/// Colour stops of the usage ramp: (fraction used, dark theme, light theme). Uneven on purpose:
/// green stays calm for the first half, then the warm colours follow quickly.
const USAGE_RAMP: [(f32, Color32, Color32); 5] = [
    (0.0, hex(0x5ad08a), hex(0x1c7a45)),
    (0.5, hex(0xa6d85a), hex(0x5f8a12)),
    (0.7, hex(0xefd84a), hex(0x9a7d00)),
    (0.85, hex(0xf09a3e), hex(0xb35a00)),
    (1.0, hex(0xef6b5b), hex(0xbd382b)),
];

/// One figure for the two quota windows: the fuller one leads and the other pulls it down by up
/// to 30 %, less the closer the fuller one is to its limit (at 100 % it is exactly 1).
pub fn blend_windows(a: f64, b: f64) -> f64 {
    let (hi, lo) = (a.max(b).clamp(0.0, 1.0), a.min(b).clamp(0.0, 1.0));
    let pull = 0.3 * (1.0 - hi.powi(3));
    hi + (lo - hi) * pull
}

/// The colour for `fraction` of a quota used: green, lime, yellow, orange, red, with every
/// segment eased so the change is smooth and has no visible kinks at the stops.
pub fn usage_colour(pal: &Palette, fraction: f32) -> Color32 {
    let f = fraction.clamp(0.0, 1.0);
    let pick = |s: &(f32, Color32, Color32)| if pal.light { s.2 } else { s.1 };
    let i = USAGE_RAMP.iter().rposition(|s| s.0 <= f).unwrap_or(0).min(USAGE_RAMP.len() - 2);
    let (a, b) = (&USAGE_RAMP[i], &USAGE_RAMP[i + 1]);
    let t = ((f - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    crate::theme::lerp(pick(a), pick(b), t * t * (3.0 - 2.0 * t))
}

pub fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

pub fn format_duration_ms(ms: f64) -> String {
    let mins = (ms / 60_000.0).round().max(1.0) as u64;
    if mins < 60 {
        return format!("{mins} min");
    }
    let h = mins / 60;
    let m = mins % 60;
    if h < 24 {
        if m > 0 { format!("{h} h {m} min") } else { format!("{h} h") }
    } else {
        let d = h / 24;
        let rem = h % 24;
        if rem > 0 { format!("{d} d {rem} h") } else { format!("{d} d") }
    }
}

fn pct(x: f64) -> u32 {
    (x * 100.0).round().clamp(0.0, 100.0) as u32
}

/// `formatReset`: "15:40 (in 1 h 12 min)", with the weekday when it isn't today (local time
/// and the system's 12/24 h setting on Android; UTC on the desktop).
pub fn format_reset(at_ms: f64, now_ms: f64) -> String {
    format!("{} (in {})", clock::when(at_ms, now_ms), format_duration_ms(at_ms - now_ms))
}

/// Resolves the effective `(pct, is_exact)` for each window, dropping non-exact percentages for
/// Claude even when talking to an older bridge that still sent hardcoded Claude guesses.
fn effective_windows(backend: Backend, lim: &Limits) -> ((Option<f64>, bool), (Option<f64>, bool)) {
    let e5 = lim.is_5h_exact();
    let e7 = lim.is_7d_exact();
    let p5 = lim
        .pct5h
        .filter(|v| v.is_finite())
        .filter(|_| !matches!(backend, Backend::Claude | Backend::Kimi) || e5);
    let p7 = lim
        .pct7d
        .filter(|v| v.is_finite())
        .filter(|_| !matches!(backend, Backend::Claude | Backend::Kimi) || e7);
    ((p5, e5), (p7, e7))
}

/// Whether `limits` for `backend` will display an approximate (`~`) quota percentage.
pub fn effective_has_approx(backend: Backend, lim: &Limits) -> bool {
    if lim.no_limits {
        return false;
    }
    let ((p5, e5), (p7, e7)) = effective_windows(backend, lim);
    (p5.is_some() && !e5) || (p7.is_some() && !e7)
}

fn format_window(pct_val: Option<f64>, exact: bool) -> String {
    match pct_val {
        Some(v) => {
            let approx = if exact { "" } else { "~" };
            format!("{approx}{}%", pct(v))
        }
        None => "N/A".to_owned(),
    }
}

pub fn describe_usage(backend: Backend, agent_name: &str, limits: Option<&Limits>, usage: Option<&Usage>, now_ms: f64) -> UsageView {
    let mut parts = Vec::new();
    let mut tips = Vec::new();
    let mut notice = None;
    let mut fraction = None;
    let mut has_approx = false;

    if let Some(lim) = limits
        && !lim.no_limits
    {
        let ((p5, e5), (p7, e7)) = effective_windows(backend, lim);
        has_approx = (p5.is_some() && !e5) || (p7.is_some() && !e7);
        let has_na = p5.is_none() || p7.is_none();

        let w5 = format_window(p5, e5);
        let w7 = format_window(p7, e7);
        let long_label = if backend == Backend::Kimi { "monthly" } else { "7d" };
        let long_name = if backend == Backend::Kimi { "monthly" } else { "7-day" };
        if p5.is_none() && p7.is_none() {
            parts.push(if lim.limit_hit {
                "Limit reached".into()
        } else {
                "Quota N/A".into()
            });
        } else {
            parts.push(format!("5h {w5} · {long_label} {w7}"));
        }

        let reset5 = lim
            .resets5h_at
            .filter(|v| *v > 0.0)
            .map(|at| format!(", resets {}", format_reset(at, now_ms)))
            .unwrap_or_default();
        let reset7 = lim
            .resets7d_at
            .filter(|v| *v > 0.0)
            .map(|at| format!(", resets {}", format_reset(at, now_ms)))
            .unwrap_or_default();
        tips.push(format!("5-hour window: {w5}{reset5}"));
        tips.push(format!("{} window: {w7}{reset7}", if backend == Backend::Kimi { "Monthly" } else { "7-day" }));
        if backend == Backend::Kimi {
            tips.push("Kimi membership usage is monthly, not a 7-day window.".into());
        }

        let tok5 = lim.tokens5h.unwrap_or(0);
        let tok7 = lim.tokens7d.unwrap_or(0);
        if has_approx {
            let cal = if lim.calibrated { ", calibrated" } else { "" };
            tips.push(format!(
                "Estimated from local transcripts (5h {}, 7d {} weighted tokens{cal}): {agent_name} doesn't report its quota.",
                format_tokens(tok5),
                format_tokens(tok7),
            ));
        } else if has_na {
            if tok5 > 0 || tok7 > 0 {
                tips.push(format!(
                    "Local transcripts: 5h {}, 7d {} weighted tokens.",
                    format_tokens(tok5),
                    format_tokens(tok7),
                ));
            }
            if matches!(backend, Backend::Claude | Backend::Kimi) {
                tips.push(format!(
                    "{agent_name} quota isn't available locally until it reports a rate limit."
                ));
            } else {
                tips.push(format!("{agent_name} doesn't report its quota locally."));
            }
        }

        fraction = if lim.limit_hit {
            Some(1.0)
        } else {
            match (p5, p7) {
                (Some(a), Some(b)) => Some(blend_windows(a, b)),
                (Some(a), None) | (None, Some(a)) => Some(a.clamp(0.0, 1.0)),
                (None, None) => None,
            }
        };

        if lim.limit_hit {
            let reset_at = lim.limit_resets_at.filter(|v| *v > 0.0);
            let key = format!("limit-{}", reset_at.map_or_else(|| "unknown".to_owned(), |v| (v as u64).to_string()));
            let body = if let Some(at) = reset_at {
                format!("It resets at {}.", format_reset(at, now_ms))
            } else if let Some(msg) = lim.limit_message.as_deref().filter(|m| !m.is_empty()) {
                format!("The reset time wasn't reported: {msg}")
            } else {
                "The reset time wasn't reported.".into()
            };
            notice = Some(UsageNotice {
                level: UsageLevel::Limit,
                key,
                title: format!("{agent_name} usage limit reached"),
                body,
            });
        } else {
            let candidate = match (p5, p7) {
                (Some(a), Some(b)) if b >= a => Some((long_label, b, e7, lim.resets7d_at, long_name)),
                (Some(a), _) => Some(("5h", a, e5, lim.resets5h_at, "5-hour")),
                (None, Some(b)) => Some((long_label, b, e7, lim.resets7d_at, long_name)),
                (None, None) => None,
            };
            if let Some((worst, worst_pct, worst_exact, reset_at, window_name)) = candidate
                && worst_pct >= USAGE_WARN_AT
            {
                let reset_at = reset_at.filter(|v| *v > 0.0);
                let key = format!(
                    "warn-{worst}-{}",
                    reset_at
                        .map(|v| v as u64)
                        .unwrap_or((worst_pct * 20.0).floor() as u64)
                );
                let body = if let Some(at) = reset_at {
                    format!("The window resets at {}.", format_reset(at, now_ms))
                } else if worst_exact {
                    "Close to the limit.".into()
                } else {
                    "Estimated from local transcripts, the real limit may differ.".into()
                };
                let approx = if worst_exact { "" } else { "~" };
                notice = Some(UsageNotice {
                    level: UsageLevel::Warn,
                    key,
                    title: format!("{agent_name} {window_name} usage at {approx}{}%", pct(worst_pct)),
                    body,
                });
            }
        }
    }

    if let Some(u) = usage {
        if u.total_input_tokens > 0 || u.total_output_tokens > 0 {
            let conv = u.total_input_tokens + u.total_output_tokens;
            parts.push(format!("{} tok", format_tokens(conv)));
            let mut tip = format!("This conversation: {} in / {} out", format_tokens(u.total_input_tokens), format_tokens(u.total_output_tokens));
            if u.total_cache_read_tokens > 0 {
                tip.push_str(&format!(" (+{} cache reads)", format_tokens(u.total_cache_read_tokens)));
            }
            if u.turns > 0 {
                tip.push_str(&format!(" over {} turn{}", u.turns, if u.turns == 1 { "" } else { "s" }));
            }
            tips.push(tip);
        } else if u.input_tokens > 0 || u.output_tokens > 0 {
            parts.push(format!("{} in / {} out", format_tokens(u.input_tokens), format_tokens(u.output_tokens)));
        }
        // `input_tokens` adds up every API call of a turn, so only the bridge's last-call count
        // says how full the window is.
        if let Some(ctx) = u.context_window
            && ctx > 0
            && let Some(used) = u.context_tokens.filter(|n| *n > 0)
        {
            let pct_ctx = ((used as f64 / ctx as f64) * 100.0).round().clamp(0.0, 100.0) as u32;
            parts.push(format!("ctx {pct_ctx}%"));
            tips.push(format!("Context window: {pct_ctx}% ({} of {})", format_tokens(used), format_tokens(ctx)));
        }
        if let Some(tps) = u.tokens_per_sec
            && tps.is_finite()
            && tps > 0.0
        {
            parts.push(format!("{tps:.1} tok/s"));
        }
        if let Some(cost) = u.cost_usd
            && cost.is_finite()
            && cost > 0.0
        {
            tips.push(format!("Last turn cost: ${cost:.3}"));
        }
    }

    tips.push(if has_approx { "Auto-updates while approximate · Tap to refresh.".into() } else { "Tap to refresh.".into() });
    UsageView { pill: (!parts.is_empty()).then(|| parts.join(" · ")), tooltip: tips.join("\n"), notice, fraction, has_approx }
}

/// Schedules silent `usage:refresh` polls whenever the active agent displays an approximate (`~`)
/// estimate, has an expired reset window, is missing limits, or is actively streaming.
#[derive(Debug, Default)]
pub struct UsageAutoRefresh {
    last_sent: Option<Instant>,
    last_agent: Option<Backend>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefreshDecision {
    pub send_now: bool,
    pub next_check_after: Option<Duration>,
}

impl UsageAutoRefresh {
    pub fn reset(&mut self) {
        self.last_sent = None;
        self.last_agent = None;
    }

    pub fn note_manual_refresh(&mut self, now: Instant) {
        self.last_sent = Some(now);
    }

    pub fn poll(
        &mut self,
        connected: bool,
        agent: Backend,
        limits: Option<&Limits>,
        is_streaming: bool,
        now: Instant,
        now_ms: f64,
    ) -> RefreshDecision {
        if !connected || limits.is_some_and(|l| l.no_limits) {
            return RefreshDecision { send_now: false, next_check_after: None };
        }
        let approx = limits.is_some_and(|l| effective_has_approx(agent, l));
        let expired = limits.is_some_and(|l| l.has_expired_reset(now_ms));
        let missing = limits.is_none();
        let needs_poll = approx || expired || missing || is_streaming;
        let agent_changed = self.last_agent.is_some_and(|prev| prev != agent);
        self.last_agent = Some(agent);

        if !needs_poll {
            return RefreshDecision { send_now: false, next_check_after: None };
        }

        let min_gap = if agent_changed || expired { SWITCH_REFRESH_DEBOUNCE } else { AUTO_REFRESH_INTERVAL };
        match self.last_sent {
            None => {
                self.last_sent = Some(now);
                RefreshDecision { send_now: true, next_check_after: Some(AUTO_REFRESH_INTERVAL) }
            }
            Some(prev) => {
                let elapsed = now.saturating_duration_since(prev);
                if elapsed >= min_gap {
                    self.last_sent = Some(now);
                    RefreshDecision { send_now: true, next_check_after: Some(AUTO_REFRESH_INTERVAL) }
                } else {
                    RefreshDecision { send_now: false, next_check_after: Some(min_gap - elapsed) }
                }
            }
        }
    }
}

/// Local clock text for [`format_reset`] (`toLocaleTimeString({hour: '2-digit', minute:
/// '2-digit'})`, weekday prefix on other days), cached per minute.
mod clock {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static CACHE: RefCell<HashMap<(i64, i64), String>> = RefCell::new(HashMap::new());
    }

    pub fn when(at_ms: f64, now_ms: f64) -> String {
        let key = ((at_ms / 60_000.0).floor() as i64, (now_ms / 60_000.0).floor() as i64);
        if let Some(s) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
            return s;
        }
        let s = compute(at_ms as i64, now_ms as i64);
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() > 64 {
                c.clear();
            }
            c.insert(key, s.clone());
        });
        s
    }

    #[cfg(target_os = "android")]
    fn compute(at: i64, now: i64) -> String {
        java(at, now).unwrap_or_else(|| utc(at, now))
    }

    #[cfg(not(target_os = "android"))]
    fn compute(at: i64, now: i64) -> String {
        utc(at, now)
    }

    /// `HH:MM` in UTC (desktop fallback), weekday when not today.
    pub(super) fn utc(at: i64, now: i64) -> String {
        const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        let day = |ms: i64| ms.div_euclid(86_400_000);
        let mins = at.rem_euclid(86_400_000) / 60_000;
        let time = format!("{:02}:{:02}", mins / 60, mins % 60);
        if day(at) == day(now) { time } else { format!("{} {time}", DAYS[(day(at) + 4).rem_euclid(7) as usize]) }
    }

    /// The device's time zone, locale and 12/24 h setting, through `SimpleDateFormat`.
    #[cfg(target_os = "android")]
    fn java(at: i64, now: i64) -> Option<String> {
        use jni::objects::{JObject, JString, JValue};
        let ctx = ndk_context::android_context();
        // Safety: android-activity initialised ndk-context with the process VM and the
        // application context (a global reference that lives as long as the process).
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let app = unsafe { JObject::from_raw(ctx.context().cast()) };
        let out = env.with_local_frame(16, |env| -> jni::errors::Result<String> {
            let is24 = env
                .call_static_method("android/text/format/DateFormat", "is24HourFormat", "(Landroid/content/Context;)Z", &[JValue::Object(&app)])?
                .z()?;
            let fmt = |env: &mut jni::JNIEnv, pattern: &str, ms: i64| -> jni::errors::Result<String> {
                let p = env.new_string(pattern)?;
                let f = env.new_object("java/text/SimpleDateFormat", "(Ljava/lang/String;)V", &[JValue::Object(&p)])?;
                let d = env.new_object("java/util/Date", "(J)V", &[JValue::Long(ms)])?;
                let s = env.call_method(&f, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[JValue::Object(&d)])?.l()?;
                let s: String = env.get_string(&JString::from(s))?.into();
                Ok(s)
            };
            let time = fmt(env, if is24 { "HH:mm" } else { "hh:mm a" }, at)?;
            let same = fmt(env, "yyyyMMdd", at)? == fmt(env, "yyyyMMdd", now)?;
            Ok(if same { time } else { format!("{} {time}", fmt(env, "EEE", at)?) })
        });
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        out.map_err(|e| log::warn!("format reset time: {e}")).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ThemeMode;

    #[test]
    fn usage_view_formats_exact_windows_and_notices() {
        let limits = Limits { pct5h: Some(0.92), pct7d: Some(0.41), exact: true, resets5h_at: Some(3_600_000.0), ..Default::default() };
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
        // Older bridges sent hardcoded fake pct5h/pct7d with exact: false for Claude.
        let legacy = Limits { pct5h: Some(0.04), pct7d: Some(0.95), tokens5h: Some(80_000), tokens7d: Some(2_400_000), exact: false, ..Default::default() };
        let view = describe_usage(Backend::Claude, "Claude Code", Some(&legacy), None, 0.0);
        assert_eq!(view.pill.as_deref(), Some("Quota N/A"));
        assert_eq!(view.fraction, None);
        assert!(view.notice.is_none(), "never fires bogus warnings from non-exact Claude estimates");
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
    fn kimi_uses_a_monthly_window_and_rejects_estimates() {
        let limits = Limits {
            pct5h: Some(0.2),
            pct7d: Some(0.4),
            exact: false,
            ..Default::default()
        };
        let view = describe_usage(Backend::Kimi, "Kimi Code", Some(&limits), None, 0.0);
        assert_eq!(view.pill.as_deref(), Some("Quota N/A"));
        assert!(view.tooltip.contains("Monthly window: N/A"));
        assert!(view.tooltip.contains("monthly, not a 7-day window"));

        let exact = Limits {
            pct7d: Some(0.4),
            exact: true,
            ..Default::default()
        };
        let view = describe_usage(Backend::Kimi, "Kimi Code", Some(&exact), None, 0.0);
        assert_eq!(view.pill.as_deref(), Some("5h N/A · monthly 40%"));
        assert!(!view.tooltip.contains("7-day window: 40%"));
    }

    #[test]
    fn auto_refresh_polls_only_when_approx_expired_missing_or_streaming() {
        let mut ar = UsageAutoRefresh::default();
        let t0 = Instant::now();
        let exact = Limits {
            pct5h: Some(0.3),
            pct7d: Some(0.2),
            exact: true,
            resets5h_at: Some(9_999_999.0),
            ..Default::default()
        };
        let approx = Limits {
            pct5h: Some(0.3),
            pct7d: Some(0.2),
            exact: false,
            ..Default::default()
        };

        // Exact & idle -> no poll.
        assert!(
            !ar.poll(true, Backend::Claude, Some(&exact), false, t0, 1000.0)
                .send_now
        );

        // Approx (`~`) -> sends immediately, then waits AUTO_REFRESH_INTERVAL.
        let d1 = ar.poll(true, Backend::Agy, Some(&approx), false, t0, 1000.0);
        assert!(d1.send_now);
        let d2 = ar.poll(
            true,
            Backend::Agy,
            Some(&approx),
            false,
            t0 + Duration::from_secs(5),
            6000.0,
        );
        assert!(!d2.send_now);
        assert!(d2.next_check_after.is_some());
        let d3 = ar.poll(
            true,
            Backend::Agy,
            Some(&approx),
            false,
            t0 + AUTO_REFRESH_INTERVAL,
            16_000.0,
        );
        assert!(d3.send_now);

        // Expired reset timestamp triggers refresh after SWITCH_REFRESH_DEBOUNCE.
        let expired = Limits {
            pct5h: Some(0.3),
            exact: true,
            resets5h_at: Some(500.0),
            ..Default::default()
        };
        assert!(
            !ar.poll(
                true,
                Backend::Claude,
                Some(&expired),
                false,
                t0 + AUTO_REFRESH_INTERVAL + Duration::from_secs(1),
                17_000.0
            )
            .send_now
        );
        assert!(
            ar.poll(
                true,
                Backend::Claude,
                Some(&expired),
                false,
                t0 + AUTO_REFRESH_INTERVAL + SWITCH_REFRESH_DEBOUNCE,
                19_000.0
            )
            .send_now
        );
    }

    #[test]
    fn usage_colour_runs_from_green_to_red_without_jumps() {
        let pal = Palette::of(
            ThemeMode::Dark,
            crate::backdrop::Agent::Agy,
            &Default::default(),
        );
        assert_eq!(usage_colour(&pal, 0.0), USAGE_RAMP[0].1);
        assert_eq!(usage_colour(&pal, 0.5), USAGE_RAMP[1].1);
        assert_eq!(usage_colour(&pal, 0.7), USAGE_RAMP[2].1);
        assert_eq!(usage_colour(&pal, 1.0), USAGE_RAMP[4].1);
        assert_eq!(usage_colour(&pal, 3.0), USAGE_RAMP[4].1, "clamped");
        let step = |a: Color32, b: Color32| {
            (a.r() as i32 - b.r() as i32)
                .abs()
                .max((a.g() as i32 - b.g() as i32).abs())
                .max((a.b() as i32 - b.b() as i32).abs())
        };
        for i in 0..1000 {
            let (a, b) = (
                usage_colour(&pal, i as f32 / 1000.0),
                usage_colour(&pal, (i + 1) as f32 / 1000.0),
            );
            assert!(step(a, b) <= 3, "jump at {i}: {a:?} -> {b:?}");
        }
        let light = Palette::of(
            ThemeMode::Light,
            crate::backdrop::Agent::Agy,
            &Default::default(),
        );
        assert_eq!(usage_colour(&light, 0.0), USAGE_RAMP[0].2);
    }
}
