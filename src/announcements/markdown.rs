use super::*;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use reqwest::Url;
use std::sync::Arc;

#[derive(Clone, Default)]
struct Style {
    bold: bool,
    italic: bool,
    code: bool,
    strike: bool,
    link: Option<Arc<str>>,
}

struct Run {
    text: String,
    pos: Vec2,
    size: f32,
    width: f32,
    style: Style,
}

#[derive(Default)]
pub(super) struct Document {
    runs: Vec<Run>,
    rules: Vec<f32>,
    pub height: f32,
}

fn external_url(value: &str) -> Option<Arc<str>> {
    let url = Url::parse(value).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    Some(Arc::from(url.as_str()))
}

struct Writer {
    doc: Document,
    style: Style,
    size: f32,
    width: f32,
    x: f32,
    y: f32,
    indent: f32,
    lists: Vec<Option<u64>>,
    quote: usize,
}

impl Writer {
    fn newline(&mut self, gap: f32) {
        if self.x > self.indent {
            self.y += self.size * 1.56;
        }
        self.y += gap;
        self.x = self.indent;
    }

    fn text(&mut self, text: &str) {
        let mut run = String::new();
        let mut width = 0.;
        for c in text.chars() {
            if c == '\n' {
                self.flush(&mut run, width);
                width = 0.;
                self.newline(0.);
                continue;
            }
            if c.is_control() && c != '\t' {
                continue;
            }
            let mut bytes = [0; 4];
            let glyph = if c == '\t' {
                "    "
            } else {
                c.encode_utf8(&mut bytes)
            };
            let advance = text_width(glyph, self.size);
            if self.x + width + advance > self.width && self.x + width > self.indent {
                self.flush(&mut run, width);
                width = 0.;
                self.newline(0.);
            }
            if c == ' ' && self.x == self.indent && run.is_empty() && !self.style.code {
                continue;
            }
            run.push_str(glyph);
            width += advance;
        }
        self.flush(&mut run, width);
    }

    fn flush(&mut self, run: &mut String, width: f32) {
        if run.is_empty() {
            return;
        }
        self.doc.runs.push(Run {
            text: std::mem::take(run),
            pos: vec2(self.x, self.y + self.size * 0.78),
            size: self.size,
            width,
            style: self.style.clone(),
        });
        self.x += width;
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                self.newline(0.);
                self.style.bold = true;
                self.size = match level {
                    HeadingLevel::H1 => 35.,
                    HeadingLevel::H2 => 31.,
                    _ => 27.,
                };
            }
            Event::End(TagEnd::Heading(_)) => {
                self.newline(10.);
                self.style.bold = false;
                self.size = 23.;
            }
            Event::Start(Tag::Strong) => self.style.bold = true,
            Event::End(TagEnd::Strong) => self.style.bold = false,
            Event::Start(Tag::Emphasis) => self.style.italic = true,
            Event::End(TagEnd::Emphasis) => self.style.italic = false,
            Event::Start(Tag::Strikethrough) => self.style.strike = true,
            Event::End(TagEnd::Strikethrough) => self.style.strike = false,
            Event::Start(Tag::Link { dest_url, .. }) => self.style.link = external_url(&dest_url),
            Event::End(TagEnd::Link) => self.style.link = None,
            Event::Start(Tag::List(start)) => self.lists.push(start),
            Event::End(TagEnd::List(_)) => {
                self.lists.pop();
                self.newline(8.);
            }
            Event::Start(Tag::Item) => {
                self.newline(0.);
                self.indent = (self.indent + 28.).min(self.width / 3.);
                self.x = self.indent - 28.;
                let marker = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        let marker = format!("{n}. ");
                        *n = n.saturating_add(1);
                        marker
                    }
                    _ => "• ".to_owned(),
                };
                self.text(&marker);
                self.x = self.x.max(self.indent);
            }
            Event::End(TagEnd::Item) => {
                self.newline(2.);
                self.indent = (self.indent - 28.).max(0.);
                self.x = self.indent;
            }
            Event::Start(Tag::BlockQuote(_)) => {
                self.newline(4.);
                self.quote += 1;
                self.style.italic = true;
                self.indent += 22.;
                self.x = self.indent;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                self.newline(6.);
                self.quote -= 1;
                self.style.italic = self.quote > 0;
                self.indent -= 22.;
                self.x = self.indent;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                self.newline(4.);
                self.style.code = true;
                self.size = 20.;
            }
            Event::End(TagEnd::CodeBlock) => {
                self.newline(10.);
                self.style.code = false;
                self.size = 23.;
            }
            Event::Code(code) => {
                self.style.code = true;
                self.text(&code);
                self.style.code = false;
            }
            Event::Text(text) => self.text(&text),
            Event::SoftBreak | Event::HardBreak => self.newline(0.),
            Event::End(TagEnd::Paragraph) => self.newline(12.),
            Event::Rule => {
                self.newline(10.);
                self.doc.rules.push(self.y);
                self.y += 18.;
            }
            Event::TaskListMarker(done) => self.text(if done { "☑ " } else { "□ " }),
            // Images contribute only their alt text. Never load remote assets
            // or interpret embedded HTML.
            _ => {}
        }
    }
}

impl Document {
    pub fn layout(markdown: &str, width: f32) -> Self {
        let mut writer = Writer {
            doc: Self::default(),
            style: Style::default(),
            size: 23.,
            width,
            x: 0.,
            y: 0.,
            indent: 0.,
            lists: Vec::new(),
            quote: 0,
        };
        let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
        for event in Parser::new_ext(markdown, options) {
            writer.event(event);
        }
        writer.newline(0.);
        writer.doc.height = writer.y;
        writer.doc
    }

    pub fn draw(&self, region: Region, scroll: f32, interactive: bool) -> Option<Arc<str>> {
        let panel = region.bounds();
        let flat = matches!(region, Region::Import(_));
        let mut selected = None;
        clip_rows(panel.y, panel.y + panel.h, || {
            for &rule in &self.rules {
                let y = panel.y + rule - scroll;
                region.row(y, 1., 0., panel.w, a(WHITE, if flat { 0.65 } else { 0.2 }));
            }
            for run in &self.runs {
                let y = panel.y + run.pos.y - scroll;
                if y < panel.y - run.size || y > panel.y + panel.h + run.size {
                    continue;
                }
                let x = region.left(y) + run.pos.x;
                let hit = Rect::new(x, y - run.size * 0.72, run.width, run.size * 1.44);
                let style = &run.style;
                let tint = if let Some(url) = &style.link {
                    let inside = |p| region.contains(p) && hit.contains(p);
                    if interactive && activated(inside) {
                        selected = Some(url.clone());
                    }
                    let color = if flat || inside(mouse()) {
                        WHITE
                    } else {
                        CYAN_LIGHT
                    };
                    draw_rectangle(
                        x,
                        y + run.size * 0.64,
                        run.width,
                        if flat { 2.5 } else { 1.5 },
                        fade(color),
                    );
                    color
                } else if style.code {
                    draw_rectangle(x, hit.y, run.width, hit.h, fade(a(WHITE, 0.09)));
                    if flat { WHITE } else { SUN }
                } else if style.italic {
                    a(WHITE, 0.7)
                } else {
                    WHITE
                };
                if style.bold {
                    title(&run.text, x, y, run.size, 5000., tint);
                } else {
                    label(&run.text, x, y, run.size, tint);
                }
                if style.strike {
                    draw_rectangle(x, y, run.width, 1.6, fade(tint));
                }
            }
        });
        selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_web_links_are_openable() {
        for url in [
            "javascript:alert(1)",
            "file:///a",
            "data:text/html,x",
            "https://user@example.org",
            "/local",
        ] {
            assert!(external_url(url).is_none());
        }
        assert_eq!(
            &*external_url("https://example.org/docs?q=1").unwrap(),
            "https://example.org/docs?q=1"
        );
        assert!(external_url("http://127.0.0.1:19792/").is_some());
    }
}
