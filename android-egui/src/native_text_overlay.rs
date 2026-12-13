//! Android selection for conversation text: **a native `TextView` laid over the egui text**.
//!
//! What you see while selecting is NOT egui. egui stops painting that text block and
//! `NaronTextOverlay.kt` draws it again, so that selection handles, the toolbar and the magnifier
//! are Android's own.
//!
//! FONT PARITY: everything that affects a glyph's shape or position must be equal on both sides,
//! or the text visibly jumps or re-wraps when the overlay appears. That means face, weight, size,
//! line height, wrap width, letter spacing, kerning, ligatures, hinting, italics and decorations.
//! Change fonts or conversation text styling (`fonts.rs`, `markdown.rs`, `chat.rs`) and you must
//! change this file and `NaronTextOverlay.kt` too. See "Conversation text overlay" in
//! ARCHITECTURE.md.

use egui::{Color32, FontFamily, Galley, Pos2, Rect};

pub const MONO: i32 = 1;
pub const ITALIC: i32 = 2;
pub const UNDERLINE: i32 = 4;
pub const STRIKETHROUGH: i32 = 8;
pub const GEOMETRIC: i32 = 16;
/// Ints per run: start, end (UTF-16), colour, background, weight, flags, size px, letter spacing px.
pub const RUN_LEN: usize = 8;

/// Everything Kotlin needs to redraw one galley. Lengths are physical pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlaySpec {
    /// Left, top, wrap width.
    pub rect: [i32; 3],
    /// Top and bottom of the transcript viewport.
    pub visible_y: [i32; 2],
    /// Where the finger was, relative to the text: the word there starts out selected.
    pub press: [i32; 2],
    pub text: String,
    pub runs: Vec<i32>,
    pub line_height: i32,
    pub accent: i32,
    pub system_font: bool,
}

fn argb(c: Color32) -> i32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    i32::from_be_bytes([a, r, g, b])
}

/// Describes `galley` (painted at `pos`) for the native side.
#[allow(clippy::too_many_arguments)]
pub fn spec(galley: &Galley, pos: Pos2, viewport: Rect, press: Pos2, fallback: Color32, accent: Color32, ppp: f32, font_mode: crate::settings::FontMode) -> OverlaySpec {
    let system_font = font_mode == crate::settings::FontMode::System;
    let px = |v: f32| (v * ppp).round() as i32;
    let job = &galley.job;
    let mut runs = Vec::with_capacity(job.sections.len() * RUN_LEN);
    let utf16 = |byte: usize| job.text[..byte].encode_utf16().count() as i32;
    for section in &job.sections {
        let f = &section.format;
        let name = match &f.font_id.family {
            FontFamily::Name(name) => name.as_ref(),
            FontFamily::Monospace => "mono",
            FontFamily::Proportional => "sans",
        };
        // `fonts::family_name`: "naron-<family>-<weight>".
        let weight = name.rsplit('-').next().and_then(|w| w.parse().ok()).unwrap_or(400);
        let is_mono = name.contains("mono") || font_mode == crate::settings::FontMode::Mono;
        let is_geometric = !is_mono && (name.contains("display") || font_mode == crate::settings::FontMode::Geometric);
        let flags = [
            (is_mono, MONO),
            (f.italics, ITALIC),
            (!f.underline.is_empty(), UNDERLINE),
            (!f.strikethrough.is_empty(), STRIKETHROUGH),
            (is_geometric, GEOMETRIC),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |all, (_, flag)| all | flag);
        let colour = if f.color == Color32::PLACEHOLDER { fallback } else { f.color };
        runs.extend([
            utf16(section.byte_range.start.0),
            utf16(section.byte_range.end.0),
            argb(colour),
            argb(f.background),
            weight,
            flags,
            px(f.font_id.size),
            px(f.extra_letter_spacing),
        ]);
    }
    OverlaySpec {
        rect: [px(pos.x), px(pos.y), (job.wrap.max_width.min(100_000.0) * ppp).ceil() as i32],
        visible_y: [px(viewport.top()), px(viewport.bottom())],
        press: [px(press.x - pos.x), px(press.y - pos.y)],
        text: job.text.clone(),
        runs,
        line_height: galley.rows.first().map_or(0, |row| px(row.rect().height())),
        accent: argb(accent),
        system_font,
    }
}
