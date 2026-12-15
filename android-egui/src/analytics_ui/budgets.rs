//! The Summary's budgets card: tokens used in the last 5 hours and 7 days (from the bridge's
//! `usage:limits`) against the budgets of Settings > Agents, with the usage ramp colour and a
//! warning from 90 %, the same threshold as the composer's usage notice.

use egui::{Rect, RichText, Sense, Ui, vec2};

use crate::settings::BUDGET_NAMES;
use crate::style::{Palette, card};
use crate::usage::{USAGE_WARN_AT, format_tokens, usage_colour};

/// One budget with what the bridge reports as used in that window (`None`: no reading).
pub(crate) struct BudgetRow {
    pub name: &'static str,
    pub used: Option<u64>,
    pub budget: Option<u64>,
}

impl BudgetRow {
    /// The four rows from the budgets and the used tokens per window (Antigravity 5 h, 7 d, Claude 5 h, 7 d).
    pub fn all(budgets: [Option<u64>; 4], used: [Option<u64>; 4]) -> Vec<Self> {
        (0..4).map(|i| Self { name: BUDGET_NAMES[i], used: used[i], budget: budgets[i] }).collect()
    }
}

pub(crate) fn render_budgets(ui: &mut Ui, pal: &Palette, rows: &[BudgetRow]) {
    ui.add_space(4.0);
    card(ui, pal, None, |ui| {
        ui.label(RichText::new("Usage budgets").size(12.0).strong().color(pal.text_secondary));
        if rows.iter().all(|row| row.budget.is_none()) {
            ui.label(RichText::new("No budgets set. Add token budgets in Settings > Agents to see them here.").size(11.5).color(pal.text_muted));
            return;
        }
        for row in rows.iter().filter(|row| row.budget.is_some()) {
            let budget = row.budget.unwrap_or(1);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(row.name).size(12.0).color(pal.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let text = row.used.map_or_else(|| format!("Unavailable / {}", format_tokens(budget)), |used| format!("{} / {}", format_tokens(used), format_tokens(budget)));
                    ui.label(RichText::new(text).monospace().size(11.5).color(pal.text_secondary));
                });
            });
            let Some(used) = row.used else { continue };
            let fraction = (used as f64 / budget as f64) as f32;
            let colour = usage_colour(pal, fraction);
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
            ui.painter().rect_filled(bar, 3.0, pal.border);
            if fraction > 0.0 {
                ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2((bar.width() * fraction.min(1.0)).max(3.0), bar.height())), 3.0, colour);
            }
            if f64::from(fraction) >= 1.0 {
                ui.label(RichText::new(format!("Over the {} budget ({:.0}%).", row.name, fraction * 100.0)).size(11.5).strong().color(colour));
            } else if f64::from(fraction) >= USAGE_WARN_AT {
                ui.label(RichText::new(format!("Close to the {} budget ({:.0}%).", row.name, fraction * 100.0)).size(11.5).strong().color(colour));
            }
        }
    });
}
