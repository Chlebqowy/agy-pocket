use egui::{Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use orbit_egui::backdrop::Agent;
use orbit_egui::chat_fold::{FoldBadge, FoldPill, is_open, set_open, summarize_files, summarize_tools};
use orbit_egui::icons::Icon;
use orbit_egui::settings::{CustomPalette, Settings, ThemeMode};
use orbit_egui::style::Palette;
use orbit_egui::theme::Tone;
use orbit_core::files::FileTouch;
use orbit_proto::{ToolCallItem, ToolStatus};

fn frame_input(time: f64, width: f32, events: Vec<Event>) -> RawInput {
    RawInput {
        time: Some(time),
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 400.0))),
        events,
        ..Default::default()
    }
}

fn click_at(ctx: &egui::Context, pos: Pos2, width: f32, time: f64, f: impl Fn(&mut egui::Ui) -> (bool, Rect)) -> (bool, Rect) {
    let mut res = (false, Rect::NOTHING);
    for (dt, pressed) in [(0.0, true), (0.05, false)] {
        let mut out = ctx.run_ui(
            frame_input(
                time + dt,
                width,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            ),
            |ui| {
                res = f(ui);
            },
        );
        out.textures_delta.clear();
    }
    res
}

fn render_pill(
    ctx: &egui::Context,
    width: f32,
    time: f64,
    f: impl Fn(&mut egui::Ui) -> (bool, Rect),
) -> (bool, Rect) {
    let mut res = (false, Rect::NOTHING);
    let mut out = ctx.run_ui(frame_input(time, width, vec![]), |ui| {
        res = f(ui);
    });
    out.textures_delta.clear();
    res
}

#[test]
fn fold_pill_respects_default_toggles_on_click_and_follows_default_changes() {
    let ctx = egui::Context::default();
    let pal = Palette::of(ThemeMode::Dark, Agent::Agy, &CustomPalette::default());

    let tools = [
        ToolCallItem {
            id: "1".into(),
            title: "Read".into(),
            kind: None,
            status: ToolStatus::Completed,
            input: None,
            output: None,
            parent_id: None,
            agent_text: None,
        },
        ToolCallItem {
            id: "2".into(),
            title: "Edit".into(),
            kind: None,
            status: ToolStatus::Failed,
            input: None,
            output: None,
            parent_id: None,
            agent_text: None,
        },
    ];
    let summary = summarize_tools(&tools);
    let badges = [FoldBadge { text: "1 failed", color: pal.danger }];

    let draw = |ui: &mut egui::Ui, default_open: bool| -> (bool, Rect) {
        let mut open = false;
        let resp = ui.vertical(|ui| {
            open = FoldPill {
                id_salt: "tools-open",
                default_open,
                icon: Icon::Wrench,
                tone: pal.tone(Tone::Other),
                label: &summary.label,
                badges: &badges,
                pulse: None,
            }
            .show(ui);
        });
        (open, resp.response.rect)
    };

    // 1. Collapsed by default.
    let (open, rect) = render_pill(&ctx, 360.0, 0.0, |ui| draw(ui, false));
    assert!(!open);
    assert!(rect.width() > 40.0 && rect.height() >= 28.0);

    // 2. Clicking toggles it open.
    let (open, _) = click_at(&ctx, rect.center(), 360.0, 1.0, |ui| draw(ui, false));
    assert!(open);

    // 3. Clicking again collapses it.
    let (open, _) = click_at(&ctx, rect.center(), 360.0, 2.0, |ui| draw(ui, false));
    assert!(!open);

    // 4. Changing global default to expanded overrides the stale collapsed state.
    let (open, rect2) = render_pill(&ctx, 360.0, 3.0, |ui| draw(ui, true));
    assert!(open);

    // 5. Clicking collapses it while default is expanded.
    let (open, _) = click_at(&ctx, rect2.center(), 360.0, 4.0, |ui| draw(ui, true));
    assert!(!open);
}

#[test]
fn fold_pill_clamps_width_on_narrow_mobile_containers() {
    let ctx = egui::Context::default();
    let pal = Palette::of(ThemeMode::Light, Agent::Claude, &CustomPalette::default());
    let files = [
        FileTouch { path: "/a.rs".into(), name: "a.rs".into(), action: "Edited", added: 120, removed: 45 },
        FileTouch { path: "/b.rs".into(), name: "b.rs".into(), action: "Read", added: 0, removed: 0 },
    ];
    let summary = summarize_files(&files);
    let badges = [
        FoldBadge { text: "+120", color: pal.success },
        FoldBadge { text: "-45", color: pal.danger },
    ];

    let max_w = 110.0;
    let mut pill_rect = Rect::NOTHING;
    let mut out = ctx.run_ui(frame_input(0.0, 200.0, vec![]), |ui| {
        ui.allocate_ui_with_layout(vec2(max_w, 60.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            let resp = ui.vertical(|ui| {
                FoldPill {
                    id_salt: "files-open",
                    default_open: true,
                    icon: Icon::Pencil,
                    tone: pal.tone(Tone::Edit),
                    label: &summary.label,
                    badges: &badges,
                    pulse: None,
                }
                .show(ui);
            });
            pill_rect = resp.response.rect;
        });
    });
    out.textures_delta.clear();
    assert!(pill_rect.width() <= max_w + 0.5, "pill width {} exceeded container {}", pill_rect.width(), max_w);
}

#[test]
fn fold_override_tracks_and_resets_with_default() {
    let ctx = egui::Context::default();
    let id = Id::unique("section-integration-test");

    assert!(!is_open(&ctx, id, false));
    assert!(is_open(&ctx, id, true));

    set_open(&ctx, id, false, true);
    assert!(is_open(&ctx, id, false));
    assert!(is_open(&ctx, id, true));

    set_open(&ctx, id, true, false);
    assert!(!is_open(&ctx, id, true));
    assert!(!is_open(&ctx, id, false));
}

#[test]
fn tools_and_files_summaries_cover_counts_and_states() {
    let running_tools = [
        ToolCallItem {
            id: "1".into(),
            title: "Read".into(),
            kind: None,
            status: ToolStatus::Completed,
            input: None,
            output: None,
            parent_id: None,
            agent_text: None,
        },
        ToolCallItem {
            id: "2".into(),
            title: "Run".into(),
            kind: None,
            status: ToolStatus::InProgress,
            input: None,
            output: None,
            parent_id: None,
            agent_text: None,
        },
    ];
    let ts = summarize_tools(&running_tools);
    assert_eq!((ts.total, ts.running, ts.failed, ts.label.as_str()), (2, 1, 0, "2 tools used"));

    let mod_only = summarize_files(&[FileTouch {
        path: "/p/x.rs".into(),
        name: "x.rs".into(),
        action: "Written",
        added: 12,
        removed: 0,
    }]);
    assert!(mod_only.has_modifications());
    assert_eq!((mod_only.label.as_str(), mod_only.added, mod_only.removed), ("1 file modified", 12, 0));

    let read_only = summarize_files(&[FileTouch {
        path: "/p/y.rs".into(),
        name: "y.rs".into(),
        action: "Read",
        added: 0,
        removed: 0,
    }]);
    assert!(!read_only.has_modifications());
    assert_eq!(read_only.label, "1 file");
}

#[test]
fn settings_fold_defaults_and_json_round_trip() {
    let legacy: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert!(!legacy.expand_tools_by_default);
    assert!(!legacy.expand_files_by_default);

    let mut s = Settings::default();
    s.expand_tools_by_default = true;
    s.expand_files_by_default = true;
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"expandToolsByDefault\":true"));
    assert!(json.contains("\"expandFilesByDefault\":true"));
    let decoded: Settings = serde_json::from_str(&json).unwrap();
    assert!(decoded.expand_tools_by_default);
    assert!(decoded.expand_files_by_default);
}
