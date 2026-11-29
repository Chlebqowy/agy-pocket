//! Files tab for browsing bridge directories and linking files in chat.

use super::{CreateKind, EditorMode, leaf_name};
use crate::{OrbitApp, ViewTab};
use crate::connection::Status;
use crate::fonts::{Family, TextStyle, Weight};
use crate::fx::{self, Floating, Fx};
use crate::style::{self, ButtonKind, Icon, Palette, button, field_box, pill};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use crate::theme::{self, RADIUS_SM, Tone};
use egui::{CornerRadius, RichText, Sense, Shape, Stroke, pos2, vec2};
use orbit_proto::request;

impl OrbitApp {
    pub(crate) fn browse_editor_dir(&mut self, target: Option<&str>) {
        if self.conn.status() != Status::Connected {
            return;
        }
        if self.conn.is_demo() {
            return; // demo
        }
        let base = self.current_cwd();
        self.editor.confirm_trash = None;
        self.editor.loading_dir = true;
        self.editor.dir_error.clear();
        self.editor.browse_req = self.conn.send(request::list_dirs(target, (!base.is_empty()).then_some(base.as_str()), true));
        if self.editor.browse_req.is_none() {
            self.editor.loading_dir = false;
            self.editor.dir_error = "Could not reach the bridge".into();
        }
    }

    pub(crate) fn file_manager_view(&mut self, ui: &mut egui::Ui, pal: &Palette, show_native_fields: bool) {
        let connected = self.conn.status() == Status::Connected;
        if connected && !self.editor.initialized_browser {
            self.editor.initialized_browser = true;
            let cwd = self.current_cwd();
            self.browse_editor_dir((!cwd.is_empty()).then_some(cwd.as_str()));
        }

        let mut go_dir: Option<String> = None;
        let mut open_file: Option<String> = None;
        let mut link_file: Option<String> = None;
        let mut trash_file: Option<String> = None;
        let mut create_req: Option<(CreateKind, String)> = None;

        // .editor-home-card: centered up to 640px, glass-strong + border-strong + decor blobs
        let avail_w = ui.available_width();
        let card_w = avail_w.clamp(160.0, 640.0);
        let side_pad = ((avail_w - card_w) * 0.5).clamp(0.0, f32::from(i8::MAX)) as i8;
        let fx_clock = Fx::of(ui.ctx());
        let fx_tokens = fx::Tokens::resolve(self.settings.theme, pal, None);
        let env = fx::Env { t: &fx_tokens, frost: self.backdrop.frost(), busy: false, launching: false, fx: fx_clock };
          // TODO make frost more interesting, bring parity to frost as it's different for the term, editor and file manager, make sure to keep the constrast good
        let h_id = egui::Id::unique("orbit-file-manager-h");
        let prev_h = ui.ctx().data(|d| d.get_temp::<f32>(h_id)).unwrap_or(0.0);

        egui::Frame::new()
            .inner_margin(egui::Margin { left: side_pad, right: side_pad, top: 8, bottom: 8 })
            .show(ui, |ui| {
                ui.set_width(card_w);
                let start = ui.cursor().min;
                let slot = ui.painter().add(Shape::Noop);
                if prev_h > 0.5 {
                    fx::floating(ui.painter(), egui::Rect::from_min_size(start, vec2(card_w, prev_h)), Floating::EditorHomeCard, &env);
                }

                let inner = egui::Frame::new().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
                    ui.set_width((card_w - 32.0).max(120.0));
                    ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
                    // Path bar + Go
                    ui.horizontal(|ui| {
                        let avail = (ui.available_width() - 56.0).max(80.0);
                        if show_native_fields {
                            let opts = TextFieldOptions {
                                hint: "~/projects",
                                kind: FieldKind::Url,
                                accent: pal.agent[1],
                                font_size: 13.0,
                                ..Default::default()
                            };
                            let out = ui
                                .allocate_ui_with_layout(vec2(avail, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    field_box(ui, false, pal, |ui| text_field(ui, "files-path", &mut self.editor.path_input, &opts))
                                })
                                .inner;
                            if out.submitted {
                                go_dir = Some(self.editor.path_input.trim().to_owned());
                            }
                        } else {
                            let _ = ui.allocate_exact_size(vec2(avail, 34.0), Sense::hover());
                        }
                        if button(ui, ButtonKind::Secondary, None, "Go", pal, !self.editor.loading_dir).clicked() {
                            go_dir = Some(self.editor.path_input.trim().to_owned());
                        }
                    });

                    // Quick chips: ~ Home, .. Up, + File, + Folder
                    ui.horizontal_wrapped(|ui| {
                        if pill(ui, "~ Home", None, false, pal).clicked() {
                            go_dir = Some(self.editor.home.clone().unwrap_or_else(|| "~".into()));
                        }
                        if let Some(parent) = self.editor.parent.clone()
                            && pill(ui, ".. Up", None, false, pal).clicked()
                        {
                            go_dir = Some(parent);
                        }
                        if pill(ui, "File", Some(Icon::Plus), self.editor.creating == Some(CreateKind::File), pal).clicked() {
                            self.editor.creating = if self.editor.creating == Some(CreateKind::File) { None } else { Some(CreateKind::File) };
                            self.editor.new_name.clear();
                        }
                        if pill(ui, "Folder", Some(Icon::Plus), self.editor.creating == Some(CreateKind::Dir), pal).clicked() {
                            self.editor.creating = if self.editor.creating == Some(CreateKind::Dir) { None } else { Some(CreateKind::Dir) };
                            self.editor.new_name.clear();
                        }
                    }); // TODO make more like SHELL_KEYS, EDITOR_KEYS etc, also move them there

                    // Recent files
                    let recent = self.settings.recent_files.clone();
                    if !recent.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            let rg = TextStyle::web(Family::Sans, Weight::W600, 12.0).galley(ui, "Recent:", pal.text_muted);
                            let (rr, _) = ui.allocate_exact_size(vec2(rg.size().x, 28.0), Sense::hover());
                            ui.painter().galley(pos2(rr.left(), rr.center().y - rg.size().y / 2.0), rg, pal.text_muted);
                            for p in recent.iter().take(3) {
                                if pill(ui, leaf_name(p), Some(Icon::File), false, pal).on_hover_text(p).clicked() {
                                    open_file = Some(p.clone());
                                }
                            }
                        });
                    } // TODO put in the same line as horizontal_wrapped, remove title

                    // Inline new file / folder creator
                    if let Some(kind) = self.editor.creating {
                        ui.horizontal(|ui| {
                            let avail = (ui.available_width() - 134.0).max(80.0);
                            let hint = if kind == CreateKind::File { "New file name" } else { "New folder name" };
                            let mut submit = false;
                            if show_native_fields {
                                let opts = TextFieldOptions {
                                    hint,
                                    kind: FieldKind::Url,
                                    accent: pal.agent[1],
                                    font_size: 13.0,
                                    ..Default::default()
                                };
                                let out = ui
                                    .allocate_ui_with_layout(vec2(avail, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                        field_box(ui, false, pal, |ui| text_field(ui, "files-new-item", &mut self.editor.new_name, &opts))
                                    })
                                    .inner;
                                submit = out.submitted;
                            } else {
                                let _ = ui.allocate_exact_size(vec2(avail, 34.0), Sense::hover());
                            }
                            let can_create = !self.editor.new_name.trim().is_empty();
                            if (button(ui, ButtonKind::Primary, None, "Create", pal, can_create).clicked() || submit) && can_create {
                                create_req = Some((kind, self.editor.new_name.trim().to_owned()));
                            }
                            if button(ui, ButtonKind::Ghost, None, "Cancel", pal, true).clicked() {
                                self.editor.creating = None;
                            }
                        });
                    }

                    if !self.editor.dir_error.is_empty() {
                        ui.label(RichText::new(&self.editor.dir_error).size(12.0).color(pal.danger));
                    }

                    // Scrollable folders & files list inside a single clean `.dir-list` container
                    let list_h = (ui.available_height() - 24.0).max(44.0);
                    egui::Frame::new()
                        .fill(pal.surface)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(RADIUS_SM as u8))
                        .inner_margin(egui::Margin::same(4))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("file-manager-entries")
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    if self.editor.loading_dir {
                                        let g = TextStyle::web(Family::Sans, Weight::W400, 12.0).galley(ui, "Loading…", pal.text_muted);
                                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
                                        ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, pal.text_muted);
                                        return;
                                    }
                                    if self.editor.dirs.is_empty() && self.editor.files.is_empty() {
                                        let g = TextStyle::web(Family::Sans, Weight::W400, 12.0).galley(ui, "Empty folder.", pal.text_muted);
                                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
                                        ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, pal.text_muted);
                                        return;
                                    }
                                    for d in &self.editor.dirs {
                                        let resp = entry_row(ui, pal, &d.path, &d.name, true);
                                        if resp.clicked() {
                                            go_dir = Some(d.path.clone());
                                        }
                                    }
                                    for f in &self.editor.files {
                                        ui.push_id(&f.path, |ui| {
                                            ui.horizontal(|ui| {
                                                let link_width = 56.0;
                                                let trash_width = 68.0;
                                                let entry_width = ui.available_width() - link_width - trash_width - 2.0 * ui.spacing().item_spacing.x;
                                                ui.allocate_ui(vec2(entry_width, 44.0), |ui| {
                                                    ui.set_width(entry_width);
                                                    if entry_row(ui, pal, &f.path, &f.name, false).clicked() {
                                                        open_file = Some(f.path.clone());
                                                    }
                                                });
                                                let label = format!("Link {} to chat", f.name);
                                                let response = ui.add_sized([link_width, 44.0], egui::Button::new(
                                                    RichText::new("Link").color(pal.text),
                                                ).fill(pal.surface_raised));
                                                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                                                if response.on_hover_text(label).clicked() {
                                                    link_file = Some(f.path.clone());
                                                }
                                                let confirming = self.editor.confirm_trash.as_deref() == Some(&f.path);
                                                let pending = self.editor.trash_req.is_some();
                                                let trash_label = if confirming { "Confirm" } else { "Trash" };
                                                let label = format!("{trash_label} {}", f.name);
                                                let response = ui.add_enabled(!pending, egui::Button::new(
                                                    RichText::new(trash_label).color(pal.danger),
                                                ).min_size(vec2(trash_width, 44.0)));
                                                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !pending, &label));
                                                if response.on_hover_text("Move to .orbit-trash").clicked() {
                                                    if confirming {
                                                        trash_file = Some(f.path.clone());
                                                    } else {
                                                        self.editor.confirm_trash = Some(f.path.clone());
                                                    }
                                                } // TODO make them pills
                                            });
                                        });
                                    }
                                });
                        });
                });

                let rect = inner.response.rect;
                if (rect.height() - prev_h).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(h_id, rect.height()));
                    ui.ctx().request_repaint();
                }
                if prev_h <= 0.5 {
                    ui.painter().set(
                        slot,
                        Shape::Vec(vec![
                            Shape::rect_filled(rect, CornerRadius::same(14), pal.glass_strong),
                            Shape::rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, pal.border_strong), egui::StrokeKind::Inside),
                        ]),
                    );
                }
            });

        if let Some(path) = trash_file {
            self.editor.confirm_trash = None;
            if self.editor.open_path.as_deref() == Some(&path) {
                self.toast("Close the file in Editor before moving it to Trash");
                return;
            }
            self.editor.trash_req = self.conn.send(request::file_trash(&path)).map(|id| (id, path));
            if self.editor.trash_req.is_none() {
                self.toast("Could not reach the bridge");
            }
        } else if let Some(path) = link_file {
            self.editor.confirm_trash = None;
            let reference = format!("File: {}", serde_json::Value::String(path));
            let mut draft = self.composer.draft.clone();
            if !draft.lines().any(|line| line == reference) {
                if !draft.is_empty() && !draft.ends_with('\n') {
                    draft.push('\n');
                }
                draft.push_str(&reference);
                draft.push('\n');
            }
            self.composer.set_draft(&draft);
            self.active_tab = ViewTab::Chat;
        } else if let Some(p) = open_file {
            self.editor.confirm_trash = None;
            self.open_editor_tab(&p, EditorMode::Visual);
        } else if let Some((kind, name)) = create_req {
            let dir = if self.editor.cwd.is_empty() { self.editor.path_input.clone() } else { self.editor.cwd.clone() };
            let base = self.current_cwd();
            let k = if kind == CreateKind::File { "file" } else { "dir" };
            self.editor.create_req = self.conn.send(request::fs_create(&dir, &name, k, (!base.is_empty()).then_some(base.as_str())));
        } else if let Some(dir) = go_dir {
            self.browse_editor_dir(if dir.is_empty() { None } else { Some(dir.as_str()) });
        }
    }
}

fn entry_row(
    ui: &mut egui::Ui,
    pal: &Palette,
    id: &str,
    name: &str,
    is_dir: bool,
) -> egui::Response {
    ui.push_id(id, |ui| {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 44.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        if resp.hovered() || resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, CornerRadius::same(RADIUS_SM as u8), pal.surface_hover);
        }
        // Left icon
        let icon_c = pos2(rect.left() + 17.0, rect.center().y);
        let (icon, tint) = if is_dir { (Icon::Folder, pal.agent[0]) } else { (Icon::File, pal.tone(Tone::Edit)) };
        style::paint_icon(ui.painter(), icon, icon_c, 14.0, tint);

        // Show a chevron for folders.
        let mut right_edge = rect.right() - 10.0;
        if is_dir {
            style::paint_icon(ui.painter(), Icon::ChevronRight, pos2(right_edge - 6.0, rect.center().y), 12.0, pal.text_muted);
            right_edge -= 18.0;
        }

        // Entry name (`.dir-item` = pal.text for dirs, `.dir-item-file` = pal.text_secondary for files)
        let fg = if is_dir { pal.text } else { pal.text_secondary };
        let text_left = rect.left() + 32.0;
        let text_max = (right_edge - text_left).max(24.0);
        let st = TextStyle::web(Family::Mono, Weight::W400, 13.0);
        let mut job = st.job(name, fg, text_max);
        job.wrap = egui::text::TextWrapping::truncate_at_width(text_max);
        let ng = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter().galley(pos2(text_left, rect.center().y - ng.size().y / 2.0), ng, fg);
        resp
    })
    .inner
}
