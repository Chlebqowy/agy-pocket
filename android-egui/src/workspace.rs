//! Working-directory picker modal (`WorkspaceBar` + `PathBrowser`, PLAN A8).
//! Uses `fs:list_dirs`, `fs:create`, and `session:set_cwd` over the bridge.

use crate::connection::Status;
use crate::fx::{self, Floating, Fx, Motion};
use crate::style::{self, ButtonKind, Icon, Palette, button, card, field_box, pill};
use crate::text_field::{FieldKind, TextFieldOptions, hidden_text_field, text_field};
use crate::OrbitApp;
use egui::{Id, Rect, RichText, pos2, vec2};
use orbit_proto::{ClientEvent, ServerEvent, request};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub path: String,
}

#[derive(Default)]
pub struct WorkspacePicker {
    pub open: bool,
    pub input: String,
    pub cwd: String,
    pub parent: Option<String>,
    pub home: Option<String>,
    pub dirs: Vec<DirEntry>,
    pub loading: bool,
    pub error: String,
    pub creating_dir: bool,
    pub new_dir_name: String,
    browse_req: Option<u64>,
    create_req: Option<u64>,
}

impl WorkspacePicker {
    pub fn open_at(&mut self, start_path: &str) {
        self.open = true;
        self.input = start_path.to_owned();
        self.error.clear();
        self.creating_dir = false;
        self.new_dir_name.clear();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.creating_dir = false;
        self.new_dir_name.clear();
    }

    pub fn ingest(&mut self, events: &[ClientEvent]) -> Option<String> {
        let mut created_path = None;
        for ev in events {
            match ev {
                ClientEvent::Event { event, req_id } => {
                    if self.browse_req.is_some() && *req_id == self.browse_req {
                        self.browse_req = None;
                        self.loading = false;
                        match event {
                            ServerEvent::Other { value, .. } => {
                                let cwd = value.get("cwd").or_else(|| value.get("path")).and_then(Value::as_str).unwrap_or("").to_owned();
                                if !cwd.is_empty() {
                                    self.cwd = cwd.clone();
                                    self.input = cwd;
                                }
                                self.parent = value.get("parent").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
                                self.home = value.get("home").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
                                self.dirs = value
                                    .get("dirs")
                                    .and_then(Value::as_array)
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|item| {
                                                let path = item.get("path").and_then(Value::as_str)?.to_owned();
                                                let name = item.get("name").and_then(Value::as_str).unwrap_or(&path).to_owned();
                                                Some(DirEntry { name, path })
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                self.error = value.get("error").and_then(Value::as_str).unwrap_or("").to_owned();
                            }
                            ServerEvent::Error { message } => {
                                self.error = if message.is_empty() { "Could not list folders".into() } else { message.clone() };
                            }
                            _ => {}
                        }
                    }
                    if self.create_req.is_some() && *req_id == self.create_req {
                        self.create_req = None;
                        match event {
                            ServerEvent::Other { value, .. } => {
                                self.creating_dir = false;
                                self.new_dir_name.clear();
                                self.error.clear();
                                if let Some(p) = value.get("path").and_then(Value::as_str) {
                                    created_path = Some(p.to_owned());
                                }
                            }
                            ServerEvent::Error { message } => {
                                self.error = if message.is_empty() { "Could not create folder".into() } else { message.clone() };
                            }
                            _ => {}
                        }
                    }
                }
                ClientEvent::SendFailed { req_id } => {
                    if self.browse_req == Some(*req_id) {
                        self.browse_req = None;
                        self.loading = false;
                        self.error = "Could not reach bridge".into();
                    }
                    if self.create_req == Some(*req_id) {
                        self.create_req = None;
                        self.error = "Could not create folder".into();
                    }
                }
                _ => {}
            }
        }
        created_path
    }
}

fn leaf_of(p: &str) -> &str {
    p.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(p)
}

impl OrbitApp {
    pub(crate) fn open_workspace_picker(&mut self) {
        self.dismiss_drawer();
        self.composer.close_popups();
        let start = self.current_cwd();
        self.workspace.open_at(&start);
        self.browse_workspace(if start.is_empty() { None } else { Some(start.as_str()) });
    }

    pub(crate) fn browse_workspace(&mut self, target: Option<&str>) {
        if self.conn.status() != Status::Connected {
            return;
        }
        let base = self.current_cwd();
        self.workspace.loading = true;
        self.workspace.error.clear();
        self.workspace.browse_req = self.conn.send(request::list_dirs(target, (!base.is_empty()).then_some(base.as_str()), false));
    }

    pub(crate) fn record_recent_cwd(&mut self, path: &str) {
        let clean = path.trim();
        if clean.is_empty() {
            return;
        }
        self.settings.recent_cwds.retain(|p| p != clean);
        self.settings.recent_cwds.insert(0, clean.to_owned());
        self.settings.recent_cwds.truncate(8);
        self.mark_dirty();
    }

    pub(crate) fn change_directory(&mut self, path: &str) {
        let clean = path.trim();
        if clean.is_empty() {
            return;
        }
        self.conn.send(request::set_cwd(self.active_session.as_deref(), clean, false, self.settings.agent));
        self.record_recent_cwd(clean);
        self.workspace.close();
    }

    pub(crate) fn workspace_modal(&mut self, ctx: &egui::Context, screen: Rect, safe: Rect, pal: &Palette) -> bool {
        let open = self.workspace.open;
        let scrim = fx::presence(ctx, Id::unique("workspace-scrim-presence"), open, Motion::Scrim);
        let pres = fx::presence(ctx, Id::unique("workspace-popover-presence"), open, Motion::Float);
        if !pres.mounted && !scrim.mounted {
            return false;
        }
        let fx_clock = Fx::of(ctx);
        let fx_tokens = fx::Tokens::resolve(self.settings.theme, pal, None);
        let env = fx::Env {
            t: &fx_tokens,
            frost: self.backdrop.frost(),
            busy: self.chat.is_streaming(),
            launching: false,
            fx: fx_clock,
        };

        let top = safe.top() + (safe.height() * 0.10).clamp(8.0, 48.0);
        let modal_rect = Rect::from_min_max(
            pos2((screen.center().x - 240.0).max(screen.left() + 12.0), top),
            pos2((screen.center().x + 240.0).min(screen.right() - 12.0), (safe.bottom() - 12.0).min(top + 540.0)),
        );
        if scrim.mounted {
            let dim = egui::Area::new(Id::unique("workspace-dim"))
                .order(egui::Order::Middle)
                .fade_in(false)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                    ui.painter().rect_filled(r, 0.0, pal.scrim.gamma_multiply(scrim.opacity));
                    resp
                });
            if open && dim.inner.clicked() {
                self.workspace.close();
                ctx.request_repaint();
                return true;
            }
        }
        if !pres.mounted {
            return true;
        }

        let connected = self.conn.status() == Status::Connected;
        let mut go_to: Option<String> = None;
        let mut pick: Option<String> = None;
        let mut create_name: Option<String> = None;
        let mut close = false;
        let area_id = Id::unique("workspace-modal");

        egui::Area::new(area_id)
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
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 22.0), egui::Sense::hover());
                        style::paint_icon(ui.painter(), Icon::Folder, r.center(), 15.0, pal.agent[0]);
                        ui.label(RichText::new("Workspace folder").size(16.0).strong().color(pal.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), egui::Sense::click());
                            style::paint_icon(ui.painter(), Icon::Close, r.center(), 15.0, pal.text_secondary);
                            close = resp.on_hover_text("Close").clicked();
                        });
                    });

                    // Path input + Go
                    ui.horizontal(|ui| {
                        let avail = (ui.available_width() - 62.0).max(80.0);
                        let opts = TextFieldOptions {
                            hint: "~/projects",
                            kind: FieldKind::Url,
                            accent: pal.agent[1],
                            font_size: 13.5,
                            text_colour: pal.text,
                            hint_colour: pal.text_muted,
                            ..Default::default()
                        };
                        // The box is the same whether the field is live or (while the sheet moves) painted.
                        let live = !pres.animating;
                        let input = &mut self.workspace.input;
                        let submitted = ui
                            .allocate_ui_with_layout(vec2(avail, 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                field_box(ui, false, pal, |ui| {
                                    if live {
                                        text_field(ui, "workspace-path", input, &opts).submitted
                                    } else {
                                        hidden_text_field(ui, "workspace-path", input, &opts, true);
                                        false
                                    }
                                })
                            })
                            .inner;
                        if submitted && !self.workspace.input.trim().is_empty() {
                            pick = Some(self.workspace.input.trim().to_owned());
                        }
                        if button(ui, ButtonKind::Secondary, None, "Go", pal, connected && !self.workspace.loading).clicked() {
                            go_to = Some(self.workspace.input.trim().to_owned());
                        }
                    });

                // Shortcuts: ~ Home, .. Up, recent workspaces, + Folder
                let recent = self.settings.recent_cwds.clone();
                ui.horizontal_wrapped(|ui| {
                    if pill(ui, "~ Home", None, false, pal).clicked() && connected {
                        go_to = Some(self.workspace.home.clone().unwrap_or_else(|| "~".into()));
                    }
                    if let Some(parent) = self.workspace.parent.clone()
                        && pill(ui, ".. Up", None, false, pal).clicked()
                    {
                        go_to = Some(parent);
                    }
                    for p in recent.iter().take(3) {
                        if pill(ui, leaf_of(p), None, false, pal).on_hover_text(p).clicked() {
                            go_to = Some(p.clone());
                        }
                    }
                    if connected && !self.workspace.creating_dir && pill(ui, "Folder", Some(Icon::Plus), false, pal).clicked() {
                        self.workspace.creating_dir = true;
                        self.workspace.new_dir_name.clear();
                    }
                });

                // Inline new folder form
                if self.workspace.creating_dir {
                    ui.horizontal(|ui| {
                        let avail = (ui.available_width() - 140.0).max(80.0);
                        let opts = TextFieldOptions { hint: "New folder name", kind: FieldKind::Url, accent: pal.agent[1], font_size: 13.0, ..Default::default() };
                        let out = ui
                            .allocate_ui_with_layout(vec2(avail, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                field_box(ui, false, pal, |ui| text_field(ui, "workspace-new-dir", &mut self.workspace.new_dir_name, &opts))
                            })
                            .inner;
                        let can_create = !self.workspace.new_dir_name.trim().is_empty();
                        if (button(ui, ButtonKind::Primary, None, "Create", pal, can_create).clicked() || out.submitted) && can_create {
                            create_name = Some(self.workspace.new_dir_name.trim().to_owned());
                        }
                        if button(ui, ButtonKind::Ghost, None, "Cancel", pal, true).clicked() {
                            self.workspace.creating_dir = false;
                        }
                    });
                }

                if !self.workspace.error.is_empty() {
                    ui.label(RichText::new(&self.workspace.error).size(12.0).color(style::DANGER));
                }

                // Subfolder list
                card(ui, pal, None, |ui| {
                    let list_h = (ui.available_height() - 52.0).clamp(100.0, 260.0);
                    egui::ScrollArea::vertical().id_salt("workspace-dirs").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
                        if self.workspace.loading && self.workspace.dirs.is_empty() {
                            ui.label(RichText::new("Loading…").size(12.5).color(style::TEXT_MUTED));
                        } else if self.workspace.dirs.is_empty() {
                            ui.label(RichText::new("No subfolders here.").size(12.5).color(style::TEXT_MUTED));
                        } else {
                            for d in self.workspace.dirs.iter().take(80) {
                                let resp = ui
                                    .push_id(&d.path, |ui| {
                                        egui::Frame::new()
                                            .fill(style::SURFACE)
                                            .stroke(egui::Stroke::new(1.0, style::BORDER))
                                            .corner_radius(8)
                                            .inner_margin(egui::Margin::symmetric(10, 7))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 16.0), egui::Sense::hover());
                                                    style::paint_icon(ui.painter(), Icon::Folder, r.center(), 12.0, pal.agent[0]);
                                                    ui.add(egui::Label::new(RichText::new(&d.name).size(13.0)).truncate());
                                                });
                                            })
                                            .response
                                            .interact(egui::Sense::click())
                                    })
                                    .inner;
                                if resp.clicked() {
                                    go_to = Some(d.path.clone());
                                }
                            }
                        }
                    });
                });

                // Actions
                ui.horizontal(|ui| {
                    let can_use = !self.workspace.input.trim().is_empty();
                    if button(ui, ButtonKind::Primary, None, "Use folder", pal, can_use).clicked() {
                        pick = Some(self.workspace.input.trim().to_owned());
                    }
                    if button(ui, ButtonKind::Ghost, None, "Cancel", pal, true).clicked() {
                        close = true;
                    }
                });
            });
        });
        if close {
            self.workspace.close();
        } else if let Some(path) = pick {
            self.change_directory(&path);
        } else if let Some(name) = create_name {
            let dir = if self.workspace.cwd.is_empty() { self.workspace.input.clone() } else { self.workspace.cwd.clone() };
            let base = self.current_cwd();
            self.workspace.create_req = self.conn.send(request::fs_create(&dir, &name, "dir", (!base.is_empty()).then_some(base.as_str())));
        } else if let Some(dir) = go_to {
            self.browse_workspace(if dir.is_empty() { None } else { Some(dir.as_str()) });
        }
        true
    }
}
