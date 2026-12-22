// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! EPUB 3 books, written from Typst's HTML document. A reading app lays
//! the text out itself, at the size and in the font its reader chose, so
//! this keeps what the text says and how it is structured, and leaves the
//! page behind.
//!
//! An .epub is a zip of XHTML files with a list of them. The document
//! becomes one file for each top heading, which is how reading apps
//! remember where they were, with the footnotes in a file of their own.
//! Links are pointed at whichever file their target went to. Pictures come
//! out of the text into files, and maths stays MathML.
//!
//! The package says what it knows about how accessible the book is
//! (whether every picture has alt text, say). It does not claim to meet
//! EPUB Accessibility: that takes a person's check.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write};

use typst::comemo::Track;
use typst::foundations::{Datetime, Smart};
use typst::model::{Document, LateLinkResolver};
use typst_html::{HtmlDocument, HtmlElement, HtmlFrame, HtmlNode};

use crate::dom::{attr, data_uri, dividing_level, embedded, escape, figure_alt, tag, text_of};

/// Writes `document` as the bytes of an .epub file. `now` is the moment
/// it was made, which the format asks for.
pub fn epub(document: &HtmlDocument, now: Option<Datetime>) -> Result<Vec<u8>, String> {
    let root = document.root();
    let body = child(root, "body").ok_or("the document has no body")?;
    let divides = dividing_level(root);
    let chapters = chapters(&body.children, divides);

    let mut places = HashMap::new();
    for (i, chapter) in chapters.iter().enumerate() {
        for node in &chapter.nodes {
            note_ids(node, i, &mut places);
        }
    }
    let mut book = Book {
        document,
        places,
        divides,
        at: 0,
        page: Page::default(),
        pictures: Vec::new(),
        contents: Vec::new(),
        ids: 0,
        frames: 0,
        undescribed: false,
        maths: false,
        figure_alt: None,
    };
    let pages: Vec<Page> = chapters
        .iter()
        .enumerate()
        .map(|(i, chapter)| {
            book.at = i;
            book.page = Page::default();
            for node in &chapter.nodes {
                book.node(node, Around::default());
            }
            std::mem::take(&mut book.page)
        })
        .collect();
    book.package(root, &chapters, &pages, now)
}

fn child<'a>(el: &'a HtmlElement, name: &str) -> Option<&'a HtmlElement> {
    el.children.iter().find_map(|c| match c {
        HtmlNode::Element(e) if tag(e) == name => Some(e),
        _ => None,
    })
}

/// One file of the book.
struct Chapter<'a> {
    nodes: Vec<&'a HtmlNode>,
    /// Its heading, which becomes the file's title.
    title: Option<String>,
}

/// Splits the body where a heading of the level that `divides` it starts,
/// and before the footnotes.
fn chapters(nodes: &[HtmlNode], divides: u8) -> Vec<Chapter<'_>> {
    let divides = format!("h{divides}");
    let mut out: Vec<Chapter> = vec![Chapter {
        nodes: Vec::new(),
        title: None,
    }];
    for node in nodes {
        if let HtmlNode::Element(el) = node {
            let heading = tag(el) == divides;
            if heading || attr(el, "role") == Some("doc-endnotes") {
                out.push(Chapter {
                    nodes: Vec::new(),
                    title: heading.then(|| text_of(el).trim().to_owned()),
                });
            }
        }
        out.last_mut().unwrap().nodes.push(node);
    }
    out.retain(|c| c.nodes.iter().any(|n| shows(n)));
    if out.is_empty() {
        // An empty document is still a book with one empty page.
        out.push(Chapter {
            nodes: Vec::new(),
            title: None,
        });
    }
    out
}

/// Whether a node puts anything on the page.
fn shows(node: &HtmlNode) -> bool {
    match node {
        HtmlNode::Tag(_) => false,
        HtmlNode::Text(text, _) => !text.trim().is_empty(),
        HtmlNode::Frame(_) => true,
        HtmlNode::Element(el) => {
            let name = tag(el);
            !DROPPED.contains(&name.as_str())
                && (matches!(name.as_str(), "img" | "hr") || el.children.iter().any(shows))
        }
    }
}

/// Which file each link target is in.
fn note_ids(node: &HtmlNode, chapter: usize, places: &mut HashMap<String, usize>) {
    match node {
        HtmlNode::Element(el) => {
            if let Some(id) = attr(el, "id") {
                places.entry(id.to_owned()).or_insert(chapter);
            }
            for c in &el.children {
                note_ids(c, chapter, places);
            }
        }
        HtmlNode::Frame(frame) => {
            for id in frame
                .id
                .iter()
                .chain(frame.anchors.iter().map(|(_, id)| id))
            {
                places.entry(id.to_string()).or_insert(chapter);
            }
        }
        _ => {}
    }
}

fn file_name(chapter: usize) -> String {
    format!("text-{:03}.xhtml", chapter + 1)
}

/// Elements a book cannot hold: they need a script, the network or another
/// program. Typst writes none of them itself; `html.elem` can.
const DROPPED: &[&str] = &[
    "script", "noscript", "style", "link", "meta", "base", "template", "iframe", "object", "embed",
    "canvas", "audio", "video", "source", "track", "form", "input", "button", "select", "textarea",
];

const VOID: &[&str] = &["area", "br", "col", "hr", "img", "wbr"];

/// What the element being written stands inside.
#[derive(Clone, Copy, Default)]
struct Around {
    /// Inside a contents list, whose heading is not one of the book's.
    contents: bool,
    /// Inside a footnote's mark in the text.
    mark: bool,
}

/// One file being written.
#[derive(Default)]
struct Page {
    xhtml: String,
    maths: bool,
    drawing: bool,
}

struct Picture {
    name: String,
    mime: &'static str,
    bytes: Vec<u8>,
}

/// A line of the book's contents.
struct Entry {
    level: u8,
    text: String,
    href: String,
}

struct Book<'a> {
    document: &'a HtmlDocument,
    /// The chapter each id is in.
    places: HashMap<String, usize>,
    /// The heading level chapters start at.
    divides: u8,
    /// The chapter being written.
    at: usize,
    page: Page,
    pictures: Vec<Picture>,
    contents: Vec<Entry>,
    /// Ids given to headings that had none.
    ids: usize,
    frames: usize,
    /// A picture or a drawing came without a description.
    undescribed: bool,
    maths: bool,
    /// The alt text of the figure being written, for what is drawn in it.
    figure_alt: Option<String>,
}

impl Book<'_> {
    fn node(&mut self, node: &HtmlNode, around: Around) {
        match node {
            HtmlNode::Tag(_) => {
                if let Some(alt) = figure_alt(node) {
                    self.figure_alt = Some(alt);
                }
            }
            HtmlNode::Text(text, _) => self.page.xhtml.push_str(&escape(text)),
            HtmlNode::Element(el) => self.element(el, around),
            HtmlNode::Frame(frame) => self.frame(frame),
        }
    }

    fn element(&mut self, el: &HtmlElement, mut around: Around) {
        let name = tag(el);
        if DROPPED.contains(&name.as_str()) || !is_name(&name) {
            return;
        }
        if name == "img" {
            self.picture(el);
            return;
        }
        let role = attr(el, "role");
        around.contents |= role == Some("doc-toc");
        around.mark |= role == Some("doc-noteref");

        // What the plain attributes do not say.
        let mut more = String::new();
        match name.as_str() {
            "math" => {
                self.page.maths = true;
                self.maths = true;
                more.push_str(" xmlns=\"http://www.w3.org/1998/Math/MathML\"");
            }
            "svg" => {
                self.page.drawing = true;
                self.undescribed = true;
                if attr(el, "xmlns").is_none() {
                    more.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
                }
            }
            "a" if around.mark => more.push_str(" epub:type=\"noteref\""),
            "section" if role == Some("doc-endnotes") => more.push_str(" epub:type=\"endnotes\""),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if !around.contents => {
                let text = text_of(el);
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let id = match attr(el, "id") {
                    Some(id) => id.to_owned(),
                    None => {
                        let id = loop {
                            self.ids += 1;
                            let id = format!("heading-{}", self.ids);
                            if !self.places.contains_key(&id) {
                                break id;
                            }
                        };
                        let _ = write!(more, " id=\"{id}\"");
                        id
                    }
                };
                if !text.is_empty() {
                    self.contents.push(Entry {
                        // The document's title sits beside its chapters,
                        // not over them.
                        level: (name.as_bytes()[1] - b'0').max(self.divides),
                        text,
                        href: format!("{}#{id}", file_name(self.at)),
                    });
                }
            }
            _ => {}
        }

        let _ = write!(self.page.xhtml, "<{name}{more}");
        for (key, value) in &el.attrs.0 {
            let key = key.resolve();
            let key = key.as_str();
            // Handlers are scripts, which a book does not run.
            if !is_name(key) || key.starts_with("on") {
                continue;
            }
            let value = if key == "href" && name == "a" {
                match self.link(value) {
                    Some(href) => href,
                    None => continue,
                }
            } else {
                value.to_string()
            };
            let _ = write!(self.page.xhtml, " {key}=\"{}\"", escape(&value));
        }
        if VOID.contains(&name.as_str()) {
            self.page.xhtml.push_str("/>");
            return;
        }
        self.page.xhtml.push('>');
        for c in &el.children {
            self.node(c, around);
        }
        if name == "figure" {
            self.figure_alt = None;
        }
        let _ = write!(self.page.xhtml, "</{name}>");
    }

    /// Where a link goes once its target has a file. Links to files beside
    /// the document lead nowhere from inside a book, so they lose their
    /// address and keep their text.
    fn link(&self, href: &str) -> Option<String> {
        if let Some(id) = href.strip_prefix('#') {
            let chapter = *self.places.get(id)?;
            return Some(if chapter == self.at {
                href.to_owned()
            } else {
                format!("{}{href}", file_name(chapter))
            });
        }
        let scheme = href.split_once(':')?.0.to_ascii_lowercase();
        matches!(scheme.as_str(), "http" | "https" | "mailto" | "tel").then(|| address(href))
    }

    fn picture(&mut self, el: &HtmlElement) {
        let alt = attr(el, "alt");
        let src = attr(el, "src").unwrap_or("");
        let found = data_uri(src)
            .map(|(ext, bytes)| {
                let mime = match ext {
                    "png" => "image/png",
                    "gif" => "image/gif",
                    _ => "image/jpeg",
                };
                (ext, mime, bytes)
            })
            .or_else(|| Some(("svg", "image/svg+xml", embedded(src, "image/svg+xml")?)))
            .or_else(|| Some(("webp", "image/webp", embedded(src, "image/webp")?)));
        let Some((ext, mime, bytes)) = found else {
            // A picture on the web, or in a format books do not have.
            let _ = write!(self.page.xhtml, "<em>{}</em>", escape(alt.unwrap_or("")));
            return;
        };
        self.undescribed |= alt.is_none_or(|a| a.trim().is_empty());
        let name = match self.pictures.iter().find(|p| p.bytes == bytes) {
            Some(same) => same.name.clone(),
            None => {
                let name = format!("pictures/picture-{}.{ext}", self.pictures.len() + 1);
                self.pictures.push(Picture {
                    name: name.clone(),
                    mime,
                    bytes,
                });
                name
            }
        };
        let _ = write!(self.page.xhtml, "<img src=\"{name}\"");
        for (key, value) in &el.attrs.0 {
            let key = key.resolve();
            if matches!(
                key.as_str(),
                "alt" | "id" | "class" | "style" | "title" | "width" | "height" | "role"
            ) {
                let _ = write!(self.page.xhtml, " {}=\"{}\"", key.as_str(), escape(value));
            }
        }
        self.page.xhtml.push_str("/>");
    }

    /// Something Typst drew, as a drawing in the text.
    fn frame(&mut self, frame: &HtmlFrame) {
        self.page.drawing = true;
        self.frames += 1;
        let resolver = LateLinkResolver::new(None, self.document.introspector().as_ref());
        let svg = typst_svg::svg_in_html(
            &frame.inner,
            frame.text_size,
            false,
            frame.id.as_deref(),
            &frame.css.to_inline().to_string(),
            &frame.anchors,
            resolver.track(),
        );
        let svg = self.settle(&svg);
        match &self.figure_alt {
            Some(alt) => {
                let said = format!("<svg role=\"img\" aria-label=\"{}\"", escape(alt));
                self.page.xhtml.push_str(&svg.replacen("<svg", &said, 1));
            }
            None => {
                self.undescribed = true;
                self.page.xhtml.push_str(&svg);
            }
        }
    }

    /// Makes a drawing's own ids its alone, since two drawings with the
    /// same letter in them name it alike, and points its links at the
    /// files their targets are in.
    fn settle(&self, svg: &str) -> String {
        let mut out = String::with_capacity(svg.len());
        let mut rest = svg;
        // Every id and every use of one sits straight after one of these.
        while let Some((at, found)) = ["id=\"", "href=\"#", "url(#"]
            .iter()
            .filter_map(|p| rest.find(p).map(|at| (at, *p)))
            .min()
        {
            let start = at + found.len();
            let end = rest[start..]
                .find(['"', ')'])
                .map_or(rest.len(), |n| start + n);
            let id = &rest[start..end];
            let hash = found.len() - usize::from(found.ends_with('#'));
            out.push_str(&rest[..at + hash]);
            match self.places.get(id) {
                Some(chapter) if found == "href=\"#" && *chapter != self.at => {
                    let _ = write!(out, "{}#{id}", file_name(*chapter));
                }
                known => {
                    out.push_str(&found[hash..]);
                    if known.is_none() {
                        let _ = write!(out, "drawing-{}-", self.frames);
                    }
                    out.push_str(id);
                }
            }
            rest = &rest[end..];
        }
        out.push_str(rest);
        out
    }

    fn package(
        self,
        root: &HtmlElement,
        chapters: &[Chapter],
        pages: &[Page],
        now: Option<Datetime>,
    ) -> Result<Vec<u8>, String> {
        use zip::CompressionMethod::{Deflated, Stored};
        use zip::write::SimpleFileOptions;
        let info = self.document.info();
        let title = info
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .or(self.contents.first().map(|e| e.text.as_str()))
            .unwrap_or("Untitled")
            .to_owned();
        let lang = escape(attr(root, "lang").unwrap_or("en"));
        let rtl = attr(root, "dir") == Some("rtl");
        let html = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{lang}\" xml:lang=\"{lang}\"{}>",
            if rtl { " dir=\"rtl\"" } else { "" }
        );

        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let mut put = |name: &str, bytes: &[u8], method| -> Result<(), String> {
            zip.start_file(
                name,
                SimpleFileOptions::default().compression_method(method),
            )
            .map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };
        // First and as it is, so the file can be told from any other zip.
        put("mimetype", b"application/epub+zip", Stored)?;
        put("META-INF/container.xml", CONTAINER.as_bytes(), Deflated)?;

        let mut manifest = String::from(
            "<item id=\"contents\" href=\"contents.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/><item id=\"look\" href=\"book.css\" media-type=\"text/css\"/>",
        );
        let mut spine = String::new();
        for (i, (chapter, page)) in chapters.iter().zip(pages).enumerate() {
            let name = file_name(i);
            let heading = chapter.title.as_deref().filter(|t| !t.is_empty());
            let file = format!(
                "{html}<head><title>{}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"book.css\"/></head><body>{}</body></html>\n",
                escape(heading.unwrap_or(&title)),
                page.xhtml
            );
            put(&format!("book/{name}"), file.as_bytes(), Deflated)?;
            let has: Vec<&str> = [(page.maths, "mathml"), (page.drawing, "svg")]
                .into_iter()
                .filter_map(|(has, what)| has.then_some(what))
                .collect();
            let has = if has.is_empty() {
                String::new()
            } else {
                format!(" properties=\"{}\"", has.join(" "))
            };
            let _ = write!(
                manifest,
                "<item id=\"text-{i}\" href=\"{name}\" media-type=\"application/xhtml+xml\"{has}/>"
            );
            let _ = write!(spine, "<itemref idref=\"text-{i}\"/>");
        }
        for (i, picture) in self.pictures.iter().enumerate() {
            put(&format!("book/{}", picture.name), &picture.bytes, Stored)?;
            let _ = write!(
                manifest,
                "<item id=\"picture-{i}\" href=\"{}\" media-type=\"{}\"/>",
                picture.name, picture.mime
            );
        }
        let mut look = LOOK.to_owned();
        if self.maths {
            // Typst's rules for laying out maths, which it puts in the head.
            // Reading apps and checkers may not know the "any case" flag,
            // and Typst always writes these values in small letters.
            let styles = child(root, "head").into_iter().flat_map(|h| &h.children);
            for style in styles {
                if let HtmlNode::Element(style) = style
                    && tag(style) == "style"
                {
                    look.push_str(&text_of(style).replace("\" i]", "\"]"));
                }
            }
        }
        put("book/book.css", look.as_bytes(), Deflated)?;

        let list = if self.contents.is_empty() {
            format!(
                "<ol><li><a href=\"{}\">{}</a></li></ol>",
                file_name(0),
                escape(&title)
            )
        } else {
            contents_list(&self.contents)
        };
        let contents = format!(
            "{html}<head><title>{0}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"book.css\"/></head><body><nav epub:type=\"toc\" role=\"doc-toc\"><h1>{0}</h1>{list}</nav></body></html>\n",
            escape(&title)
        );
        put("book/contents.xhtml", contents.as_bytes(), Deflated)?;

        let mut meta = String::new();
        let _ = write!(
            meta,
            "<dc:identifier id=\"book\">urn:uuid:{}</dc:identifier><dc:title>{}</dc:title><dc:language>{lang}</dc:language>",
            self.identifier(pages),
            escape(&title)
        );
        for author in &info.author {
            let _ = write!(meta, "<dc:creator>{}</dc:creator>", escape(author));
        }
        if let Some(about) = &info.description {
            let _ = write!(meta, "<dc:description>{}</dc:description>", escape(about));
        }
        for word in &info.keywords {
            let _ = write!(meta, "<dc:subject>{}</dc:subject>", escape(word));
        }
        if let Smart::Custom(Some(date)) = &info.date
            && let (Some(y), Some(m), Some(d)) = (date.year(), date.month(), date.day())
        {
            let _ = write!(meta, "<dc:date>{y:04}-{m:02}-{d:02}</dc:date>");
        }
        let _ = write!(
            meta,
            "<meta property=\"dcterms:modified\">{}</meta>",
            moment(now)
        );
        self.accessibility(pages, &mut meta);

        let direction = if rtl {
            " page-progression-direction=\"rtl\""
        } else {
            ""
        };
        let package = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"book\" xml:lang=\"{lang}\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{meta}</metadata><manifest>{manifest}</manifest><spine{direction}>{spine}</spine></package>\n"
        );
        put("book/package.opf", package.as_bytes(), Deflated)?;
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }

    /// The same for every export of a book with the same title and authors,
    /// so a reading app takes a new one for a new version. A book with no
    /// title goes by its text.
    fn identifier(&self, pages: &[Page]) -> String {
        let info = self.document.info();
        let hash = match &info.title {
            Some(title) => typst::utils::hash128(&(title.as_str(), &info.author)),
            None => {
                let text: Vec<&str> = pages.iter().map(|p| p.xhtml.as_str()).collect();
                typst::utils::hash128(&text)
            }
        };
        // Version 8, "made some other way", and the usual variant.
        let bits = (hash & !(0xF << 76) & !(0x3 << 62)) | (0x8 << 76) | (0x2 << 62);
        let hex = format!("{bits:032x}");
        format!(
            "{}-{}-{}-{}-{}",
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..]
        )
    }

    /// What libraries and shops show about how a book can be read.
    fn accessibility(&self, pages: &[Page], meta: &mut String) {
        let seen = !self.pictures.is_empty() || pages.iter().any(|p| p.drawing);
        let mut say = |property: &str, value: &str| {
            let _ = write!(meta, "<meta property=\"schema:{property}\">{value}</meta>");
        };
        say("accessMode", "textual");
        if seen {
            say("accessMode", "visual");
            say("accessModeSufficient", "textual,visual");
        }
        if !self.undescribed {
            say("accessModeSufficient", "textual");
        }
        for (has, feature) in [
            (true, "readingOrder"),
            (true, "displayTransformability"),
            (!self.contents.is_empty(), "structuralNavigation"),
            (!self.contents.is_empty(), "tableOfContents"),
            (seen && !self.undescribed, "alternativeText"),
            (self.maths, "MathML"),
        ] {
            if has {
                say("accessibilityFeature", feature);
            }
        }
        // A GIF may flash; nothing else here moves or makes a sound.
        let moves = self.pictures.iter().any(|p| p.mime == "image/gif");
        say(
            "accessibilityHazard",
            if moves { "unknown" } else { "none" },
        );
    }
}

/// Nested lists of the headings. A level that is skipped nests one deep,
/// since a list cannot hold a list with nothing above it.
fn contents_list(entries: &[Entry]) -> String {
    let mut out = String::from("<ol>");
    let mut open: Vec<u8> = Vec::new();
    for entry in entries {
        while open.last().is_some_and(|&level| level > entry.level) && open.len() > 1 {
            out.push_str("</li></ol>");
            open.pop();
        }
        match open.last() {
            None => open.push(entry.level),
            Some(&level) if level < entry.level => {
                out.push_str("<ol>");
                open.push(entry.level);
            }
            Some(_) => {
                out.push_str("</li>");
                *open.last_mut().unwrap() = entry.level;
            }
        }
        let _ = write!(
            out,
            "<li><a href=\"{}\">{}</a>",
            escape(&entry.href),
            escape(&entry.text)
        );
    }
    for _ in open {
        out.push_str("</li></ol>");
    }
    out
}

fn moment(now: Option<Datetime>) -> String {
    let part = |of: fn(&Datetime) -> Option<u8>| now.as_ref().and_then(of);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        now.as_ref().and_then(Datetime::year).unwrap_or(1970),
        part(Datetime::month).unwrap_or(1),
        part(Datetime::day).unwrap_or(1),
        part(Datetime::hour).unwrap_or(0),
        part(Datetime::minute).unwrap_or(0),
        part(Datetime::second).unwrap_or(0)
    )
}

/// Whether XML takes `name` for an element or attribute.
fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A web address with the characters addresses may not hold written as
/// codes. Browsers forgive them; book checkers do not.
fn address(href: &str) -> String {
    let mut out = String::with_capacity(href.len());
    for c in href.trim().chars() {
        if c.is_control()
            || matches!(
                c,
                ' ' | '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}'
            )
        {
            let _ = write!(out, "%{:02X}", c as u32);
        } else {
            out.push(c);
        }
    }
    out
}

const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book/package.opf" media-type="application/oebps-package+xml"/></rootfiles></container>
"#;

/// As little as reads well: the font, size and colours stay the reader's.
const LOOK: &str = "\
h1, h2, h3, h4, h5, h6 { break-after: avoid; line-height: 1.25; }
img, svg { max-width: 100%; }
img { height: auto; }
figure { margin: 1em 0; break-inside: avoid; }
figcaption { margin-top: 0.5em; font-size: 0.9em; }
table { border-collapse: collapse; margin: 1em 0; }
th, td { border: 1px solid; padding: 0.3em 0.6em; text-align: start; vertical-align: top; }
pre { white-space: pre-wrap; }
blockquote { margin: 1em 1.5em; }
sup, sub { line-height: 0; }
nav ol { list-style: none; }
";
