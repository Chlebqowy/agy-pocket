//! Settings > Agents > Usage budgets: tokens per window, as in Acrux's Settings > Agents. The
//! Antigravity budgets become the denominators of its estimated 5 h and 7 d meters (the bridge
//! applies them on the next `usage:refresh`); the Dashboard's Summary shows all four against use.

use super::{field, hint, input, section, section_head};
use crate::settings::{AgentDefaults, BUDGET_NAMES, parse_token_cap};
use crate::style::{Icon, Palette};
use crate::text_field::FieldKind;
use crate::theme::Tone;
use egui::Ui;

pub(super) fn budgets_section(ui: &mut Ui, pal: &Palette, live: bool, agents: &mut AgentDefaults) {
    section(ui, pal, |ui| {
        section_head(ui, pal, Tone::Edit, Icon::Clock, "Usage budgets", Some("Tokens per window, for the usage meters"));
        for (index, name) in BUDGET_NAMES.into_iter().enumerate() {
            field(ui, pal, &[(name, false)], |ui| {
                input(ui, pal, live, format!("agent-budget-{index}"), &mut agents.usage_budgets[index], "Automatic (for example 25M)", FieldKind::Url, true);
            });
        }
        let invalid = agents.usage_budgets.iter().any(|text| !text.trim().is_empty() && parse_token_cap(text).is_none_or(|n| n == 0));
        hint(
            ui,
            pal,
            if invalid {
                "Use a number such as 25M, 500k or 25000000. Entries that are not numbers are ignored."
            } else {
                "Leave a field empty for the automatic figure. Antigravity's meter then divides by the budget instead of its calibrated estimate; Claude only reports exact windows, so its budgets are for the dashboard."
            },
        );
    });
}
