//! Markdown and fenced code for the chat prototype. Raw HTML, images and local file links
//! are displayed as text. Only an explicit tap on an HTTP(S) link opens a browser.

use crate::{platform, style};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Stroke, Ui};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;
use std::sync::OnceLock;
use syntect::{easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet, util::LinesWithEndings};

pub(crate) enum Block {
    Text { job: LayoutJob, links: Vec<Link> },
    Code { language: String, raw: String, job: LayoutJob },
    Rule,
}

pub(crate) struct Link {
    chars: Range<usize>,
    url: String,
}

#[derive(Default)]
struct Document {
    blocks: Vec<Block>,
    job: LayoutJob,
    links: Vec<Link>,
    link: Option<(usize, String)>,
    lists: Vec<Option<u64>>,
    quote_depth: usize,
    heading_size: Option<f32>,
    bold: usize,
    italic: usize,
    strike: usize,
}

impl Document {
    fn flush(&mut self) {
        if !self.job.text.is_empty() {
            self.blocks.push(Block::Text { job: std::mem::take(&mut self.job), links: std::mem::take(&mut self.links) });
        }
    }

    fn text(&mut self, text: &str, code: bool) {
        let size = self.heading_size.unwrap_or(14.0);
        let colour = if self.link.is_some() {
            style::INFO
        } else if code || self.quote_depth > 0 {
            style::TEXT_SECONDARY
        } else if self.bold > 0 || self.heading_size.is_some() {
            Color32::WHITE
        } else {
            style::TEXT
        };
        self.job.append(
            text,
            0.0,
            TextFormat {
                font_id: if code { FontId::monospace(size - 1.0) } else { FontId::proportional(size) },
                color: colour,
                background: if code { style::SURFACE_RAISED } else { Color32::TRANSPARENT },
                italics: self.italic > 0,
                underline: if self.link.is_some() { Stroke::new(1.0, colour) } else { Stroke::NONE },
                strikethrough: if self.strike > 0 { Stroke::new(1.0, colour) } else { Stroke::NONE },
                ..Default::default()
            },
        );
    }
}

pub(crate) fn parse(source: &str, highlight: bool) -> Vec<Block> {
    let mut doc = Document::default();
    let mut code: Option<(String, String)> = None;
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    for event in Parser::new_ext(source, options) {
        if let Some((_, raw)) = &mut code {
            match event {
                Event::End(TagEnd::CodeBlock) => {
                    if let Some((language, raw)) = code.take() {
                        let job = code_job(&language, &raw, highlight);
                        doc.blocks.push(Block::Code { language, raw, job });
                    }
                }
                Event::Text(text) => raw.push_str(&text),
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                doc.flush();
                doc.heading_size = Some(22.0 - (level as u8 - 1).min(3) as f32 * 2.0);
            }
            Event::End(TagEnd::Heading(_)) => {
                doc.flush();
                doc.heading_size = None;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                doc.flush();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or_default().to_owned(),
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
                doc.text(&prefix, false);
            }
            Event::Start(Tag::BlockQuote(_)) => {
                doc.flush();
                doc.quote_depth += 1;
            }
            Event::Start(Tag::Paragraph) if doc.quote_depth > 0 && doc.job.text.is_empty() => doc.text("│ ", false),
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
            Event::TaskListMarker(done) => doc.text(if done { "[x] " } else { "[ ] " }, false),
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

fn code_job(language: &str, raw: &str, highlight: bool) -> LayoutJob {
    let base = TextFormat { font_id: FontId::monospace(12.0), color: style::TEXT, ..Default::default() };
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
        other => other,
    };
    let Some(syntax) = syntaxes.find_syntax_by_token(token) else { return plain() };
    let Some(theme) = THEMES.get_or_init(ThemeSet::load_defaults).themes.get("base16-ocean.dark") else { return plain() };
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

pub(crate) fn show(ui: &mut Ui, blocks: &[Block]) {
    for (index, block) in blocks.iter().enumerate() {
        ui.push_id(index, |ui| match block {
            Block::Text { job, links } if links.is_empty() => {
                ui.add(egui::Label::new(job.clone()).wrap());
            }
            Block::Text { job, links } => {
                let (pos, galley, response) = egui::Label::new(job.clone()).wrap().sense(egui::Sense::click()).layout_in_ui(ui);
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &job.text));
                let pointer = response.interact_pointer_pos().or_else(|| response.hover_pos());
                let link = match pointer {
                    Some(pointer) if galley.rect.contains((pointer - pos).to_pos2()) => {
                        let index = galley.cursor_from_pos(pointer - pos).index.0;
                        links.iter().find(|link| link.chars.contains(&index))
                    }
                    None if links.len() == 1 && response.has_focus() => links.first(),
                    _ => None,
                };
                if let Some(link) = link {
                    if response.clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&link.url));
                    }
                    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&link.url);
                }
                ui.painter().galley(pos, galley, style::TEXT);
            }
            Block::Code { language, raw, job } => {
                egui::Frame::new().fill(style::SURFACE).corner_radius(8).inner_margin(8).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(if language.is_empty() { "text" } else { language }).monospace().small());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let id = ui.make_persistent_id("copied");
                            let now = ui.input(|i| i.time);
                            let copied = ui.ctx().data(|d| d.get_temp::<f64>(id)).is_some_and(|until| now < until);
                            if ui.small_button(if copied { "Copied" } else { "Copy" }).clicked() {
                                platform::copy_to_clipboard(ui.ctx(), raw);
                                ui.ctx().data_mut(|d| d.insert_temp(id, now + 1.8));
                                ui.ctx().request_repaint_after(std::time::Duration::from_millis(1800));
                            }
                        });
                    });
                    // Keep the transcript vertically scrollable on phones without competing
                    // touch targets from a nested horizontal scroll area.
                    ui.add(egui::Label::new(job.clone()).wrap());
                });
            }
            Block::Rule => {
                ui.separator();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fenced_rust_keeps_copy_text_and_adds_syntax_colours() {
        let blocks = parse("```rust\nfn main() { let count = 3; }\n```", true);
        let [Block::Code { raw, job, .. }] = blocks.as_slice() else { panic!("expected one code block") };
        assert_eq!(raw, "fn main() { let count = 3; }\n");
        assert_eq!(job.text, *raw);
        assert!(job.sections.windows(2).any(|pair| pair[0].format.color != pair[1].format.color));
    }
}
