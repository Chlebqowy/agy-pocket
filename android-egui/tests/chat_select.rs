use egui::{Color32, Event, FontId, Modifiers, PointerButton, Pos2, RawInput, Rect, TouchDeviceId, TouchId, TouchPhase, pos2, vec2};
use orbit_egui::backdrop::Agent;
use orbit_egui::chat_select::{ChatSelection, MessageKey, SelectableOptions, slice_chars, word_bounds_at};
use orbit_egui::settings::{CustomPalette, ThemeMode};
use orbit_egui::style::Palette;

fn touch_input(time: f64, pos: Pos2, phase: TouchPhase, button_pressed: Option<bool>) -> RawInput {
    let mut events = vec![
        Event::PointerMoved(pos),
        Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(1),
            phase,
            pos,
            force: None,
        },
    ];
    if let Some(pressed) = button_pressed {
        events.push(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    RawInput {
        time: Some(time),
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 600.0))),
        events,
        ..Default::default()
    }
}

fn run_bubble_frame(ctx: &egui::Context, sel: &mut ChatSelection, pal: &Palette, input: RawInput, text: &str) -> Rect {
    let mut bubble_rect = Rect::NOTHING;
    let mut out = ctx.run_ui(input, |ui| {
        let vp = ui.ctx().content_rect();
        sel.begin_frame(vp);
        let job = egui::text::LayoutJob::simple(text.to_owned(), FontId::proportional(14.0), Color32::WHITE, 260.0);
        let (_, _, resp) = sel.show_job(
            ui,
            pal,
            MessageKey::Sent(0),
            "user-bubble",
            job,
            Color32::WHITE,
            SelectableOptions { on_accent_bg: true, suppress_tap_select: false },
        );
        bubble_rect = resp.rect;
        sel.finish_frame(ui.ctx(), pal, true);
    });
    out.textures_delta.clear();
    bubble_rect
}

#[test]
fn word_bounds_and_unicode_slicing() {
    let s = "hello world! path/to/file.rs";
    let (a, b) = word_bounds_at(s, 1);
    assert_eq!(slice_chars(s, a, b), "hello");
    // Space falls back to adjacent word.
    let (a, b) = word_bounds_at(s, 5);
    assert_eq!(slice_chars(s, a, b), "hello");
    // File path stays grouped.
    let (a, b) = word_bounds_at(s, 20);
    assert_eq!(slice_chars(s, a, b), "path/to/file.rs");

    let u = "héllo 🌍 world";
    assert_eq!(slice_chars(u, 0, 5), "héllo");
    assert_eq!(slice_chars(u, 6, 7), "🌍");
    assert_eq!(slice_chars(u, 8, 99), "world");
}

#[test]
fn touch_long_press_selects_word_and_scroll_drag_does_not() {
    let ctx = egui::Context::default();
    let pal = Palette::of(ThemeMode::Dark, Agent::Agy, &CustomPalette::default());
    let mut sel = ChatSelection::default();
    let text = "Please select this bubble";

    // Frame 0: initial layout to locate the bubble.
    let rect = run_bubble_frame(&ctx, &mut sel, &pal, RawInput {
        time: Some(0.0),
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 600.0))),
        ..Default::default()
    }, text);
    let target = pos2(rect.left() + 18.0, rect.center().y);

    // 1. Touch down and drag 30pt (scroll gesture) -> must NOT select text.
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(1.0, target, TouchPhase::Start, Some(true)), text);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(1.1, target + vec2(0.0, 30.0), TouchPhase::Move, None), text);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(1.5, target + vec2(0.0, 30.0), TouchPhase::Move, None), text);
    assert!(!sel.has_selection(), "scroll drag must not trigger selection");
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(1.6, target + vec2(0.0, 30.0), TouchPhase::End, Some(false)), text);

    // 2. Stationary long-press (within 16pt slop for >= 0.38s) -> selects word under finger!
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(2.0, target, TouchPhase::Start, Some(true)), text);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(2.2, target + vec2(4.0, 3.0), TouchPhase::Move, None), text);
    assert!(!sel.has_selection(), "should not select before long-press threshold");
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(2.42, target + vec2(5.0, 3.0), TouchPhase::Move, None), text);
    assert!(sel.has_selection(), "stationary long-press should select word");
    assert_eq!(sel.selected_text(), "Please");

    // 3. Releasing the finger keeps the selection active.
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(2.5, target + vec2(5.0, 3.0), TouchPhase::End, Some(false)), text);
    assert!(sel.has_selection(), "lifting finger after long-press keeps selection");
    assert_eq!(sel.selected_text(), "Please");

    // 4. Tapping outside clears the selection.
    let outside = pos2(350.0, 500.0);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(3.0, outside, TouchPhase::Start, Some(true)), text);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(3.05, outside, TouchPhase::End, Some(false)), text);
    assert!(!sel.has_selection(), "tapping outside should dismiss selection");
}

#[test]
fn touch_double_tap_selects_word_and_scroll_preserves_selection() {
    let ctx = egui::Context::default();
    let pal = Palette::of(ThemeMode::Dark, Agent::Claude, &CustomPalette::default());
    let mut sel = ChatSelection::default();
    let text = "Double tap selects word";

    let rect = run_bubble_frame(&ctx, &mut sel, &pal, RawInput {
        time: Some(0.0),
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 600.0))),
        ..Default::default()
    }, text);
    let target = pos2(rect.left() + 14.0, rect.center().y);

    // Tap 1
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(1.0, target, TouchPhase::Start, Some(true)), text);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(1.05, target, TouchPhase::End, Some(false)), text);
    assert!(!sel.has_selection());

    // Tap 2 within 0.35s -> selects "Double"
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(1.15, target, TouchPhase::Start, Some(true)), text);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(1.20, target, TouchPhase::End, Some(false)), text);
    assert!(sel.has_selection());
    assert_eq!(sel.selected_text(), "Double");

    // Dragging outside (scrolling) preserves the selection!
    let outside = pos2(350.0, 400.0);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(2.0, outside, TouchPhase::Start, Some(true)), text);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(2.05, outside + vec2(0.0, 40.0), TouchPhase::Move, None), text);
    run_bubble_frame(&ctx, &mut sel, &pal, touch_input(2.10, outside + vec2(0.0, 40.0), TouchPhase::End, Some(false)), text);
    assert!(sel.has_selection(), "scrolling while selected must preserve selection");
}
