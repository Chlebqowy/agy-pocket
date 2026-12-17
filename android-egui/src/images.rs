//! Images in the chat and the Markdown preview: `![alt](path)` with a path on the bridge's machine.
//! The views call [`show`]; what is on screen is fetched (`image:read`), decoded on its own thread
//! and kept as a texture until it falls out of the memory budget. Images on the web are never
//! fetched by themselves (a reply could leak data through the address): they stay links.

use crate::connection::{Connection, Status};
use crate::fonts::{Family, TextStyle, Weight};
use crate::fx::{self, Fx};
use crate::icons::{Icon, paint_icon};
use crate::style::Palette;
use crate::theme::TEXT_XS;
use crate::{NaronApp, platform};
use egui::epaint::RectShape;
use egui::{Color32, ColorImage, CornerRadius, Id, Rect, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2};
use naron_proto::{ClientEvent, ConnState, ServerEvent, request};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};

/// Longest side of a texture in pixels.
const MAX_SIDE: u32 = 1600;
const MAX_SHOWN: Vec2 = Vec2::new(420.0, 320.0);
const LOADING: Vec2 = Vec2::new(200.0, 120.0);
const NOTE_H: f32 = 46.0;
/// Textures beyond this are dropped, least recently seen first, and fetched again when needed.
const TEXTURE_BUDGET: usize = 96 * 1024 * 1024;
const MAX_REQUESTS: usize = 2;

/// (base folder, path as written)
type Key = (String, String);
type Decoded = (Key, Result<ColorImage, String>);

#[derive(Default)]
enum State {
    /// Not loaded; `true` once it was on screen.
    Idle(bool),
    Requested(u64),
    #[default]
    Decoding,
    Ready(TextureHandle),
    Failed(String),
}

struct Entry {
    state: State,
    /// Kept when the texture is dropped, so the layout doesn't jump.
    size: Option<Vec2>,
    /// Absolute path and file time, once the bridge answered.
    path: Option<String>,
    mtime: f64,
    /// Asks whether the file changed, while the current texture stays up.
    check: Option<u64>,
    seen: u64,
}

struct Store {
    base: String,
    origin: u64,
    online: bool,
    entries: HashMap<Key, Entry>,
    /// The image the user tapped.
    open: Option<String>,
    tx: Sender<Decoded>,
    rx: Receiver<Decoded>,
}

impl Default for Store {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { base: String::new(), origin: 0, online: false, entries: HashMap::new(), open: None, tx, rx }
    }
}

type Shared = Arc<Mutex<Store>>;

fn store(ctx: &egui::Context) -> Shared {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Shared>(Id::unique("chat-images")).clone())
}

fn lock(shared: &Shared) -> MutexGuard<'_, Store> {
    shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The folder relative paths start from, for the views drawn next.
pub(crate) fn set_base(ctx: &egui::Context, folder: &str) {
    let shared = store(ctx);
    let mut s = lock(&shared);
    if s.base != folder {
        folder.clone_into(&mut s.base);
    }
}

/// An absolute path, as the bridge reads a prompt's attachments (`imagePrompt` in `images.mjs`).
fn is_absolute(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with(['/', '\\'])
        || path.starts_with("~/")
        || path.starts_with("file:")
        || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\'))
}

/// A user message's text without its attached images, and those images as (alt, path).
pub(crate) fn split(text: &str) -> (String, Vec<(&str, &str)>) {
    let (mut out, mut images, mut rest) = (String::new(), Vec::new(), text);
    while let Some(at) = rest.find("![") {
        let (before, tail) = rest.split_at(at);
        out.push_str(before);
        let found = tail[2..].split_once("](").filter(|(alt, _)| !alt.contains([']', '\n'])).and_then(|(alt, dest)| {
            let (path, after) = match dest.strip_prefix('<') {
                Some(d) => d.split_once(">)")?,
                None => dest.split_once(')')?,
            };
            (is_absolute(path) && !path.contains('\n')).then_some((alt, path, after))
        });
        if let Some((alt, path, after)) = found {
            images.push((alt, path));
            rest = after;
        } else {
            out.push_str("![");
            rest = &tail[2..];
        }
    }
    out.push_str(rest);
    (if images.is_empty() { out } else { out.trim().to_owned() }, images)
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn fit(size: Vec2, width: f32) -> Vec2 {
    let scale = (MAX_SHOWN.x.min(width) / size.x).min(MAX_SHOWN.y / size.y).min(1.0);
    (size * scale).max(Vec2::splat(1.0))
}

/// One image, or its loading or error state. A tap opens the file in the system's viewer.
pub(crate) fn show(ui: &mut Ui, pal: &Palette, alt: &str, src: &str) {
    let shared = store(ui.ctx());
    let mut s = lock(&shared);
    let online = s.online;
    let key = (s.base.clone(), src.to_owned());
    let entry = s.entries.entry(key).or_insert_with(|| Entry {
        state: State::Idle(false),
        size: None,
        path: None,
        mtime: 0.0,
        check: None,
        seen: 0,
    });
    let width = ui.available_width().max(48.0);
    let note = match &entry.state {
        State::Failed(message) => Some(message.as_str()),
        State::Idle(_) if !online => Some("Connect to the bridge to load this image"),
        _ => None,
    };
    let size = match entry.size {
        _ if note.is_some() => vec2(width.min(MAX_SHOWN.x), NOTE_H),
        Some(size) => fit(size, width),
        None => fit(LOADING, width),
    };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let label = if alt.is_empty() { file_name(src) } else { alt };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if !ui.is_rect_visible(rect) {
        return;
    }
    entry.seen = ui.ctx().cumulative_frame_nr();
    let radius = CornerRadius::same(pal.corners.control as u8);
    let border = Stroke::new(1.0, if resp.hovered() { pal.border_strong } else { pal.border });
    let p = ui.painter();
    if let (State::Ready(texture), None) = (&entry.state, note) {
        // The surface shows through transparent images
        p.rect_filled(rect, radius, pal.surface);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.add(Shape::Rect(RectShape::filled(rect, radius, Color32::WHITE).with_texture(texture.id(), uv)));
        p.rect_stroke(rect, radius, border, egui::StrokeKind::Inside);
    } else {
        p.rect(rect, radius, pal.surface, border, egui::StrokeKind::Inside);
        if let Some(message) = note {
            paint_icon(p, Icon::Image, pos2(rect.left() + 20.0, rect.center().y), 16.0, pal.text_muted);
            let p = p.with_clip_rect(p.clip_rect().intersect(rect.shrink2(vec2(10.0, 0.0))));
            let name = TextStyle::web(Family::Sans, Weight::W600, TEXT_XS).galley(ui, label, pal.text);
            let text = TextStyle::web(Family::Sans, Weight::W400, 11.0).galley(ui, message, pal.text_muted);
            let top = rect.center().y - (name.size().y + text.size().y + 1.0) / 2.0;
            let below = top + name.size().y + 1.0;
            p.galley(pos2(rect.left() + 38.0, top), name, pal.text);
            p.galley(pos2(rect.left() + 38.0, below), text, pal.text_muted);
        } else {
            fx::spinner(p, rect.center(), 18.0, pal.border_strong, pal.agent[0], Fx::of(ui.ctx()));
            if matches!(entry.state, State::Idle(false)) {
                entry.state = State::Idle(true);
                ui.ctx().request_repaint();
            }
        }
    }
    if resp.clicked() {
        let path = entry.path.clone().unwrap_or_else(|| src.to_owned());
        s.open = Some(path);
        ui.ctx().request_repaint();
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label);
}

/// Decodes the first frame, upright and no larger than [`MAX_SIDE`].
fn decode(bytes: &[u8]) -> Result<ColorImage, String> {
    use image::ImageDecoder as _;
    let read = || -> image::ImageResult<image::DynamicImage> {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(16_384);
        limits.max_image_height = Some(16_384);
        limits.max_alloc = Some(256 * 1024 * 1024);
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        let turn = decoder.orientation()?;
        let mut img = image::DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(turn);
        Ok(img)
    };
    let mut img = read().map_err(|e| {
        log::warn!("image: {e}");
        "This image couldn’t be decoded".to_owned()
    })?;
    if img.width().max(img.height()) > MAX_SIDE {
        img = img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
    }
    let rgba = img.into_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

impl Store {
    fn finish(&mut self, ctx: &egui::Context, key: &Key, result: Result<ColorImage, String>) {
        let Some(entry) = self.entries.get_mut(key) else { return };
        entry.state = match result {
            Ok(img) => {
                entry.size = Some(vec2(img.width() as f32, img.height() as f32));
                State::Ready(ctx.load_texture(&key.1, img, TextureOptions::LINEAR))
            }
            Err(message) => State::Failed(message),
        };
    }

    fn reply(&mut self, ctx: &egui::Context, id: u64, value: &Value) {
        let Some((key, entry)) = self.entries.iter_mut().find(|(_, e)| e.check == Some(id) || matches!(e.state, State::Requested(r) if r == id)) else {
            return;
        };
        entry.check = None;
        if value["unchanged"] == true {
            return;
        }
        entry.path = value["path"].as_str().filter(|p| !p.is_empty()).map(str::to_owned);
        entry.mtime = value["mtimeMs"].as_f64().unwrap_or_default();
        let Some(data) = value["contentBase64"].as_str().map(str::to_owned) else {
            entry.state = State::Failed(value["error"].as_str().unwrap_or("The bridge couldn’t read this image").to_owned());
            return;
        };
        if !matches!(entry.state, State::Ready(_)) {
            entry.state = State::Decoding;
        }
        let (key, tx, ctx) = (key.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send((key, decode(&naron_proto::pty::decode_base64(&data))));
            ctx.request_repaint();
        });
    }

    /// Files a finished turn may have written: try the missing ones again and look for changes.
    fn recheck(&mut self, conn: &Connection) {
        for ((base, src), entry) in &mut self.entries {
            match entry.state {
                State::Failed(_) => entry.state = State::Idle(false),
                State::Ready(_) if entry.check.is_none() => {
                    entry.check = conn.send(request::image_read(src, base, entry.mtime));
                }
                _ => {}
            }
        }
    }

    fn request_wanted(&mut self, conn: &Connection) {
        let mut busy = self.entries.values().filter(|e| matches!(e.state, State::Requested(_))).count();
        for ((base, src), entry) in self.entries.iter_mut().filter(|(_, e)| matches!(e.state, State::Idle(true))) {
            if !conn.has_feature("images") {
                entry.state = State::Failed("Update the bridge to show images".into());
            } else if busy < MAX_REQUESTS
                && let Some(id) = conn.send(request::image_read(src, base, 0.0))
            {
                entry.state = State::Requested(id);
                busy += 1;
            }
        }
    }

    fn drop_unseen(&mut self, frame: u64) {
        let bytes = |e: &Entry| if let State::Ready(t) = &e.state { t.byte_size() } else { 0 };
        let mut total: usize = self.entries.values().map(bytes).sum();
        while total > TEXTURE_BUDGET {
            let oldest = self.entries.values_mut().filter(|e| e.seen + 2 < frame && bytes(e) > 0).min_by_key(|e| e.seen);
            let Some(entry) = oldest else { break };
            total -= bytes(entry);
            entry.state = State::Idle(false);
        }
    }

    /// demo: a drawn picture for every path, except "missing" ones.
    fn fill_demo(&mut self, ctx: &egui::Context) {
        let wanted: Vec<Key> = self.entries.iter().filter(|(_, e)| matches!(e.state, State::Idle(true))).map(|(k, _)| k.clone()).collect();
        for key in wanted.iter().filter(|k| !k.1.contains("loading")) {
            let result = if key.1.contains("missing") { Err("Image not found".to_owned()) } else { Ok(demo_picture(key.1.contains("tall"))) };
            self.finish(ctx, key, result);
        }
    }
}

fn demo_picture(tall: bool) -> ColorImage {
    let [w, h] = if tall { [360, 640] } else { [960, 600] };
    let mut img = ColorImage::filled([w, h], Color32::BLACK);
    let (cx, cy, r) = (w as f32 * 0.5, h as f32 * 0.5, w.min(h) as f32 * 0.28);
    for y in 0..h {
        for x in 0..w {
            let t = y as f32 / h as f32;
            let sky = [40.0 + 190.0 * t, 60.0 + 70.0 * t, 130.0 - 20.0 * t];
            let inside = (x as f32 - cx).hypot(y as f32 - cy) < r;
            let c = if inside { [250.0, 205.0 - 60.0 * t, 120.0] } else { sky };
            img[(x, y)] = Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8);
        }
    }
    img
}

impl NaronApp {
    /// Fetches what the last frame showed, takes the answers, and opens a tapped image.
    pub(crate) fn poll_images(&mut self, events: &[ClientEvent], ctx: &egui::Context) {
        let shared = store(ctx);
        let mut s = lock(&shared);
        if s.origin != self.conn.origin {
            // Another machine: the same paths are other files
            s.origin = self.conn.origin;
            s.entries.clear();
        }
        s.online = self.conn.status() == Status::Connected;
        for event in events {
            match event {
                ClientEvent::Event { event: ServerEvent::Other { kind, value }, req_id: Some(id) } if kind == "image:content" => s.reply(ctx, *id, value),
                ClientEvent::Event { event: ServerEvent::PromptFinished { .. }, .. } => s.recheck(&self.conn),
                ClientEvent::State(ConnState::Disconnected { .. }) => {
                    for entry in s.entries.values_mut() {
                        entry.check = None;
                        if matches!(entry.state, State::Requested(_)) {
                            entry.state = State::Idle(false);
                        }
                    }
                }
                _ => {}
            }
        }
        while let Ok((key, result)) = s.rx.try_recv() {
            s.finish(ctx, &key, result);
        }
        if self.conn.is_demo() {
            s.fill_demo(ctx);
        } else if s.online && self.conn.hello.is_some() {
            s.request_wanted(&self.conn);
        }
        s.drop_unseen(ctx.cumulative_frame_nr());
        let open = s.open.take();
        drop(s);
        if let Some(path) = open {
            self.open_external_file(&path);
        }
        self.poll_attachments(events, platform::take_picked_images());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_messages_split_into_text_and_attached_images() {
        let (text, images) = split("What is this?\n\n![cat](/home/u/cat.png)\n![a b](</tmp/a b.png>)");
        assert_eq!(text, "What is this?");
        assert_eq!(images, [("cat", "/home/u/cat.png"), ("a b", "/tmp/a b.png")]);
        for plain in ["![rel](docs/x.png)", "![web](https://e.com/x.png)", "a ![ b", "![x](", " keeps  spaces "] {
            assert_eq!(split(plain), (plain.to_owned(), vec![]));
        }
        assert_eq!(split("![p](C:/pics/x.png)").1, [("p", "C:/pics/x.png")]);
    }

    #[test]
    fn large_images_are_scaled_down_and_bad_data_is_an_error() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(3200, 100, image::Rgba([10, 20, 30, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let img = decode(png.get_ref()).unwrap();
        assert_eq!(img.size, [1600, 50]);
        assert_eq!(img[(0, 0)], Color32::from_rgb(10, 20, 30));
        assert!(decode(b"not an image").is_err());
    }

    #[test]
    fn shown_size_keeps_the_shape_and_never_enlarges() {
        assert_eq!(fit(vec2(100.0, 50.0), 400.0), vec2(100.0, 50.0));
        assert_eq!(fit(vec2(1600.0, 800.0), 300.0), vec2(300.0, 150.0));
        assert_eq!(fit(vec2(500.0, 1000.0), 400.0), vec2(160.0, 320.0));
    }
}
