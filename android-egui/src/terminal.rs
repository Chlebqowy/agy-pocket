//! Native VT100 PTY surface for the Shell, Agent TUI and Terminal Editor tabs (PLAN Z2, Z4 U6):
//! a port of `web/src/components/TuiView.tsx` + its `styles.css` rules.
//!
//! Layout (`.tui-main`, column, gap 12; the caller insets the tab area by the web's 12 px
//! padding): `.tui-toolbar` (horizontal scroll, gap 8, no scrollbar: mode key, `Kbd`, the
//! `.tui-key key-*` shortcut keys, `Restart` pushed right by `.tui-key-right`), `.tui-window`
//! (radius 8, `#090b14` / light `#101326` / black-hole `#000`, 1 px `--border`, xterm host
//! padding 8, JetBrains Mono 13 px at line-height 1.25 = 21 px rows, `.tui-empty-hint`), and the
//! `.composer-wrap.tui-composer-wrap` input row (`.composer` glass + effects via
//! [`fx::composer`], `.composer-textarea` + round `.btn-send`) while direct keyboard mode is off.
//!
//! Native-only, kept: theme/agent-synced ANSI colours (blue/magenta/cyan slots follow the agent),
//! scrollback by drag/wheel with the "↑ N lines" badge, the exit/error notice with Restart, the
//! extra touch keys (←/→, Enter, Ctrl+L; editor Ctrl+F/Ctrl+Y/Ctrl+C/Ctrl+K), desktop keyboard
//! forwarding. `Kbd` = the web's direct keyboard mode: it hides the input bar and types straight
//! into the PTY (soft keyboard via egui's IME request on Android).
//!
//! Shared chrome used by `editor.rs` too: [`TuiKey`] (`.tui-key`), [`segmented`] (`.segmented`
//! in the toolbar), [`toolbar`] (`.tui-toolbar`), [`fx_tokens`].

use crate::fonts::{self, Weight};
use crate::fx::{self, BoxShadow, Ease, Env, Frost, Fx};
use crate::settings::ThemeMode;
use crate::style::{Icon, Palette, paint_icon};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use crate::theme::{self, Gradient, Tone, fade, hex, mix};
use egui::text::{LayoutJob, TextWrapping};
use egui::{Align, Color32, FontId, Layout, Rect, Response, Sense, Stroke, StrokeKind, TextFormat, Ui, UiBuilder, pos2, vec2};
use orbit_proto::{Backend, PtyClient, PtyEvent, PtyKind, PtySpec, Target};
use std::sync::Arc;

const SCROLLBACK_LINES: usize = 1500;
/// xterm.js `fontSize: 13`.
const FONT_SIZE: f32 = 13.0;
/// xterm.js `lineHeight: 1.25` over the measured glyph height (17 px for JetBrains Mono 13):
/// `floor(17 * 1.25)` = 21 px rows, as the web renders them.
const LINE_HEIGHT: f32 = 1.25;

/// `.tui-main` gap (and padding, applied by the caller).
pub(crate) const GAP: f32 = 12.0;
/// `.tui-key` min-height.
pub(crate) const KEY_H: f32 = 30.0;
/// `.segmented` in the toolbar: 36 px buttons + 3 px padding + 1 px border.
pub(crate) const SEG_H: f32 = 44.0;
/// `.composer` (padding 8 + 44 px textarea + padding 8).
const COMPOSER_H: f32 = 60.0;

// ------------------------------------------------------------------------------------------
// Keys
// ------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyGroup {
    Ctrl,
    Nav,
    Cmd,
}

impl KeyGroup {
    /// `.key-ctrl` / `.key-nav` / `.key-cmd` tones.
    fn look(self) -> KeyLook {
        KeyLook::Tone(match self {
            KeyGroup::Ctrl => Tone::Search,
            KeyGroup::Nav => Tone::Web,
            KeyGroup::Cmd => Tone::Read,
        })
    }
}

struct TouchKey {
    label: &'static str,
    seq: &'static str,
    title: &'static str,
    group: KeyGroup,
}

const fn key(label: &'static str, seq: &'static str, title: &'static str, group: KeyGroup) -> TouchKey {
    TouchKey { label, seq, title, group }
}

/// `TOUCH_KEYS` (TuiView.tsx:33) + the native extras (←, →, Enter, Ctrl+L).
const AGENT_KEYS: &[TouchKey] = &[
    key("Ctrl+K", "\x0b", "Approve tool execution", KeyGroup::Ctrl),
    key("Ctrl+C", "\x03", "Interrupt current action", KeyGroup::Ctrl),
    key("Esc", "\x1b", "Escape", KeyGroup::Nav),
    key("Tab", "\t", "Autocomplete / switch focus", KeyGroup::Nav),
    key("↑", "\x1b[A", "Previous line or history", KeyGroup::Nav),
    key("↓", "\x1b[B", "Next line or history", KeyGroup::Nav),
    key("←", "\x1b[D", "Left", KeyGroup::Nav),
    key("→", "\x1b[C", "Right", KeyGroup::Nav),
    key("/model", "/model\r", "Switch model", KeyGroup::Cmd),
    key("/usage", "/usage\r", "Show usage limits", KeyGroup::Cmd),
    key("Enter", "\r", "Enter", KeyGroup::Nav),
    key("Ctrl+L", "\x0c", "Clear screen", KeyGroup::Cmd),
];

/// `EDITOR_KEYS` (TuiView.tsx:44) + the native extras (Ctrl+F, Ctrl+Y, Ctrl+C, Ctrl+K).
const EDITOR_KEYS: &[TouchKey] = &[
    key("Ctrl+S", "\x13", "Save (micro)", KeyGroup::Cmd),
    key("Ctrl+Q", "\x11", "Quit (micro)", KeyGroup::Ctrl),
    key("Ctrl+Z", "\x1a", "Undo (micro)", KeyGroup::Cmd),
    key("Ctrl+Y", "\x19", "Redo (micro)", KeyGroup::Cmd),
    key("Ctrl+F", "\x06", "Find (micro)", KeyGroup::Cmd),
    key("Ctrl+O", "\x0f", "Save (nano)", KeyGroup::Cmd),
    key("Ctrl+X", "\x18", "Exit (nano)", KeyGroup::Ctrl),
    key("Ctrl+C", "\x03", "Copy / interrupt", KeyGroup::Ctrl),
    key("Ctrl+K", "\x0b", "Cut line", KeyGroup::Ctrl),
    key("Esc", "\x1b", "Escape (vim/micro)", KeyGroup::Nav),
    key("↑", "\x1b[A", "Up", KeyGroup::Nav),
    key("↓", "\x1b[B", "Down", KeyGroup::Nav),
    key("←", "\x1b[D", "Left", KeyGroup::Nav),
    key("→", "\x1b[C", "Right", KeyGroup::Nav),
];

/// `SHELL_KEYS` (TuiView.tsx:57) + the native Enter.
const SHELL_KEYS: &[TouchKey] = &[
    key("Ctrl+C", "\x03", "Interrupt", KeyGroup::Ctrl),
    key("Ctrl+D", "\x04", "End of input / exit", KeyGroup::Ctrl),
    key("Ctrl+L", "\x0c", "Clear screen", KeyGroup::Cmd),
    key("Ctrl+R", "\x12", "Search history", KeyGroup::Cmd),
    key("Tab", "\t", "Complete", KeyGroup::Nav),
    key("Esc", "\x1b", "Escape", KeyGroup::Nav),
    key("↑", "\x1b[A", "Previous command", KeyGroup::Nav),
    key("↓", "\x1b[B", "Next command", KeyGroup::Nav),
    key("←", "\x1b[D", "Left", KeyGroup::Nav),
    key("→", "\x1b[C", "Right", KeyGroup::Nav),
    key("Enter", "\r", "Enter", KeyGroup::Nav),
];

// ------------------------------------------------------------------------------------------
// Shared chrome: `.tui-key`, `.segmented`, `.tui-toolbar`
// ------------------------------------------------------------------------------------------

/// The `fx` recipe tokens from this frame's palette (F1's token set, so the recipes see the
/// exact theme values). Local helper until `fx`/`theme` offer one.
pub(crate) fn fx_tokens(pal: &Palette) -> fx::Tokens {
    fx::Tokens {
        agent: pal.agent,
        glass: pal.glass,
        glass_strong: pal.glass_strong,
        glass_grad: [pal.glass_grad.first(), pal.glass_grad.last()],
        glass_strong_grad: [pal.glass_strong_grad.first(), pal.glass_strong_grad.last()],
        border: pal.border,
        border_strong: pal.border_strong,
        scrim: pal.scrim,
        bg: pal.bg_base,
        warning: pal.warning,
        danger: pal.danger,
        tone_search: pal.tone(Tone::Search),
        tone_edit_2: pal.tone_2(Tone::Edit),
        fx: fx::FxTheme::of(pal.mode),
    }
}

/// `filter: brightness(b)` on every stop.
pub(crate) fn brighten(g: &Gradient, b: f32) -> Gradient {
    if (b - 1.0).abs() < 1e-3 {
        return *g;
    }
    let stops: Vec<(f32, Color32)> = g.stops().iter().map(|s| (s.pos, fx::filter_colour(s.color, 1.0, b))).collect();
    Gradient::new(g.angle, &stops)
}

/// The `.tui-key` variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyLook {
    /// `.key-agent`: `--fill-grad`, `--on-fill`, glow + inset highlight.
    Agent,
    /// A `--tone` tint (`.key-ctrl` search, `.key-nav` web, `.key-cmd` read, `.key-restart` /
    /// `.tui-editor-badge` edit, plain `.tui-key` other).
    Tone(Tone),
}

/// One `.tui-key` (pill, 30 px, sans 12/600, padding 0 12, icon gap 4).
pub(crate) struct TuiKey<'a> {
    label: &'a str,
    icon: Option<(Icon, f32)>,
    look: KeyLook,
    enabled: bool,
    clickable: bool,
    max_width: f32,
}

impl<'a> TuiKey<'a> {
    pub(crate) fn new(label: &'a str, look: KeyLook) -> Self {
        Self { label, icon: None, look, enabled: true, clickable: true, max_width: f32::INFINITY }
    }
    pub(crate) fn icon(mut self, icon: Icon, size: f32) -> Self {
        self.icon = Some((icon, size));
        self
    }
    /// `disabled`: opacity .42, no hover, no shadow.
    pub(crate) fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    /// A `<span class="tui-key">` (looks like a key, takes no clicks).
    pub(crate) fn static_label(mut self) -> Self {
        self.clickable = false;
        self
    }
    /// `max-width` with `text-overflow: ellipsis` (`.tui-editor-badge`: 190).
    pub(crate) fn max_width(mut self, w: f32) -> Self {
        self.max_width = w;
        self
    }

    fn lead(&self) -> f32 {
        self.icon.map_or(0.0, |(_, s)| s + 4.0)
    }

    fn job(&self, colour: Color32, max_text: f32) -> LayoutJob {
        let mut job = LayoutJob::single_section(
            self.label.to_owned(),
            TextFormat { font_id: fonts::sans(Weight::W600, theme::TEXT_XS), color: colour, ..Default::default() },
        );
        job.wrap = TextWrapping::truncate_at_width(max_text);
        job
    }

    /// The key's width (padding 12 + icon + text, capped at `max_width`).
    pub(crate) fn width(&self, ui: &Ui) -> f32 {
        let g = ui.fonts_mut(|f| f.layout_job(self.job(Color32::WHITE, f32::INFINITY)));
        (24.0 + self.lead() + g.size().x).min(self.max_width).ceil()
    }

    pub(crate) fn show(self, ui: &mut Ui, pal: &Palette) -> Response {
        let w = self.width(ui);
        let sense = if self.enabled && self.clickable { Sense::click() } else { Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(vec2(w, KEY_H), sense);
        let role = if self.clickable { egui::Role::Button } else { egui::Role::Label };
        resp.widget_info(|| egui::WidgetInfo::labeled(role, self.enabled, self.label));
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let interactive = self.enabled && self.clickable;
        let ctx = ui.ctx().clone();
        let hover = fx::tween(&ctx, resp.id.with("hover"), if interactive && resp.hovered() { 1.0 } else { 0.0 }, theme::EASE_SECS, Ease::STANDARD);
        let pressed = interactive && resp.is_pointer_button_down_on();
        let press = fx::tween(&ctx, resp.id.with("press"), if pressed { 1.0 } else { 0.0 }, theme::EASE_SECS, Ease::STANDARD);
        // `:active { transform: scale(0.96) }`
        let r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.04 * press));
        let radius = (theme::RADIUS_PILL).min(r.height() / 2.0);
        let o = if self.enabled { 1.0 } else { 0.42 };
        let painter = ui.painter();
        let fg = match self.look {
            KeyLook::Agent => {
                if self.enabled {
                    fx::box_shadows(painter, r, radius, &[BoxShadow::new(0.0, 4.0, 14.0, 0.0, fade(pal.agent[1], 0.30))]);
                }
                let fill = brighten(&pal.fill_grad, 1.0 + 0.12 * hover).gamma_multiply(o);
                theme::gradient_rect(painter, r, radius, &fill);
                if self.enabled {
                    let (pr, pc) = fx::padding_box(r, radius, 1.0);
                    fx::inset_highlight(painter, pr, pc, 1.0, Color32::from_white_alpha(51));
                }
                pal.on_fill
            }
            KeyLook::Tone(t) => {
                let (tone, tone2) = (pal.tone(t), pal.tone_2(t));
                theme::gradient_rect(painter, r, radius, &pal.glass_grad.gamma_multiply(o));
                let tint = Gradient::new(
                    135.0,
                    &[(0.0, fade(tone, 0.16 + 0.10 * hover)), (1.0, fade(tone2, 0.12 + 0.08 * hover))],
                );
                theme::gradient_rect(painter, r, radius, &tint.gamma_multiply(o));
                painter.rect_stroke(r, radius, Stroke::new(1.0, mix(tone, 0.34, pal.border).gamma_multiply(o)), StrokeKind::Inside);
                mix(tone, 0.70, pal.text)
            }
        };
        let fg = fg.gamma_multiply(o);
        let max_text = (w - 24.0 - self.lead()).max(8.0);
        let g = ui.fonts_mut(|f| f.layout_job(self.job(fg, max_text)));
        let content = self.lead() + g.size().x;
        let mut x = r.center().x - content / 2.0;
        if let Some((icon, size)) = self.icon {
            paint_icon(painter, icon, pos2(x + size / 2.0, r.center().y), size, fg);
            x += size + 4.0;
        }
        painter.galley(pos2(x, r.center().y - g.size().y / 2.0), g, fg);
        resp
    }
}

/// `.segmented` (in `.tui-toolbar`): pill track (120deg `--surface-raised` -> agent-2 10 %
/// over `--surface`, 1 px `--border`, padding 3, gap 2) with equal-width `.seg-btn`s (36 px,
/// padding 0 12, sans 12/600 `--text-muted`, hover `--text`); `.seg-active` = `--fill-grad`,
/// `--on-fill`, `0 2px 10px` agent-2 35 %. Returns the clicked index (other than `active`).
pub(crate) fn segmented(ui: &mut Ui, pal: &Palette, labels: &[&str], active: usize) -> Option<usize> {
    let font = fonts::sans(Weight::W600, theme::TEXT_XS);
    let galleys: Vec<Arc<egui::Galley>> =
        labels.iter().map(|l| ui.fonts_mut(|f| f.layout_no_wrap((*l).to_owned(), font.clone(), Color32::WHITE))).collect();
    let btn_w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max).ceil() + 24.0;
    let n = labels.len() as f32;
    let size = vec2(2.0 + 6.0 + n * btn_w + (n - 1.0).max(0.0) * 2.0, SEG_H);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().clone();
    let radius = theme::RADIUS_PILL;
    let track = Gradient::new(120.0, &[(0.0, pal.surface_raised), (1.0, mix(pal.agent[1], 0.10, pal.surface))]);
    theme::gradient_rect(&painter, rect, radius, &track);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    let mut clicked = None;
    for (i, g) in galleys.into_iter().enumerate() {
        let b = Rect::from_min_size(pos2(rect.left() + 4.0 + i as f32 * (btn_w + 2.0), rect.top() + 4.0), vec2(btn_w, 36.0));
        let resp = ui.interact(b, ui.scope_id().with(("seg", labels[i])), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, i == active, labels[i]));
        let fg = if i == active {
            fx::box_shadows(&painter, b, radius, &[BoxShadow::new(0.0, 2.0, 10.0, 0.0, fade(pal.agent[1], 0.35))]);
            theme::gradient_rect(&painter, b, radius, &pal.fill_grad);
            pal.on_fill
        } else {
            let h = fx::tween(ui.ctx(), resp.id.with("hover"), if resp.hovered() { 1.0 } else { 0.0 }, theme::EASE_SECS, Ease::STANDARD);
            theme::lerp(pal.text_muted, pal.text, h)
        };
        painter.galley(b.center() - g.size() / 2.0, g, fg);
        if resp.clicked() && i != active {
            clicked = Some(i);
        }
    }
    clicked
}

/// `.tui-toolbar`: a row `height` tall that scrolls sideways (no scrollbar), gap 8; `right`
/// (`right_w` wide) gets `margin-left: auto` when everything fits.
pub(crate) fn toolbar<R>(ui: &mut Ui, id: &str, height: f32, right_w: f32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui) -> R) -> R {
    let vw = ui.available_width();
    let (outer, _) = ui.allocate_exact_size(vec2(vw, height), Sense::hover());
    let mut child = ui.new_child(UiBuilder::new().max_rect(outer).layout(Layout::left_to_right(Align::Center)));
    egui::ScrollArea::horizontal()
        .id_salt((id, "tui-toolbar"))
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut child, |ui| {
            ui.set_min_height(height);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                let x0 = ui.cursor().min.x;
                left(ui);
                let used = ui.cursor().min.x - x0;
                let pad = vw - used - right_w;
                if pad > 0.0 {
                    ui.add_space(pad);
                }
                right(ui)
            })
            .inner
        })
        .inner
}

/// `.btn-primary.btn-icon.btn-send`: 44 px circle, `--fill-grad`, `0 4px 16px` agent-2 35 % +
/// inset highlight, `icon` 18 px in `--on-fill`; hover brightness 1.12, active scale .96.
pub(crate) fn send_button(ui: &mut Ui, pal: &Palette, rect: Rect, icon: Icon, enabled: bool, id: egui::Id) -> Response {
    let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, "Send terminal input"));
    let ctx = ui.ctx().clone();
    let hover = fx::tween(&ctx, id.with("hover"), if enabled && resp.hovered() { 1.0 } else { 0.0 }, theme::EASE_SECS, Ease::STANDARD);
    let press = fx::tween(&ctx, id.with("press"), if enabled && resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, theme::EASE_SECS, Ease::STANDARD);
    let r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.04 * press));
    let o = if enabled { 1.0 } else { 0.42 };
    let painter = ui.painter();
    let radius = r.width() / 2.0;
    if enabled {
        fx::box_shadows(painter, r, radius, &[BoxShadow::new(0.0, 4.0, 16.0, 0.0, fade(pal.agent[1], 0.35))]);
    }
    theme::gradient_rect(painter, r, radius, &brighten(&pal.fill_grad, 1.0 + 0.12 * hover).gamma_multiply(o));
    if enabled {
        let (pr, pc) = fx::padding_box(r, radius, 1.0);
        fx::inset_highlight(painter, pr, pc, 1.0, Color32::from_white_alpha(51));
    }
    paint_icon(painter, icon, r.center(), 18.0, pal.on_fill.gamma_multiply(o));
    resp
}

/// `.tui-window` background per theme (`#090b14`; `[data-theme=light|light-color]` `#101326`;
/// black-hole `#000`).
pub(crate) fn window_fill(pal: &Palette) -> Color32 {
    match pal.mode {
        ThemeMode::Light | ThemeMode::LightColor => hex(0x101326),
        ThemeMode::BlackHole => Color32::BLACK,
        _ => hex(0x090b14),
    }
}

/// `.tui-empty-hint` text colour.
pub(crate) const HINT: Color32 = Color32::from_rgba_premultiplied(156, 176, 164, 184);

/// `.tui-empty-hint`: centred mono 12 / line-height 1.6, padding 24, `pre-line`.
pub(crate) fn empty_hint(ui: &Ui, rect: Rect, text: &str) {
    let style = fonts::TextStyle::new(fonts::Family::Mono, Weight::W400, theme::TEXT_XS).line_height(1.6);
    let mut job = style.job(text, HINT, (rect.width() - 48.0).max(40.0));
    job.halign = Align::Center;
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let pos = pos2(rect.center().x, rect.center().y - g.size().y / 2.0);
    ui.painter().with_clip_rect(rect).galley(pos, g, HINT);
}

// ------------------------------------------------------------------------------------------
// Session
// ------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalStatus {
    Idle,
    Connecting,
    Connected,
    Exited(Option<i32>),
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BindKey {
    origin: u64,
    kind: PtyKind,
    backend: Backend,
    cwd: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalAction {
    CycleBackend(Backend),
    SwitchToVisual,
    CloseEditor,
    /// The editor badge: "Tap to change preferred terminal editor in Settings".
    OpenEditorSettings,
}

pub struct TerminalSession {
    parser: vt100::Parser,
    client: Option<PtyClient>,
    bound: Option<BindKey>,
    status: TerminalStatus,
    cols: u16,
    rows: u16,
    scrollback: usize,
    meta_editor: String,
    input: String,
    /// The web's `keyboardOn` (direct keyboard mode): input bar hidden, keys go to the PTY.
    pub direct_kbd: bool,
    /// Output arrived since the last (re)connect (`hasOutput`: hides the empty hint).
    has_output: bool,
    /// The editor preference (`settings.editor_pref`) for the badge when the PTY hasn't named
    /// its editor yet.
    pub(crate) editor_pref: String,
    /// Backdrop blur source for the input bar's glass (`Backdrop::frost`); set by the caller.
    pub(crate) frost: Option<Frost>,
    /// `<html data-busy>` (agent streaming): the input bar's edges flow.
    pub(crate) busy: bool,
    /// Terminal font size in points (default 13.0, zoomable 8.0..=24.0).
    font_size: f32,
    /// demo: fed from `demo.rs`, never connects
    demo: bool,
}

impl Default for TerminalSession {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalSession {
    pub fn new() -> Self {
        Self {
            parser: vt100::Parser::new(28, 80, SCROLLBACK_LINES),
            client: None,
            bound: None,
            status: TerminalStatus::Idle,
            cols: 80,
            rows: 28,
            scrollback: 0,
            meta_editor: String::new(),
            input: String::new(),
            direct_kbd: false,
            has_output: false,
            editor_pref: String::new(),
            frost: None,
            busy: false,
            font_size: FONT_SIZE,
            demo: false,
        }
    }

    /// Adjust terminal font size by `delta` points, clamped to `8.0..=24.0`.
    pub fn zoom_by(&mut self, delta: f32) {
        self.font_size = (self.font_size + delta).clamp(8.0, 24.0);
    }

    /// Reset terminal font size to the default `13.0` pt.
    pub fn reset_zoom(&mut self) {
        self.font_size = FONT_SIZE;
    }

    pub fn disconnect(&mut self) {
        self.client = None;
        self.bound = None;
        self.status = TerminalStatus::Idle;
    }

    /// The caller's effect inputs for this frame (backdrop blur source, `data-busy`).
    pub(crate) fn set_env(&mut self, frost: Option<Frost>, busy: bool) {
        self.frost = frost;
        self.busy = busy;
    }

    /// The editor the PTY reported (`pty:meta`), else the preference, else "editor".
    pub(crate) fn editor_name(&self) -> &str {
        if !self.meta_editor.is_empty() {
            &self.meta_editor
        } else if !self.editor_pref.trim().is_empty() && self.editor_pref.trim() != "auto" {
            self.editor_pref.trim()
        } else {
            ""
        }
    }

    /// Ensures a live PTY session for this `(origin, kind, backend, cwd)` when bridge is connected.
    pub fn ensure(&mut self, origin: u64, target: &Target, kind: PtyKind, backend: Backend, cwd: &str, ctx: &egui::Context) {
        if self.demo {
            return; // demo
        }
        let key = bind_key(origin, &kind, backend, cwd);
        if self.bound.as_ref() != Some(&key) {
            self.connect_internal(key, target.clone(), kind, backend, cwd, false, ctx);
        }
    }

    pub fn restart(&mut self, origin: u64, target: &Target, kind: PtyKind, backend: Backend, cwd: &str, ctx: &egui::Context) {
        if self.demo {
            return; // demo
        }
        let key = bind_key(origin, &kind, backend, cwd);
        self.connect_internal(key, target.clone(), kind, backend, cwd, true, ctx);
    }

    #[allow(clippy::too_many_arguments)]
    fn connect_internal(&mut self, key: BindKey, target: Target, kind: PtyKind, backend: Backend, cwd: &str, fresh: bool, ctx: &egui::Context) {
        self.client = None;
        self.parser = vt100::Parser::new(self.rows, self.cols, SCROLLBACK_LINES);
        self.scrollback = 0;
        self.meta_editor.clear();
        self.has_output = false;
        self.status = TerminalStatus::Connecting;
        let spec = PtySpec { target, cols: self.cols, rows: self.rows, backend, kind, cwd: (!cwd.is_empty()).then(|| cwd.to_owned()), fresh };
        let wake = ctx.clone();
        self.client = Some(PtyClient::connect(spec, move || wake.request_repaint()));
        self.bound = Some(key);
    }

    /// demo: shows `bytes` as the session output, status Connected.
    pub(crate) fn demo_feed(&mut self, bytes: &[u8]) {
        self.demo = true;
        self.status = TerminalStatus::Connected;
        self.has_output |= !bytes.is_empty();
        self.parser.process(bytes);
    }

    pub fn poll(&mut self) {
        let Some(client) = &self.client else { return };
        let events = client.poll();
        for ev in events {
            match ev {
                PtyEvent::Connected => {
                    self.status = TerminalStatus::Connected;
                }
                PtyEvent::Meta { editor, .. } => {
                    if !editor.is_empty() {
                        self.meta_editor = editor;
                    }
                }
                PtyEvent::Output(bytes) => {
                    self.has_output |= !bytes.is_empty();
                    self.parser.process(&bytes);
                }
                PtyEvent::Exit { code } => {
                    self.status = TerminalStatus::Exited(code);
                    let msg = format!("\r\n[Process exited with code {}]\r\n", code.unwrap_or(0));
                    self.parser.process(msg.as_bytes());
                }
                PtyEvent::Closed { error } => {
                    if !matches!(self.status, TerminalStatus::Exited(_)) {
                        self.status = match error {
                            Some(e) if !e.is_empty() => TerminalStatus::Error(e),
                            _ => TerminalStatus::Exited(None),
                        };
                    }
                }
            }
        }
    }

    pub fn send(&mut self, data: &str) {
        if self.scrollback > 0 {
            self.scrollback = 0;
            self.parser.set_scrollback(0);
        }
        if let Some(c) = &self.client {
            c.send_input(data);
        }
    }

    fn update_size(&mut self, cols: u16, rows: u16) {
        // xterm fit: at least 20 x 8 (TuiView.tsx `syncFit`)
        let cols = cols.clamp(20, 240);
        let rows = rows.clamp(8, 120);
        if cols != self.cols || rows != self.rows {
            self.cols = cols;
            self.rows = rows;
            self.parser.set_size(rows, cols);
            if let Some(c) = &self.client {
                c.resize(cols, rows);
            }
        }
    }

    /// The whole tab (toolbar, terminal window, input bar). Returns the toolbar action and
    /// whether Restart (`fresh=1`) was asked for.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        kind: &PtyKind,
        backend: Backend,
        connected: bool,
        show_native_fields: bool,
        id_prefix: &str,
    ) -> (Option<TerminalAction>, bool) {
        self.poll();
        let mut action: Option<TerminalAction> = None;
        let mut want_restart = false;
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let is_editor = matches!(kind, PtyKind::Editor { .. });
        let is_shell = matches!(kind, PtyKind::Shell);

        // 1. `.tui-toolbar`
        let tb_h = if is_editor { SEG_H } else { KEY_H };
        let tb_rect = Rect::from_min_size(area.min, vec2(area.width(), tb_h));
        let mut tb = ui.new_child(UiBuilder::new().max_rect(tb_rect).id_salt((id_prefix, "toolbar")));
        let restart_key = TuiKey::new("Restart", KeyLook::Tone(Tone::Edit));
        let restart_w = restart_key.width(&tb);
        let keys = if is_editor {
            EDITOR_KEYS
        } else if is_shell {
            SHELL_KEYS
        } else {
            AGENT_KEYS
        };
        let restart_clicked = toolbar(
            &mut tb,
            id_prefix,
            tb_h,
            restart_w,
            |ui| {
                match kind {
                    PtyKind::Shell => {
                        let _ = TuiKey::new("Shell", KeyLook::Agent).static_label().show(ui, pal).on_hover_text("Login shell on the bridge");
                    }
                    PtyKind::Editor { file, .. } => {
                        if TuiKey::new("Close", KeyLook::Agent).icon(Icon::Close, 13.0).show(ui, pal).on_hover_text("Close the file").clicked() {
                            action = Some(TerminalAction::CloseEditor);
                        }
                        if segmented(ui, pal, &["Visual", "Terminal"], 1) == Some(0) {
                            action = Some(TerminalAction::SwitchToVisual);
                        }
                        let base = leaf(file);
                        let name = self.editor_name();
                        let badge = format!("{} · {base}", if name.is_empty() { "editor" } else { name });
                        if TuiKey::new(&badge, KeyLook::Tone(Tone::Edit))
                            .max_width(190.0)
                            .show(ui, pal)
                            .on_hover_text("Tap to change preferred terminal editor in Settings")
                            .clicked()
                        {
                            action = Some(TerminalAction::OpenEditorSettings);
                        }
                    }
                    PtyKind::Agent => {
                        let label = format!("CLI: {}", cli_label(backend));
                        if TuiKey::new(&label, KeyLook::Agent).show(ui, pal).on_hover_text("Switch between agy, claude, and codex TUI").clicked() {
                            action = Some(TerminalAction::CycleBackend(next_cli_backend(backend)));
                        }
                    }
                }
                let (label, look, tip) = if self.direct_kbd {
                    ("Kbd: ON", KeyLook::Agent, "Direct keyboard mode ON (tap to show bottom text input)")
                } else {
                    ("Kbd", KeyLook::Tone(Tone::Read), "Direct keyboard mode OFF (tap to type directly & hide bottom text input)")
                };
                if TuiKey::new(label, look).enabled(connected).show(ui, pal).on_hover_text(tip).clicked() {
                    self.direct_kbd = !self.direct_kbd;
                }
                for k in keys {
                    if TuiKey::new(k.label, k.group.look()).enabled(connected).show(ui, pal).on_hover_text(k.title).clicked() {
                        self.send(k.seq);
                    }
                }
                // Terminal font zoom controls (A- / size / A+)
                if TuiKey::new("A−", KeyLook::Tone(Tone::Read)).show(ui, pal).on_hover_text("Zoom out terminal text").clicked() {
                    self.zoom_by(-1.0);
                }
                if (self.font_size - FONT_SIZE).abs() > 0.25 {
                    let pct = format!("{}%", ((self.font_size / FONT_SIZE) * 100.0).round() as i32);
                    if TuiKey::new(&pct, KeyLook::Agent).show(ui, pal).on_hover_text("Reset terminal zoom to 100%").clicked() {
                        self.reset_zoom();
                    }
                }
                if TuiKey::new("A+", KeyLook::Tone(Tone::Read)).show(ui, pal).on_hover_text("Zoom in terminal text").clicked() {
                    self.zoom_by(1.0);
                }
            },
            |ui| restart_key.show(ui, pal).on_hover_text("Restart the process").clicked(),
        );
        want_restart |= restart_clicked;

        // 2. Pure egui Orbit prompt strip (Shell tab) + bottom input bar while direct keyboard mode is off.
        let composer = !self.direct_kbd;
        let composer_pad_b = 4.0;
        let prompt_bar_h = if is_shell { 30.0 } else { 0.0 };
        let prompt_gap = if is_shell { 6.0 } else { 0.0 };
        let composer_space = if composer { COMPOSER_H + GAP + composer_pad_b } else { 0.0 };
        let bottom = area.bottom() - composer_space - prompt_bar_h - prompt_gap;
        let win = Rect::from_min_max(pos2(area.left(), tb_rect.bottom() + GAP), pos2(area.right(), bottom.max(tb_rect.bottom() + GAP + 80.0)));

        // 3. `.tui-window`
        want_restart |= self.window(ui, pal, win, kind, backend, connected, id_prefix);

        // 3b. Pure egui Orbit prompt bar (replaces Starship inside the Orbit app Shell tab;
        // standalone Termux still gets the full Starship capsule prompt).
        if is_shell {
            let pb_top = win.bottom() + prompt_gap;
            let pb_rect = Rect::from_min_size(pos2(area.left(), pb_top), vec2(area.width(), prompt_bar_h));
            let live_dir = self.parser.screen().title();
            let dir_label = if live_dir.trim().is_empty() { "~" } else { live_dir.trim() };
            let fx = Fx::of(ui.ctx());
            paint_prompt_effect(ui.painter(), pb_rect, pb_rect.left() + 84.0, pal, fx);
            if fx.full() {
                fx.animate(ui.ctx());
            }
            // Agent capsule pill (`◈ agy` / `◈ claude` / `◈ codex` / `◈ local`)
            let ag_txt = format!("◈ {}", backend.as_str());
            let ag_g = fonts::TextStyle::web(fonts::Family::Sans, Weight::W600, 11.0).galley(ui, &ag_txt, pal.on_fill);
            let ag_w = ag_g.size().x + 14.0;
            let ag_rect = Rect::from_min_size(pos2(pb_rect.left() + 8.0, pb_rect.center().y - 10.0), vec2(ag_w, 20.0));
            theme::gradient_rect(ui.painter(), ag_rect, 10.0, &pal.fill_grad);
            ui.painter().galley(ag_rect.center() - ag_g.size() / 2.0, ag_g, pal.on_fill);

            // Right chevron indicator (`❯` or `Kbd`)
            let right_txt = if self.direct_kbd { "Kbd ❯" } else { "❯" };
            let rg = fonts::TextStyle::web(fonts::Family::Mono, Weight::W700, 12.0).galley(ui, right_txt, pal.agent[0]);
            let rx = pb_rect.right() - 10.0 - rg.size().x;
            ui.painter().galley(pos2(rx, pb_rect.center().y - rg.size().y / 2.0), rg, pal.agent[0]);

            // Live working directory from OSC title (`\e]0;\w\a`)
            let dir_x = ag_rect.right() + 8.0;
            let dir_max = (rx - dir_x - 8.0).max(24.0);
            let mut dir_job = fonts::TextStyle::web(fonts::Family::Mono, Weight::W400, 12.0).job(dir_label, pal.text, dir_max);
            dir_job.wrap = TextWrapping::truncate_at_width(dir_max);
            let dir_g = ui.fonts_mut(|f| f.layout_job(dir_job));
            ui.painter().galley(pos2(dir_x, pb_rect.center().y - dir_g.size().y / 2.0), dir_g, pal.text);
        }

        if composer {
            let w = (area.width() - 4.0).clamp(120.0, 820.0);
            let crect = Rect::from_min_size(pos2(area.center().x - w / 2.0, area.bottom() - COMPOSER_H - composer_pad_b), vec2(w, COMPOSER_H));
            let placeholder = if is_editor {
                "Type text for editor (Enter to send, Kbd for direct keys)…"
            } else if is_shell {
                "Command…"
            } else {
                "Type input or slash command…"
            };
            if let Some(text) = self.input_bar(ui, pal, crect, placeholder, connected, show_native_fields, id_prefix) {
                // TuiView.tsx `submit`: empty = Enter; the editor gets the text as typed
                if text.is_empty() {
                    self.send("\r");
                } else {
                    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
                    let payload = if is_editor { normalized } else { normalized + "\r" };
                    self.send(&payload);
                }
            }
        }
        (action, want_restart)
    }

    /// `.tui-window` with the xterm host. Returns true when the notice's Restart was tapped.
    #[allow(clippy::too_many_arguments)]
    fn window(&mut self, ui: &mut Ui, pal: &Palette, win: Rect, kind: &PtyKind, backend: Backend, connected: bool, id_prefix: &str) -> bool {
        let fx = Fx::of(ui.ctx());
        let bg = window_fill(pal);
        let painter = ui.painter().clone();
        painter.rect(win, theme::RADIUS_SM, bg, Stroke::new(1.0, pal.border), StrokeKind::Inside);
        let host = win.shrink(1.0 + 8.0);

        let font = fonts::mono(Weight::W400, self.font_size);
        let bold = fonts::mono(Weight::W700, self.font_size);
        let (cell_w, cell_h) = ui.fonts_mut(|f| {
            let w = f.glyph_width(&font, 'W').max(5.0);
            let h = (f.row_height(&font).ceil() * LINE_HEIGHT).floor().max(11.0);
            (w, h)
        });
        let cols = (host.width() / cell_w).floor().max(1.0) as u16;
        let rows = (host.height() / cell_h).floor().max(1.0) as u16;
        self.update_size(cols, rows);

        let resp = ui.interact(win, ui.scope_id().with((id_prefix, "tui-window")), Sense::click_and_drag());
        // Pinch-to-zoom (Android/touchpad) and Ctrl+scroll zoom on the terminal window
        if resp.hovered() || resp.is_pointer_button_down_on() {
            let z = ui.input(|i| i.zoom_delta());
            if (z - 1.0).abs() > 0.01 {
                self.font_size = (self.font_size * z).clamp(8.0, 24.0);
            }
        }
        if resp.clicked() && self.direct_kbd {
            resp.request_focus();
        }
        if !self.direct_kbd && resp.has_focus() {
            resp.surrender_focus();
        }
        // Scrollback by wheel / touch drag
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy.abs() > 1.0 {
                self.adjust_scrollback((dy / cell_h).round() as isize);
            }
        }
        if resp.dragged() {
            let dy = resp.drag_delta().y;
            if dy.abs() >= cell_h * 0.5 {
                self.adjust_scrollback((dy / cell_h).round() as isize);
            }
        }
        let focused = self.direct_kbd && resp.has_focus();
        if focused {
            for s in collect_keyboard_input(ui) {
                if connected {
                    self.send(&s);
                }
            }
        }

        let clip = painter.with_clip_rect(win.shrink(1.0));
        let screen = self.parser.screen();
        let (s_rows, s_cols) = screen.size();
        let (cur_r, cur_c) = screen.cursor_position();
        // Z4 custom egui prompt effect: painted behind both past Orbit prompts (works while
        // scrolled in scrollback too) and the active editable line, keeping prompt text,
        // Nerd Font glyphs, cursor, wrapping, and selection completely intact on top.
        if self.has_output && !screen.alternate_screen() {
            let active_band = (screen.scrollback() == 0 && cur_r < s_rows)
                .then(|| prompt_band_rect(host, win, screen, cur_r, s_rows, cell_h))
                .flatten();
            // Paint subtle static orbital bands behind past Orbit prompts visible in viewport
            // (including while scrolled up in scrollback).
            for past_rect in past_prompt_bands(host, win, screen, s_rows, cell_h) {
                if active_band.is_some_and(|ab| ab.intersects(past_rect)) {
                    continue;
                }
                paint_past_prompt_effect(&clip, past_rect, pal);
            }
            if let Some(prompt_rect) = active_band {
                let cursor_x = host.left() + f32::from(cur_c) * cell_w;
                paint_prompt_effect(&clip, prompt_rect, cursor_x, pal, fx);
                if fx.full() {
                    fx.animate(ui.ctx());
                }
            }
        }
        for r in 0..s_rows {
            let y = host.top() + f32::from(r) * cell_h;
            if y + cell_h > win.bottom() {
                break;
            }
            paint_row(ui, &clip, screen, r, s_cols, pos2(host.left(), y), (cell_w, cell_h), (&font, &bold), pal);
        }
        // xterm's focused cursor: a blinking 1 px bar (cursorStyle 'bar', cursorBlink).
        if focused && !screen.hide_cursor() && screen.scrollback() == 0 {
            let blink_on = !fx.full() || (fx.time % 1.2) < 0.6;
            if fx.full() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            if blink_on {
                let x = host.left() + f32::from(cur_c) * cell_w;
                let y = host.top() + f32::from(cur_r) * cell_h;
                clip.rect_filled(Rect::from_min_size(pos2(x, y), vec2(1.0, cell_h)), 0.0, pal.agent[0]);
            }
            // Android: ask for the soft keyboard (direct typing into the PTY)
            let cursor = Rect::from_min_size(pos2(host.left() + f32::from(cur_c) * cell_w, host.top() + f32::from(cur_r) * cell_h), vec2(1.0, cell_h));
            ui.ctx().output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput { purpose: egui::IMEPurpose::Terminal, rect: win, cursor_rect: cursor, should_interrupt_composition: false });
            });
        }

        if self.scrollback > 0 {
            let text = format!("↑ {} lines", self.scrollback);
            let g = ui.fonts_mut(|f| f.layout_no_wrap(text, fonts::sans(Weight::W600, 11.0), pal.on_fill));
            let br = Rect::from_min_size(pos2(win.right() - g.size().x - 20.0 - 8.0, win.top() + 8.0), vec2(g.size().x + 20.0, 22.0));
            theme::gradient_rect(&clip, br, 11.0, &pal.fill_grad);
            clip.galley(br.center() - g.size() / 2.0, g, pal.on_fill);
        }

        let is_editor = matches!(kind, PtyKind::Editor { .. });
        let is_shell = matches!(kind, PtyKind::Shell);
        if !self.has_output {
            let hint = if !connected {
                "Connect to a bridge to use this tab.".to_owned()
            } else if let PtyKind::Editor { file, .. } = kind {
                let name = self.editor_name();
                format!(
                    "Opening {} in {}…\n(Tap Kbd for direct typing, or use the input bar below.)",
                    leaf(file),
                    if name.is_empty() { "terminal editor" } else { name }
                )
            } else if is_shell {
                "Starting shell…".to_owned()
            } else {
                format!("Waiting for {} TUI output…", cli_name(backend))
            };
            empty_hint(ui, win, &hint);
        }
        let _ = is_editor;

        // Native: the session ended / failed -> a notice with Restart at the window's foot.
        let notice = match &self.status {
            TerminalStatus::Exited(code) if connected => Some(format!("Session ended (exit {}).", code.unwrap_or(0))),
            TerminalStatus::Error(err) if connected => Some(format!("Terminal error: {err}")),
            _ => None,
        };
        let mut restart = false;
        if let Some(text) = notice {
            let strip = Rect::from_min_max(pos2(win.left() + 1.0, win.bottom() - 1.0 - 46.0), pos2(win.right() - 1.0, win.bottom() - 1.0));
            clip.rect_filled(strip, egui::CornerRadius { nw: 0, ne: 0, sw: 7, se: 7 }, fade(bg, 0.92));
            clip.rect_filled(Rect::from_min_size(strip.min, vec2(strip.width(), 1.0)), 0.0, pal.border);
            let mut row = ui.new_child(UiBuilder::new().max_rect(strip.shrink2(vec2(8.0, 8.0))).layout(Layout::right_to_left(Align::Center)));
            restart = TuiKey::new("Restart", KeyLook::Tone(Tone::Edit)).show(&mut row, pal).clicked();
            let avail = row.available_rect_before_wrap();
            let g = ui.fonts_mut(|f| {
                let mut job = LayoutJob::single_section(text, TextFormat { font_id: fonts::mono(Weight::W400, theme::TEXT_XS), color: HINT, ..Default::default() });
                job.wrap = TextWrapping::truncate_at_width(avail.width() - 8.0);
                f.layout_job(job)
            });
            clip.galley(pos2(avail.left(), avail.center().y - g.size().y / 2.0), g, HINT);
        }
        restart
    }

    /// `.composer` holding `.composer-textarea` + `.btn-send`. Returns the text to send.
    #[allow(clippy::too_many_arguments)]
    fn input_bar(&mut self, ui: &mut Ui, pal: &Palette, rect: Rect, placeholder: &str, connected: bool, show_native_fields: bool, id_prefix: &str) -> Option<String> {
        let fx = Fx::of(ui.ctx());
        let tokens = fx_tokens(pal);
        let focused_id = ui.scope_id().with((id_prefix, "pty-input-focused"));
        let was_focused = ui.ctx().data(|d| d.get_temp::<bool>(focused_id).unwrap_or(false));
        let env = Env { t: &tokens, frost: self.frost, busy: self.busy, launching: false, fx };
        fx::composer(ui.painter(), rect, &env, was_focused.then_some(pal.agent_line));
        fx.animate(ui.ctx());

        let inner = rect.shrink(8.0);
        let send_rect = Rect::from_min_size(pos2(inner.right() - 44.0, inner.top()), vec2(44.0, 44.0));
        let ta = Rect::from_min_max(inner.min, pos2(send_rect.left() - 8.0, inner.top() + 44.0));
        let painter = ui.painter();
        painter.rect(ta, 14.0, pal.surface, Stroke::new(1.0, if was_focused { pal.agent_line } else { Color32::TRANSPARENT }), StrokeKind::Inside);
        let field_rect = ta.shrink2(vec2(12.0, 1.0));
        let mut submit = false;
        let mut focused = false;
        if show_native_fields && connected {
            let mut child = ui.new_child(UiBuilder::new().max_rect(field_rect).layout(Layout::left_to_right(Align::Center)));
            let opts = TextFieldOptions {
                hint: placeholder,
                kind: FieldKind::Url,
                fixed_height: Some(field_rect.height()),
                font_size: theme::TEXT_SM,
                text_colour: pal.text,
                hint_colour: pal.text_muted,
                accent: pal.agent[1],
                ..Default::default()
            };
            let out = text_field(&mut child, (id_prefix, "pty-input"), &mut self.input, &opts);
            submit = out.submitted;
            focused = out.focused;
        } else {
            let g = ui.fonts_mut(|f| {
                let mut job = LayoutJob::single_section(placeholder.to_owned(), TextFormat { font_id: fonts::sans(Weight::W400, theme::TEXT_SM), color: pal.text_muted, ..Default::default() });
                job.wrap = TextWrapping::truncate_at_width(field_rect.width());
                f.layout_job(job)
            });
            ui.painter().galley(pos2(field_rect.left(), field_rect.center().y - g.size().y / 2.0), g, pal.text_muted);
        }
        ui.ctx().data_mut(|d| d.insert_temp(focused_id, focused));
        let send = send_button(ui, pal, send_rect, Icon::Send, connected, ui.scope_id().with((id_prefix, "pty-send")));
        if (send.clicked() || submit) && connected {
            return Some(std::mem::take(&mut self.input));
        }
        None
    }

    fn adjust_scrollback(&mut self, delta_lines: isize) {
        let next = if delta_lines >= 0 { self.scrollback.saturating_add(delta_lines as usize) } else { self.scrollback.saturating_sub((-delta_lines) as usize) };
        self.parser.set_scrollback(next);
        self.scrollback = self.parser.screen().scrollback();
    }
}

fn bind_key(origin: u64, kind: &PtyKind, backend: Backend, cwd: &str) -> BindKey {
    let agent = matches!(kind, PtyKind::Agent);
    BindKey {
        origin,
        kind: kind.clone(),
        backend: if agent { backend } else { Backend::Agy },
        cwd: if agent { cwd.to_owned() } else { String::new() },
    }
}

fn leaf(p: &str) -> &str {
    p.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(p)
}

fn cli_label(b: Backend) -> &'static str {
    match b {
        Backend::Agy | Backend::Local => "agy",
        Backend::Claude => "claude",
        Backend::Codex => "codex",
    }
}

/// `cliLabel` in the empty hint.
fn cli_name(b: Backend) -> &'static str {
    match b {
        Backend::Claude => "Claude Code",
        Backend::Codex => "OpenAI Codex",
        Backend::Agy | Backend::Local => "Antigravity",
    }
}

fn next_cli_backend(b: Backend) -> Backend {
    match b {
        Backend::Agy => Backend::Claude,
        Backend::Claude => Backend::Codex,
        Backend::Codex | Backend::Local => Backend::Agy,
    }
}

// ------------------------------------------------------------------------------------------
// Z4 custom egui terminal prompt effect
// ------------------------------------------------------------------------------------------

/// Computes the screen-space band covering the active editable terminal line (and any soft-wrapped
/// continuation rows) so the effect sits cleanly behind the prompt without disturbing wrapping.
fn prompt_band_rect(host: Rect, win: Rect, screen: &vt100::Screen, cur_r: u16, s_rows: u16, cell_h: f32) -> Option<Rect> {
    if cur_r >= s_rows || cell_h <= 0.0 {
        return None;
    }
    let mut start_r = cur_r;
    while start_r > 0 && screen.row_wrapped(start_r - 1) {
        start_r -= 1;
    }
    // Unify Starship's 2-line Orbit prompt (`╭─ ...` header directly above `╰─❯ ...`) into one band.
    if start_r > 0
        && screen.cell(start_r - 1, 0).is_some_and(|c| c.contents() == "╭")
    {
        start_r -= 1;
    }
    let mut end_r = cur_r;
    while end_r + 1 < s_rows && screen.row_wrapped(end_r) {
        end_r += 1;
    }
    let top = (host.top() + f32::from(start_r) * cell_h - 2.0).max(win.top() + 2.0);
    let bottom = (host.top() + f32::from(end_r + 1) * cell_h + 2.0).min(win.bottom() - 2.0);
    if bottom <= top {
        return None;
    }
    Some(Rect::from_min_max(pos2((host.left() - 4.0).max(win.left() + 3.0), top), pos2((host.right() + 4.0).min(win.right() - 3.0), bottom)))
}

/// Renders the custom Orbit Native prompt aura behind the editable terminal line.
/// Uses active theme + agent colours; Full mode animates a subtle orbital shimmer + cursor halo,
/// Fast mode draws a crisp static tinted band with left accent rail.
fn paint_prompt_effect(painter: &egui::Painter, rect: Rect, cursor_x: f32, pal: &Palette, fx: Fx) {
    let radius = 6.0;
    let a0 = pal.agent[0];
    let a1 = pal.agent[1];
    let a2 = pal.agent[2];

    if fx.full() {
        // 1. Base agent-tinted horizontal aura band
        let base_grad = Gradient::new(90.0, &[(0.0, fade(a0, 0.16)), (0.45, fade(a1, 0.08)), (1.0, fade(a2, 0.03))]);
        theme::gradient_rect(painter, rect, radius, &base_grad);

        // 2. Animated orbital shimmer sweep gliding across the prompt band (5.5s cycle)
        let phase = ((fx.time as f32) / 5.5).fract();
        let sweep_w = (rect.width() * 0.42).clamp(64.0, 220.0);
        let sweep_cx = rect.left() - sweep_w * 0.3 + phase * (rect.width() + sweep_w * 0.6);
        let sweep = Rect::from_center_size(pos2(sweep_cx, rect.center().y), vec2(sweep_w, rect.height())).intersect(rect);
        if sweep.width() > 2.0 {
            let shimmer = Gradient::new(
                90.0,
                &[(0.0, Color32::TRANSPARENT), (0.5, fade(a2, 0.13)), (1.0, Color32::TRANSPARENT)],
            );
            theme::gradient_rect(painter, sweep, radius, &shimmer);
        }

        // 3. Soft cursor-tracking halo centered under the editable cursor position
        let halo_w = 56.0;
        let halo_cx = cursor_x.clamp(rect.left() + 8.0, rect.right() - 8.0);
        let halo = Rect::from_center_size(pos2(halo_cx, rect.center().y), vec2(halo_w, rect.height())).intersect(rect);
        if halo.width() > 2.0 {
            let halo_grad = Gradient::new(
                90.0,
                &[(0.0, Color32::TRANSPARENT), (0.5, fade(a0, 0.18)), (1.0, Color32::TRANSPARENT)],
            );
            theme::gradient_rect(painter, halo, radius, &halo_grad);
        }

        // 4. Subtle top & bottom luminous hairline
        let pulse = 0.72 + 0.28 * ((fx.time as f32) * 2.1).sin();
        let top_line = Rect::from_min_size(pos2(rect.left() + 6.0, rect.top()), vec2((rect.width() - 12.0).max(0.0), 1.0));
        let bot_line = Rect::from_min_size(pos2(rect.left() + 6.0, rect.bottom() - 1.0), vec2((rect.width() - 12.0).max(0.0), 1.0));
        let edge_grad = Gradient::new(
            90.0,
            &[(0.0, fade(a0, 0.34 * pulse)), (0.55, fade(a1, 0.20 * pulse)), (1.0, Color32::TRANSPARENT)],
        );
        theme::gradient_rect(painter, top_line, 0.0, &edge_grad);
        theme::gradient_rect(painter, bot_line, 0.0, &edge_grad);
    } else {
        // Fast mode: crisp static tinted band + hairline border, zero animation cost.
        painter.rect(rect, radius, fade(a0, 0.11), Stroke::new(1.0, fade(a1, 0.22)), StrokeKind::Inside);
    }

    // Left orbital accent rail anchoring the editable prompt line
    let rail = Rect::from_min_size(pos2(rect.left() + 1.0, rect.top() + 3.0), vec2(2.5, (rect.height() - 6.0).max(4.0)));
    let rail_grad = Gradient::new(180.0, &[(0.0, a0), (1.0, a1)]);
    theme::gradient_rect(painter, rail, 1.25, &rail_grad);
}

/// Scans visible terminal rows (works in scrollback too) for past Orbit Starship 2-line prompts
/// (`╭─ ...` followed by `╰─❯ ...`) so they keep a subtle cohesive orbital card behind them.
fn past_prompt_bands(host: Rect, win: Rect, screen: &vt100::Screen, s_rows: u16, cell_h: f32) -> Vec<Rect> {
    let mut out = Vec::new();
    if cell_h <= 0.0 {
        return out;
    }
    let mut r = 0u16;
    while r < s_rows {
        let is_top = screen.cell(r, 0).is_some_and(|c| c.contents() == "╭");
        let is_bot = screen.cell(r, 0).is_some_and(|c| c.contents() == "╰");
        if is_top && r + 1 < s_rows && screen.cell(r + 1, 0).is_some_and(|c| c.contents() == "╰") {
            let mut end_r = r + 1;
            while end_r + 1 < s_rows && screen.row_wrapped(end_r) {
                end_r += 1;
            }
            let top = (host.top() + f32::from(r) * cell_h - 2.0).max(win.top() + 2.0);
            let bottom = (host.top() + f32::from(end_r + 1) * cell_h + 2.0).min(win.bottom() - 2.0);
            if bottom > top {
                out.push(Rect::from_min_max(pos2((host.left() - 4.0).max(win.left() + 3.0), top), pos2((host.right() + 4.0).min(win.right() - 3.0), bottom)));
            }
            r = end_r + 1;
            continue;
        } else if is_bot {
            let mut end_r = r;
            while end_r + 1 < s_rows && screen.row_wrapped(end_r) {
                end_r += 1;
            }
            let top = (host.top() + f32::from(r) * cell_h - 2.0).max(win.top() + 2.0);
            let bottom = (host.top() + f32::from(end_r + 1) * cell_h + 2.0).min(win.bottom() - 2.0);
            if bottom > top {
                out.push(Rect::from_min_max(pos2((host.left() - 4.0).max(win.left() + 3.0), top), pos2((host.right() + 4.0).min(win.right() - 3.0), bottom)));
            }
            r = end_r + 1;
            continue;
        }
        r += 1;
    }
    out
}

/// Subtle static orbital card painted behind past prompts (including while scrolled in scrollback).
fn paint_past_prompt_effect(painter: &egui::Painter, rect: Rect, pal: &Palette) {
    let a0 = pal.agent[0];
    let a1 = pal.agent[1];
    painter.rect(rect, 6.0, fade(a0, 0.06), Stroke::new(1.0, fade(a1, 0.12)), StrokeKind::Inside);
    let rail = Rect::from_min_size(pos2(rect.left() + 1.0, rect.top() + 3.0), vec2(2.0, (rect.height() - 6.0).max(4.0)));
    painter.rect_filled(rail, 1.0, fade(a0, 0.55));
}

// ------------------------------------------------------------------------------------------
// Grid painting
// ------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
struct CellStyle {
    fg: Color32,
    bg: Color32,
    bold: bool,
    italic: bool,
    underline: bool,
}

/// One screen row: background runs as cell-aligned rects, text runs as galleys placed on the
/// cell grid (ASCII runs share a galley; any other glyph sits in its own cell so fallback fonts
/// can't shift the columns).
#[allow(clippy::too_many_arguments)]
fn paint_row(ui: &Ui, painter: &egui::Painter, screen: &vt100::Screen, row: u16, cols: u16, origin: egui::Pos2, cell: (f32, f32), fonts: (&FontId, &FontId), pal: &Palette) {
    let (cell_w, cell_h) = cell;
    let mut run = String::new();
    let mut run_start = 0u16;
    let mut run_style: Option<CellStyle> = None;
    let flush = |run: &mut String, start: u16, style: Option<CellStyle>| {
        let Some(st) = style else { return };
        if run.is_empty() {
            return;
        }
        let x = origin.x + f32::from(start) * cell_w;
        let n = run.chars().count() as f32;
        if st.bg != Color32::TRANSPARENT {
            painter.rect_filled(Rect::from_min_size(pos2(x, origin.y), vec2(n * cell_w, cell_h)), 0.0, st.bg);
        }
        if run.trim().is_empty() {
            run.clear();
            return;
        }
        let fmt = TextFormat {
            font_id: if st.bold { fonts.1.clone() } else { fonts.0.clone() },
            color: st.fg,
            italics: st.italic,
            underline: if st.underline { Stroke::new(1.0, st.fg) } else { Stroke::NONE },
            ..Default::default()
        };
        let g = ui.fonts_mut(|f| f.layout_job(LayoutJob::single_section(std::mem::take(run), fmt)));
        painter.galley(pos2(x, origin.y + (cell_h - g.size().y) / 2.0), g, st.fg);
    };
    for c in 0..cols {
        let Some(cell_ref) = screen.cell(row, c) else { continue };
        if cell_ref.is_wide_continuation() {
            continue;
        }
        let mut fg_c = cell_ref.fgcolor();
        // xterm drawBoldTextInBrightColors: bold + ANSI 0-7 -> 8-15
        if cell_ref.bold()
            && let vt100::Color::Idx(i) = fg_c
            && i < 8
        {
            fg_c = vt100::Color::Idx(i + 8);
        }
        let mut fg = ansi_color(fg_c, DEFAULT_FG, pal);
        let mut bg = ansi_color(cell_ref.bgcolor(), Color32::TRANSPARENT, pal);
        if cell_ref.inverse() {
            let real_bg = if bg == Color32::TRANSPARENT { BG } else { bg };
            (fg, bg) = (real_bg, fg);
        }
        let style = CellStyle { fg, bg, bold: cell_ref.bold(), italic: cell_ref.italic(), underline: cell_ref.underline() };
        let contents = cell_ref.contents();
        let ascii = contents.is_empty() || contents.is_ascii();
        if run_style != Some(style) || !ascii {
            flush(&mut run, run_start, run_style);
            run_start = c;
            run_style = Some(style);
        }
        if contents.is_empty() {
            run.push(' ');
        } else {
            run.push_str(&contents);
        }
        if !ascii {
            flush(&mut run, run_start, run_style);
            run_start = c + if cell_ref.is_wide() { 2 } else { 1 };
        }
    }
    flush(&mut run, run_start, run_style);
}

/// xterm theme `background` / `foreground` (TuiView.tsx:130).
const BG: Color32 = hex(0x090b14);
const DEFAULT_FG: Color32 = hex(0xe4ecfa);

fn ansi_color(c: vt100::Color, fallback: Color32, pal: &Palette) -> Color32 {
    match c {
        vt100::Color::Default => fallback,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(idx) => xterm_256(idx, pal),
    }
}

/// The web's xterm palette (TuiView.tsx:136-151) with the native agent sync: blue, magenta and
/// cyan lean towards the active agent's ramp (bright variants are the ramp itself).
fn xterm_256(idx: u8, pal: &Palette) -> Color32 {
    const ANSI16: [u32; 16] = [
        0x1a1f2e, 0xff6b7a, 0x75ff98, 0xffd166, 0x6cb6ff, 0xd29bff, 0x5ce1e6, 0xe4ecfa, // normal
        0x6b7694, 0xff8a96, 0x9dffb6, 0xffe08a, 0x8cc9ff, 0xe2bcff, 0x88eef2, 0xffffff, // bright
    ];
    match idx {
        4 => return theme::lerp(pal.agent[0], hex(ANSI16[4]), 0.25),
        5 => return theme::lerp(pal.agent[1], hex(ANSI16[5]), 0.25),
        6 => return theme::lerp(pal.agent[2], hex(ANSI16[6]), 0.25),
        12 => return pal.agent[0],
        13 => return pal.agent[1],
        14 => return pal.agent[2],
        _ => {}
    }
    if idx < 16 {
        return hex(ANSI16[idx as usize]);
    }
    if idx < 232 {
        let n = idx - 16;
        let to_c = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
        return Color32::from_rgb(to_c(n / 36), to_c((n / 6) % 6), to_c(n % 6));
    }
    let gray = 8 + (idx - 232) * 10;
    Color32::from_rgb(gray, gray, gray)
}

fn collect_keyboard_input(ui: &Ui) -> Vec<String> {
    let mut out = Vec::new();
    ui.input(|i| {
        for ev in &i.events {
            match ev {
                egui::Event::Text(t) if !t.is_empty() => out.push(t.clone()),
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    if modifiers.ctrl
                        && let Some(byte) = ctrl_key_byte(*key)
                    {
                        out.push(String::from(byte as char));
                        continue;
                    }
                    let seq = match key {
                        egui::Key::Enter => Some("\r"),
                        egui::Key::Backspace => Some("\x7f"),
                        egui::Key::Tab => Some("\t"),
                        egui::Key::Escape => Some("\x1b"),
                        egui::Key::ArrowUp => Some("\x1b[A"),
                        egui::Key::ArrowDown => Some("\x1b[B"),
                        egui::Key::ArrowRight => Some("\x1b[C"),
                        egui::Key::ArrowLeft => Some("\x1b[D"),
                        egui::Key::Home => Some("\x1b[H"),
                        egui::Key::End => Some("\x1b[F"),
                        egui::Key::Delete => Some("\x1b[3~"),
                        _ => None,
                    };
                    if let Some(s) = seq {
                        out.push(s.to_owned());
                    }
                }
                _ => {}
            }
        }
    });
    out
}

fn ctrl_key_byte(key: egui::Key) -> Option<u8> {
    Some(match key {
        egui::Key::A => 1,
        egui::Key::B => 2,
        egui::Key::C => 3,
        egui::Key::D => 4,
        egui::Key::E => 5,
        egui::Key::F => 6,
        egui::Key::K => 11,
        egui::Key::L => 12,
        egui::Key::N => 14,
        egui::Key::O => 15,
        egui::Key::P => 16,
        egui::Key::Q => 17,
        egui::Key::R => 18,
        egui::Key::S => 19,
        egui::Key::U => 21,
        egui::Key::W => 23,
        egui::Key::X => 24,
        egui::Key::Y => 25,
        egui::Key::Z => 26,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vt100_parses_ansi_text_and_colors() {
        let mut sess = TerminalSession::new();
        sess.parser.process(b"\x1b[32mhello\x1b[0m world");
        let screen = sess.parser.screen();
        assert_eq!(screen.cell(0, 0).unwrap().contents(), "h");
        assert_eq!(screen.cell(0, 0).unwrap().fgcolor(), vt100::Color::Idx(2));
        assert_eq!(screen.cell(0, 6).unwrap().contents(), "w");
        assert_eq!(screen.cell(0, 6).unwrap().fgcolor(), vt100::Color::Default);
    }

    #[test]
    fn cli_backend_cycles_agent_clis() {
        assert_eq!(next_cli_backend(Backend::Agy), Backend::Claude);
        assert_eq!(next_cli_backend(Backend::Claude), Backend::Codex);
        assert_eq!(next_cli_backend(Backend::Codex), Backend::Agy);
    }

    #[test]
    fn web_key_sets_come_first() {
        let labels = |keys: &[TouchKey]| keys.iter().map(|k| k.label).collect::<Vec<_>>();
        assert_eq!(&labels(AGENT_KEYS)[..6], ["Ctrl+K", "Ctrl+C", "Esc", "Tab", "↑", "↓"]);
        assert_eq!(&labels(SHELL_KEYS)[..4], ["Ctrl+C", "Ctrl+D", "Ctrl+L", "Ctrl+R"]);
        assert!(labels(EDITOR_KEYS).contains(&"Ctrl+O"));
    }

    #[test]
    fn editor_name_prefers_pty_meta_then_preference() {
        let mut s = TerminalSession::new();
        assert_eq!(s.editor_name(), "");
        s.editor_pref = "auto".into();
        assert_eq!(s.editor_name(), "");
        s.editor_pref = "nano".into();
        assert_eq!(s.editor_name(), "nano");
        s.meta_editor = "micro".into();
        assert_eq!(s.editor_name(), "micro");
    }

    #[test]
    fn prompt_band_spans_wrapped_editable_lines() {
        let mut parser = vt100::Parser::new(6, 10, 0);
        // 15 chars on a 10-col terminal wraps row 0 -> row 1.
        parser.process(b"abcdefghijklmno");
        let screen = parser.screen();
        assert_eq!(screen.cursor_position(), (1, 5));
        let host = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 120.0));
        let win = host.expand(8.0);
        let band = prompt_band_rect(host, win, screen, 1, 6, 20.0).expect("prompt band");
        // Should cover both row 0 and row 1 (40 px + 4 px vertical padding = 44 px).
        assert!((band.height() - 44.0).abs() < 0.5, "got height {}", band.height());

        // 2-line Starship prompt (`╭─` header above `╰─❯` input) unifies into one band.
        let mut p2 = vt100::Parser::new(6, 30, 0);
        p2.process("╭─ agy ~/app\r\n╰─❯ ".as_bytes());
        let s2 = p2.screen();
        assert_eq!(s2.cursor_position().0, 1);
        let b2 = prompt_band_rect(host, win, s2, 1, 6, 20.0).expect("2-line prompt band");
        assert!((b2.height() - 44.0).abs() < 0.5, "2-line prompt height {}", b2.height());
    }

    #[test]
    fn terminal_zoom_clamps_and_resets() {
        let mut s = TerminalSession::new();
        assert_eq!(s.font_size, FONT_SIZE);
        s.zoom_by(20.0);
        assert_eq!(s.font_size, 24.0);
        s.zoom_by(-50.0);
        assert_eq!(s.font_size, 8.0);
        s.reset_zoom();
        assert_eq!(s.font_size, FONT_SIZE);
    }
}
