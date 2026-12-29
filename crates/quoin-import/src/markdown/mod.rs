// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads Markdown: CommonMark with GitHub's tables, task lists, footnotes
//! and alerts, YAML front matter, TeX maths between dollar signs, and
//! definition lists. Also what Pandoc, Quarto, R Markdown and Obsidian add:
//! citations, captions, references, callouts and the like.

mod attributes;
mod front;
mod gather;
mod lines;
mod marks;
mod pasted;
mod tables;

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;

use base64::Engine;
use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd,
};

use crate::html::{Piece, pieces};
use crate::letters;
use crate::model::{
    Align, Block, Cell, Doc, Equations, Form, Inline, Mark, Picture, Table, each_run, each_runs,
    on_page_mut, plain, tick_box,
};
use crate::notes::{Kind, Notes};
use crate::pictures::{MAX_PICTURE_BYTES, Pictures};
use crate::tex_math;
use crate::works::{FILE, Works};
use attributes::{Attributes, width};
use front::FrontMatter;
use gather::gather;
use lines::{Code, outside_code};
pub use pasted::pasted;

/// Blocks nested deeper than this are read as plain text, so a file made
/// to nest without end cannot exhaust the stack.
const MAX_DEPTH: usize = 14;

/// `pandoc` is for a file that only makes sense to Pandoc, by its name.
pub fn read(
    text: &str,
    folder: &Path,
    pandoc: bool,
    pictures: &mut Pictures,
    notes: &mut Notes,
) -> Doc {
    let text = &with_included(text, folder, &mut (0, 0), notes);
    let front = FrontMatter::read(&front_of(text));
    let pandoc = pandoc || front.pandoc;
    let vault = is_vault(text, folder);
    let (text, divs) = lines::signs(&tables::redrawn(text), vault);
    let mut options = options();
    // To GitHub these are plain, or mean something else.
    options.set(
        Options::ENABLE_SMART_PUNCTUATION | Options::ENABLE_SUPERSCRIPT | Options::ENABLE_SUBSCRIPT,
        pandoc,
    );
    options.set(Options::ENABLE_WIKILINKS, vault);
    // In other Markdown a name such as `@sec-ops` is somebody's.
    let names = pandoc || text.contains("{#");
    let mut reader = Reader {
        source: &text,
        events: Parser::new_ext(&text, options).into_offset_iter().collect(),
        at: 0,
        depth: 0,
        folder: Some(folder),
        options,
        pandoc,
        names,
        divs,
        pictures,
        notes,
        footnotes: HashMap::new(),
        works: Works::default(),
        missing: Vec::new(),
        alt: Vec::new(),
        id: None,
    };
    reader.read_works(&front);
    let blocks = reader.blocks();
    let title = match (&front.title, &front.subtitle) {
        (Some(title), Some(below)) if title.ends_with(['?', '!', ':', '.']) => {
            Some(format!("{title} {below}"))
        }
        (Some(title), Some(below)) => Some(format!("{title}: {below}")),
        (title, below) => title.clone().or_else(|| below.clone()),
    };
    // To Pandoc these are Markdown too.
    let title = title.map(|title| match pandoc {
        true => reader.line(&title),
        false => vec![Inline::Text(title)],
    });
    let mut first = Vec::new();
    if let Some(summary) = &front.summary {
        let name = Inline::Marked(Mark::Strong, vec![Inline::Text("Abstract".into())]);
        first.push(Block::Paragraph(vec![name]));
        for part in summary.split("\n\n").filter(|p| !p.trim().is_empty()) {
            first.push(Block::Paragraph(reader.line(part)));
        }
    }
    if front.contents {
        first.push(Block::contents());
    }
    let mut works = std::mem::take(&mut reader.works);
    let missing = std::mem::take(&mut reader.missing);
    let mut footnotes = std::mem::take(&mut reader.footnotes);
    let mut doc = Doc {
        title,
        byline: true,
        authors: front.authors,
        date: front.date,
        language: front.language,
        numbered: front.numbered,
        blocks,
        ..Default::default()
    };
    letters::settle(&mut doc);
    let above = settle_title(&mut doc);
    let titled = matches!(doc.blocks.first(), Some(Block::Heading { level: 0, .. }));
    let after = usize::from(titled);
    doc.blocks.splice(after..after, first);
    // Three to Pandoc, unless the file says.
    let levels = front.contents_depth.unwrap_or(3);
    doc.list_contents_to(levels.saturating_sub(above.into()));
    // Turning the page back with nothing after it would add an empty one.
    if matches!(doc.blocks.last(), Some(Block::Turn(_))) {
        doc.blocks.pop();
    }
    place_footnotes(&mut doc.blocks, &mut footnotes);
    settle_links(&mut doc, &works, pandoc, notes);
    for key in missing {
        notes.add(Kind::CitationMissing, key);
    }
    if !works.is_empty() && !std::mem::replace(&mut works.printed, true) {
        // Pandoc prints no heading over them, and people write their own.
        doc.blocks.push(Block::Bibliography {
            path: FILE.into(),
            style: String::new(),
            titled: !matches!(doc.blocks.last(), Some(Block::Heading { .. })),
            full: false,
        });
    }
    works.settle(&mut doc, pictures, notes);
    doc
}

/// What every kind of Markdown has here.
fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM
        | Options::ENABLE_DEFINITION_LIST
}

/// `text` with the files that Quarto would put in it, each named on a line
/// such as `{{< include method.qmd >}}`.
///
/// `read` counts them and how long they are, for a file may name itself.
fn with_included(
    text: &str,
    folder: &Path,
    read: &mut (usize, usize),
    notes: &mut Notes,
) -> String {
    const SIGN: &str = "{{< include ";
    if !text.contains(SIGN) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let name = line.trim().strip_prefix(SIGN);
        let Some(name) = name.and_then(|n| n.strip_suffix(">}}")) else {
            out.push_str(line);
            continue;
        };
        let name = name.trim().trim_matches(['"', '\'']);
        read.0 += 1;
        let room = read.0 <= 200 && read.1 < 20_000_000;
        let bytes = room.then(|| read_beside(folder, name)).flatten();
        match bytes.and_then(|b| crate::text(b).ok()) {
            Some(text) => {
                read.1 += text.len();
                out.push_str(&with_included(&text, folder, read, notes));
                out.push('\n');
            }
            None => notes.add(Kind::FileMissing, name),
        }
    }
    out
}

/// The settings at the start of a file, before anything else is known.
fn front_of(text: &str) -> String {
    let mut events = Parser::new_ext(text, Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
    if !matches!(events.next(), Some(Event::Start(Tag::MetadataBlock(_)))) {
        return String::new();
    }
    let words = events.map_while(|e| match e {
        Event::Text(t) => Some(t.to_string()),
        _ => None,
    });
    words.collect()
}

/// Whether a file is one of Obsidian's: it is in a vault, or has links in
/// two square brackets that are not also Markdown's.
fn is_vault(text: &str, folder: &Path) -> bool {
    let vault = |f: &Path| f.join(".obsidian").is_dir();
    let links = |line: &str| {
        outside_code(line, "[[").into_iter().any(|at| {
            let inside = &line[at + 2..];
            let end = inside.find([']', '[']).unwrap_or(0);
            let after = inside[end..].strip_prefix("]]");
            end > 0 && after.is_some_and(|after| !after.starts_with(['(', '[']))
        })
    };
    let mut code = Code::default();
    folder.ancestors().take(8).any(vault) || text.lines().any(|l| !code.holds(l) && links(l))
}

struct Reader<'a> {
    source: &'a str,
    /// With where each is in the source.
    events: Vec<(Event<'a>, Range<usize>)>,
    at: usize,
    depth: usize,
    /// Where the files are that it names, for one that is a file itself.
    folder: Option<&'a Path>,
    options: Options,
    pandoc: bool,
    /// Reads `@fig-quay` as a reference.
    names: bool,
    /// What the blocks between colons say of themselves, by their number.
    divs: Vec<Attributes>,
    pictures: &'a mut Pictures,
    notes: &'a mut Notes,
    footnotes: HashMap<String, Vec<Block>>,
    works: Works,
    /// Keys that name no work.
    missing: Vec<String>,
    /// The words of the last picture, which may be its caption, and the
    /// name of that or of the last equation.
    alt: Vec<Inline>,
    id: Option<String>,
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
        let e = self.events.get(self.at).map(|(e, _)| e.clone());
        self.at += 1;
        e
    }

    fn peek(&self) -> Option<&Event<'a>> {
        self.events.get(self.at).map(|(e, _)| e)
    }

    /// A line of Markdown from somewhere else than the text.
    fn line(&mut self, text: &str) -> Vec<Inline> {
        let words = text.replace('\n', " ");
        let mut other = Reader {
            source: &words,
            events: Parser::new_ext(&words, self.options)
                .into_offset_iter()
                .collect(),
            at: 0,
            depth: 0,
            divs: Vec::new(),
            footnotes: HashMap::new(),
            works: std::mem::take(&mut self.works),
            missing: std::mem::take(&mut self.missing),
            alt: Vec::new(),
            id: None,
            pictures: self.pictures,
            notes: self.notes,
            folder: self.folder,
            pandoc: self.pandoc,
            names: self.names,
            options: self.options,
        };
        let runs = match other.next() {
            Some(Event::Start(Tag::Paragraph)) => other.inlines(true),
            _ => vec![Inline::Text(words.clone())],
        };
        self.works = std::mem::take(&mut other.works);
        self.missing = std::mem::take(&mut other.missing);
        runs
    }

    /// What is said in curly brackets right after what was read last, which
    /// is then read too.
    fn attributes(&mut self, spaced: bool) -> Option<Attributes> {
        let end = self.events.get(self.at.checked_sub(1)?)?.1.end;
        let after = self.source.get(end..)?;
        let space = after.len() - after.trim_start_matches([' ', '\t']).len();
        if space > 0 && !spaced {
            return None;
        }
        let (read, length) = Attributes::read(&after[space..])?;
        let end = end + space + length;
        while let Some((event, range)) = self.events.get_mut(self.at) {
            let whole = range.end <= end;
            match event {
                Event::Text(_) if whole => {}
                // The rest of these words stays.
                Event::Text(t) if range.start < end => {
                    *t = self.source.get(end..range.end)?.to_string().into();
                    range.start = end;
                    break;
                }
                _ => break,
            }
            self.at += 1;
        }
        Some(read)
    }

    /// The works in the files that the settings name.
    fn read_works(&mut self, front: &FrontMatter) {
        for name in &front.bibliography {
            let text = self.beside(name).and_then(|b| crate::text(b).ok());
            let Some(text) = text else {
                self.notes.add(Kind::FileMissing, name.as_str());
                continue;
            };
            if name.to_ascii_lowercase().ends_with(".json") {
                self.works.add_csl(&text, self.notes);
            } else {
                self.works.add(&text, self.notes);
            }
        }
        self.works.all = front.cites_all;
        // Pandoc's own when a document names none.
        let csl = front.csl.as_deref().map(|csl| {
            let file = csl.rsplit(['/', '\\']).next().unwrap_or(csl);
            file.trim_end_matches(".csl")
        });
        self.works.csl = Some(csl.unwrap_or("chicago-author-date").into());
    }

    /// Blocks up to the end of the element they are in.
    fn blocks(&mut self) -> Vec<Block> {
        let mut out = Vec::new();
        self.depth += 1;
        while let Some(event) = self.peek() {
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
        gather(out, &self.divs, self.depth == 0, &mut self.works)
    }

    fn block(&mut self, tag: Tag<'a>, out: &mut Vec<Block>) {
        match tag {
            Tag::Paragraph => {
                let runs = self.inlines(true);
                self.paragraph(runs, out);
            }
            Tag::Heading {
                level, id, classes, ..
            } => {
                let body = self.inlines(true);
                let unnumbered = classes.iter().any(|c| &**c == "unnumbered");
                out.push(Block::Heading {
                    level: level as u8,
                    body,
                    label: id.map(|i| i.to_string()),
                    unnumbered,
                });
            }
            Tag::BlockQuote(kind) => {
                let mut body = self.blocks();
                let kind = kind.map(|k| match k {
                    BlockQuoteKind::Note => "note",
                    BlockQuoteKind::Tip => "tip",
                    BlockQuoteKind::Important => "important",
                    BlockQuoteKind::Warning => "warning",
                    BlockQuoteKind::Caution => "caution",
                });
                let Some(kind) = kind else {
                    out.push(Block::Quote(body));
                    return;
                };
                if !lines::take_title(&mut body) {
                    let name = Inline::Text(gather::capital(kind));
                    let name = Inline::Marked(Mark::Strong, vec![name]);
                    body.insert(0, Block::Paragraph(vec![name]));
                }
                out.push(Block::Boxed(kind.into(), body));
            }
            Tag::CodeBlock(kind) => {
                let mut text = self.words();
                let info = match &kind {
                    CodeBlockKind::Fenced(info) => info.trim(),
                    CodeBlockKind::Indented => "",
                };
                // ```{r} runs, and ```{.r} does not.
                let runs = info.starts_with('{') && !info.starts_with(['{', '.', '=', '#']);
                let runs = runs
                    || info
                        .strip_prefix('{')
                        .is_some_and(|i| i.starts_with(char::is_alphabetic));
                let language = info
                    .trim_start_matches(['{', '.'])
                    .split([' ', ',', '{', '}'])
                    .next()
                    .filter(|l| !l.is_empty())
                    .map(str::to_string);
                // For another kind of file than this.
                if self.pandoc && info.starts_with("{=") {
                    return;
                }
                if self.pandoc && runs {
                    let settings: Vec<&str> = text
                        .lines()
                        .take_while(|l| l.starts_with("#|") || l.starts_with("//|"))
                        .collect();
                    let hides = |s: &str| {
                        let s = s.replace(' ', "").to_ascii_lowercase();
                        s.contains("include=false") || s.contains("include:false")
                    };
                    if hides(info) || settings.iter().any(|s| hides(s)) {
                        return;
                    }
                    let start: usize = text
                        .split_inclusive('\n')
                        .take(settings.len())
                        .map(str::len)
                        .sum();
                    text.drain(..start);
                    self.notes.add(Kind::CodeRuns, "");
                    if text.trim().is_empty() {
                        return;
                    }
                }
                if language.as_deref() == Some("math") {
                    let maths = self.maths(&text);
                    out.push(Block::Math {
                        typst: maths,
                        label: None,
                    });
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
                    loose |= matches!(self.peek(), Some(Event::Start(Tag::Paragraph)));
                    items.push(self.blocks());
                }
                out.push(Block::List {
                    start,
                    form: Form::default(),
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
                        let body = self.inlines(true);
                        let body = if body.is_empty() {
                            Vec::new()
                        } else {
                            vec![Block::Paragraph(body)]
                        };
                        row.push(Cell::new(body));
                    }
                    if part == Tag::TableHead {
                        // Some writers leave the header empty on purpose.
                        if row.iter().any(|c| !c.blocks.is_empty()) {
                            table.header.push(row);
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
            Tag::MetadataBlock(_) => _ = self.words(),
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
                // To Pandoc a picture's words are its caption.
                Inline::Picture(picture)
                    if (self.pandoc || self.id.is_some()) && !self.alt.is_empty() =>
                {
                    Block::Figure {
                        content: Box::new(Block::Picture(picture)),
                        caption: Some(std::mem::take(&mut self.alt)),
                        label: self.id.take(),
                        kind: None,
                        across: false,
                    }
                }
                Inline::Picture(picture) => Block::Picture(picture),
                Inline::DisplayMath(m) => Block::Math {
                    typst: m,
                    label: self.id.take(),
                },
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
                out.push(Block::Figure {
                    content: Box::new(Block::Picture(picture)),
                    caption: Some(caption).filter(|c| !c.is_empty()),
                    label: self.id.take(),
                    kind: None,
                    across: false,
                });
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
        self.id = None;
        while let Some(event) = self.peek() {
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
                    self.id = self.attributes(true).and_then(|a| a.id);
                }
                Event::SoftBreak => runs.push(Inline::Text(" ".into())),
                Event::HardBreak => runs.push(Inline::LineBreak),
                Event::TaskListMarker(done) => runs.push(tick_box(done)),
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
                        self.attributes(false);
                        if matches!(link_type, LinkType::WikiLink { .. }) {
                            // With no words of its own it shows as Obsidian's.
                            let body = match &body[..] {
                                [Inline::Text(t)] if **t == *dest_url => {
                                    let words = t.trim_start_matches('#').replace('#', " > ");
                                    vec![Inline::Text(words)]
                                }
                                _ => body,
                            };
                            // Only a heading of this note is in the document.
                            match dest_url.strip_prefix('#') {
                                Some(heading) => runs.push(Inline::Link {
                                    url: format!("#{}", github_slug(heading)),
                                    body,
                                }),
                                None => body.into_iter().for_each(|i| runs.push(i)),
                            }
                            continue;
                        }
                        let url = if link_type == LinkType::Email {
                            format!("mailto:{dest_url}")
                        } else {
                            dest_url.to_string()
                        };
                        runs.push(Inline::Link { url, body });
                    }
                    Tag::Image {
                        link_type,
                        dest_url,
                        title,
                        ..
                    } => {
                        let words = self.inlines(true);
                        let mut alt = plain(&words);
                        let said = self.attributes(false).unwrap_or_default();
                        let mut wide = said.width();
                        let in_vault = matches!(link_type, LinkType::WikiLink { .. });
                        if in_vault {
                            // Its name again, or how wide it is.
                            wide = width(alt.split('x').next().unwrap_or_default());
                            alt = String::new();
                        }
                        if let Some(own) = said.get("fig-alt").or_else(|| said.get("alt")) {
                            alt = own.to_string();
                        }
                        let mut picture = self.picture(&dest_url, &alt);
                        if let Inline::Picture(p) = &mut picture {
                            p.width = wide;
                        }
                        self.alt = if in_vault { Vec::new() } else { words };
                        self.id = said.id;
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
        let mut marks = marks::Marks {
            pandoc: self.pandoc,
            names: self.names,
            works: &self.works,
            missing: &mut self.missing,
        };
        marks.read(runs.take())
    }

    /// The picture at `url`, or what stands in for one Quoin cannot bring.
    fn beside(&self, name: &str) -> Option<Vec<u8>> {
        read_beside(self.folder?, name)
    }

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
            // Obsidian keeps them in a folder of their own, and says only
            // what they are called.
            let folders = ["", "attachments/", "assets/", "images/", "media/"];
            folders
                .iter()
                .find_map(|f| self.beside(&format!("{f}{url}")))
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
                width: None,
                side: Align::Auto,
                chart: None,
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
                        unnumbered: false,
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
pub(crate) fn read_beside(folder: &Path, url: &str) -> Option<Vec<u8>> {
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

/// A document that starts with the only heading of level 1 has that for its
/// title, unless the front matter gives it another. The sections under it
/// start at level 1.
///
/// Answers how many levels the headings went up by.
fn settle_title(doc: &mut Doc) -> u8 {
    let top = doc
        .blocks
        .iter()
        .filter(|b| matches!(b, Block::Heading { level: 1, .. }))
        .count();
    if let Some(Block::Heading { level: 1, body, .. }) = doc.blocks.first()
        && top == 1
        && doc
            .title
            .as_ref()
            .is_none_or(|t| plain(t).trim().eq_ignore_ascii_case(plain(body).trim()))
    {
        // It stays among the blocks, for the notes in it and links to it.
        doc.title = None;
        if let Some(Block::Heading { level, .. }) = doc.blocks.first_mut() {
            *level = 0;
        }
    } else if doc.title.is_none() {
        return 0;
    }
    let mut levels: Vec<&mut u8> = on_page_mut(&mut doc.blocks)
        .filter_map(|b| match b {
            Block::Heading { level, .. } if *level > 0 => Some(level),
            _ => None,
        })
        .collect();
    let above = levels.iter().map(|l| **l).min().unwrap_or(1) - 1;
    for level in &mut levels {
        **level -= above;
    }
    above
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
fn settle_links(doc: &mut Doc, works: &Works, pandoc: bool, notes: &mut Notes) {
    let blocks = &mut doc.blocks;
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut taken: HashSet<String> = works.keys().map(str::to_string).collect();
    let mut free = |name: &str| {
        let base = label_name(name);
        let mut label = base.clone();
        let mut n = 2;
        while !taken.insert(label.clone()) {
            label = format!("{base}-{n}");
            n += 1;
        }
        label
    };
    // What headings say, and whether they have a number to refer to.
    let mut headings: HashMap<String, (Vec<Inline>, bool)> = HashMap::new();
    let numbered = doc.numbered;
    each_heading(blocks, &mut |body, label, plain_one| {
        let slug = label.clone().unwrap_or_else(|| github_slug(&plain(body)));
        let n = seen.entry(slug.clone()).or_default();
        let name = if *n == 0 { slug } else { format!("{slug}-{n}") };
        *n += 1;
        let words = body
            .iter()
            .filter(|r| !matches!(r, Inline::Footnote { .. }));
        headings.insert(
            name.clone(),
            (words.cloned().collect(), numbered && !plain_one),
        );
        names.push(name);
    });
    let mut labels: HashMap<String, String> = HashMap::new();
    for name in &names {
        labels.insert(name.clone(), free(name));
    }
    let mut equations = false;
    each_name(blocks, &mut |name, of_maths| {
        equations |= of_maths;
        let label = free(name);
        labels
            .entry(std::mem::replace(name, label.clone()))
            .or_insert(label);
    });
    let mut used = HashSet::new();
    each_runs(blocks, &mut |runs| {
        each_run(runs, &mut |run| {
            if let Inline::Reference(name, _) = run {
                match (labels.get(name.as_str()), headings.get(name.as_str())) {
                    (Some(label), Some((words, false))) => {
                        used.insert(name.clone());
                        *run = Inline::Jump {
                            label: label.clone(),
                            body: words.clone(),
                            page: false,
                        };
                    }
                    (Some(label), _) => {
                        used.insert(name.clone());
                        name.clone_from(label);
                    }
                    (None, _) if !pandoc => *run = Inline::Text(format!("@{name}")),
                    (None, _) => {
                        notes.add(Kind::ReferenceMissing, name.as_str());
                        *run = Inline::Text("??".into());
                    }
                }
                return;
            }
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
                    *run = Inline::Jump {
                        label,
                        body: words,
                        page: false,
                    };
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
    each_heading(blocks, &mut |_, label, _| {
        *label = names
            .next()
            .filter(|n| used.contains(n))
            .and_then(|n| labels.get(&n).cloned());
    });
    if equations {
        doc.equations = Equations::Labelled;
    }
}

/// Runs in the place of one.
fn only_words(mut words: Vec<Inline>) -> Inline {
    if words.len() == 1 {
        words.remove(0)
    } else {
        Inline::Text(plain(&words))
    }
}

/// Calls `f` with the label of every figure and equation, and whether it is
/// an equation's.
fn each_name(blocks: &mut [Block], f: &mut dyn FnMut(&mut String, bool)) {
    for b in blocks {
        match b {
            Block::Figure {
                label: Some(label), ..
            } => f(label, false),
            Block::Math {
                label: Some(label), ..
            } => f(label, true),
            Block::Quote(body) | Block::Boxed(_, body) => each_name(body, f),
            Block::List { items, .. } => items.iter_mut().for_each(|i| each_name(i, f)),
            Block::Terms(items) => items.iter_mut().for_each(|(_, m)| each_name(m, f)),
            _ => {}
        }
    }
}

/// Takes the words of a heading, its label and whether it has no number.
type OfHeading<'a> = dyn FnMut(&[Inline], &mut Option<String>, bool) + 'a;

/// Calls `f` on every heading.
fn each_heading(blocks: &mut [Block], f: &mut OfHeading) {
    for b in blocks {
        match b {
            Block::Heading {
                body,
                label,
                unnumbered,
                ..
            } => f(body, label, *unnumbered),
            Block::Quote(body) | Block::Boxed(_, body) => each_heading(body, f),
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
