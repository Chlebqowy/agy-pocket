//! Tool approval and AskUserQuestion cards (PLAN A5 / Z4 U3).
//! Keeps the oldest pending permission request in view directly above the composer,
//! matching `web/src/components/PermissionCard.tsx` and `.permission-card` / `.question-*`
//! in `web/src/styles.css`.

use crate::fonts::{Family, TextStyle, Weight};
use crate::fx::{self, Floating, Fx, Motion};
use crate::settings::ThemeMode;
use crate::style::{self, ButtonKind, Icon, Palette, button};
use crate::theme::{RADIUS_SM, TEXT_MD, TEXT_SM, TEXT_XS};
use egui::{CornerRadius, Id, Sense, Shape, Stroke, Ui, pos2, vec2};
use orbit_proto::types::{Permission, display_value};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default)]
pub struct PermissionState {
    rpc_id: Option<Value>,
    /// Last permission kept while the exit animation plays (`usePresentValue`).
    last: Option<Permission>,
    /// Question text -> selected option labels.
    picked: HashMap<String, Vec<String>>,
    /// Measured card height from previous pass so `fx::floating` paints behind content.
    last_height: f32,
    /// Measured non-scrolling chrome height (margins + header + gaps + action buttons).
    last_chrome_height: f32,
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
            self.last_height = 0.0;
            self.last_chrome_height = 0.0;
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

    pub fn show(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        theme: ThemeMode,
        frost: Option<fx::Frost>,
        perm: Option<&Permission>,
        max_height: f32,
    ) -> Option<PermissionAction> {
        if let Some(p) = perm {
            self.sync_rpc(&p.rpc_id);
            self.last = Some(p.clone());
        }
        let open = perm.is_some();
        let pres = fx::presence(ui.ctx(), Id::unique("orbit-permission-card"), open, Motion::Float);
        if !pres.mounted {
            if !open {
                self.last = None;
                self.last_height = 0.0;
                self.last_chrome_height = 0.0;
            }
            return None;
        }
        let active = perm.or(self.last.as_ref())?.clone();

        let is_question = active.is_question() && !active.questions.is_empty();
        let mut action = None;
        let fx_clock = Fx::of(ui.ctx());
        let fx_tokens = fx::Tokens::resolve(theme, pal, None);
        let env = fx::Env { t: &fx_tokens, frost, busy: false, launching: false, fx: fx_clock };

        let max_height = max_height.max(96.0);
        let compact = max_height < 200.0;
        let pad_v: i8 = if compact { 10 } else { 16 };
        let gap_y = if compact { 8.0 } else { 12.0 };
        let default_chrome = if compact { 104.0 } else { 128.0 };
        let chrome_est = if self.last_chrome_height > 1.0 { self.last_chrome_height } else { default_chrome };
        let scroll_max_h = (max_height - chrome_est).max(36.0);

        let slot = ui.painter().add(Shape::Noop);
        let opacity = pres.opacity;
        let start = ui.cursor().min;
        let width = ui.available_width();
        let pre_painted = self.last_height > 0.5;
        if pre_painted {
            let bg_rect = egui::Rect::from_min_size(start, vec2(width, self.last_height.min(max_height)));
            let mut bg_painter = ui.painter().clone();
            if opacity < 0.999 {
                bg_painter.set_opacity(opacity);
            }
            fx::floating(&bg_painter, bg_rect, Floating::PermissionCard, &env);
        }

        let mut body_height = 0.0;
        let inner = ui.scope(|ui| {
            if opacity < 0.999 {
                ui.multiply_opacity(opacity);
            }
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, pad_v)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8.0, gap_y);

                // .permission-head: 32x32 warning-tinted icon box (glow-warn) + Display 12px 700 uppercase
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                    fx::glow_warn(ui.painter(), icon_rect, RADIUS_SM, pal.warning, fx_clock);
                    ui.painter().rect_filled(icon_rect, RADIUS_SM, pal.warning_tint);
                    style::paint_icon(
                        ui.painter(),
                        if is_question { Icon::Spark } else { Icon::Shield },
                        icon_rect.center(),
                        18.0,
                        pal.warning,
                    );
                    let head_text = if is_question { "QUESTION" } else { "APPROVAL REQUIRED" };
                    let head_g = TextStyle::web(Family::Display, Weight::W700, TEXT_XS)
                        .tracking(0.06)
                        .galley(ui, head_text, pal.warning);
                    let (trect, _) = ui.allocate_exact_size(head_g.size(), Sense::hover());
                    ui.painter().galley(trect.min, head_g, pal.warning);
                });

                if is_question {
                    let body_top = ui.cursor().top();
                    egui::ScrollArea::vertical()
                        .id_salt(("perm-questions", &active.rpc_id))
                        .max_height(scroll_max_h.min(320.0))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 12.0;
                            for (qi, q) in active.questions.iter().enumerate() {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    // legend.permission-title + optional .question-header badge
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                                        if let Some(header) = q.header.as_deref().filter(|s| !s.is_empty()) {
                                            let hg = TextStyle::web(Family::Sans, Weight::W700, 11.0).galley(ui, header, pal.ink);
                                            let (hrect, _) = ui.allocate_exact_size(vec2(hg.size().x + 16.0, hg.size().y + 4.0), Sense::hover());
                                            ui.painter().rect_filled(hrect, hrect.height() / 2.0, pal.soft());
                                            ui.painter().galley(hrect.center() - hg.size() / 2.0, hg, pal.ink);
                                        }
                                        let qg = TextStyle::web(Family::Sans, Weight::W600, TEXT_MD)
                                            .galley_wrapped(ui, &q.question, pal.text, ui.available_width());
                                        let (qrect, _) = ui.allocate_exact_size(qg.size(), Sense::hover());
                                        ui.painter().galley(qrect.min, qg, pal.text);
                                    });

                                    // .question-options: gap 4px
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 4.0;
                                        for (oi, opt) in q.options.iter().enumerate() {
                                            let selected = self
                                                .picked
                                                .get(&q.question)
                                                .is_some_and(|list| list.iter().any(|l| l == &opt.label));
                                            let resp = ui
                                                .push_id((qi, oi, &opt.label), |ui| {
                                                    let opt_slot = ui.painter().add(Shape::Noop);
                                                    let opt_inner = egui::Frame::new()
                                                        .inner_margin(egui::Margin::symmetric(12, 8))
                                                        .show(ui, |ui| {
                                                            ui.set_min_height(28.0);
                                                            ui.set_width(ui.available_width());
                                                            ui.spacing_mut().item_spacing.y = 2.0;
                                                            let lg = TextStyle::web(Family::Sans, Weight::W600, TEXT_SM)
                                                                .galley_wrapped(ui, &opt.label, pal.text, ui.available_width());
                                                            let (lr, _) = ui.allocate_exact_size(lg.size(), Sense::hover());
                                                            ui.painter().galley(lr.min, lg, pal.text);
                                                            if let Some(desc) = opt.description.as_deref().filter(|s| !s.is_empty()) {
                                                                let dg = TextStyle::web(Family::Sans, Weight::W400, TEXT_XS)
                                                                    .galley_wrapped(ui, desc, pal.text_muted, ui.available_width());
                                                                let (dr, _) = ui.allocate_exact_size(dg.size(), Sense::hover());
                                                                ui.painter().galley(dr.min, dg, pal.text_muted);
                                                            }
                                                        });
                                                    let rect = opt_inner.response.rect;
                                                    let resp = ui.interact(rect, ui.scope_id().with("opt"), Sense::click());
                                                    let bg = if selected {
                                                        pal.soft()
                                                    } else if resp.hovered() {
                                                        pal.surface_hover
                                                    } else {
                                                        pal.surface
                                                    };
                                                    let border = if selected {
                                                        pal.agent[1]
                                                    } else if resp.hovered() {
                                                        pal.border_strong
                                                    } else {
                                                        pal.border
                                                    };
                                                    let mut shapes = vec![
                                                        Shape::rect_filled(rect, CornerRadius::same(RADIUS_SM as u8), bg),
                                                        Shape::rect_stroke(
                                                            rect,
                                                            CornerRadius::same(RADIUS_SM as u8),
                                                            Stroke::new(1.0, border),
                                                            egui::StrokeKind::Inside,
                                                        ),
                                                    ];
                                                    if selected {
                                                        // box-shadow: inset 3px 0 0 var(--agent-1)
                                                        let bar = egui::Rect::from_min_max(
                                                            pos2(rect.left() + 1.0, rect.top() + 3.0),
                                                            pos2(rect.left() + 4.0, rect.bottom() - 3.0),
                                                        );
                                                        shapes.push(Shape::rect_filled(bar, CornerRadius::same(2), pal.agent[0]));
                                                    }
                                                    ui.painter().set(opt_slot, Shape::Vec(shapes));
                                                    resp
                                                })
                                                .inner;
                                            if resp.clicked() && open {
                                                self.toggle(&q.question, &opt.label, q.multi_select);
                                            }
                                        }
                                    });
                                });
                            }
                        });
                    body_height = (ui.cursor().top() - body_top - gap_y).max(0.0);

                    let ready = self.all_answered(&active);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        if button(ui, ButtonKind::Primary, None, "Send answers", pal, ready && open)
                            .on_hover_text(if ready { "Send your answers" } else { "Pick an answer for every question" })
                            .clicked()
                        {
                            let answers = active
                                .questions
                                .iter()
                                .map(|q| (q.question.clone(), self.picked.get(&q.question).cloned().unwrap_or_default()))
                                .collect();
                            action = Some(PermissionAction::Answers { rpc_id: active.rpc_id.clone(), answers });
                        }
                        if button(ui, ButtonKind::Ghost, None, "Skip", pal, open).clicked() {
                            action = Some(PermissionAction::Skip { rpc_id: active.rpc_id.clone() });
                        }
                    });
                } else {
                    let body_top = ui.cursor().top();
                    let formatted_input = active
                        .tool_call
                        .raw_input
                        .as_ref()
                        .map(display_value)
                        .filter(|s| !s.is_empty());
                    let title = if active.tool_call.title.trim().is_empty() {
                        "Run tool action"
                    } else {
                        active.tool_call.title.as_str()
                    };
                    let title_max_h = if formatted_input.is_some() {
                        (scroll_max_h * 0.35).clamp(44.0, 96.0)
                    } else {
                        scroll_max_h
                    };
                    let title_top = ui.cursor().top();
                    egui::ScrollArea::vertical()
                        .id_salt(("perm-title", &active.rpc_id))
                        .max_height(title_max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let tg = TextStyle::web(Family::Sans, Weight::W600, TEXT_MD)
                                .galley_wrapped(ui, title, pal.text, ui.available_width());
                            let (trect, _) = ui.allocate_exact_size(tg.size(), Sense::hover());
                            ui.painter().galley(trect.min, tg, pal.text);
                        });
                    let title_h = (ui.cursor().top() - title_top).max(0.0);

                    if let Some(formatted) = formatted_input {
                        // Reserve frame vertical margin (16pt) + spacing so the card stays within `max_height`.
                        let input_max_h = (scroll_max_h - title_h - 16.0).max(48.0);
                        egui::Frame::new()
                            .fill(pal.code_bg)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(CornerRadius::same(RADIUS_SM as u8))
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                let inner_w = ui.available_width();
                                ui.set_width(inner_w);
                                egui::ScrollArea::both()
                                    .id_salt(("perm-input", &active.rpc_id))
                                    .max_height(input_max_h)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        let pre_g = TextStyle::web(Family::Mono, Weight::W400, TEXT_XS)
                                            .line_height(1.5)
                                            .galley_wrapped(ui, &formatted, pal.text_secondary, inner_w);
                                        let (pr, _) = ui.allocate_exact_size(pre_g.size(), Sense::hover());
                                        ui.painter().galley(pr.min, pre_g, pal.text_secondary);
                                    });
                            });
                    }
                    body_height = (ui.cursor().top() - body_top - gap_y).max(0.0);

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        if !active.options.is_empty() {
                            for opt in &active.options {
                                let is_reject = opt.kind.starts_with("reject");
                                let kind = if is_reject {
                                    ButtonKind::Danger
                                } else if opt.kind == "allow_once" {
                                    ButtonKind::Primary
                                } else {
                                    ButtonKind::Secondary
                                };
                                let label = if opt.name.trim().is_empty() { opt.option_id.as_str() } else { opt.name.as_str() };
                                if button(ui, kind, None, label, pal, open).clicked() {
                                    action = Some(PermissionAction::Option {
                                        rpc_id: active.rpc_id.clone(),
                                        option_id: opt.option_id.clone(),
                                        cancelled: false,
                                    });
                                }
                            }
                        } else {
                            if button(ui, ButtonKind::Primary, None, "Approve", pal, open).clicked() {
                                action = Some(PermissionAction::Option {
                                    rpc_id: active.rpc_id.clone(),
                                    option_id: "allow_once".into(),
                                    cancelled: false,
                                });
                            }
                            if button(ui, ButtonKind::Danger, None, "Disapprove", pal, open).clicked() {
                                action = Some(PermissionAction::Option {
                                    rpc_id: active.rpc_id.clone(),
                                    option_id: "reject_once".into(),
                                    cancelled: true,
                                });
                            }
                        }
                    });
                }
            })
            .response
            .rect
        });

        // Sync measured height for `fx::floating` behind content and chrome height for scroll cap.
        let rect = inner.inner;
        let chrome_measured = (rect.height() - body_height).max(0.0);
        if (chrome_measured - self.last_chrome_height).abs() > 0.5 {
            self.last_chrome_height = chrome_measured;
            ui.ctx().request_repaint();
        }
        if (rect.height() - self.last_height).abs() > 0.5 {
            self.last_height = rect.height();
            ui.ctx().request_repaint();
        }
        if !pre_painted {
            ui.painter().set(
                slot,
                Shape::Vec(vec![
                    Shape::rect_filled(rect, CornerRadius::same(14), pal.glass_strong),
                    Shape::rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.5, pal.warning), egui::StrokeKind::Inside),
                ]),
            );
        }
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
