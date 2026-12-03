use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use orbit_egui::backdrop::Agent;
use orbit_egui::chat_fold::summarize_tool_indices;
use orbit_egui::chat_subagents::{ToolPartition, show_subagents_fold_header};
use orbit_egui::fx::Fx;
use orbit_egui::Effects;
use orbit_egui::settings::{CustomPalette, Settings, ThemeMode};
use orbit_egui::style::Palette;
use orbit_proto::{ToolCallItem, ToolStatus};

fn frame_input(time: f64, width: f32, events: Vec<Event>) -> RawInput {
    RawInput {
        time: Some(time),
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 400.0))),
        events,
        ..Default::default()
    }
}

fn click_at<T>(
    ctx: &egui::Context,
    pos: Pos2,
    width: f32,
    time: f64,
    f: impl Fn(&mut egui::Ui) -> T,
) -> T {
    let mut res = None;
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
                res = Some(f(ui));
            },
        );
        out.textures_delta.clear();
    }
    res.expect("ui callback ran")
}

fn render_once<T>(
    ctx: &egui::Context,
    width: f32,
    time: f64,
    f: impl Fn(&mut egui::Ui) -> T,
) -> T {
    let mut res = None;
    let mut out = ctx.run_ui(frame_input(time, width, vec![]), |ui| {
        res = Some(f(ui));
    });
    out.textures_delta.clear();
    res.expect("ui callback ran")
}

fn make_call(id: &str, title: &str, kind: Option<&str>, status: ToolStatus, parent_id: Option<&str>) -> ToolCallItem {
    ToolCallItem {
        id: id.into(),
        title: title.into(),
        kind: kind.map(str::to_owned),
        status,
        input: None,
        output: None,
        parent_id: parent_id.map(str::to_owned),
        agent_text: None,
    }
}

#[test]
fn active_only_subagents_are_always_visible_and_not_collapsible() {
    let ctx = egui::Context::default();
    let pal = Palette::of(ThemeMode::Dark, Agent::Agy, &CustomPalette::default());
    let calls = [
        make_call("s1", "Sub-agent (Explore): scan repo", Some("agent"), ToolStatus::InProgress, None),
        make_call("s2", "Sub-agent (Review): audit diff", Some("agent"), ToolStatus::Pending, None),
    ];
    let part = ToolPartition::partition(&calls);
    let summary = part.subagents_summary(&calls);
    assert_eq!(summary.label, "2 active sub-agents");
    assert!(!summary.has_collapsible());

    let draw = |ui: &mut egui::Ui| -> (Vec<usize>, Rect) {
        let mut visible = Vec::new();
        let resp = ui.vertical(|ui| {
            let finished_open = show_subagents_fold_header(ui, &pal, &summary, false, Fx::at(0.0, Effects::Fast));
            visible = part.visible_subagents(finished_open);
        });
        (visible, resp.response.rect)
    };

    let (visible, rect) = render_once(&ctx, 360.0, 0.0, draw);
    assert_eq!(visible, [0, 1]);

    // Tapping the status pill must NOT collapse active sub-agents.
    let (visible_after_click, _) = click_at(&ctx, rect.center(), 360.0, 1.0, draw);
    assert_eq!(visible_after_click, [0, 1]);
}

#[test]
fn mixed_active_and_finished_subagents_collapse_only_finished_ones() {
    let ctx = egui::Context::default();
    let pal = Palette::of(ThemeMode::Dark, Agent::Claude, &CustomPalette::default());
    let calls = [
        make_call("r1", "Read src/lib.rs", Some("read"), ToolStatus::Completed, None),
        make_call("s1", "Sub-agent (Design): logo 1", Some("agent"), ToolStatus::Completed, None),
        make_call("s1-c", "Write logo1.svg", Some("edit"), ToolStatus::Completed, Some("s1")),
        make_call("s2", "Sub-agent (Design): logo 2", Some("agent"), ToolStatus::InProgress, None),
        make_call("s2-c", "Run python3 verify.py", Some("execute"), ToolStatus::InProgress, Some("s2")),
        make_call("s3", "Sub-agent (Design): logo 3", Some("agent"), ToolStatus::Failed, None),
    ];
    let part = ToolPartition::partition(&calls);
    // Regular tools only include r1 (subagents and their children are separated).
    assert_eq!(part.regular_roots, [0]);
    let regular_summary = summarize_tool_indices(&calls, &part.regular_all);
    assert_eq!((regular_summary.total, regular_summary.label.as_str()), (1, "1 tool used"));

    let summary = part.subagents_summary(&calls);
    assert_eq!((summary.total, summary.active, summary.finished, summary.failed), (3, 1, 2, 1));
    assert_eq!(summary.label, "3 sub-agents (1 active)");
    assert!(summary.has_collapsible());

    let draw = |ui: &mut egui::Ui, default_open: bool| -> (bool, Vec<usize>, Rect) {
        let mut finished_open = false;
        let mut visible = Vec::new();
        let resp = ui.vertical(|ui| {
            finished_open = show_subagents_fold_header(ui, &pal, &summary, default_open, Fx::at(0.5, Effects::Fast));
            visible = part.visible_subagents(finished_open);
        });
        (finished_open, visible, resp.response.rect)
    };

    // 1. Default collapsed: ONLY the active sub-agent (index 3) is visible.
    let (open, visible, rect) = render_once(&ctx, 360.0, 0.0, |ui| draw(ui, false));
    assert!(!open);
    assert_eq!(visible, [3]);

    // 2. Clicking the pill expands finished sub-agents while keeping the active one first.
    let (open, visible, rect) = click_at(&ctx, rect.center(), 360.0, 1.0, |ui| draw(ui, false));
    assert!(open);
    assert_eq!(visible, [3, 1, 5]);

    // 3. Clicking again collapses ONLY the finished sub-agents; active stays visible!
    let (open, visible, _) = click_at(&ctx, rect.center(), 360.0, 2.0, |ui| draw(ui, false));
    assert!(!open);
    assert_eq!(visible, [3]);

    // 4. Changing global default to Expanded resets the per-message override.
    let (open, visible, _) = render_once(&ctx, 360.0, 3.0, |ui| draw(ui, true));
    assert!(open);
    assert_eq!(visible, [3, 1, 5]);
}

#[test]
fn finished_only_subagents_collapse_completely_and_clamp_on_narrow_screens() {
    let ctx = egui::Context::default();
    let pal = Palette::of(ThemeMode::Light, Agent::Agy, &CustomPalette::default());
    let calls = [
        make_call("s1", "Sub-agent (Explore): scan", Some("agent"), ToolStatus::Completed, None),
        make_call("s2", "Sub-agent (Test): cargo test", Some("agent"), ToolStatus::Failed, None),
    ];
    let part = ToolPartition::partition(&calls);
    let summary = part.subagents_summary(&calls);
    assert_eq!(summary.label, "2 sub-agents");
    assert_eq!(summary.failed, 1);

    let max_w = 110.0;
    let mut pill_rect = Rect::NOTHING;
    let mut visible = Vec::new();
    let mut out = ctx.run_ui(frame_input(0.0, 200.0, vec![]), |ui| {
        ui.allocate_ui_with_layout(vec2(max_w, 120.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            let resp = ui.vertical(|ui| {
                let open = show_subagents_fold_header(ui, &pal, &summary, false, Fx::at(0.0, Effects::Fast));
                visible = part.visible_subagents(open);
            });
            pill_rect = resp.response.rect;
        });
    });
    out.textures_delta.clear();

    assert!(visible.is_empty(), "all-finished subagents start collapsed");
    assert!(pill_rect.width() <= max_w + 0.5, "pill width {} exceeded {}", pill_rect.width(), max_w);
}

#[test]
fn settings_subagent_fold_default_round_trips_and_loads_legacy_json() {
    let legacy: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert!(!legacy.expand_subagents_by_default);

    let mut s = Settings::default();
    s.expand_subagents_by_default = true;
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"expandSubagentsByDefault\":true"));
    let decoded: Settings = serde_json::from_str(&json).unwrap();
    assert!(decoded.expand_subagents_by_default);
}
