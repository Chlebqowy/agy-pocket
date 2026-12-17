use egui::{Id, Rect, RichText, Sense, Ui, vec2};

use crate::analytics::{GroupRow, Group, Period, Provider, Range, Screen, Totals};
use crate::platform;
use naron_proto::Backend;

mod budgets;
use budgets::{BudgetRow, render_budgets};
use crate::fx::{self, Floating, Fx, Motion};
use crate::style::{ButtonKind, Icon, Palette, button, card, field_box, paint_icon};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use crate::NaronApp;

const RANGES: [(Range, &str); 4] = [
    (Range::All, "All"),
    (Range::Week, "7 days"),
    (Range::Month, "30 days"),
    (Range::Custom, "Custom"),
];

const SCREENS: [(Screen, &str); 7] = [
    (Screen::Summary, "Summary"),
    (Screen::Models, "Models"),
    (Screen::Projects, "Projects"),
    (Screen::Sessions, "Sessions"),
    (Screen::Categories, "Categories"),
    (Screen::Subagents, "Subagents"),
    (Screen::OverTime, "Over time"),
];

impl NaronApp {
    pub(crate) fn analytics_modal(
        &mut self,
        ctx: &egui::Context,
        screen: Rect,
        safe: Rect,
        pal: &Palette,
    ) -> bool {
        let open = self.analytics.open;
        let scrim = fx::presence(ctx, Id::unique("analytics-scrim-presence"), open, Motion::Scrim);
        let pres = fx::presence(ctx, Id::unique("analytics-popover-presence"), open, Motion::Float);
        if !pres.mounted && !scrim.mounted {
            return false;
        }
        let fx_tokens = fx::Tokens::resolve(self.settings.theme, pal, None);
        let env = fx::Env {
            t: &fx_tokens,
            frost: self.backdrop.frost(),
            busy: self.analytics.loading,
            launching: false,
            fx: Fx::of(ctx),
        };
        let top = safe.top() + (safe.height() * 0.06).clamp(8.0, 36.0);
        let half_w = (screen.width() * 0.5 - 12.0).min(300.0);
        let modal_rect = Rect::from_min_max(
            egui::pos2(screen.center().x - half_w, top),
            egui::pos2(
                screen.center().x + half_w,
                (safe.bottom() - 12.0).min(top + 680.0),
            ),
        );
        if scrim.mounted {
            let dim = egui::Area::new(Id::unique("analytics-dim"))
                .order(egui::Order::Middle)
                .fade_in(false)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
                    ui.painter().rect_filled(rect, 0.0, pal.scrim.gamma_multiply(scrim.opacity));
                    response
                });
            if open && dim.inner.clicked() {
                self.analytics.open = false;
                ctx.request_repaint();
                return true;
            }
        }
        if !pres.mounted {
            return true;
        }

        let direct_calls = self.direct_chat.telemetry_calls();
        let used = |backend| self.conn.limits_for(backend).map_or((None, None), |l| (l.tokens5h, l.tokens7d));
        let (agy, claude) = (used(Backend::Agy), used(Backend::Claude));
        let budget_rows = BudgetRow::all(self.settings.agents.budgets(), [agy.0, agy.1, claude.0, claude.1]);
        let analysis = self.analytics.analysis(&direct_calls);
        let fields_live = open && !pres.exiting && pres.opacity > 0.95;

        let mut close = false;
        let mut want_refresh = false;
        let mut provider = self.analytics.filters.provider;
        let mut range = self.analytics.filters.range;
        let mut project = self.analytics.filters.project.clone();
        let mut from = self.analytics.filters.from.clone();
        let mut through = self.analytics.filters.through.clone();
        let mut view = self.analytics.screen;
        let mut group = self.analytics.group;
        let mut split = self.analytics.split;
        let mut period = self.analytics.period;
        let mut copy_csv = false;
        let loading = self.analytics.loading;
        let files = self.analytics.files;
        let bad_lines = self.analytics.bad_lines;
        let bad_files = self.analytics.bad_files;
        let error = self.analytics.error.clone();
        let total_records = self.analytics.calls.len() + direct_calls.len();

        egui::Area::new(Id::unique("analytics-modal"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .fixed_pos(modal_rect.min)
            .constrain(false)
            .show(ctx, |ui| {
                ctx.set_transform_layer(ui.layer_id(), pres.transform(modal_rect));
                ui.set_opacity(pres.opacity);
                if pres.exiting {
                    ui.disable();
                }
                ui.set_clip_rect(modal_rect.expand(60.0));
                fx::floating(ui.painter(), modal_rect, Floating::WorkspacePopover, &env);
                let inner = modal_rect.shrink(14.0);
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);

                    // Header row
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(RichText::new("Usage analytics").size(16.0).strong().color(pal.text));
                            let sub = if loading {
                                "Scanning transcripts…".to_owned()
                            } else {
                                format!("{total_records} records · {files} files")
                            };
                            ui.label(RichText::new(sub).size(11.5).color(pal.text_muted));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (cr, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                            paint_icon(ui.painter(), Icon::Close, cr.center(), 15.0, pal.text_secondary);
                            close = resp.on_hover_text("Close").clicked();
                            if button(
                                ui,
                                ButtonKind::Secondary,
                                Some(Icon::Refresh),
                                if loading { "…" } else { "Refresh" },
                                pal,
                                !loading,
                            )
                            .clicked()
                            {
                                want_refresh = true;
                            }
                        });
                    });

                    // Screen tabs stay pinned under the header; filters & content scroll together
                    // so landscape screens still have plenty of room for the breakdown. A short
                    // window scrolls the tabs too.
                    let short = crate::layout::is_short(ui.ctx());
                    if !short {
                        pills(ui, pal, SCREENS, &mut view);
                    }

                    let scroll_h = (inner.bottom() - ui.cursor().top()).max(110.0);
                    egui::ScrollArea::vertical()
                        .id_salt("analytics-scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if short {
                                pills(ui, pal, SCREENS, &mut view);
                            }
                            // Provider filter pills
                            pills(ui, pal, Provider::FILTERS.map(|p| (p, p.map_or("All", Provider::short_label))), &mut provider);

                            // Date range pills (UTC)
                            pills(ui, pal, RANGES, &mut range);

                            if range == Range::Custom {
                                ui.horizontal(|ui| {
                                    let w = ((ui.available_width() - 8.0) * 0.5).max(80.0);
                                    compact_input(ui, pal, fields_live, "usage-from", &mut from, "From YYYY-MM-DD", w);
                                    compact_input(ui, pal, fields_live, "usage-through", &mut through, "Through YYYY-MM-DD", w);
                                });
                            }

                            // Project filter
                            compact_input(
                                ui,
                                pal,
                                fields_live,
                                "usage-project",
                                &mut project,
                                "Filter project…",
                                ui.available_width(),
                            );

                            if let Some(err) = &error {
                                card(ui, pal, Some(pal.warning), |ui| {
                                    ui.label(RichText::new(err).size(12.0).color(pal.warning));
                                });
                            }

                            match &analysis {
                                Err(msg) => {
                                    card(ui, pal, Some(pal.warning), |ui| {
                                        ui.label(RichText::new(*msg).size(12.5).color(pal.warning));
                                    });
                                }
                                Ok(data) if data.total.calls == 0 => {
                                    card(ui, pal, None, |ui| {
                                        ui.label(
                                            RichText::new(if loading {
                                                "Loading transcript usage…"
                                            } else {
                                                "No matching usage records in this range."
                                            })
                                            .size(12.5)
                                            .color(pal.text_muted),
                                        );
                                    });
                                }
                                Ok(data) => match view {
                                    Screen::Summary => render_summary(ui, pal, data, &budget_rows, bad_lines, bad_files),
                                    Screen::Models => render_rows(ui, pal, &data.models),
                                    Screen::Projects => render_rows(ui, pal, &data.projects),
                                    Screen::Sessions => render_rows(ui, pal, &data.sessions),
                                    Screen::Categories => {
                                        section_label(ui, pal, "Group by");
                                        pills(ui, pal, Group::LIST.map(|g| (g, g.label())), &mut group);
                                        section_label(ui, pal, "Then by");
                                        let then = std::iter::once((None, "None")).chain(Group::LIST.into_iter().filter(|g| *g != group).map(|g| (Some(g), g.label())));
                                        pills(ui, pal, then, &mut split);
                                        render_breakdown(ui, pal, &data.breakdown, "No usage matches these filters.");
                                    }
                                    Screen::Subagents => {
                                        if matches!(&data.breakdown, Ok(rows) if !rows.is_empty())
                                            && button(ui, ButtonKind::Secondary, None, "Copy subagent CSV", pal, true).clicked()
                                        {
                                            copy_csv = true;
                                        }
                                        render_breakdown(ui, pal, &data.breakdown, "No subagent usage matches these filters.");
                                    }
                                    Screen::OverTime => {
                                        pills(ui, pal, Period::OPTIONS, &mut period);
                                        ui.label(RichText::new("Time buckets are in UTC; weeks start on Monday.").size(11.0).color(pal.text_muted));
                                        render_breakdown(ui, pal, &data.breakdown, "No usage matches these filters.");
                                    }
                                },
                            }
                        });
                });
            });

        self.analytics.filters.provider = provider;
        self.analytics.filters.range = range;
        self.analytics.filters.project = project;
        self.analytics.filters.from = from;
        self.analytics.filters.through = through;
        self.analytics.screen = view;
        self.analytics.group = group;
        self.analytics.split = split.filter(|s| *s != group);
        self.analytics.period = period;
        if copy_csv {
            match self.analytics.subagent_csv(&direct_calls) {
                Some(csv) => {
                    platform::copy_to_clipboard(ctx, &csv);
                    self.toast("Copied subagent CSV");
                }
                None => self.toast("No subagent rows to copy"),
            }
        }
        if close {
            self.analytics.open = false;
        }
        if want_refresh {
            self.refresh_usage(ctx);
        }
        true
    }
}

/// A wrapped row of segmented buttons: the selected one is primary.
fn pills<T: Copy + PartialEq>(ui: &mut Ui, pal: &Palette, options: impl IntoIterator<Item = (T, &'static str)>, value: &mut T) {
    ui.horizontal_wrapped(|ui| {
        for (option, label) in options {
            let kind = if *value == option { ButtonKind::Primary } else { ButtonKind::Secondary };
            if button(ui, kind, None, label, pal, true).clicked() {
                *value = option;
            }
        }
    });
}

fn section_label(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.label(RichText::new(text).size(11.0).strong().color(pal.text_muted));
}

/// Rows of Categories, Subagents or Over time, or the plain reason they are unavailable.
fn render_breakdown(ui: &mut Ui, pal: &Palette, rows: &Result<Vec<GroupRow>, &'static str>, empty: &str) {
    match rows {
        Err(reason) => card(ui, pal, Some(pal.warning), |ui| {
            ui.label(RichText::new("Unavailable").size(12.5).strong().color(pal.warning));
            ui.label(RichText::new(*reason).size(12.0).color(pal.text_secondary));
        }),
        Ok(rows) if rows.is_empty() => {
            ui.label(RichText::new(empty).size(12.0).color(pal.text_muted));
        }
        Ok(rows) => render_rows(ui, pal, rows),
    }
}

fn compact_input(
    ui: &mut Ui,
    pal: &Palette,
    live: bool,
    id: &str,
    value: &mut String,
    hint: &str,
    width: f32,
) {
    ui.allocate_ui_with_layout(
        vec2(width, 34.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            field_box(ui, !value.is_empty(), pal, |ui| {
                if live {
                    let opts = TextFieldOptions {
                        hint,
                        kind: FieldKind::Text,
                        multiline: false,
                        text_colour: pal.text,
                        hint_colour: pal.text_muted,
                        accent: pal.accent,
                        ..Default::default()
                    };
                    text_field(ui, id, value, &opts);
                } else {
                    let text = if value.is_empty() { hint } else { value.as_str() };
                    let color = if value.is_empty() { pal.text_muted } else { pal.text };
                    ui.label(RichText::new(text).size(12.5).color(color));
                }
            });
        },
    );
}

fn render_summary(
    ui: &mut Ui,
    pal: &Palette,
    data: &crate::analytics::Analysis,
    budget_rows: &[BudgetRow],
    bad_lines: usize,
    bad_files: usize,
) {
    let t = &data.total;
    card(ui, pal, Some(pal.accent), |ui| {
        ui.columns(2, |cols| {
            cols[0].label(RichText::new("TOTAL TOKENS").size(10.5).strong().color(pal.text_muted));
            cols[0].label(RichText::new(fmt_count(t.total_tokens())).size(20.0).strong().color(pal.text));
            cols[1].label(RichText::new("EST. API COST").size(10.5).strong().color(pal.text_muted));
            cols[1].label(RichText::new(t.money()).size(18.0).strong().color(pal.ink));
        });
        ui.add_space(4.0);
        let cache = t
            .cache_hit()
            .map(|r| format!("{:.1}% cache hit", r * 100.0))
            .unwrap_or_else(|| "No prompt tokens".into());
        ui.label(
            RichText::new(format!("{} calls · {cache}", t.calls))
                .size(12.0)
                .color(pal.text_secondary),
        );
    });

    render_budgets(ui, pal, budget_rows);

    ui.add_space(4.0);
    card(ui, pal, None, |ui| {
        ui.label(RichText::new("Token & cost breakdown").size(12.0).strong().color(pal.text_secondary));
        ui.add_space(4.0);
        let total_tok = t.total_tokens().max(1) as f32;
        let parts = [
            ("Fresh input", t.tokens[0], t.cost[0], pal.agent[0]),
            ("Cache write", t.tokens[1], t.cost[1], pal.warning),
            ("Cache read", t.tokens[2], t.cost[2], pal.success),
            ("Output", t.tokens[3], t.cost[3], pal.accent),
        ];
        for (name, count, cost, color) in parts {
            let frac = (count as f32 / total_tok).clamp(0.0, 1.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).size(12.0).color(pal.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let right = if t.unpriced_calls == t.calls && t.calls > 0 {
                        fmt_count(count)
                    } else {
                        format!("{} · ${cost:.4}", fmt_count(count))
                    };
                    ui.label(RichText::new(right).monospace().size(11.5).color(pal.text_secondary));
                });
            });
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
            ui.painter().rect_filled(bar, 3.0, pal.border);
            if frac > 0.0 {
                let fill = Rect::from_min_size(bar.min, vec2((bar.width() * frac).max(3.0), bar.height()));
                ui.painter().rect_filled(fill, 3.0, color);
            }
            ui.add_space(3.0);
        }
        if t.thinking > 0 || t.web_searches > 0 {
            let mut extras = Vec::new();
            if t.thinking > 0 {
                extras.push(format!("Thinking: {}", fmt_count(t.thinking)));
            }
            if t.web_searches > 0 {
                extras.push(format!("Web searches: {}", t.web_searches));
            }
            ui.label(RichText::new(extras.join(" · ")).size(11.5).color(pal.text_muted));
        }
    });

    if !data.unpriced.is_empty() {
        ui.add_space(4.0);
        let list: Vec<&str> = data.unpriced.iter().map(String::as_str).collect();
        ui.label(
            RichText::new(format!("Unpriced models (tokens counted, cost omitted): {}", list.join(", ")))
                .size(11.0)
                .color(pal.text_muted),
        );
    }
    if bad_lines > 0 || bad_files > 0 {
        ui.label(
            RichText::new(format!("Skipped {bad_lines} malformed lines and {bad_files} unreadable files."))
                .size(11.0)
                .color(pal.text_muted),
        );
    }
}

fn render_rows(ui: &mut Ui, pal: &Palette, rows: &[GroupRow]) {
    if rows.is_empty() {
        ui.label(RichText::new("No rows in this view.").size(12.0).color(pal.text_muted));
        return;
    }
    let top_tokens = rows.iter().map(|r| r.total.total_tokens()).max().unwrap_or(1).max(1) as f32;
    const SHOWN: usize = 120;
    for row in rows.iter().take(SHOWN) {
        let t: &Totals = &row.total;
        card(ui, pal, None, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&row.label).size(12.5).strong().color(pal.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(t.money()).monospace().size(11.5).color(pal.ink));
                });
            });
            if !row.detail.is_empty() {
                ui.label(RichText::new(&row.detail).size(11.0).color(pal.text_muted));
            }
            let cache = t
                .cache_hit()
                .map(|r| format!(" · {:.0}% cache", r * 100.0))
                .unwrap_or_default();
            ui.label(
                RichText::new(format!("{} tokens · {} calls{cache}", fmt_count(t.total_tokens()), t.calls))
                    .monospace()
                    .size(11.5)
                    .color(pal.text_secondary),
            );
            let frac = (t.total_tokens() as f32 / top_tokens).clamp(0.0, 1.0);
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
            ui.painter().rect_filled(bar, 2.0, pal.border);
            if frac > 0.0 {
                let fill = Rect::from_min_size(bar.min, vec2((bar.width() * frac).max(3.0), bar.height()));
                ui.painter().rect_filled(fill, 2.0, pal.accent);
            }
        });
        ui.add_space(4.0);
    }
    if rows.len() > SHOWN {
        ui.label(RichText::new(format!("Showing the first {SHOWN} of {} rows. Narrow the date range to see the rest.", rows.len())).size(11.0).color(pal.text_muted));
    }
}

fn fmt_count(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.2}B", n as f64 / 1e9)
    } else if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}
