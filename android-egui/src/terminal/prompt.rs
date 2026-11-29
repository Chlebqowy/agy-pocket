//! Bash prompt detection in the VT100 grid.

use egui::{Rect, pos2};

// SGR foreground tags from the bridge's Bash startup. The terminal grid retains them with the
// text through redraws, wrapping and scrollback, and the bridge's raw replay restores both.
pub(super) const PROMPT_BODY: vt100::Color = vt100::Color::Rgb(222, 231, 248);
pub(super) const PROMPT_CONTEXT: vt100::Color = vt100::Color::Rgb(180, 198, 235);
pub(super) const PROMPT_CHEVRON: vt100::Color = vt100::Color::Rgb(111, 214, 244);
/// Extra left inset for shell prompt rows so text clears the left orbital accent rail.
pub(super) const PROMPT_PAD_X: f32 = 6.0;

fn has_orbit_prompt_tag(screen: &vt100::Screen, (first, last): (u16, u16)) -> bool {
    (first..=last).any(|row| {
        (0..screen.size().1).any(|col| {
            screen.cell(row, col).is_some_and(|cell| {
                cell.has_contents() && matches!(cell.fgcolor(), PROMPT_BODY | PROMPT_CONTEXT | PROMPT_CHEVRON)
            })
        })
    })
}

pub(super) fn legacy_prompt_input(screen: &vt100::Screen, row: u16) -> bool {
    let at = |col, glyph| screen.cell(row, col).is_some_and(|cell| cell.contents() == glyph);
    at(0, "╰") && at(1, "─") && at(2, "❯")
}

fn logical_line_end(screen: &vt100::Screen, mut row: u16) -> u16 {
    while row + 1 < screen.size().0 && screen.row_wrapped(row) {
        row += 1;
    }
    row
}

pub(super) fn get_prompt_line(screen: &vt100::Screen, row: u16, shell: bool) -> (u16, u16) {
    let mut start = row;
    while start > 0 && screen.row_wrapped(start - 1) {
        start -= 1;
    }
    if shell && start > 0 && legacy_prompt_input(screen, start)
        && screen.cell(start - 1, 0).is_some_and(|cell| cell.contents() == "╭")
    {
        start -= 1;
    }
    (start, logical_line_end(screen, row))
}

pub(super) fn prompt_band_rect(host: Rect, win: Rect, (start, end): (u16, u16), cell_h: f32) -> Rect {
    Rect::from_min_max(
        pos2(host.left() - 4.0, host.top() + f32::from(start) * cell_h - 2.0),
        pos2(host.right() + 4.0, host.top() + f32::from(end + 1) * cell_h + 2.0),
    ).intersect(win.shrink(2.0))
}

/// Find prompt lines in the visible grid, including legacy Orbit prompts from older bridges.
pub(super) fn past_prompt_lines(screen: &vt100::Screen) -> impl Iterator<Item = (u16, u16)> + '_ {
    let rows = screen.size().0;
    let mut start = 0;
    std::iter::from_fn(move || {
        while start < rows {
            let end = logical_line_end(screen, start);
            let line = start..=end;
            start = end + 1;
            if legacy_prompt_input(screen, *line.start()) {
                return Some(get_prompt_line(screen, *line.start(), true));
            }
            if has_orbit_prompt_tag(screen, (*line.start(), end)) || screen.cell(*line.start(), 0).is_some_and(|cell| {
                // The previous in-app Bash prompt was a bold cyan chevron.
                cell.contents() == "❯" && cell.bold() && cell.fgcolor() == vt100::Color::Idx(6)
            }) {
                return Some((*line.start(), end));
            }
        }
        None
    })
}
