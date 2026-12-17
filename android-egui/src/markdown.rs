//! Markdown and fenced code for the chat transcript, matching `web/src/components/Markdown.tsx`
//! and `.md-*` rules in `web/src/styles.css`. Raw HTML and local file links are displayed as text;
//! only an explicit tap on an HTTP(S) link opens a browser. Images on the bridge's machine are shown
//! (`images.rs`); images on the web become links.

use crate::chat_select::{ChatSelection, MessageKey, SelectableOptions};
use crate::fonts::{Family, TextStyle, Weight};
use crate::style::Palette;
use crate::theme::{self, TEXT_MD, TEXT_SM, TEXT_XS, Tone};
use crate::platform;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, CornerRadius, Sense, Shape, Stroke, Ui, pos2, vec2};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;
use std::sync::OnceLock;
use syntect::{easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet, util::LinesWithEndings};

pub(crate) enum Block {
    Text { job: LayoutJob, links: Vec<Link>, top_gap: f32, quote: bool },
    Code { language: String, raw: String, job: LayoutJob },
    Image { alt: String, src: String },
    Rule,
}

pub(crate) struct Link {
    chars: Range<usize>,
    url: String,
}

struct Document<'a> {
    pal: &'a Palette,
    blocks: Vec<Block>,
    job: LayoutJob,
    links: Vec<Link>,
    link: Option<(usize, String)>,
    lists: Vec<Option<u64>>,
    quote_depth: usize,
    heading_level: Option<u8>,
    bold: usize,
    italic: usize,
    strike: usize,
}

impl<'a> Document<'a> {
    fn new(pal: &'a Palette) -> Self {
        Self {
            pal,
            blocks: Vec::new(),
            job: LayoutJob::default(),
            links: Vec::new(),
            link: None,
            lists: Vec::new(),
            quote_depth: 0,
            heading_level: None,
            bold: 0,
            italic: 0,
            strike: 0,
        }
    }

    fn flush(&mut self) {
        if !self.job.text.is_empty() {
            let top_gap = match self.heading_level {
                Some(1..=3) => 8.0,
                Some(_) => 4.0,
                None => 0.0,
            };
            self.blocks.push(Block::Text {
                job: std::mem::take(&mut self.job),
                links: std::mem::take(&mut self.links),
                top_gap,
                quote: self.quote_depth > 0,
            });
        }
    }

    /// A picture of its own, or its description where one can't go (a link, a table, inline data).
    fn image(&mut self, src: String, alt: String, in_table: bool) {
        if web_link(&src) && self.link.is_none() {
            let start = self.job.text.chars().count();
            self.link = Some((start, src));
            self.text(if alt.is_empty() { "image" } else { &alt }, false);
            if let Some((start, url)) = self.link.take() {
                self.links.push(Link { chars: start..self.job.text.chars().count(), url });
            }
        } else if src.is_empty() || src.starts_with("data:") || web_link(&src) || self.link.is_some() || in_table {
            self.text(&alt, false);
        } else {
            self.flush();
            self.blocks.push(Block::Image { alt, src });
        }
    }

    fn marker(&mut self, text: &str) {
        let style = TextStyle::web(Family::Sans, Weight::W600, TEXT_SM).line_height(1.5);
        self.job.append(text, 0.0, style.format(self.pal.agent[1]));
    }

    fn text(&mut self, text: &str, code: bool) {
        let (family, weight, css_size, lh) = if let Some(lvl) = self.heading_level {
            if lvl <= 3 {
                (Family::Display, Weight::W700, TEXT_MD, 1.35)
            } else {
                (Family::Display, Weight::W700, TEXT_SM, 1.4)
            }
        } else if code {
            (Family::Mono, Weight::W400, TEXT_SM * 0.86, 1.5)
        } else if self.bold > 0 {
            (Family::Sans, Weight::W600, TEXT_SM, 1.5)
        } else {
            (Family::Sans, Weight::W400, TEXT_SM, 1.5)
        };

        let colour = if self.link.is_some() {
            self.pal.ink
        } else if code {
            self.pal.text
        } else if self.quote_depth > 0 {
            self.pal.text_secondary
        } else if self.bold > 0 && self.heading_level.is_none() {
            self.pal.ink
        } else {
            self.pal.text
        };

        let mut fmt = TextStyle::web(family, weight, css_size).line_height(lh).format(colour);
        if code {
            fmt.background = theme::fade(self.pal.tone(Tone::Search), 0.14);
        }
        fmt.italics = self.italic > 0;
        if self.link.is_some() {
            fmt.underline = Stroke::new(1.0, colour);
        }
        if self.strike > 0 {
            fmt.strikethrough = Stroke::new(1.0, colour);
        }
        self.job.append(text, 0.0, fmt);
    }
}

pub(crate) fn parse(source: &str, highlight: bool, pal: &Palette) -> Vec<Block> {
    let mut doc = Document::new(pal);
    let mut code: Option<(String, String)> = None;
    let mut image: Option<(String, String)> = None;
    let mut in_table = false;
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    for event in Parser::new_ext(source, options) {
        if let Some((_, raw)) = &mut code {
            match event {
                Event::End(TagEnd::CodeBlock) => {
                    if let Some((language, raw)) = code.take() {
                        let job = code_job(&language, &raw, highlight, pal);
                        doc.blocks.push(Block::Code { language, raw, job });
                    }
                }
                Event::Text(text) => raw.push_str(&text),
                _ => {}
            }
            continue;
        }
        if let Some((_, alt)) = &mut image {
            match event {
                Event::End(TagEnd::Image) => {
                    if let Some((src, alt)) = image.take() {
                        doc.image(src, alt, in_table);
                    }
                }
                Event::Text(text) | Event::Code(text) => alt.push_str(&text),
                Event::SoftBreak | Event::HardBreak => alt.push(' '),
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(Tag::Image { dest_url, .. }) => image = Some((dest_url.into_string(), String::new())),
            Event::Start(Tag::Table(_)) => in_table = true,
            Event::End(TagEnd::Table) => in_table = false,
            Event::Start(Tag::Heading { level, .. }) => {
                doc.flush();
                doc.heading_level = Some(level as u8);
            }
            Event::End(TagEnd::Heading(_)) => {
                doc.flush();
                doc.heading_level = None;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                doc.flush();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or_default().to_ascii_lowercase(),
                    CodeBlockKind::Indented => String::new(),
                };
                code = Some((language, String::new()));
            }
            Event::Start(Tag::List(start)) => {
                doc.flush();
                doc.lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                doc.flush();
                doc.lists.pop();
            }
            Event::Start(Tag::Item) => {
                doc.flush();
                let mut prefix = "  ".repeat(doc.lists.len().saturating_sub(1).min(6));
                if let Some(Some(number)) = doc.lists.last_mut() {
                    prefix.push_str(&format!("{number}. "));
                    *number = number.saturating_add(1);
                } else {
                    prefix.push_str("• ");
                }
                doc.marker(&prefix);
            }
            Event::Start(Tag::BlockQuote(_)) => {
                doc.flush();
                doc.quote_depth += 1;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                doc.flush();
                doc.quote_depth -= 1;
            }
            Event::End(TagEnd::Paragraph | TagEnd::Item | TagEnd::TableHead | TagEnd::TableRow | TagEnd::HtmlBlock) => doc.flush(),
            Event::Start(Tag::TableCell) if !doc.job.text.is_empty() => doc.text("   │   ", false),
            Event::Start(Tag::Strong) => doc.bold += 1,
            Event::End(TagEnd::Strong) => doc.bold -= 1,
            Event::Start(Tag::Emphasis) => doc.italic += 1,
            Event::End(TagEnd::Emphasis) => doc.italic -= 1,
            Event::Start(Tag::Strikethrough) => doc.strike += 1,
            Event::End(TagEnd::Strikethrough) => doc.strike -= 1,
            Event::Start(Tag::Link { dest_url, .. }) if web_link(&dest_url) => {
                doc.link = Some((doc.job.text.chars().count(), dest_url.into_string()));
            }
            Event::End(TagEnd::Link) => {
                if let Some((start, url)) = doc.link.take() {
                    doc.links.push(Link { chars: start..doc.job.text.chars().count(), url });
                }
            }
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => doc.text(&text, false),
            Event::Code(text) => doc.text(&text, true),
            Event::SoftBreak => doc.text(" ", false),
            Event::HardBreak => doc.text("\n", false),
            Event::TaskListMarker(done) => doc.marker(if done { "[x] " } else { "[ ] " }),
            Event::Rule => {
                doc.flush();
                doc.blocks.push(Block::Rule);
            }
            _ => {}
        }
    }
    doc.flush();
    doc.blocks
}

fn web_link(url: &str) -> bool {
    url.split_once("://")
        .is_some_and(|(scheme, rest)| (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")) && !rest.is_empty())
}

fn code_job(language: &str, raw: &str, highlight: bool, pal: &Palette) -> LayoutJob {
    let base = TextStyle::web(Family::Mono, Weight::W400, TEXT_XS).line_height(1.6).format(pal.text);
    let plain = || LayoutJob::single_section(raw.to_owned(), base.clone());
    if !highlight || language.is_empty() || raw.len() > 64 * 1024 || raw.lines().any(|line| line.len() > 2048) {
        return plain();
    }
    static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();
    static THEMES: OnceLock<ThemeSet> = OnceLock::new();
    let syntaxes = SYNTAXES.get_or_init(SyntaxSet::load_defaults_newlines);
    let token = match language {
        "ps1" | "pwsh" => "PowerShell",
        "sh" | "bash" | "zsh" => "Shell-Unix-Generic",
        "ts" | "tsx" => "js",
        other => other,
    };
    let Some(syntax) = syntaxes.find_syntax_by_token(token) else { return plain() };
    let theme_name = if pal.light { "InspiredGitHub" } else { "base16-ocean.dark" };
    let Some(theme) = THEMES.get_or_init(ThemeSet::load_defaults).themes.get(theme_name) else { return plain() };
    let mut highlighter = HighlightLines::new(syntax, theme);
    let mut job = LayoutJob::default();
    for line in LinesWithEndings::from(raw) {
        let Ok(parts) = highlighter.highlight_line(line, syntaxes) else { return plain() };
        for (style, text) in parts {
            let c = style.foreground;
            job.append(text, 0.0, TextFormat { color: Color32::from_rgb(c.r, c.g, c.b), ..base.clone() });
        }
    }
    job
}

// FONT PARITY: this text is redrawn by the native overlay on selection. A new text style or
// `TextFormat` field used here must also be carried by `native_text_overlay.rs`.
pub(crate) fn show(ui: &mut Ui, pal: &Palette, blocks: &[Block], msg: MessageKey, sel: &mut ChatSelection) {
    ui.spacing_mut().item_spacing.y = 8.0;
    for (index, block) in blocks.iter().enumerate() {
        ui.push_id(index, |ui| match block {
            Block::Text { job, links, top_gap, quote } => {
                if *top_gap > 0.0 && index > 0 {
                    ui.add_space(*top_gap);
                }
                let mut draw_text = |ui: &mut Ui| {
                    if links.is_empty() {
                        let (_, _, response) = sel.show_job(
                            ui,
                            pal,
                            msg,
                            ("md-text", index),
                            job.clone(),
                            pal.text,
                            SelectableOptions::default(),
                        );
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &job.text));
                    } else {
                        let mut wrapped = job.clone();
                        wrapped.wrap.max_width = ui.available_width().max(24.0);
                        let galley = ui.fonts_mut(|f| f.layout_job(wrapped));
                        let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
                        let pos = rect.min;
                        let pointer = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
                        let link = match pointer {
                            Some(pointer) if rect.contains(pointer) => {
                                let idx = galley.cursor_from_pos(pointer - pos).index.0;
                                links.iter().find(|link| link.chars.contains(&idx))
                            }
                            _ => None,
                        };
                        let response = sel.show_galley_at(
                            ui,
                            pal,
                            msg,
                            ui.make_persistent_id(("md-text", index)),
                            rect,
                            pos,
                            galley,
                            pal.text,
                            SelectableOptions { on_accent_bg: false, suppress_tap_select: link.is_some() },
                        );
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &job.text));
                        let link = link.or_else(|| (links.len() == 1 && response.has_focus()).then(|| &links[0]));
                        if let Some(link) = link {
                            if response.clicked() && !sel.has_selection() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(&link.url));
                            }
                            response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&link.url);
                        }
                    }
                };
                if *quote {
                    let slot = ui.painter().add(Shape::Noop);
                    let inner = egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 0, top: 2, bottom: 2 }).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        draw_text(ui);
                    });
                    let r = inner.response.rect;
                    let bar = egui::Rect::from_min_max(r.min, pos2(r.left() + 2.0, r.bottom()));
                    ui.painter().set(slot, Shape::rect_filled(bar, CornerRadius::same(1), pal.border_strong));
                } else {
                    draw_text(ui);
                }
            }
            Block::Code { language, raw, job } => {
                show_code_block(ui, pal, language, raw, job, msg, index, sel);
            }
            Block::Image { alt, src } => crate::images::show(ui, pal, alt, src),
            Block::Rule => {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
                let y = rect.center().y;
                ui.painter().hline(rect.x_range(), y, Stroke::new(1.0, pal.border));
            }
        });
    }
}

/// `.md-code-block`: `--code-bg`, 1px `--border`, radius 14, `--shadow-card`, header with 3 window
/// dots + lowercase `--tone-edit` language + right-aligned Copy button, 12px mono body.
#[allow(clippy::too_many_arguments)]
fn show_code_block(
    ui: &mut Ui,
    pal: &Palette,
    language: &str,
    raw: &str,
    job: &LayoutJob,
    msg: MessageKey,
    index: usize,
    sel: &mut ChatSelection,
) {
    let slot = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(egui::Margin::same(1)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

        // .md-code-header: padding 4px 8px 4px 58px, --surface bg, bottom --border
        let header_h = 30.0;
        let (hrect, _) = ui.allocate_exact_size(vec2(ui.available_width(), header_h), Sense::hover());
        let p = ui.painter();
        p.rect_filled(hrect, CornerRadius { nw: (pal.corners.card - 1.0) as u8, ne: (pal.corners.card - 1.0) as u8, sw: 0, se: 0 }, pal.surface);
        p.hline(hrect.x_range(), hrect.bottom() - 0.5, Stroke::new(1.0, pal.border));

        // Window dots: #ef6b5f, #f0b54a, #5ad08a (8px circles, 13px step, left 12px)
        let dot_y = hrect.center().y;
        let dot_colors = [Color32::from_rgb(0xef, 0x6b, 0x5f), Color32::from_rgb(0xf0, 0xb5, 0x4a), Color32::from_rgb(0x5a, 0xd0, 0x8a)];
        for (i, c) in dot_colors.into_iter().enumerate() {
            p.circle_filled(pos2(hrect.left() + 16.0 + i as f32 * 13.0, dot_y), 4.0, c);
        }

        // .md-code-lang: mono 11px 700, --tone-edit, lowercase, starting at left + 58px
        let lang = if language.is_empty() { "text" } else { language };
        let lang_g = TextStyle::web(Family::Mono, Weight::W700, 11.0).galley(ui, lang, pal.tone(Tone::Edit));
        p.galley(pos2(hrect.left() + 58.0, dot_y - lang_g.size().y / 2.0), lang_g, pal.tone(Tone::Edit));

        // Copy button on the right
        let copy_id = ui.make_persistent_id("copied");
        let now = ui.input(|i| i.time);
        let copied = ui.ctx().data(|d| d.get_temp::<f64>(copy_id)).is_some_and(|until| now < until);
        let copy_label = if copied { "Copied" } else { "Copy" };
        let copy_col = if copied { pal.success } else { pal.text_secondary };
        let copy_g = TextStyle::web(Family::Sans, Weight::W600, 11.0).galley(ui, copy_label, copy_col);
        let btn_w = copy_g.size().x + 16.0;
        let btn_h = 22.0;
        let btn_rect = egui::Rect::from_min_size(pos2(hrect.right() - 8.0 - btn_w, dot_y - btn_h / 2.0), vec2(btn_w, btn_h));
        let copy_resp = ui.interact(btn_rect, copy_id.with("btn"), Sense::click());
        let bg = if copy_resp.hovered() || copy_resp.is_pointer_button_down_on() { pal.surface_hover } else { pal.surface_raised };
        p.rect(btn_rect, 6.0, bg, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        p.galley(btn_rect.center() - copy_g.size() / 2.0, copy_g, copy_col);
        if copy_resp.clicked() {
            platform::copy_to_clipboard(ui.ctx(), raw);
            ui.ctx().data_mut(|d| d.insert_temp(copy_id, now + 1.8));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(1800));
        }

        // .md-pre: padding 12px, mono 12px line-height 1.6
        egui::Frame::new().inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            sel.show_job(ui, pal, msg, ("md-code", index), job.clone(), pal.text, SelectableOptions::default());
        });
    });

    let rect = inner.response.rect;
    let mut shapes = vec![
        pal.shadow_card.to_egui().as_shape(rect, CornerRadius::same(pal.corners.card as u8)).into(),
        Shape::rect_filled(rect, CornerRadius::same(pal.corners.card as u8), pal.code_bg),
        Shape::rect_stroke(rect, CornerRadius::same(pal.corners.card as u8), Stroke::new(1.0, pal.border), egui::StrokeKind::Inside),
    ];
    let _ = &mut shapes;
    ui.painter().set(slot, Shape::Vec(shapes));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backdrop::Agent;
    use crate::settings::{CustomPalette, ThemeMode};

    #[test]
    fn fenced_rust_keeps_copy_text_and_adds_syntax_colours() {
        let pal = Palette::of(ThemeMode::Dark, Agent::Agy, &CustomPalette::default());
        let blocks = parse("```rust\nfn main() { let count = 3; }\n```", true, &pal);
        let [Block::Code { raw, job, .. }] = blocks.as_slice() else { panic!("expected one code block") };
        assert_eq!(raw, "fn main() { let count = 3; }\n");
        assert_eq!(job.text, *raw);
        assert!(job.sections.windows(2).any(|pair| pair[0].format.color != pair[1].format.color));
    }

    #[test]
    fn local_images_are_blocks_and_web_images_are_links() {
        let pal = Palette::of(ThemeMode::Dark, Agent::Agy, &CustomPalette::default());
        let blocks = parse("Before ![a *b*](</tmp/a b.png>) after\n\n![web](https://e.com/x.png) ![](data:image/png;base64,AA)", false, &pal);
        let [Block::Text { .. }, Block::Image { alt, src }, Block::Text { .. }, Block::Text { job, links, .. }] = blocks.as_slice() else {
            panic!("expected text, image, text, link")
        };
        assert_eq!((alt.as_str(), src.as_str()), ("a b", "/tmp/a b.png"));
        assert_eq!(job.text, "web ");
        assert_eq!(links[0].url, "https://e.com/x.png");
        // Where a picture can't go, its description stays
        for source in ["[![badge](x.png)](https://e.com)", "| a |\n|---|\n| ![badge](x.png) |"] {
            assert!(parse(source, false, &pal).iter().any(|b| matches!(b, Block::Text { job, .. } if job.text == "badge")), "{source}");
        }
    }

    #[test]
    fn headings_and_bold_follow_theme_palette() {
        let light = Palette::of(ThemeMode::Light, Agent::Claude, &CustomPalette::default());
        let blocks = parse("### Heading\n\nNormal **bold** `code`", true, &light);
        assert_eq!(blocks.len(), 2);
        let Block::Text { job, .. } = &blocks[1] else { panic!("expected paragraph") };
        assert_eq!(job.sections[0].format.color, light.text);
        assert_eq!(job.sections[1].format.color, light.ink);
    }
}
