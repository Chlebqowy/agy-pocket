//! Apps: the phone's launchable apps, searched and started from Naron. With Naron as the home app
//! (Settings > Look), the Home button opens it (`HomeActivity.kt`).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use egui::{CornerRadius, Rect, Sense, TextureHandle, pos2, vec2};

use crate::changes_ui::{empty, section};
use crate::fonts::{Family, TextStyle, Weight};
use crate::style::{self, Icon, Palette, field_box};
use crate::text_field::{FieldKind, TextFieldOptions, hidden_text_field, text_field};
use crate::{NaronApp, platform, settings};

const MAX_RECENT: usize = 5;
const ROW_H: f32 = 44.0;
const ICON: f32 = 28.0;

#[derive(Clone)]
pub struct AppEntry {
    pub label: String,
    /// The launcher activity, flattened (`package/class`).
    pub component: String,
    pub icon: Option<TextureHandle>,
}

#[derive(Default)]
pub(crate) struct AppsPanel {
    pub open: bool,
    query: String,
    focus: bool,
    list: Vec<AppEntry>,
    loading: bool,
    /// Whether Naron is the home app, and when that was asked.
    home: Option<(bool, Instant)>,
}

/// Lists from the loading thread, until the UI takes them.
static LOADED: Mutex<Option<Vec<AppEntry>>> = Mutex::new(None);

/// Labels and icons take up to a second on a full phone, so they are read on a thread: first the
/// names, then the icons not in `known`.
fn load(ctx: &egui::Context, known: HashMap<String, TextureHandle>) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let publish = |list: &[AppEntry]| {
            if let Ok(mut loaded) = LOADED.lock() {
                *loaded = Some(list.to_vec());
            }
            ctx.request_repaint();
        };
        let mut list: Vec<AppEntry> = parse_list(&platform::list_apps().unwrap_or_default())
            .into_iter()
            .map(|(label, component)| AppEntry { icon: known.get(&component).cloned(), label, component })
            .collect();
        publish(&list);
        let px = (ICON * ctx.pixels_per_point()).round().clamp(24.0, 192.0) as usize;
        let mut changed = false;
        for app in list.iter_mut().filter(|app| app.icon.is_none()) {
            let Some(rgba) = platform::app_icon(&app.component, px).filter(|rgba| rgba.len() == px * px * 4) else { continue };
            let image = egui::ColorImage::from_rgba_premultiplied([px, px], &rgba);
            app.icon = Some(ctx.load_texture(app.component.as_str(), image, egui::TextureOptions::LINEAR));
            changed = true;
        }
        if changed {
            publish(&list);
        }
    });
}

/// `[[label, component], …]` from `Apps.kt`, sorted by label.
fn parse_list(json: &str) -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = serde_json::from_str(json).unwrap_or_default();
    list.sort_by_cached_key(|(label, component)| (label.to_lowercase(), component.clone()));
    list
}

/// How well `label` answers `query` (lower case): a start, a word's start, then anywhere.
fn rank(label: &str, query: &str) -> Option<u8> {
    let label = label.to_lowercase();
    if label.starts_with(query) {
        Some(0)
    } else if label.split(|c: char| !c.is_alphanumeric()).any(|word| word.starts_with(query)) {
        Some(1)
    } else {
        label.contains(query).then_some(2)
    }
}

/// The apps `query` finds, best first.
fn search<'a>(list: &'a [AppEntry], query: &str) -> Vec<&'a AppEntry> {
    let query = query.trim().to_lowercase();
    let mut hits: Vec<(u8, &AppEntry)> = list.iter().filter_map(|app| Some((rank(&app.label, &query)?, app))).collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().map(|(_, app)| app).collect()
}

impl AppsPanel {
    /// demo: a few apps without icons.
    pub(crate) fn demo() -> Self {
        let list = ["Calculator", "Calendar", "Camera", "Clock", "Contacts", "Files", "Firefox", "Maps", "Messages", "Music", "Phone", "Settings", "Termux"]
            .map(|label| AppEntry { label: label.into(), component: label.to_lowercase(), icon: None });
        Self { open: true, list: list.into(), ..Default::default() }
    }
}

impl NaronApp {
    /// `/apps [search]`, the drawer's Apps button and, as the home app, the Home button.
    pub(crate) fn open_apps(&mut self, ctx: &egui::Context, query: &str) {
        if !platform::can_launch_apps() {
            self.toast("Apps can be launched on Android only");
            return;
        }
        self.dismiss_drawer();
        self.composer.close_popups();
        self.changes.open = false;
        self.analytics.open = false;
        self.workspace.close();
        if self.sheet.is_some() {
            self.close_sheet(ctx);
        }
        platform::hide_keyboard();
        self.apps.open = true;
        query.trim().clone_into(&mut self.apps.query);
        // The on-screen keyboard would cover half the list.
        self.apps.focus = platform::hardware_keyboard();
        self.apps.loading = true;
        let known = self.apps.list.iter().filter_map(|app| Some((app.component.clone(), app.icon.clone()?))).collect();
        load(ctx, known);
    }

    /// Whether Naron is the home app; asked again every two seconds, since Android's own settings change it.
    pub(crate) fn is_home_app(&mut self) -> bool {
        match self.apps.home {
            Some((home, at)) if at.elapsed() < Duration::from_secs(2) => home,
            _ => {
                let home = platform::is_home_app();
                self.apps.home = Some((home, Instant::now()));
                home
            }
        }
    }

    /// Opens Apps when the Home button asked for it, whatever else is on screen.
    pub(crate) fn poll_home_button(&mut self, ctx: &egui::Context) {
        if platform::take_open_apps() {
            self.open_apps(ctx, "");
        }
    }

    pub(crate) fn apps_modal(&mut self, ctx: &egui::Context, screen: Rect, safe: Rect, pal: &Palette) -> bool {
        if let Some(list) = LOADED.lock().ok().and_then(|mut loaded| loaded.take()) {
            self.apps.list = list;
            self.apps.loading = false;
        }
        let mut open = self.apps.open;
        let mut query = std::mem::take(&mut self.apps.query);
        let mut focus = self.apps.focus;
        let mut launch: Option<String> = None;
        let mounted = self.popover(ctx, [screen, safe], pal, "apps", "Apps", &mut open, |ui, live| {
            let width = ui.available_width();
            let submitted = ui
                .allocate_ui_with_layout(vec2(width, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    field_box(ui, !query.is_empty(), pal, |ui| {
                        let opts = TextFieldOptions {
                            hint: "Search apps",
                            kind: FieldKind::Url,
                            request_focus: live && std::mem::take(&mut focus),
                            font_size: 14.0,
                            text_colour: pal.text,
                            hint_colour: pal.text_muted,
                            accent: pal.agent[1],
                            ..Default::default()
                        };
                        if live {
                            text_field(ui, "apps-search", &mut query, &opts).submitted
                        } else {
                            hidden_text_field(ui, "apps-search", &query, &opts, true);
                            false
                        }
                    })
                })
                .inner;
            let searching = !query.trim().is_empty();
            let shown = search(&self.apps.list, &query);
            if submitted && searching {
                launch = shown.first().map(|app| app.component.clone());
            }
            egui::ScrollArea::vertical()
                .id_salt("apps-list")
                .max_height(ui.available_height().max(100.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mut rows = |ui: &mut egui::Ui, title: &str, apps: &[&AppEntry]| {
                        section(ui, title, pal);
                        ui.push_id(title, |ui| {
                            for app in apps {
                                if app_row(ui, pal, app) {
                                    launch = Some(app.component.clone());
                                }
                            }
                        });
                    };
                    if !searching {
                        let recent: Vec<&AppEntry> = self
                            .settings
                            .recent_apps
                            .iter()
                            .filter_map(|component| self.apps.list.iter().find(|app| app.component == *component))
                            .collect();
                        if !recent.is_empty() {
                            rows(ui, "Recent", &recent);
                        }
                    }
                    if shown.is_empty() {
                        ui.add_space(4.0);
                        empty(ui, if self.apps.loading { "Reading the installed apps…" } else { "No apps found" }, pal);
                    } else {
                        rows(ui, if searching { "Results" } else { "All apps" }, &shown);
                    }
                });
        });
        self.apps.open = open;
        self.apps.query = query;
        self.apps.focus = focus;
        if let Some(component) = launch {
            platform::hide_keyboard();
            if platform::launch_app(&component) {
                self.apps.open = false;
                settings::push_recent(&mut self.settings.recent_apps, &component, MAX_RECENT);
                self.mark_dirty();
            } else {
                self.toast("Could not open this app");
            }
        }
        mounted
    }
}

/// One app, in the style of a Files row. Returns whether it was tapped.
fn app_row(ui: &mut egui::Ui, pal: &Palette, app: &AppEntry) -> bool {
    ui.push_id(&app.component, |ui| {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &app.label));
        if ui.is_rect_visible(rect) {
            if resp.hovered() || resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(rect, CornerRadius::same(pal.corners.control as u8), pal.surface_hover);
            }
            let icon = Rect::from_center_size(pos2(rect.left() + 8.0 + ICON / 2.0, rect.center().y), vec2(ICON, ICON));
            match &app.icon {
                Some(texture) => {
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(texture.id(), icon, uv, egui::Color32::WHITE);
                }
                None => style::paint_icon(ui.painter(), Icon::Phone, icon.center(), 16.0, pal.agent[0]),
            }
            let left = icon.right() + 12.0;
            let width = (rect.right() - 8.0 - left).max(24.0);
            let mut job = TextStyle::web(Family::Sans, Weight::W400, 14.0).job(&app.label, pal.text, width);
            job.wrap = egui::text::TextWrapping::truncate_at_width(width);
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            ui.painter().galley(pos2(left, rect.center().y - galley.size().y / 2.0), galley, pal.text);
        }
        resp.clicked()
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sorted_and_bad_json_is_empty() {
        let list = parse_list(r#"[["maps","b/B"],["Camera","a/A"]]"#);
        assert_eq!(list[0].0, "Camera");
        assert!(parse_list("").is_empty() && parse_list("{}").is_empty());
    }

    #[test]
    fn search_prefers_starts_over_word_starts_over_the_rest() {
        let list: Vec<AppEntry> = ["Bitmaps", "Google Maps", "Maps", "Phone"]
            .map(|label| AppEntry { label: label.into(), component: label.into(), icon: None })
            .into();
        let found: Vec<&str> = search(&list, " MAPS ").iter().map(|app| app.label.as_str()).collect();
        assert_eq!(found, ["Maps", "Google Maps", "Bitmaps"]);
        assert_eq!(search(&list, "").len(), 4);
        assert!(search(&list, "zzz").is_empty());
    }
}
