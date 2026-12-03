//! Collapsible chat message sections (Thinking, Skills/Tools used, Files modified).
//!
//! Shares one Orbit-styled pill toggle and per-message fold state across all collapsible blocks in
//! an assistant turn. Manual taps persist per message in `egui::Context` temporary data, and
//! automatically reset to follow a new global default whenever the user changes the setting.

use crate::fonts::{Family, TextStyle, Weight};
use crate::fx::{self, Fx};
use crate::icons::{Icon, paint_icon};
use crate::theme::{self, TEXT_XS};
use egui::{Color32, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use orbit_core::files::FileTouch;
use orbit_proto::{ToolCallItem, ToolStatus};

/// Default expansion state for collapsible chat message sections, sourced from [`crate::settings::Settings`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FoldDefaults {
    pub tools_expanded: bool,
    pub files_expanded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FoldOverride {
    default_when_set: bool,
    open: bool,
}

/// Returns whether a collapsible section identified by `id` is currently expanded.
///
/// If the user has manually toggled the section under the current `default_open`, that override
/// wins. If the global default changed since the manual toggle, the section follows the new
/// default.
pub fn is_open(ctx: &egui::Context, id: Id, default_open: bool) -> bool {
    ctx.data(|d| d.get_temp::<FoldOverride>(id))
        .filter(|ov| ov.default_when_set == default_open)
        .map_or(default_open, |ov| ov.open)
}

/// Records an explicit user toggle for `id` under the active `default_open`.
pub fn set_open(ctx: &egui::Context, id: Id, default_open: bool, open: bool) {
    ctx.data_mut(|d| d.insert_temp(id, FoldOverride { default_when_set: default_open, open }));
}

/// Compact colored inline tag rendered inside a [`FoldPill`] before the chevron (e.g. `+12`, `-4`,
/// `1 running`, `1 failed`).
#[derive(Debug, Clone, Copy)]
pub struct FoldBadge<'a> {
    pub text: &'a str,
    pub color: Color32,
}

/// Shared Orbit collapsible pill toggle (`height = 28`, full pill radius, tinted fill & border,
/// leading icon, title, optional inline badges / live pulse dot, trailing chevron).
pub struct FoldPill<'a> {
    pub id_salt: &'a str,
    pub default_open: bool,
    pub icon: Icon,
    pub tone: Color32,
    pub label: &'a str,
    pub badges: &'a [FoldBadge<'a>],
    pub pulse: Option<(Color32, Fx)>,
}

impl<'a> FoldPill<'a> {
    /// Renders the pill toggle, handles clicks, and returns whether the section is now expanded.
    pub fn show(&self, ui: &mut Ui) -> bool {
        let id = ui.make_persistent_id(self.id_salt);
        let mut open = is_open(ui.ctx(), id, self.default_open);

        let label_g = TextStyle::web(Family::Sans, Weight::W600, TEXT_XS).galley(ui, self.label, self.tone);
        let badge_galleys: Vec<_> = self
            .badges
            .iter()
            .filter(|b| !b.text.is_empty())
            .map(|b| (TextStyle::web(Family::Mono, Weight::W600, 11.0).galley(ui, b.text, b.color), b.color))
            .collect();

        let pulse_w = if self.pulse.is_some() { 12.0 } else { 0.0 };
        let badges_w: f32 = badge_galleys.iter().map(|(g, _)| 6.0 + g.size().x).sum();
        let natural_w = 12.0 + 13.0 + 5.0 + pulse_w + label_g.size().x + badges_w + 5.0 + 13.0 + 12.0;
        let pill_w = natural_w.min(ui.available_width().max(48.0));

        let (rect, resp) = ui.allocate_exact_size(vec2(pill_w, 28.0), Sense::click());
        if resp.clicked() {
            open = !open;
            set_open(ui.ctx(), id, self.default_open, open);
        }

        let fill = theme::fade(self.tone, if resp.hovered() { 0.18 } else { 0.10 });
        let border = theme::fade(self.tone, 0.50);
        let p = ui.painter();
        let cy = rect.center().y;
        p.rect(rect, 14.0, fill, Stroke::new(1.0, border), egui::StrokeKind::Inside);

        let mut x = rect.left() + 12.0;
        paint_icon(p, self.icon, pos2(x + 6.5, cy), 13.0, self.tone);
        x += 18.0;

        let chev_cx = rect.right() - 12.0 - 6.5;
        let content_right = (chev_cx - 6.5 - 5.0).max(x);
        let clip = Rect::from_min_max(pos2(x, rect.top()), pos2(content_right, rect.bottom()));
        let cp = p.with_clip_rect(p.clip_rect().intersect(clip));

        if let Some((dot_col, clock)) = self.pulse {
            fx::dot_pulse(&cp, pos2(x + 3.5, cy), dot_col, clock);
            x += 12.0;
        }
        cp.galley(pos2(x, cy - label_g.size().y / 2.0), label_g.clone(), self.tone);
        x += label_g.size().x;

        for (bg, color) in badge_galleys {
            x += 6.0;
            cp.galley(pos2(x, cy - bg.size().y / 2.0), bg.clone(), color);
            x += bg.size().x;
        }

        paint_icon(p, if open { Icon::ChevronDown } else { Icon::ChevronRight }, pos2(chev_cx, cy), 13.0, self.tone);
        open
    }
}

/// Aggregated metadata for a message's tool/skill calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolsSummary {
    pub total: usize,
    pub running: usize,
    pub failed: usize,
    pub label: String,
}

pub fn summarize_tools(calls: &[ToolCallItem]) -> ToolsSummary {
    let total = calls.len();
    let mut running = 0;
    let mut failed = 0;
    for tc in calls {
        match tc.status {
            ToolStatus::InProgress | ToolStatus::Pending => running += 1,
            ToolStatus::Failed => failed += 1,
            ToolStatus::Completed => {}
        }
    }
    let label = if total == 1 { "1 tool used".into() } else { format!("{total} tools used") };
    ToolsSummary { total, running, failed, label }
}

/// Aggregated metadata for a message's touched/modified files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesSummary {
    pub total: usize,
    pub modified: usize,
    pub added: u32,
    pub removed: u32,
    pub label: String,
}

impl FilesSummary {
    pub fn has_modifications(&self) -> bool {
        self.modified > 0
    }
}

pub fn summarize_files(touched: &[FileTouch]) -> FilesSummary {
    let total = touched.len();
    let mut modified = 0;
    let mut added = 0u32;
    let mut removed = 0u32;
    for f in touched {
        if matches!(f.action, "Written" | "Edited" | "Changed") {
            modified += 1;
        }
        added = added.saturating_add(f.added);
        removed = removed.saturating_add(f.removed);
    }
    let label = if modified == total {
        if total == 1 { "1 file modified".into() } else { format!("{total} files modified") }
    } else if modified > 0 {
        format!("{total} files ({modified} modified)")
    } else if total == 1 {
        "1 file".into()
    } else {
        format!("{total} files")
    };
    FilesSummary { total, modified, added, removed, label }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(status: ToolStatus) -> ToolCallItem {
        ToolCallItem {
            id: "t".into(),
            title: "Read".into(),
            kind: None,
            status,
            input: None,
            output: None,
            parent_id: None,
            agent_text: None,
        }
    }

    fn touch(action: &'static str, added: u32, removed: u32) -> FileTouch {
        FileTouch { path: "/p/a.rs".into(), name: "a.rs".into(), action, added, removed }
    }

    #[test]
    fn fold_override_tracks_and_resets_with_default() {
        let ctx = egui::Context::default();
        let id = Id::unique("section-test");

        assert!(!is_open(&ctx, id, false));
        assert!(is_open(&ctx, id, true));

        // User opens a collapsed-by-default section.
        set_open(&ctx, id, false, true);
        assert!(is_open(&ctx, id, false));

        // Changing global default to expanded resets the stale override cleanly.
        assert!(is_open(&ctx, id, true));

        // User collapses an expanded-by-default section.
        set_open(&ctx, id, true, false);
        assert!(!is_open(&ctx, id, true));

        // Switching global default back to collapsed follows the new default.
        assert!(!is_open(&ctx, id, false));
    }

    #[test]
    fn tools_summary_counts_statuses_and_pluralises() {
        let one = summarize_tools(&[tool(ToolStatus::Completed)]);
        assert_eq!((one.total, one.running, one.failed, one.label.as_str()), (1, 0, 0, "1 tool used"));

        let mixed = summarize_tools(&[
            tool(ToolStatus::Completed),
            tool(ToolStatus::InProgress),
            tool(ToolStatus::Pending),
            tool(ToolStatus::Failed),
        ]);
        assert_eq!((mixed.total, mixed.running, mixed.failed, mixed.label.as_str()), (4, 2, 1, "4 tools used"));
    }

    #[test]
    fn files_summary_distinguishes_modified_mixed_and_read_only() {
        let single_mod = summarize_files(&[touch("Edited", 10, 3)]);
        assert!(single_mod.has_modifications());
        assert_eq!((single_mod.label.as_str(), single_mod.added, single_mod.removed), ("1 file modified", 10, 3));

        let all_mod = summarize_files(&[touch("Written", 20, 0), touch("Changed", 0, 0)]);
        assert_eq!((all_mod.label.as_str(), all_mod.modified, all_mod.added), ("2 files modified", 2, 20));

        let mixed = summarize_files(&[touch("Read", 0, 0), touch("Edited", 5, 2), touch("File", 0, 0)]);
        assert!(mixed.has_modifications());
        assert_eq!((mixed.label.as_str(), mixed.total, mixed.modified, mixed.added, mixed.removed), ("3 files (1 modified)", 3, 1, 5, 2));

        let read_only = summarize_files(&[touch("Read", 0, 0)]);
        assert!(!read_only.has_modifications());
        assert_eq!(read_only.label, "1 file");
    }
}
