//! Tool approval and AskUserQuestion cards (PLAN A5).
//! Keeps the oldest pending permission request in view directly above the composer,
//! matching `web/src/components/PermissionCard.tsx`.

use crate::style::{self, ButtonKind, Icon, Palette, alpha, button};
use egui::{Color32, RichText, Ui, vec2};
use orbit_proto::types::{Permission, display_value};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default)]
pub struct PermissionState {
    rpc_id: Option<Value>,
    /// Question text -> selected option labels.
    picked: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PermissionAction {
    Option { rpc_id: Value, option_id: String, cancelled: bool },
    Answers { rpc_id: Value, answers: Vec<(String, Vec<String>)> },
    Skip { rpc_id: Value },
}

impl PermissionState {
    fn sync_rpc(&mut self, rpc_id: &Value) {
        if self.rpc_id.as_ref() != Some(rpc_id) {
            self.rpc_id = Some(rpc_id.clone());
            self.picked.clear();
        }
    }

    pub fn toggle(&mut self, question: &str, label: &str, multi: bool) {
        let entry = self.picked.entry(question.to_owned()).or_default();
        if multi {
            if let Some(pos) = entry.iter().position(|x| x == label) {
                entry.remove(pos);
            } else {
                entry.push(label.to_owned());
            }
        } else {
            entry.clear();
            entry.push(label.to_owned());
        }
    }

    pub fn all_answered(&self, perm: &Permission) -> bool {
        perm.questions.iter().all(|q| self.picked.get(&q.question).is_some_and(|v| !v.is_empty()))
    }

    pub fn show(&mut self, ui: &mut Ui, pal: &Palette, perm: &Permission) -> Option<PermissionAction> {
        self.sync_rpc(&perm.rpc_id);
        let is_question = perm.is_question() && !perm.questions.is_empty();
        let mut action = None;
        let tint = if is_question { pal.agent[0] } else { style::INFO };

        style::card(ui, pal, Some(tint), |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 7.0, alpha(tint, 0.18));
                style::paint_icon(ui.painter(), if is_question { Icon::Spark } else { Icon::Shield }, r.center(), 14.0, tint);
                ui.label(RichText::new(if is_question { "Question" } else { "Approval required" }).size(14.0).strong().color(style::TEXT));
            });

            ui.add_space(4.0);

            if is_question {
                egui::ScrollArea::vertical().id_salt(("perm-questions", &perm.rpc_id)).max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (qi, q) in perm.questions.iter().enumerate() {
                        if qi > 0 {
                            ui.add_space(8.0);
                        }
                        ui.horizontal_wrapped(|ui| {
                            if let Some(header) = q.header.as_deref().filter(|s| !s.is_empty()) {
                                egui::Frame::new()
                                    .fill(pal.soft())
                                    .corner_radius(6)
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(header).size(11.0).strong().color(pal.ink));
                                    });
                            }
                            ui.label(RichText::new(&q.question).size(13.0).strong().color(style::TEXT));
                        });
                        ui.add_space(4.0);
                        for (oi, opt) in q.options.iter().enumerate() {
                            let selected = self.picked.get(&q.question).is_some_and(|list| list.iter().any(|l| l == &opt.label));
                            let bg = if selected { pal.soft() } else { style::SURFACE };
                            let border = if selected { pal.line() } else { style::BORDER };
                            let resp = ui
                                .push_id((qi, oi, &opt.label), |ui| {
                                    egui::Frame::new()
                                        .fill(bg)
                                        .stroke(egui::Stroke::new(1.0, border))
                                        .corner_radius(8)
                                        .inner_margin(egui::Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                let marker = if q.multi_select {
                                                    if selected { "[x]" } else { "[ ]" }
                                                } else if selected {
                                                    "(•)"
                                                } else {
                                                    "( )"
                                                };
                                                ui.label(RichText::new(marker).monospace().size(12.0).color(if selected { pal.ink } else { style::TEXT_MUTED }));
                                                ui.vertical(|ui| {
                                                    ui.label(RichText::new(&opt.label).size(13.0).strong().color(if selected { pal.ink } else { style::TEXT }));
                                                    if let Some(desc) = opt.description.as_deref().filter(|s| !s.is_empty()) {
                                                        ui.add(egui::Label::new(RichText::new(desc).size(11.5).color(style::TEXT_SECONDARY)).wrap());
                                                    }
                                                });
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click())
                                })
                                .inner;
                            if resp.clicked() {
                                self.toggle(&q.question, &opt.label, q.multi_select);
                            }
                        }
                    }
                });
                ui.add_space(6.0);
                let ready = self.all_answered(perm);
                ui.horizontal_wrapped(|ui| {
                    if button(ui, ButtonKind::Primary, None, "Send answers", pal, ready)
                        .on_hover_text(if ready { "Send your answers" } else { "Pick an answer for every question" })
                        .clicked()
                    {
                        let answers = perm
                            .questions
                            .iter()
                            .map(|q| (q.question.clone(), self.picked.get(&q.question).cloned().unwrap_or_default()))
                            .collect();
                        action = Some(PermissionAction::Answers { rpc_id: perm.rpc_id.clone(), answers });
                    }
                    if button(ui, ButtonKind::Ghost, None, "Skip", pal, true).clicked() {
                        action = Some(PermissionAction::Skip { rpc_id: perm.rpc_id.clone() });
                    }
                });
            } else {
                let title = if perm.tool_call.title.trim().is_empty() { "Run tool action" } else { perm.tool_call.title.as_str() };
                ui.add(egui::Label::new(RichText::new(title).size(13.5).strong().color(style::TEXT)).wrap());
                if let Some(raw) = &perm.tool_call.raw_input {
                    let formatted = display_value(raw);
                    if !formatted.is_empty() {
                        egui::Frame::new()
                            .fill(Color32::from_black_alpha(70))
                            .stroke(egui::Stroke::new(1.0, style::BORDER))
                            .corner_radius(8)
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical().id_salt(("perm-input", &perm.rpc_id)).max_height(110.0).auto_shrink([false, true]).show(ui, |ui| {
                                    ui.add(egui::Label::new(RichText::new(formatted).size(11.5).monospace().color(style::TEXT_SECONDARY)).wrap());
                                });
                            });
                    }
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if !perm.options.is_empty() {
                        for opt in &perm.options {
                            let is_reject = opt.kind.starts_with("reject");
                            let kind = if is_reject {
                                ButtonKind::Danger
                            } else if opt.kind == "allow_once" {
                                ButtonKind::Primary
                            } else {
                                ButtonKind::Secondary
                            };
                            let label = if opt.name.trim().is_empty() { opt.option_id.as_str() } else { opt.name.as_str() };
                            if button(ui, kind, None, label, pal, true).clicked() {
                                action = Some(PermissionAction::Option {
                                    rpc_id: perm.rpc_id.clone(),
                                    option_id: opt.option_id.clone(),
                                    cancelled: false,
                                });
                            }
                        }
                    } else {
                        if button(ui, ButtonKind::Primary, None, "Approve", pal, true).clicked() {
                            action = Some(PermissionAction::Option {
                                rpc_id: perm.rpc_id.clone(),
                                option_id: "allow_once".into(),
                                cancelled: false,
                            });
                        }
                        if button(ui, ButtonKind::Danger, None, "Disapprove", pal, true).clicked() {
                            action = Some(PermissionAction::Option {
                                rpc_id: perm.rpc_id.clone(),
                                option_id: "reject_once".into(),
                                cancelled: true,
                            });
                        }
                    }
                });
            }
        });

        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbit_proto::types::{Question, QuestionOption};
    use serde_json::json;

    fn sample_questions() -> Permission {
        Permission {
            rpc_id: json!("q1"),
            session_id: "claude-1".into(),
            kind: Some("question".into()),
            questions: vec![
                Question {
                    question: "Which target?".into(),
                    header: Some("Target".into()),
                    multi_select: false,
                    options: vec![
                        QuestionOption { label: "Phone".into(), description: None },
                        QuestionOption { label: "PC".into(), description: None },
                    ],
                },
                Question {
                    question: "Features?".into(),
                    header: None,
                    multi_select: true,
                    options: vec![
                        QuestionOption { label: "Logs".into(), description: None },
                        QuestionOption { label: "Sync".into(), description: None },
                    ],
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn single_and_multi_select_answers_and_reset_on_new_rpc() {
        let perm = sample_questions();
        let mut st = PermissionState::default();
        st.sync_rpc(&perm.rpc_id);
        assert!(!st.all_answered(&perm));
        st.toggle("Which target?", "Phone", false);
        st.toggle("Which target?", "PC", false);
        assert_eq!(st.picked["Which target?"], vec!["PC"]);
        assert!(!st.all_answered(&perm));
        st.toggle("Features?", "Logs", true);
        st.toggle("Features?", "Sync", true);
        assert!(st.all_answered(&perm));
        st.toggle("Features?", "Logs", true);
        assert_eq!(st.picked["Features?"], vec!["Sync"]);
        // New rpc_id clears prior selections
        st.sync_rpc(&json!("q2"));
        assert!(!st.all_answered(&perm));
    }
}
