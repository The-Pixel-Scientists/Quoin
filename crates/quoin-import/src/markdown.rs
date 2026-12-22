// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads Markdown: CommonMark with GitHub's tables, task lists, footnotes
//! and alerts, YAML front matter, TeX maths between dollar signs, and
//! definition lists.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use base64::Engine;
use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd,
};

use crate::html::{Piece, pieces};
use crate::model::{Align, Block, Doc, Inline, Mark, Picture, Table, plain};
use crate::notes::{Kind, Notes};
use crate::pictures::{MAX_PICTURE_BYTES, Pictures};
use crate::tex_math;

/// Blocks nested deeper than this are read as plain text, so a file made
/// to nest without end cannot exhaust the stack.
const MAX_DEPTH: usize = 14;

pub fn read(text: &str, folder: &Path, pictures: &mut Pictures, notes: &mut Notes) -> Doc {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM
        | Options::ENABLE_DEFINITION_LIST;
    let mut reader = Reader {
        events: Parser::new_ext(text, options).collect(),
        at: 0,
        depth: 0,
        folder,
        pictures,
        notes,
        front: String::new(),
        footnotes: HashMap::new(),
    };
    let blocks = reader.blocks();
    let front = FrontMatter::read(&reader.front);
    let mut footnotes = std::mem::take(&mut reader.footnotes);
    let mut doc = Doc {
        title: front.title.map(|t| vec![Inline::Text(t)]),
        authors: front.authors,
        date: front.date,
        language: front.language,
        blocks,
    };
    settle_title(&mut doc);
    place_footnotes(&mut doc.blocks, &mut footnotes);
    settle_links(&mut doc.blocks, notes);
    doc
}

struct Reader<'a> {
    events: Vec<Event<'a>>,
    at: usize,
    depth: usize,
    folder: &'a Path,
    pictures: &'a mut Pictures,
    notes: &'a mut Notes,
    front: String,
    footnotes: HashMap<String, Vec<Block>>,
}

/// Runs being gathered, with the HTML tags open around them.
#[derive(Default)]
struct Runs {
    done: Vec<Inline>,
    open: Vec<(String, Option<Wrap>, Vec<Inline>)>,
}

enum Wrap {
    Mark(Mark),
    Link(String),
}

impl Runs {
    fn push(&mut self, inline: Inline) {
        match self.open.last_mut() {
            Some((_, _, body)) => body.push(inline),
            None => self.done.push(inline),
        }
    }

    fn close(&mut self, name: &str) {
        let Some(at) = self.open.iter().rposition(|(n, _, _)| n == name) else {
            return;
        };
        while self.open.len() > at {
            let (_, wrap, body) = self.open.pop().expect("open is longer than at");
            // Tags left open inside this one never took effect.
            let wrap = if self.open.len() == at { wrap } else { None };
            match wrap {
                Some(Wrap::Mark(mark)) => self.push(Inline::Marked(mark, body)),
                Some(Wrap::Link(url)) => self.push(Inline::Link { url, body }),
                None => body.into_iter().for_each(|i| self.push(i)),
            }
        }
    }

    fn take(&mut self) -> Vec<Inline> {
        while let Some((_, _, body)) = self.open.pop() {
            body.into_iter().for_each(|i| self.push(i));
        }
        std::mem::take(&mut self.done)
    }
}

impl<'a> Reader<'a> {
    fn next(&mut self) -> Option<Event<'a>> {
        let e = self.events.get(self.at).cloned();
        self.at += 1;
        e
    }

    /// Blocks up to the end of the element they are in.
    fn blocks(&mut self) -> Vec<Block> {
        let mut out = Vec::new();
        self.depth += 1;
        while let Some(event) = self.events.get(self.at) {
            match event {
                Event::End(_) => {
                    self.at += 1;
                    break;
                }
                Event::Start(tag) if is_block(tag) => {
                    let Some(Event::Start(tag)) = self.next() else {
                        break;
                    };
                    if self.depth > MAX_DEPTH {
                        let text = self.words();
                        out.push(Block::Paragraph(vec![Inline::Text(text)]));
                    } else {
                        self.block(tag, &mut out);
                    }
                }
                Event::Rule => {
                    self.at += 1;
                    out.push(Block::Rule);
                }
                Event::Html(_) => {
                    if let Some(Event::Html(html)) = self.next() {
                        self.html(&html, &mut out);
                    }
                }
                // Runs straight in a block, as in a list without space
                // between its items.
                _ => {
                    let runs = self.inlines(false);
                    self.paragraph(runs, &mut out);
                }
            }
        }
        self.depth -= 1;
        out
    }

    fn block(&mut self, tag: Tag<'a>, out: &mut Vec<Block>) {
        match tag {
            Tag::Paragraph => {
                let runs = self.inlines(true);
                self.paragraph(runs, out);
            }
            Tag::Heading { level, id, .. } => {
                let body = self.inlines(true);
                out.push(Block::Heading {
                    level: level as u8,
                    body,
                    label: id.map(|i| i.to_string()),
                });
            }
            Tag::BlockQuote(kind) => {
                let mut body = self.blocks();
                let name = kind.map(|k| match k {
                    BlockQuoteKind::Note => "Note",
                    BlockQuoteKind::Tip => "Tip",
                    BlockQuoteKind::Important => "Important",
                    BlockQuoteKind::Warning => "Warning",
                    BlockQuoteKind::Caution => "Caution",
                });
                if let Some(name) = name {
                    let name = Inline::Marked(Mark::Strong, vec![Inline::Text(name.into())]);
                    body.insert(0, Block::Paragraph(vec![name]));
                }
                out.push(Block::Quote(body));
            }
            Tag::CodeBlock(kind) => {
                let text = self.words();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split([' ', ',', '{'])
                        .next()
                        .filter(|l| !l.is_empty())
                        .map(str::to_string),
                    CodeBlockKind::Indented => None,
                };
                if language.as_deref() == Some("math") {
                    let maths = self.maths(&text);
                    out.push(Block::Math(maths));
                } else {
                    out.push(Block::Code { language, text });
                }
            }
            Tag::HtmlBlock => {
                let html = self.words();
                self.html(&html, out);
            }
            Tag::List(start) => {
                let mut items = Vec::new();
                let mut loose = false;
                while let Some(Event::Start(Tag::Item)) = self.next() {
                    loose |= matches!(self.events.get(self.at), Some(Event::Start(Tag::Paragraph)));
                    items.push(self.blocks());
                }
                out.push(Block::List {
                    start,
                    loose,
                    items,
                });
            }
            Tag::DefinitionList => {
                let mut items: Vec<(Vec<Inline>, Vec<Block>)> = Vec::new();
                loop {
                    match self.next() {
                        Some(Event::Start(Tag::DefinitionListTitle)) => {
                            items.push((self.inlines(true), Vec::new()));
                        }
                        Some(Event::Start(Tag::DefinitionListDefinition)) => {
                            let meaning = self.blocks();
                            match items.last_mut() {
                                Some(item) => item.1.extend(meaning),
                                None => items.push((Vec::new(), meaning)),
                            }
                        }
                        _ => break,
                    }
                }
                out.push(Block::Terms(items));
            }
            Tag::Table(align) => {
                let mut table = Table {
                    align: align
                        .iter()
                        .map(|a| match a {
                            Alignment::None => Align::Auto,
                            Alignment::Left => Align::Left,
                            Alignment::Center => Align::Centre,
                            Alignment::Right => Align::Right,
                        })
                        .collect(),
                    ..Default::default()
                };
                while let Some(Event::Start(part)) = self.next() {
                    let mut row = Vec::new();
                    while let Some(Event::Start(Tag::TableCell)) = self.next() {
                        row.push(self.inlines(true));
                    }
                    if part == Tag::TableHead {
                        // Some writers leave the header empty on purpose.
                        if row.iter().any(|c| !c.is_empty()) {
                            table.header = Some(row);
                        }
                    } else {
                        table.rows.push(row);
                    }
                }
                out.push(Block::Table(table));
            }
            Tag::FootnoteDefinition(name) => {
                let body = self.blocks();
                self.footnotes.insert(name.to_string(), body);
            }
            Tag::MetadataBlock(_) => self.front = self.words(),
            // An item or a cell outside its list or table does not happen.
            _ => out.extend(self.blocks()),
        }
    }

    /// A paragraph, or the picture or equation that is all of it.
    fn paragraph(&mut self, mut runs: Vec<Inline>, out: &mut Vec<Block>) {
        let only = |i: &Inline| matches!(i, Inline::Text(t) if t.trim().is_empty());
        let real: Vec<usize> = (0..runs.len()).filter(|&i| !only(&runs[i])).collect();
        match real.as_slice() {
            [] => {}
            [one] => out.push(match runs.swap_remove(*one) {
                Inline::Picture(picture) => Block::Picture {
                    picture,
                    caption: Vec::new(),
                },
                Inline::DisplayMath(m) => Block::Math(m),
                other => Block::Paragraph(vec![other]),
            }),
            // A picture's title is its caption, and comes straight after it.
            [first, second]
                if matches!(&runs[*first], Inline::Picture(_))
                    && matches!(&runs[*second], Inline::Marked(Mark::Emphasis, _)) =>
            {
                let Inline::Marked(_, caption) = runs.swap_remove(*second) else {
                    return;
                };
                let Inline::Picture(picture) = runs.swap_remove(*first) else {
                    return;
                };
                out.push(Block::Picture { picture, caption });
            }
            _ => out.push(Block::Paragraph(runs)),
        }
    }

    /// The text up to the end of the element, whatever is in it.
    fn words(&mut self) -> String {
        let mut out = String::new();
        let mut depth = 0;
        while let Some(event) = self.next() {
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) if depth == 0 => break,
                Event::End(_) => {
                    depth -= 1;
                    out.push(' ');
                }
                Event::Text(t) | Event::Code(t) | Event::Html(t) | Event::InlineHtml(t) => {
                    out.push_str(&t)
                }
                Event::SoftBreak | Event::HardBreak => out.push('\n'),
                _ => {}
            }
        }
        out
    }

    fn maths(&mut self, tex: &str) -> String {
        let converted = tex_math::convert(tex);
        for name in converted.unknown {
            self.notes.add(Kind::MathsUnknown, name);
        }
        converted.typst
    }

    /// Runs up to the end of the element they are in. With `closes`, that
    /// end is taken too; without, runs also stop before the next block.
    fn inlines(&mut self, closes: bool) -> Vec<Inline> {
        let mut runs = Runs::default();
        self.depth += 1;
        while let Some(event) = self.events.get(self.at) {
            match event {
                Event::End(_) => {
                    self.at += usize::from(closes);
                    break;
                }
                Event::Start(tag) if is_block(tag) => break,
                Event::Rule | Event::Html(_) => break,
                _ => {}
            }
            let Some(event) = self.next() else { break };
            match event {
                Event::Text(t) => runs.push(Inline::Text(t.to_string())),
                Event::Code(t) => runs.push(Inline::Code(t.to_string())),
                Event::InlineMath(t) => {
                    let m = self.maths(&t);
                    runs.push(Inline::Math(m));
                }
                Event::DisplayMath(t) => {
                    let m = self.maths(&t);
                    runs.push(Inline::DisplayMath(m));
                }
                Event::SoftBreak => runs.push(Inline::Text(" ".into())),
                Event::HardBreak => runs.push(Inline::LineBreak),
                Event::TaskListMarker(done) => {
                    runs.push(Inline::Text(if done { "☑ " } else { "☐ " }.into()))
                }
                Event::FootnoteReference(name) => runs.push(Inline::Footnote {
                    name: name.to_string(),
                    body: Vec::new(),
                }),
                Event::InlineHtml(html) => {
                    for piece in pieces(&html) {
                        self.inline_html(piece, &mut runs);
                    }
                }
                Event::Start(_) if self.depth > MAX_DEPTH => {
                    runs.push(Inline::Text(self.words()));
                }
                Event::Start(tag) => match tag {
                    Tag::Emphasis => {
                        let body = self.inlines(true);
                        runs.push(Inline::Marked(Mark::Emphasis, body));
                    }
                    Tag::Strong => {
                        let body = self.inlines(true);
                        runs.push(Inline::Marked(Mark::Strong, body));
                    }
                    Tag::Strikethrough => {
                        let body = self.inlines(true);
                        runs.push(Inline::Marked(Mark::Strike, body));
                    }
                    Tag::Link {
                        link_type,
                        dest_url,
                        ..
                    } => {
                        let body = self.inlines(true);
                        let url = if link_type == LinkType::Email {
                            format!("mailto:{dest_url}")
                        } else {
                            dest_url.to_string()
                        };
                        runs.push(Inline::Link { url, body });
                    }
                    Tag::Image {
                        dest_url, title, ..
                    } => {
                        let alt = plain(&self.inlines(true));
                        let picture = self.picture(&dest_url, &alt);
                        let shown = matches!(picture, Inline::Picture(_));
                        runs.push(picture);
                        if shown && !title.trim().is_empty() {
                            runs.push(Inline::Text(" ".into()));
                            let title = vec![Inline::Text(title.to_string())];
                            runs.push(Inline::Marked(Mark::Emphasis, title));
                        }
                    }
                    _ => {
                        for i in self.inlines(true) {
                            runs.push(i);
                        }
                    }
                },
                Event::Rule | Event::Html(_) | Event::End(TagEnd::Paragraph) => {}
                Event::End(_) => {}
            }
        }
        self.depth -= 1;
        runs.take()
    }

    /// The picture at `url`, or what stands in for one Quoin cannot bring.
    fn picture(&mut self, url: &str, alt: &str) -> Inline {
        let bytes = if let Some(data) = url.strip_prefix("data:") {
            data.split_once(";base64,").and_then(|(_, b)| {
                base64::engine::general_purpose::STANDARD
                    .decode(b.trim())
                    .ok()
            })
        } else if url.contains("://") || url.starts_with("//") {
            self.notes.add(Kind::PictureOnline, url);
            let words = if alt.trim().is_empty() { url } else { alt };
            return Inline::Link {
                url: url.to_string(),
                body: vec![Inline::Text(words.to_string())],
            };
        } else {
            read_beside(self.folder, url)
        };
        let name = if url.starts_with("data:") { alt } else { url };
        let Some(bytes) = bytes else {
            self.notes.add(Kind::PictureMissing, name);
            let words = if alt.trim().is_empty() { name } else { alt };
            return Inline::Text(words.to_string());
        };
        // An address inside the document has no extension to take off.
        let file = if url.starts_with("data:") {
            "picture"
        } else {
            &percent_decode(url)
        };
        match self.pictures.add(file, bytes) {
            Some(path) => Inline::Picture(Picture {
                path,
                alt: alt.to_string(),
            }),
            None => {
                self.notes.add(Kind::PictureUnreadable, name);
                Inline::Text(alt.to_string())
            }
        }
    }

    fn inline_html(&mut self, piece: Piece, runs: &mut Runs) {
        match piece {
            Piece::Text(t) => runs.push(Inline::Text(t)),
            Piece::Close(name) => runs.close(&name),
            Piece::Open { name, attributes } => {
                let get = |key: &str| {
                    attributes
                        .iter()
                        .find(|(k, _)| k == key)
                        .map(|(_, v)| v.clone())
                };
                let wrap = match name.as_str() {
                    "br" => return runs.push(Inline::LineBreak),
                    "img" => {
                        if let Some(src) = get("src") {
                            let picture = self.picture(&src, &get("alt").unwrap_or_default());
                            runs.push(picture);
                        }
                        return;
                    }
                    "b" | "strong" => Some(Wrap::Mark(Mark::Strong)),
                    "i" | "em" | "cite" | "var" => Some(Wrap::Mark(Mark::Emphasis)),
                    "u" | "ins" => Some(Wrap::Mark(Mark::Underline)),
                    "s" | "del" | "strike" => Some(Wrap::Mark(Mark::Strike)),
                    "mark" => Some(Wrap::Mark(Mark::Highlight)),
                    "sup" => Some(Wrap::Mark(Mark::Superscript)),
                    "sub" => Some(Wrap::Mark(Mark::Subscript)),
                    "a" => get("href").map(Wrap::Link),
                    // Tags with nothing inside them.
                    "hr" | "wbr" | "input" | "source" | "meta" | "link" | "col" => return,
                    _ => None,
                };
                runs.open.push((name, wrap, Vec::new()));
            }
        }
    }

    /// HTML standing on its own: its headings, paragraphs and pictures,
    /// without its layout.
    fn html(&mut self, html: &str, out: &mut Vec<Block>) {
        const BREAKS: &[&str] = &[
            "p",
            "div",
            "li",
            "ul",
            "ol",
            "tr",
            "table",
            "details",
            "summary",
            "blockquote",
            "section",
            "article",
            "center",
            "figure",
            "figcaption",
            "dt",
            "dd",
            "pre",
            "header",
            "footer",
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "hr",
            "picture",
            "thead",
            "tbody",
        ];
        let mut runs = Runs::default();
        let mut heading = None;
        let mut any_text = false;
        for piece in pieces(html) {
            let (name, opens) = match &piece {
                Piece::Open { name, .. } => (name.as_str(), true),
                Piece::Close(name) => (name.as_str(), false),
                Piece::Text(t) => {
                    any_text |= !t.trim().is_empty();
                    ("", false)
                }
            };
            if BREAKS.contains(&name) {
                let body = runs.take();
                match heading.take() {
                    Some(level) if !plain(&body).trim().is_empty() => out.push(Block::Heading {
                        level,
                        body,
                        label: None,
                    }),
                    _ => self.paragraph(body, out),
                }
                if opens {
                    heading = name
                        .strip_prefix('h')
                        .and_then(|l| l.parse().ok())
                        .filter(|l| (1..=6).contains(l));
                    if name == "hr" {
                        out.push(Block::Rule);
                    }
                }
            } else if matches!(name, "td" | "th") {
                runs.push(Inline::Text(" ".into()));
            } else {
                self.inline_html(piece, &mut runs);
            }
        }
        let body = runs.take();
        self.paragraph(body, out);
        if any_text {
            self.notes.add(Kind::HtmlAsText, "");
        }
    }
}

fn is_block(tag: &Tag) -> bool {
    !matches!(
        tag,
        Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Superscript
            | Tag::Subscript
            | Tag::Link { .. }
            | Tag::Image { .. }
    )
}

/// Reads a picture named relative to the document's folder. Names from the
/// root of the disk are not followed: a document has no business there.
fn read_beside(folder: &Path, url: &str) -> Option<Vec<u8>> {
    let name = percent_decode(url);
    let relative = Path::new(&name);
    let plain = relative.components().all(|c| {
        matches!(
            c,
            std::path::Component::Normal(_)
                | std::path::Component::CurDir
                | std::path::Component::ParentDir
        )
    });
    if name.is_empty() || !plain {
        return None;
    }
    let path = folder.join(relative);
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_PICTURE_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

fn percent_decode(url: &str) -> String {
    let mut out = Vec::with_capacity(url.len());
    let bytes = url.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(bytes.get(i + 1)), hex(bytes.get(i + 2))) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The parts of YAML front matter a document has a place for.
#[derive(Debug, Default, PartialEq)]
struct FrontMatter {
    title: Option<String>,
    authors: Vec<String>,
    date: Option<String>,
    language: Option<String>,
}

impl FrontMatter {
    /// Reads `key: value` lines, and lists of names in either of YAML's
    /// two forms. Anything else in the block is for another program.
    fn read(yaml: &str) -> Self {
        fn value(text: &str) -> Option<String> {
            let text = text.trim();
            let quoted = |q: char| {
                text.strip_prefix(q)
                    .and_then(|t| t.strip_suffix(q))
                    .map(|t| match q {
                        '"' => t.replace("\\\"", "\""),
                        _ => t.replace("''", "'"),
                    })
            };
            let v = quoted('"')
                .or_else(|| quoted('\''))
                .unwrap_or_else(|| text.split(" #").next().unwrap_or("").trim().to_string());
            (!v.is_empty() && !matches!(v.as_str(), "|" | ">" | "~" | "null")).then_some(v)
        }
        let mut out = Self::default();
        let mut key = String::new();
        for line in yaml.lines() {
            let inner = line.trim_start();
            if inner.len() < line.len() || inner.starts_with("- ") {
                // `- Ann` or `- name: Ann` under `author:`.
                let item = inner.strip_prefix("- ").unwrap_or(inner);
                let name = item.strip_prefix("name:");
                if matches!(key.as_str(), "author" | "authors")
                    && (name.is_some() || (inner.starts_with("- ") && !item.contains(": ")))
                {
                    out.authors.extend(value(name.unwrap_or(item)));
                }
                continue;
            }
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            key = k.trim().to_ascii_lowercase();
            match key.as_str() {
                "title" => out.title = value(v),
                "date" => out.date = value(v),
                "lang" | "language" => out.language = value(v),
                "author" | "authors" => {
                    let v = v.trim();
                    match v.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                        Some(list) => out.authors.extend(list.split(',').filter_map(value)),
                        None => out.authors.extend(value(v)),
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// One title, at level 1, with the sections below it. A title in the front
/// matter that is also the first heading is one title.
fn settle_title(doc: &mut Doc) {
    let top = doc
        .blocks
        .iter()
        .filter(|b| matches!(b, Block::Heading { level: 1, .. }))
        .count();
    let has_front = doc.title.is_some() || !doc.authors.is_empty() || doc.date.is_some();
    if let Some(Block::Heading { level: 1, body, .. }) = doc.blocks.first()
        && top == 1
        && has_front
        && doc
            .title
            .as_ref()
            .is_none_or(|t| plain(t).trim().eq_ignore_ascii_case(plain(body).trim()))
    {
        doc.title = Some(body.clone());
        doc.blocks.remove(0);
    } else if doc.title.is_some() && top > 0 {
        for b in &mut doc.blocks {
            if let Block::Heading { level, .. } = b {
                *level = (*level + 1).min(6);
            }
        }
    }
}

/// Calls `f` on every list of runs in `blocks`, in reading order.
fn each_runs(blocks: &mut [Block], f: &mut dyn FnMut(&mut Vec<Inline>)) {
    for b in blocks {
        match b {
            Block::Paragraph(body) | Block::Heading { body, .. } => f(body),
            Block::List { items, .. } => items.iter_mut().for_each(|i| each_runs(i, f)),
            Block::Terms(items) => {
                for (term, meaning) in items {
                    f(term);
                    each_runs(meaning, f);
                }
            }
            Block::Quote(body) => each_runs(body, f),
            Block::Table(t) => {
                for cell in t.header.iter_mut().chain(&mut t.rows).flatten() {
                    f(cell);
                }
            }
            Block::Picture { caption, .. } => f(caption),
            Block::Code { .. } | Block::Math(_) | Block::Rule => {}
        }
    }
}

/// Calls `f` on every run, outside in.
fn each_run(runs: &mut [Inline], f: &mut dyn FnMut(&mut Inline)) {
    for i in runs {
        f(i);
        match i {
            Inline::Marked(_, body) | Inline::Link { body, .. } | Inline::Jump { body, .. } => {
                each_run(body, f)
            }
            Inline::Footnote { body, .. } => each_runs(body, &mut |r| each_run(r, f)),
            _ => {}
        }
    }
}

/// Puts each footnote's text where it is first marked, and points later
/// marks at it. A note inside a note is kept as its text, since Typst has
/// no such thing.
fn place_footnotes(blocks: &mut [Block], notes: &mut HashMap<String, Vec<Block>>) {
    let mut placed: HashMap<String, String> = HashMap::new();
    each_runs(blocks, &mut |runs| {
        each_run(runs, &mut |run| {
            let Inline::Footnote { name, body } = run else {
                return;
            };
            if !body.is_empty() {
                return;
            }
            if let Some(label) = placed.get(name) {
                *run = Inline::FootnoteAgain(label.clone());
            } else if let Some(mut text) = notes.remove(name) {
                each_runs(&mut text, &mut |r| {
                    each_run(r, &mut |r| {
                        if matches!(r, Inline::Footnote { .. }) {
                            *r = Inline::Text(String::new());
                        }
                    })
                });
                let label = format!("note-{}", placed.len() + 1);
                placed.insert(std::mem::replace(name, label.clone()), label);
                *body = text;
            } else {
                *run = Inline::Text(String::new());
            }
        })
    });
}

/// Points `#section` links at the headings they name, as GitHub makes the
/// names, and labels only the headings something points at.
fn settle_links(blocks: &mut [Block], notes: &mut Notes) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut names: Vec<String> = Vec::new();
    each_heading(blocks, &mut |body, label| {
        let slug = label.clone().unwrap_or_else(|| github_slug(&plain(body)));
        let n = seen.entry(slug.clone()).or_default();
        names.push(if *n == 0 { slug } else { format!("{slug}-{n}") });
        *n += 1;
    });
    let mut labels: HashMap<String, String> = HashMap::new();
    let mut taken = HashSet::new();
    for name in &names {
        let base = label_name(name);
        let mut label = base.clone();
        let mut n = 2;
        while !taken.insert(label.clone()) {
            label = format!("{base}-{n}");
            n += 1;
        }
        labels.insert(name.clone(), label);
    }
    let mut used = HashSet::new();
    each_runs(blocks, &mut |runs| {
        each_run(runs, &mut |run| {
            let Inline::Link { url, body } = run else {
                return;
            };
            let target = url.strip_prefix('#').map(percent_decode).map(|t| {
                // Browsers follow GitHub's names whatever their case.
                if labels.contains_key(&t) {
                    t
                } else {
                    t.to_lowercase()
                }
            });
            let words = std::mem::take(body);
            match target {
                Some(t) if labels.contains_key(&t) => {
                    let label = labels[&t].clone();
                    used.insert(t);
                    *run = Inline::Jump { label, body: words };
                }
                Some(t) => {
                    notes.add(Kind::LinkBroken, format!("#{t}"));
                    *run = only_words(words);
                }
                // Typst refuses an address that is empty or very long.
                None if url.trim().is_empty() || url.len() > 8000 => *run = only_words(words),
                None => *body = words,
            }
        })
    });
    let mut names = names.into_iter();
    each_heading(blocks, &mut |_, label| {
        *label = names
            .next()
            .filter(|n| used.contains(n))
            .and_then(|n| labels.get(&n).cloned());
    });
}

/// Runs in the place of one.
fn only_words(mut words: Vec<Inline>) -> Inline {
    if words.len() == 1 {
        words.remove(0)
    } else {
        Inline::Text(plain(&words))
    }
}

fn each_heading(blocks: &mut [Block], f: &mut dyn FnMut(&mut Vec<Inline>, &mut Option<String>)) {
    for b in blocks {
        match b {
            Block::Heading { body, label, .. } => f(body, label),
            Block::Quote(body) => each_heading(body, f),
            Block::List { items, .. } => items.iter_mut().for_each(|i| each_heading(i, f)),
            _ => {}
        }
    }
}

fn github_slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

/// A name Typst takes as a label.
fn label_name(name: &str) -> String {
    let out: String = name
        .chars()
        .map(|c| {
            if typst_syntax::is_id_continue(c) || matches!(c, '-' | ':' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    // A label may not end in these, and every note has a `note-` label.
    let out = out.trim_end_matches([':', '.']);
    if out.is_empty() || out.starts_with("note-") {
        format!("section-{out}")
    } else {
        out.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_matter() {
        let f = FrontMatter::read(
            "title: \"A: b\"\nauthor:\n  - Ann Lee\n  - name: Bo\n    email: b@x.org\ndate: 2027-01-04 # draft\nlang: fr\ntags: [x]\n",
        );
        assert_eq!(f.title.as_deref(), Some("A: b"));
        assert_eq!(f.authors, ["Ann Lee", "Bo"]);
        assert_eq!(f.date.as_deref(), Some("2027-01-04"));
        assert_eq!(f.language.as_deref(), Some("fr"));
        assert_eq!(FrontMatter::read("authors: [A, 'B']").authors, ["A", "B"]);
    }

    #[test]
    fn labels_are_ones_typst_takes() {
        assert_eq!(label_name("a-b²."), "a-b-");
        assert_eq!(label_name("note-1"), "section-note-1");
        assert_eq!(github_slug("What's new? (2027)"), "whats-new-2027");
    }
}
