//! Tool approval and AskUserQuestion cards (PLAN A5 / Z4 U3).
//! Keeps the oldest pending permission request in view directly above the composer,
//! matching `web/src/components/PermissionCard.tsx` and `.permission-card` / `.question-*`
//! in `web/src/styles.css`.

use crate::fonts::{Family, TextStyle, Weight};
use crate::fx::{self, Floating, Fx, Motion};
use crate::settings::ThemeMode;
use crate::style::{self, ButtonKind, Icon, Palette, button};
use crate::theme::{TEXT_MD, TEXT_SM, TEXT_XS};
use egui::{CornerRadius, Id, Sense, Shape, Stroke, Ui, pos2, vec2};
use naron_proto::types::{Permission, display_value};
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
}

#[derive(Debug, Clone, PartialEq)]
pub enum PermissionAction {
    Option { rpc_id: Value, option_id: String, cancelled: bool },
    Answers { rpc_id: Value, answers: Vec<(String, Vec<String>)> },
    Skip { rpc_id: Value },
}

/// Button descriptor used both to measure chrome height up front and to paint actions.
struct ActionButton {
    kind: ButtonKind,
    label: String,
    enabled: bool,
    hover: Option<&'static str>,
    payload: ButtonPayload,
}

enum ButtonPayload {
    Option { option_id: String, cancelled: bool },
    Answers,
    Skip,
}

/// Precomputed vertical/horizontal layout budget for the card.
struct CardLayout {
    compact: bool,
    pad_h: i8,
    pad_v: i8,
    gap_y: f32,
    inner_w: f32,
    inner_max_h: f32,
    inline_actions: bool,
    buttons_row_w: f32,
    body_budget: f32,
    scroll_whole_card: bool,
}

const BUTTON_HEIGHT: f32 = 36.0;
const BUTTON_GAP: f32 = 8.0;
/// Minimum height needed to show any usable card above the composer without crushing it.
const MIN_VISIBLE_HEIGHT: f32 = 44.0;
/// Body budget threshold above which tool approvals use separate scrolling title + input panes.
const SPLIT_BODY_MIN: f32 = 112.0;

impl PermissionState {
    fn sync_rpc(&mut self, rpc_id: &Value) {
        if self.rpc_id.as_ref() != Some(rpc_id) {
            self.rpc_id = Some(rpc_id.clone());
            self.picked.clear();
            self.last_height = 0.0;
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

    fn build_buttons(&self, active: &Permission, is_question: bool, open: bool) -> Vec<ActionButton> {
        if is_question {
            let ready = self.all_answered(active);
            return vec![
                ActionButton {
                    kind: ButtonKind::Primary,
                    label: "Send answers".into(),
                    enabled: ready && open,
                    hover: Some(if ready { "Send your answers" } else { "Pick an answer for every question" }),
                    payload: ButtonPayload::Answers,
                },
                ActionButton {
                    kind: ButtonKind::Ghost,
                    label: "Skip".into(),
                    enabled: open,
                    hover: None,
                    payload: ButtonPayload::Skip,
                },
            ];
        }
        if !active.options.is_empty() {
            active
                .options
                .iter()
                .map(|opt| {
                    let kind = if opt.kind.starts_with("reject") {
                        ButtonKind::Danger
                    } else if opt.kind == "allow_once" {
                        ButtonKind::Primary
                    } else {
                        ButtonKind::Secondary
                    };
                    let label = if opt.name.trim().is_empty() { opt.option_id.clone() } else { opt.name.clone() };
                    ActionButton {
                        kind,
                        label,
                        enabled: open,
                        hover: None,
                        payload: ButtonPayload::Option { option_id: opt.option_id.clone(), cancelled: false },
                    }
                })
                .collect()
        } else {
            vec![
                ActionButton {
                    kind: ButtonKind::Primary,
                    label: "Approve".into(),
                    enabled: open,
                    hover: None,
                    payload: ButtonPayload::Option { option_id: "allow_once".into(), cancelled: false },
                },
                ActionButton {
                    kind: ButtonKind::Danger,
                    label: "Disapprove".into(),
                    enabled: open,
                    hover: None,
                    payload: ButtonPayload::Option { option_id: "reject_once".into(), cancelled: true },
                },
            ]
        }
    }

    fn plan_layout(
        ui: &Ui,
        width: f32,
        max_height: f32,
        head_size: egui::Vec2,
        buttons: &[ActionButton],
        pal: &Palette,
    ) -> CardLayout {
        let compact = max_height < 240.0;
        let tight = max_height < 140.0;
        let pad_h: i8 = if compact { 12 } else { 16 };
        let pad_v: i8 = if tight { 6 } else if compact { 8 } else { 16 };
        let gap_y: f32 = if tight { 4.0 } else if compact { 6.0 } else { 12.0 };
        let inner_w = (width - 2.0 * pad_h as f32).max(80.0);
        let inner_max_h = (max_height - 2.0 * pad_v as f32).max(0.0);

        let icon_box: f32 = if compact { 22.0 } else { 32.0 };
        let head_h = icon_box.max(head_size.y);
        let head_w = icon_box + 8.0 + head_size.x;

        let sizes: Vec<egui::Vec2> = buttons.iter().map(|b| style::button_layout(ui, None, &b.label, pal.text, inner_w).0).collect();
        let widths: Vec<f32> = sizes.iter().map(|s| s.x).collect();
        let buttons_row_w = if widths.is_empty() {
            0.0
        } else {
            widths.iter().sum::<f32>() + BUTTON_GAP * (widths.len() - 1) as f32
        };

        // Predict wrapped button height conservatively (`inner_w - 2.0`) so chrome is never underestimated.
        let wrap_w = (inner_w - 2.0).max(1.0);
        let mut rows: usize = usize::from(!widths.is_empty());
        let mut line_x = 0.0_f32;
        for &w in &widths {
            if line_x > 0.0 && line_x + BUTTON_GAP + w > wrap_w {
                rows += 1;
                line_x = w;
            } else {
                line_x = if line_x > 0.0 { line_x + BUTTON_GAP + w } else { w };
            }
        }
        // Buttons with wrapped labels are taller than the usual row.
        let taller: f32 = sizes.iter().map(|s| s.y - BUTTON_HEIGHT).sum();
        let buttons_wrapped_h = if rows == 0 {
            0.0
        } else {
            rows as f32 * BUTTON_HEIGHT + (rows - 1) as f32 * BUTTON_GAP + taller
        };

        // In compact wide layouts (e.g. phone landscape), place header and actions on one row
        // so the body gets substantially more vertical space.
        let inline_actions = compact && !widths.is_empty() && taller == 0.0 && head_w + 16.0 + buttons_row_w <= inner_w;
        let chrome_h = if inline_actions {
            2.0 * pad_v as f32 + head_h.max(BUTTON_HEIGHT) + gap_y
        } else {
            2.0 * pad_v as f32 + head_h + 2.0 * gap_y + buttons_wrapped_h
        };
        // Reserve 2 pt for subpixel / scroll-container rounding so the card never exceeds `max_height`.
        let body_budget = (max_height - chrome_h - 2.0).max(0.0);
        let scroll_whole_card = body_budget < 24.0;

        CardLayout {
            compact,
            pad_h,
            pad_v,
            gap_y,
            inner_w,
            inner_max_h,
            inline_actions,
            buttons_row_w,
            body_budget,
            scroll_whole_card,
        }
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
        let pres = fx::presence(ui.ctx(), Id::unique("naron-permission-card"), open, Motion::Float);
        if !pres.mounted {
            if !open {
                self.last = None;
                self.last_height = 0.0;
            }
            return None;
        }
        if max_height < MIN_VISIBLE_HEIGHT {
            self.last_height = 0.0;
            return None;
        }
        let active = perm.or(self.last.as_ref())?.clone();

        let is_question = active.is_question() && !active.questions.is_empty();
        let mut action = None;
        let fx_clock = Fx::of(ui.ctx());
        let fx_tokens = fx::Tokens::resolve(theme, pal, None);
        let env = fx::Env { t: &fx_tokens, frost, busy: false, launching: false, fx: fx_clock };

        let start = ui.cursor().min;
        let width = ui.available_width().max(120.0);
        let head_text = if is_question { "QUESTION" } else { "APPROVAL REQUIRED" };
        let head_g = TextStyle::web(Family::Display, Weight::W700, TEXT_XS)
            .tracking(0.06)
            .galley(ui, head_text, pal.warning);
        let buttons = self.build_buttons(&active, is_question, open);
        let plan = Self::plan_layout(ui, width, max_height, head_g.size(), &buttons, pal);

        let slot = ui.painter().add(Shape::Noop);
        let opacity = pres.opacity;
        let pre_painted = self.last_height > 0.5;
        if pre_painted {
            let bg_rect = egui::Rect::from_min_size(start, vec2(width, self.last_height.min(max_height)));
            let mut bg_painter = ui.painter().clone();
            if opacity < 0.999 {
                bg_painter.set_opacity(opacity);
            }
            fx::floating(&bg_painter, bg_rect, Floating::PermissionCard, &env);
        }

        let card_max_rect = egui::Rect::from_min_size(start, vec2(width, max_height));
        let inner_clip = card_max_rect.shrink(1.5);
        let inner = ui.scope_builder(egui::UiBuilder::new().max_rect(card_max_rect), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(inner_clip));
            if opacity < 0.999 {
                ui.multiply_opacity(opacity);
            }
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(plan.pad_h, plan.pad_v))
                .show(ui, |ui| {
                    ui.set_width(plan.inner_w);
                    ui.spacing_mut().item_spacing = vec2(8.0, plan.gap_y);

                    if plan.scroll_whole_card {
                        egui::ScrollArea::vertical()
                            .id_salt(("perm-card-scroll", &active.rpc_id))
                            .min_scrolled_height(0.0)
                            .max_height(plan.inner_max_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.spacing_mut().item_spacing = vec2(8.0, plan.gap_y);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    paint_header(ui, is_question, plan.compact, pal, fx_clock, head_g.clone());
                                });
                                if is_question {
                                    self.paint_questions_list(ui, &active, pal, open);
                                } else {
                                    paint_tool_content_inline(ui, &active, pal, plan.compact);
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(BUTTON_GAP, BUTTON_GAP);
                                    self.paint_buttons_into(ui, &buttons, &active, pal, &mut action);
                                });
                            });
                    } else {
                        // Header row (optionally sharing the row with actions in compact landscape).
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            paint_header(ui, is_question, plan.compact, pal, fx_clock, head_g.clone());
                            if plan.inline_actions {
                                let slack = (ui.available_width() - plan.buttons_row_w).max(0.0);
                                if slack > 0.0 {
                                    ui.add_space(slack);
                                }
                                self.paint_buttons_into(ui, &buttons, &active, pal, &mut action);
                            }
                        });

                        if is_question {
                            egui::ScrollArea::vertical()
                                .id_salt(("perm-questions", &active.rpc_id))
                                .min_scrolled_height(0.0)
                                .max_height(plan.body_budget.min(320.0))
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    self.paint_questions_list(ui, &active, pal, open);
                                });
                        } else {
                            paint_tool_body(ui, &active, pal, &plan);
                        }

                        if !plan.inline_actions {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(BUTTON_GAP, BUTTON_GAP);
                                self.paint_buttons_into(ui, &buttons, &active, pal, &mut action);
                            });
                        }
                    }
                })
                .response
                .rect
        });

        // Sync measured height for `fx::floating` behind content; discard pass so background matches on frame 0.
        let rect = inner.inner.intersect(card_max_rect);
        let measured_h = rect.height().min(max_height);
        if (measured_h - self.last_height).abs() > 0.5 {
            self.last_height = measured_h;
            ui.ctx().request_discard("Permission card height changed");
            ui.ctx().request_repaint();
        }
        if !pre_painted {
            ui.painter().set(
                slot,
                Shape::Vec(vec![
                    Shape::rect_filled(rect, CornerRadius::same(pal.corners.card as u8), pal.glass_strong),
                    Shape::rect_stroke(rect, CornerRadius::same(pal.corners.card as u8), Stroke::new(1.5, pal.warning), egui::StrokeKind::Inside),
                ]),
            );
        }
        action
    }

    fn paint_buttons_into(
        &self,
        ui: &mut Ui,
        buttons: &[ActionButton],
        active: &Permission,
        pal: &Palette,
        action: &mut Option<PermissionAction>,
    ) {
        for btn in buttons {
            let mut resp = button(ui, btn.kind, None, &btn.label, pal, btn.enabled);
            if let Some(tip) = btn.hover {
                resp = resp.on_hover_text(tip);
            }
            if resp.clicked() {
                *action = Some(match &btn.payload {
                    ButtonPayload::Option { option_id, cancelled } => PermissionAction::Option {
                        rpc_id: active.rpc_id.clone(),
                        option_id: option_id.clone(),
                        cancelled: *cancelled,
                    },
                    ButtonPayload::Answers => {
                        let answers = active
                            .questions
                            .iter()
                            .map(|q| (q.question.clone(), self.picked.get(&q.question).cloned().unwrap_or_default()))
                            .collect();
                        PermissionAction::Answers { rpc_id: active.rpc_id.clone(), answers }
                    }
                    ButtonPayload::Skip => PermissionAction::Skip { rpc_id: active.rpc_id.clone() },
                });
            }
        }
    }

    fn paint_questions_list(&mut self, ui: &mut Ui, active: &Permission, pal: &Palette, open: bool) {
        ui.spacing_mut().item_spacing.y = 12.0;
        for (qi, q) in active.questions.iter().enumerate() {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                // legend.permission-title + optional .question-header badge
                let row_w = ui.available_width().max(1.0);
                if let Some(header) = q.header.as_deref().filter(|s| !s.is_empty()) {
                    let badge_max = (row_w - 16.0).max(32.0);
                    let hg = TextStyle::web(Family::Sans, Weight::W700, 11.0)
                        .galley_ellipsized(ui, header, pal.ink, badge_max);
                    let badge_size = vec2(hg.size().x + 16.0, hg.size().y + 4.0);
                    if row_w - badge_size.x - 8.0 >= 140.0 {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                            paint_badge(ui, badge_size, hg, pal);
                            let qw = ui.available_width().max(1.0);
                            let qg = TextStyle::web(Family::Sans, Weight::W600, TEXT_MD)
                                .galley_wrapped(ui, &q.question, pal.text, qw);
                            let (qrect, _) = ui.allocate_exact_size(qg.size(), Sense::hover());
                            ui.painter().galley(qrect.min, qg, pal.text);
                        });
                    } else {
                        paint_badge(ui, badge_size, hg, pal);
                        let qg = TextStyle::web(Family::Sans, Weight::W600, TEXT_MD)
                            .galley_wrapped(ui, &q.question, pal.text, row_w);
                        let (qrect, _) = ui.allocate_exact_size(qg.size(), Sense::hover());
                        ui.painter().galley(qrect.min, qg, pal.text);
                    }
                } else {
                    let qg = TextStyle::web(Family::Sans, Weight::W600, TEXT_MD)
                        .galley_wrapped(ui, &q.question, pal.text, row_w);
                    let (qrect, _) = ui.allocate_exact_size(qg.size(), Sense::hover());
                    ui.painter().galley(qrect.min, qg, pal.text);
                }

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
                                        let opt_w = ui.available_width().max(1.0);
                                        ui.set_min_height(28.0);
                                        ui.set_width(opt_w);
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        let lg = TextStyle::web(Family::Sans, Weight::W600, TEXT_SM)
                                            .galley_wrapped(ui, &opt.label, pal.text, opt_w);
                                        let (lr, _) = ui.allocate_exact_size(lg.size(), Sense::hover());
                                        ui.painter().galley(lr.min, lg, pal.text);
                                        if let Some(desc) = opt.description.as_deref().filter(|s| !s.is_empty()) {
                                            let dg = TextStyle::web(Family::Sans, Weight::W400, TEXT_XS)
                                                .galley_wrapped(ui, desc, pal.text_muted, opt_w);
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
                                    Shape::rect_filled(rect, CornerRadius::same(pal.corners.control as u8), bg),
                                    Shape::rect_stroke(
                                        rect,
                                        CornerRadius::same(pal.corners.control as u8),
                                        Stroke::new(1.0, border),
                                        egui::StrokeKind::Inside,
                                    ),
                                ];
                                if selected {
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
    }
}

fn paint_header(
    ui: &mut Ui,
    is_question: bool,
    compact: bool,
    pal: &Palette,
    fx_clock: Fx,
    head_g: std::sync::Arc<egui::Galley>,
) {
    let icon_box = if compact { 22.0 } else { 32.0 };
    let icon_size = if compact { 13.0 } else { 18.0 };
    let (icon_rect, _) = ui.allocate_exact_size(vec2(icon_box, icon_box), Sense::hover());
    fx::glow_warn(ui.painter(), icon_rect, pal.corners.control, pal.warning, fx_clock);
    ui.painter().rect_filled(icon_rect, pal.corners.control, pal.warning_tint);
    style::paint_icon(
        ui.painter(),
        if is_question { Icon::Spark } else { Icon::Shield },
        icon_rect.center(),
        icon_size,
        pal.warning,
    );
    let (trect, _) = ui.allocate_exact_size(head_g.size(), Sense::hover());
    ui.painter().galley(trect.min, head_g, pal.warning);
}

fn paint_badge(ui: &mut Ui, size: egui::Vec2, hg: std::sync::Arc<egui::Galley>, pal: &Palette) {
    let (hrect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(hrect, hrect.height() / 2.0, pal.soft());
    ui.painter().galley(hrect.center() - hg.size() / 2.0, hg, pal.ink);
}

fn tool_title(active: &Permission) -> &str {
    if active.tool_call.title.trim().is_empty() {
        "Run tool action"
    } else {
        active.tool_call.title.as_str()
    }
}

fn tool_formatted_input(active: &Permission) -> Option<String> {
    active
        .tool_call
        .raw_input
        .as_ref()
        .map(display_value)
        .filter(|s| !s.is_empty())
}

fn paint_title_text(ui: &mut Ui, title: &str, pal: &Palette) {
    let w = ui.available_width().max(1.0);
    let tg = TextStyle::web(Family::Sans, Weight::W600, TEXT_MD)
        .galley_wrapped(ui, title, pal.text, w);
    let (trect, _) = ui.allocate_exact_size(tg.size(), Sense::hover());
    ui.painter().galley(trect.min, tg, pal.text);
}

fn paint_input_box(
    ui: &mut Ui,
    formatted: &str,
    pal: &Palette,
    pad_v: i8,
    scroll: Option<(&Value, f32)>,
) {
    egui::Frame::new()
        .fill(pal.code_bg)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(pal.corners.control as u8))
        .inner_margin(egui::Margin::symmetric(12, pad_v))
        .show(ui, |ui| {
            let inner_w = ui.available_width().max(1.0);
            ui.set_width(inner_w);
            let draw_pre = |ui: &mut Ui| {
                let style = TextStyle::web(Family::Mono, Weight::W400, TEXT_XS).line_height(1.5);
                let job = crate::diff_text::job(style, formatted, pal.text_secondary, pal, inner_w);
                let pre_g = ui.fonts_mut(|f| f.layout_job(job));
                let (pr, _) = ui.allocate_exact_size(pre_g.size(), Sense::hover());
                ui.painter().galley(pr.min, pre_g, pal.text_secondary);
            };
            if let Some((rpc_id, max_h)) = scroll {
                egui::ScrollArea::vertical()
                    .id_salt(("perm-input", rpc_id))
                    .min_scrolled_height(0.0)
                    .max_height(max_h.max(0.0))
                    .auto_shrink([false, true])
                    .show(ui, draw_pre);
            } else {
                draw_pre(ui);
            }
        });
}

fn paint_tool_content_inline(ui: &mut Ui, active: &Permission, pal: &Palette, compact: bool) {
    paint_title_text(ui, tool_title(active), pal);
    if let Some(formatted) = tool_formatted_input(active) {
        paint_input_box(ui, &formatted, pal, if compact { 6 } else { 8 }, None);
    }
}

fn paint_tool_body(ui: &mut Ui, active: &Permission, pal: &Palette, plan: &CardLayout) {
    let title = tool_title(active);
    let formatted_input = tool_formatted_input(active);

    // When vertical space is ample and there is formatted input, give title and input their own
    // scroll areas so the title stays readable while scrolling a long command/payload.
    if let Some(ref formatted) = formatted_input
        && plan.body_budget >= SPLIT_BODY_MIN
    {
        let input_pad_v: i8 = if plan.compact { 6 } else { 8 };
        let min_input_box = 2.0 * input_pad_v as f32 + 24.0;
        let title_cap = (plan.body_budget - plan.gap_y - min_input_box).max(24.0);
        let title_max_h = (plan.body_budget * 0.35).clamp(24.0, 96.0).min(title_cap);

        let title_top = ui.cursor().top();
        egui::ScrollArea::vertical()
            .id_salt(("perm-title", &active.rpc_id))
            .min_scrolled_height(0.0)
            .max_height(title_max_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(1.0));
                paint_title_text(ui, title, pal);
            });
        let title_used = (ui.cursor().top() - title_top).max(0.0);
        let input_max_h = (plan.body_budget - title_used - 2.0 * input_pad_v as f32).max(16.0);
        paint_input_box(ui, formatted, pal, input_pad_v, Some((&active.rpc_id, input_max_h)));
        return;
    }

    // Compact or title-only mode: a single scroll area strictly capped at `body_budget`.
    egui::ScrollArea::vertical()
        .id_salt(("perm-body", &active.rpc_id))
        .min_scrolled_height(0.0)
        .max_height(plan.body_budget)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(ui.available_width().max(1.0));
            ui.spacing_mut().item_spacing.y = if plan.compact { 6.0 } else { 8.0 };
            paint_title_text(ui, title, pal);
            if let Some(formatted) = formatted_input {
                paint_input_box(ui, &formatted, pal, if plan.compact { 6 } else { 8 }, None);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use naron_proto::types::{Question, QuestionOption};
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
