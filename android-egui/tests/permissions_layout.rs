//! Headless egui layout tests verifying that the approval/question card never overflows
//! vertically or horizontally when the keyboard is open or the screen is in landscape.

use egui::epaint::ClippedShape;
use egui::{Rect, Shape, pos2, vec2};
use orbit_egui::backdrop::Agent;
use orbit_egui::permissions::PermissionState;
use orbit_egui::settings::ThemeMode;
use orbit_egui::theme::Theme;
use orbit_egui::{permission_max_height, style};
use orbit_proto::types::{Permission, PermissionOption, PermissionToolCall, Question, QuestionOption};
use serde_json::json;

fn long_tool_approval() -> Permission {
    Permission {
        rpc_id: json!("tool-1"),
        session_id: "claude-1".into(),
        kind: None,
        tool_call: PermissionToolCall {
            title: "Run shell command to inspect /data/data/com.termux/files/home/agy-pocket/android-egui/src/permissions.rs and verify every single wrapped line in portrait and landscape".into(),
            raw_input: Some(json!({
                "command": "cd /data/data/com.termux/files/home/agy-pocket && git diff --stat && cargo test --all-targets -- --nocapture",
                "description": "Verify approval card layout with a very long multiline payload so both title and input require scrolling in tight viewports",
                "paths": [
                    "/data/data/com.termux/files/home/agy-pocket/android-egui/src/permissions.rs",
                    "/data/data/com.termux/files/home/agy-pocket/android-egui/src/lib.rs",
                    "/data/data/com.termux/files/home/agy-pocket/android-egui/src/composer.rs",
                    "/data/data/com.termux/files/home/agy-pocket/android-egui/src/style.rs",
                    "/data/data/com.termux/files/home/agy-pocket/android-egui/src/theme.rs",
                    "/data/data/com.termux/files/home/agy-pocket/android-egui/src/fx.rs"
                ]
            })),
            ..Default::default()
        },
        options: vec![
            PermissionOption { option_id: "allow_once".into(), name: "Allow once".into(), kind: "allow_once".into() },
            PermissionOption { option_id: "allow_always".into(), name: "Always allow".into(), kind: "allow_always".into() },
            PermissionOption { option_id: "reject_once".into(), name: "Reject".into(), kind: "reject_once".into() },
        ],
        questions: Vec::new(),
        ..Default::default()
    }
}

fn wrapping_buttons_approval() -> Permission {
    let mut p = long_tool_approval();
    p.rpc_id = json!("tool-wrap");
    p.options = vec![
        PermissionOption { option_id: "allow_once".into(), name: "Allow once".into(), kind: "allow_once".into() },
        PermissionOption { option_id: "allow_session".into(), name: "Allow for session".into(), kind: "allow_always".into() },
        PermissionOption { option_id: "allow_project".into(), name: "Always allow in project".into(), kind: "allow_always".into() },
        PermissionOption { option_id: "reject_once".into(), name: "Reject".into(), kind: "reject_once".into() },
    ];
    p
}

fn sample_question_card() -> Permission {
    Permission {
        rpc_id: json!("q-long"),
        session_id: "claude-1".into(),
        kind: Some("question".into()),
        questions: vec![
            Question {
                question: "Which layout mode should Orbit use when the screen height is constrained by the soft keyboard or landscape orientation?".into(),
                header: Some("Responsive Layout Behavior".into()),
                multi_select: false,
                options: vec![
                    QuestionOption {
                        label: "Compact card with scrolling body".into(),
                        description: Some("Shrinks chrome padding and keeps every line of text clipped inside the card.".into()),
                    },
                    QuestionOption {
                        label: "Full-card scroll when ultra-tight".into(),
                        description: Some("Allows scrolling header, content and buttons together inside the bounded box.".into()),
                    },
                ],
            },
            Question {
                question: "Extra checks to run?".into(),
                header: Some("Checks".into()),
                multi_select: true,
                options: vec![
                    QuestionOption { label: "Portrait + keyboard".into(), description: None },
                    QuestionOption { label: "Landscape".into(), description: None },
                ],
            },
        ],
        ..Default::default()
    }
}

fn collect_text_bounds(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Text(t) => {
            let visible = t.visual_bounding_rect().intersect(clip);
            if visible.is_positive() {
                out.push((t.galley.text().to_owned(), visible));
            }
        }
        Shape::Vec(list) => {
            for s in list {
                collect_text_bounds(s, clip, out);
            }
        }
        _ => {}
    }
}

fn all_visible_text(shapes: &[ClippedShape]) -> Vec<(String, Rect)> {
    let mut out = Vec::new();
    for cs in shapes {
        collect_text_bounds(&cs.shape, cs.clip_rect, &mut out);
    }
    out
}

fn run_card_scenario(
    ctx: &egui::Context,
    state: &mut PermissionState,
    perm: &Permission,
    screen_size: egui::Vec2,
    card_w: f32,
    max_h: f32,
    expect_visible: bool,
    label: &str,
) -> (f32, Vec<(String, Rect)>) {
    let pal = Theme::of(ThemeMode::Dark, Agent::Claude, &Default::default());
    let mut card_height = 0.0;
    let mut last_texts = Vec::new();
    let origin = pos2(12.0, 20.0);

    // Run 3 frames so presence animation & height feedback settle completely.
    let mut prev_height = 0.0;
    for frame in 0..3 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), screen_size)),
            time: Some(frame as f64 * 0.5),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            let area = Rect::from_min_size(origin, vec2(card_w, max_h));
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let top = ui.cursor().top();
                state.show(ui, &pal, ThemeMode::Dark, None, Some(perm), max_h);
                card_height = (ui.cursor().top() - top).max(0.0);
            });
        });
        if frame == 2 {
            assert!(
                (card_height - prev_height).abs() < 0.5,
                "{label}: card height oscillated ({prev_height:.1} -> {card_height:.1})"
            );
        }
        prev_height = card_height;
        last_texts = all_visible_text(&output.shapes);
        output.textures_delta.clear();
    }

    let bounds = Rect::from_min_size(origin, vec2(card_w, max_h));
    assert!(
        card_height <= max_h + 0.5,
        "{label}: card height {card_height:.1} exceeded max_height {max_h:.1}"
    );
    if expect_visible {
        assert!(
            card_height >= 36.0 && !last_texts.is_empty(),
            "{label}: expected visible card with text, got height={card_height:.1}, texts={}",
            last_texts.len()
        );
    } else {
        assert!(
            card_height < 1.0 && last_texts.is_empty(),
            "{label}: expected card hidden when max_height={max_h:.1}, got height={card_height:.1}"
        );
    }

    let tol = 1.0;
    for (text, r) in &last_texts {
        assert!(
            r.left() >= bounds.left() - tol
                && r.right() <= bounds.right() + tol
                && r.top() >= bounds.top() - tol
                && r.bottom() <= bounds.bottom() + tol,
            "{label}: text {text:?} rect {r:?} overflowed card bounds {bounds:?}"
        );
    }
    (card_height, last_texts)
}

#[test]
fn tool_approval_never_overflows_with_keyboard_or_landscape() {
    let ctx = egui::Context::default();
    style::install_fonts(&ctx);
    let mut state = PermissionState::default();
    let perm = long_tool_approval();

    // Portrait normal -> Portrait + keyboard -> Portrait + tall keyboard -> Landscape -> Landscape + keyboard
    let cases = [
        ("portrait-normal", vec2(393.0, 851.0), 369.0, 420.0, true),
        ("portrait-keyboard-160", vec2(393.0, 500.0), 369.0, 160.0, true),
        ("portrait-keyboard-120", vec2(393.0, 440.0), 369.0, 120.0, true),
        ("portrait-keyboard-80", vec2(393.0, 400.0), 369.0, 80.0, true),
        ("landscape-150", vec2(851.0, 393.0), 796.0, 150.0, true),
        ("landscape-110", vec2(800.0, 360.0), 776.0, 110.0, true),
        ("landscape-64", vec2(800.0, 320.0), 776.0, 64.0, true),
        ("landscape-keyboard-no-room", vec2(800.0, 200.0), 776.0, 20.0, false),
        ("back-to-portrait", vec2(393.0, 851.0), 369.0, 420.0, true),
    ];

    for (name, screen, w, max_h, visible) in cases {
        let (_, texts) = run_card_scenario(&ctx, &mut state, &perm, screen, w, max_h, visible, name);
        if visible {
            let head = texts.iter().find(|(t, _)| t.contains("APPROVAL REQUIRED"));
            assert!(head.is_some(), "{name}: header text missing");
            if max_h >= 110.0 {
                // Buttons and body text must all be visible inside the card without clipping off.
                for btn in ["Allow once", "Always allow", "Reject"] {
                    assert!(
                        texts.iter().any(|(t, _)| t == btn),
                        "{name}: expected button {btn:?} visible inside card"
                    );
                }
                assert!(
                    texts.iter().any(|(t, _)| t.contains("Run shell command")),
                    "{name}: expected tool title visible inside card"
                );
            }
            if name.starts_with("landscape-") && max_h >= 110.0 {
                // Landscape compact mode places header and action buttons on one row.
                let head_y = head.unwrap().1.center().y;
                let allow_y = texts.iter().find(|(t, _)| t == "Allow once").unwrap().1.center().y;
                assert!(
                    (head_y - allow_y).abs() < 8.0,
                    "{name}: expected inline header+actions row in landscape (head_y={head_y:.1}, allow_y={allow_y:.1})"
                );
            }
        }
    }
}

#[test]
fn unbroken_long_tokens_never_overflow_horizontally() {
    let ctx = egui::Context::default();
    style::install_fonts(&ctx);
    let mut state = PermissionState::default();
    let long_token = format!("https://example.com/{}", "segment_".repeat(40));
    let perm = Permission {
        rpc_id: json!("tool-unbroken"),
        session_id: "claude-1".into(),
        tool_call: PermissionToolCall {
            title: long_token.clone(),
            raw_input: Some(json!({ "url": long_token })),
            ..Default::default()
        },
        ..Default::default()
    };
    for (name, w, max_h) in [
        ("unbroken-portrait-kb", 336.0, 140.0),
        ("unbroken-landscape", 776.0, 120.0),
        ("unbroken-ultra-tight", 336.0, 72.0),
    ] {
        run_card_scenario(&ctx, &mut state, &perm, vec2(w + 24.0, 400.0), w, max_h, true, name);
    }
}

#[test]
fn wrapped_buttons_and_question_card_stay_within_bounds() {
    let ctx = egui::Context::default();
    style::install_fonts(&ctx);

    let mut tool_state = PermissionState::default();
    let wrapped = wrapping_buttons_approval();
    for (name, w, max_h) in [
        ("narrow-wrapped-140", 336.0, 140.0),
        ("narrow-wrapped-96", 336.0, 96.0),
        ("narrow-wrapped-60", 336.0, 60.0),
        ("landscape-wrapped-120", 776.0, 120.0),
    ] {
        run_card_scenario(&ctx, &mut tool_state, &wrapped, vec2(w + 24.0, 400.0), w, max_h, true, name);
    }

    let mut q_state = PermissionState::default();
    let q = sample_question_card();
    for (name, w, max_h) in [
        ("question-portrait-360", 369.0, 360.0),
        ("question-keyboard-140", 369.0, 140.0),
        ("question-keyboard-84", 369.0, 84.0),
        ("question-landscape-130", 796.0, 130.0),
        ("question-landscape-60", 796.0, 60.0),
    ] {
        run_card_scenario(&ctx, &mut q_state, &q, vec2(w + 24.0, 450.0), w, max_h, true, name);
    }
}

#[test]
fn permission_max_height_leaves_room_for_composer() {
    // Landscape phone: body_h = 260, composer = 120 -> overhead 10 -> avail = 130
    assert_eq!(permission_max_height(260.0, 120.0), 130.0);
    // Landscape + keyboard: body_h = 120, composer = 120 -> avail = 0
    assert_eq!(permission_max_height(120.0, 120.0), 0.0);
    // Portrait normal: body_h = 720, composer = 120 -> avail = 590, min_chat = 160 -> 430
    assert_eq!(permission_max_height(720.0, 120.0), 430.0);
}
