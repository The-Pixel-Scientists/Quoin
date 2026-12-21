// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Word documents (#24), written from Typst's HTML document rather than
//! from the source, so what a template computes (numbering, generated
//! text, footnote marks) comes across as the reader sees it. The page
//! layout does not: Word lays out the text itself, with its own styles
//! named as Word expects (Heading 1, Title, List Paragraph, Caption), so
//! a house template in Word can restyle it.
//!
//! A .docx is a zip of a few XML parts. Quoin writes only what it needs:
//! the document, its styles, list numbering, links and pictures.

use std::fmt::Write as _;
use std::io::{Cursor, Write};

use base64::Engine as _;
use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

/// Writes `document` as the bytes of a .docx file.
pub fn docx(document: &HtmlDocument) -> Result<Vec<u8>, String> {
    let mut w = Writer::default();
    w.block(document.root());
    w.finish_paragraph();
    w.package()
}

/// The abstract numberings in numbering.xml, by id.
#[derive(Clone, Copy)]
enum ListKind {
    Bullet = 0,
    Number = 1,
    /// `list-style-type: none`, as Typst's outline writes: the text
    /// carries its own numbers, so Word only indents.
    Plain = 2,
}

#[derive(Clone, Copy, Default)]
struct RunStyle {
    bold: bool,
    italic: bool,
    code: bool,
    sup: bool,
    sub: bool,
    strike: bool,
    underline: bool,
}

struct Paragraph {
    style: Option<&'static str>,
    /// List numbering instance and level.
    number: Option<(usize, usize)>,
    xml: String,
    /// The run properties of the last run, so text in the same style joins it.
    last: Option<String>,
}

#[derive(Default)]
struct Writer {
    body: String,
    paragraph: Option<Paragraph>,
    /// Lists being written: numbering instance of each, innermost last.
    lists: Vec<usize>,
    /// Numbering instances, by the abstract numbering each follows.
    nums: Vec<ListKind>,
    /// Relationships beyond the fixed ones: (id, kind, target, external).
    rels: Vec<(String, &'static str, String, bool)>,
    media: Vec<(String, Vec<u8>)>,
    title: Option<String>,
    /// Inside <pre>: keep line breaks and spaces.
    pre: bool,
    /// The style for paragraphs started here, such as inside a figure.
    pending_style: Option<&'static str>,
    pictures: usize,
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Control characters other than tab and newline are not allowed in XML.
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

fn attr<'a>(el: &'a HtmlElement, name: &str) -> Option<&'a str> {
    el.attrs
        .0
        .iter()
        .find(|(k, _)| k.resolve().as_str() == name)
        .map(|(_, v)| v.as_str())
}

fn tag(el: &HtmlElement) -> String {
    el.tag.resolve().as_str().to_ascii_lowercase()
}

const BLOCK_TAGS: &[&str] = &[
    "html",
    "head",
    "body",
    "main",
    "article",
    "section",
    "div",
    "header",
    "footer",
    "nav",
    "aside",
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "figure",
    "figcaption",
    "blockquote",
    "pre",
    "hr",
    "dl",
    "dt",
    "dd",
];

impl Writer {
    fn start_paragraph(&mut self, style: Option<&'static str>) {
        self.finish_paragraph();
        let number = match (style, self.lists.last()) {
            (Some("ListParagraph"), Some(&num)) => Some((num, self.lists.len() - 1)),
            _ => None,
        };
        self.paragraph = Some(Paragraph {
            style,
            number,
            xml: String::new(),
            last: None,
        });
    }

    fn finish_paragraph(&mut self) {
        let Some(p) = self.paragraph.take() else {
            return;
        };
        self.body.push_str("<w:p>");
        if p.style.is_some() || p.number.is_some() {
            self.body.push_str("<w:pPr>");
            if let Some(style) = p.style {
                let _ = write!(self.body, "<w:pStyle w:val=\"{style}\"/>");
            }
            if let Some((num, level)) = p.number {
                let _ = write!(
                    self.body,
                    "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr>",
                    level.min(8),
                    num
                );
            }
            self.body.push_str("</w:pPr>");
        }
        self.body.push_str(&p.xml);
        self.body.push_str("</w:p>");
    }

    /// The paragraph inline content goes into, starting one if needed.
    fn paragraph(&mut self) -> &mut Paragraph {
        if self.paragraph.is_none() {
            let style = self.pending_style;
            self.start_paragraph(style);
        }
        self.paragraph.as_mut().unwrap()
    }

    fn text(&mut self, text: &str, style: RunStyle) {
        if text.is_empty() {
            return;
        }
        // Outside <pre>, whitespace between blocks is only formatting.
        if !self.pre && self.paragraph.is_none() && text.trim().is_empty() {
            return;
        }
        let mut props = String::new();
        if style.bold {
            props.push_str("<w:b/>");
        }
        if style.italic {
            props.push_str("<w:i/>");
        }
        if style.strike {
            props.push_str("<w:strike/>");
        }
        if style.underline {
            props.push_str("<w:u w:val=\"single\"/>");
        }
        if style.code {
            props.push_str("<w:rStyle w:val=\"Code\"/>");
        }
        if style.sup {
            props.push_str("<w:vertAlign w:val=\"superscript\"/>");
        } else if style.sub {
            props.push_str("<w:vertAlign w:val=\"subscript\"/>");
        }
        let pre = self.pre;
        let p = self.paragraph();
        let text = if pre {
            text.to_owned()
        } else {
            collapse(text, p.xml.is_empty())
        };
        if text.is_empty() {
            return;
        }
        if !pre && p.last.as_deref() == Some(props.as_str()) {
            // Same style as the run before: carry on in it.
            p.xml.truncate(p.xml.len() - "</w:t></w:r>".len());
            p.xml.push_str(&escape(&text));
            p.xml.push_str("</w:t></w:r>");
            return;
        }
        p.last = (!pre).then(|| props.clone());
        p.xml.push_str("<w:r>");
        if !props.is_empty() {
            let _ = write!(p.xml, "<w:rPr>{props}</w:rPr>");
        }
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                p.xml.push_str("<w:br/>");
            }
            let _ = write!(p.xml, "<w:t xml:space=\"preserve\">{}</w:t>", escape(line));
        }
        p.xml.push_str("</w:r>");
    }

    fn block(&mut self, el: &HtmlElement) {
        let name = tag(el);
        match name.as_str() {
            "head" => {
                self.title = find_title(el);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                // Typst keeps <h1> for the document's title.
                let style = match name.as_bytes()[1] - b'0' {
                    1 => "Title",
                    2 => "Heading1",
                    3 => "Heading2",
                    4 => "Heading3",
                    5 => "Heading4",
                    _ => "Heading5",
                };
                self.start_paragraph(Some(style));
                self.inlines(el, RunStyle::default());
                self.finish_paragraph();
            }
            "p" | "dt" | "dd" => {
                let style = if self.lists.is_empty() {
                    self.pending_style
                } else {
                    Some("ListContinue")
                };
                self.start_paragraph(style);
                self.inlines(el, RunStyle::default());
                self.finish_paragraph();
            }
            "ul" | "ol" => {
                self.finish_paragraph();
                let kind = if attr(el, "style").is_some_and(|s| s.contains("list-style-type: none"))
                {
                    ListKind::Plain
                } else if name == "ol" {
                    ListKind::Number
                } else {
                    ListKind::Bullet
                };
                self.nums.push(kind);
                self.lists.push(self.nums.len());
                self.children(el);
                self.lists.pop();
                self.finish_paragraph();
            }
            "li" => {
                self.start_paragraph(Some("ListParagraph"));
                // An item's first paragraph carries its number; later ones continue it.
                let mut first = true;
                self.item(&el.children, &mut first);
                self.finish_paragraph();
            }
            "table" => {
                self.finish_paragraph();
                self.table(el);
            }
            "figure" => {
                self.finish_paragraph();
                let before = self.pending_style.replace("Figure");
                self.children(el);
                self.finish_paragraph();
                self.pending_style = before;
            }
            "figcaption" => {
                self.start_paragraph(Some("Caption"));
                self.inlines(el, RunStyle::default());
                self.finish_paragraph();
            }
            "blockquote" => {
                self.finish_paragraph();
                let before = self.pending_style.replace("Quote");
                self.children(el);
                self.finish_paragraph();
                self.pending_style = before;
            }
            "pre" => {
                self.start_paragraph(Some("CodeBlock"));
                let before = std::mem::replace(&mut self.pre, true);
                self.inlines(
                    el,
                    RunStyle {
                        code: true,
                        ..RunStyle::default()
                    },
                );
                self.pre = before;
                self.finish_paragraph();
            }
            "hr" => {
                self.start_paragraph(Some("Rule"));
                self.finish_paragraph();
            }
            _ => self.children(el),
        }
    }

    /// A list item's content. Typst wraps an item with several blocks in a
    /// <div>, which is looked through so the first paragraph still carries
    /// the number.
    fn item(&mut self, nodes: &[HtmlNode], first: &mut bool) {
        for child in nodes {
            match child {
                HtmlNode::Element(c) if tag(c) == "div" => self.item(&c.children, first),
                HtmlNode::Element(c) if *first && tag(c) == "p" && !has_blocks(c) => {
                    self.inlines(c, RunStyle::default());
                    *first = false;
                }
                HtmlNode::Element(c) if is_block(c) => {
                    *first = false;
                    self.finish_paragraph();
                    self.block(c);
                }
                other => {
                    self.inline(other, RunStyle::default());
                    if self.paragraph.as_ref().is_some_and(|p| !p.xml.is_empty()) {
                        *first = false;
                    }
                }
            }
        }
    }

    fn children(&mut self, el: &HtmlElement) {
        for child in &el.children {
            match child {
                HtmlNode::Element(c) if is_block(c) => {
                    self.finish_paragraph();
                    self.block(c);
                }
                other => self.inline(other, RunStyle::default()),
            }
        }
    }

    fn inlines(&mut self, el: &HtmlElement, style: RunStyle) {
        for child in &el.children {
            self.inline(child, style);
        }
    }

    fn inline(&mut self, node: &HtmlNode, style: RunStyle) {
        match node {
            HtmlNode::Tag(_) => {}
            HtmlNode::Text(text, _) => self.text(text, style),
            HtmlNode::Frame(_) => self.text(
                "[a drawn element]",
                RunStyle {
                    italic: true,
                    ..style
                },
            ),
            HtmlNode::Element(el) => {
                let name = tag(el);
                let mut s = style;
                match name.as_str() {
                    "strong" | "b" => s.bold = true,
                    "em" | "i" => s.italic = true,
                    "code" | "kbd" | "samp" => s.code = true,
                    "sup" => s.sup = true,
                    "sub" => s.sub = true,
                    "s" | "del" => s.strike = true,
                    "u" | "ins" => s.underline = true,
                    "span" => {
                        // Typst writes some text styles as inline CSS.
                        let css = attr(el, "style").unwrap_or("");
                        s.underline |= css.contains("underline");
                        s.strike |= css.contains("line-through");
                        s.bold |=
                            css.contains("font-weight: bold") || css.contains("font-weight: 700");
                        s.italic |= css.contains("font-style: italic");
                    }
                    "br" => {
                        let p = self.paragraph();
                        p.xml.push_str("<w:r><w:br/></w:r>");
                        p.last = None;
                        return;
                    }
                    "img" => {
                        self.picture(el);
                        return;
                    }
                    "a" => {
                        self.link(el, s);
                        return;
                    }
                    "math" => {
                        // Word reads maths as OMML, which is not written yet: keep the words.
                        self.text(&text_of(el), RunStyle { italic: true, ..s });
                        return;
                    }
                    _ if is_block(el) => {
                        self.finish_paragraph();
                        self.block(el);
                        return;
                    }
                    _ => {}
                }
                self.inlines(el, s);
            }
        }
    }

    fn link(&mut self, el: &HtmlElement, style: RunStyle) {
        let href = attr(el, "href").unwrap_or("");
        let inner = {
            // Write the link's runs into a paragraph of their own, then move them in.
            let outer = self.paragraph.take();
            self.paragraph = Some(Paragraph {
                style: None,
                number: None,
                xml: String::new(),
                last: None,
            });
            self.inlines(el, style);
            let inner = self.paragraph.take().map(|p| p.xml).unwrap_or_default();
            self.paragraph = outer;
            inner
        };
        let inner = inner
            .replace(
                "<w:r><w:rPr>",
                "<w:r><w:rPr><w:rStyle w:val=\"Hyperlink\"/>",
            )
            .replace(
                "<w:r><w:t ",
                "<w:r><w:rPr><w:rStyle w:val=\"Hyperlink\"/></w:rPr><w:t ",
            );
        let p = self.paragraph();
        p.last = None;
        if let Some(anchor) = href.strip_prefix('#') {
            let _ = write!(
                p.xml,
                "<w:hyperlink w:anchor=\"{}\">{inner}</w:hyperlink>",
                escape(anchor)
            );
        } else if href.starts_with("http://")
            || href.starts_with("https://")
            || href.starts_with("mailto:")
        {
            let id = format!("rLink{}", self.rels.len() + 1);
            let p = self.paragraph.as_mut().unwrap();
            let _ = write!(p.xml, "<w:hyperlink r:id=\"{id}\">{inner}</w:hyperlink>");
            self.rels.push((id, REL_LINK, href.to_owned(), true));
        } else {
            p.xml.push_str(&inner);
        }
    }

    fn picture(&mut self, el: &HtmlElement) {
        let alt = attr(el, "alt").unwrap_or("").to_owned();
        let Some((ext, bytes)) = attr(el, "src").and_then(data_uri) else {
            self.text(
                &format!("[Picture: {alt}]"),
                RunStyle {
                    italic: true,
                    ..RunStyle::default()
                },
            );
            return;
        };
        let Some((w, h)) = pixel_size(ext, &bytes) else {
            // SVG and other formats Word cannot take without a fallback.
            self.text(
                &format!("[Picture: {alt}]"),
                RunStyle {
                    italic: true,
                    ..RunStyle::default()
                },
            );
            return;
        };
        self.pictures += 1;
        let n = self.pictures;
        let name = format!("picture{n}.{ext}");
        let id = format!("rPic{n}");
        self.rels
            .push((id.clone(), REL_IMAGE, format!("media/{name}"), false));
        self.media.push((name, bytes));
        // 96 pixels to the inch, at most six inches wide.
        let emu = 914_400_u64 / 96;
        let (mut cx, mut cy) = (u64::from(w) * emu, u64::from(h) * emu);
        let most = 6 * 914_400;
        if cx > most {
            cy = cy * most / cx;
            cx = most;
        }
        let alt = escape(&alt);
        let xml = format!(
            "<w:r><w:drawing><wp:inline><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"Picture {n}\" descr=\"{alt}\"/>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Picture {n}\" descr=\"{alt}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"{id}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>\
</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
        );
        let p = self.paragraph();
        p.xml.push_str(&xml);
        p.last = None;
    }

    fn table(&mut self, el: &HtmlElement) {
        let mut rows: Vec<Vec<(bool, &HtmlElement)>> = Vec::new();
        collect_rows(el, &mut rows);
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        self.body.push_str("<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/></w:tblPr><w:tblGrid>");
        for _ in 0..columns {
            self.body.push_str("<w:gridCol/>");
        }
        self.body.push_str("</w:tblGrid>");
        for row in rows {
            let header = row.iter().all(|(h, _)| *h);
            self.body.push_str("<w:tr>");
            if header {
                self.body.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            for (is_head, cell) in &row {
                self.body.push_str("<w:tc>");
                let lists = std::mem::take(&mut self.lists);
                let start = self.body.len();
                if has_blocks(cell) {
                    self.children(cell);
                } else {
                    self.start_paragraph(None);
                    self.inlines(
                        cell,
                        RunStyle {
                            bold: *is_head,
                            ..RunStyle::default()
                        },
                    );
                }
                self.finish_paragraph();
                // A cell must hold at least one paragraph.
                if self.body.len() == start {
                    self.body.push_str("<w:p/>");
                }
                self.lists = lists;
                self.body.push_str("</w:tc>");
            }
            for _ in row.len()..columns {
                self.body.push_str("<w:tc><w:p/></w:tc>");
            }
            self.body.push_str("</w:tr>");
        }
        self.body.push_str("</w:tbl>");
        // Word needs a paragraph between a table and whatever follows.
        self.body.push_str("<w:p/>");
    }

    fn package(self) -> Result<Vec<u8>, String> {
        use zip::write::SimpleFileOptions;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };

        let mut types = String::from(CONTENT_TYPES_HEAD);
        for ext in ["png", "jpeg", "gif"] {
            if self.media.iter().any(|(n, _)| n.ends_with(ext)) {
                let _ = write!(
                    types,
                    "<Default Extension=\"{ext}\" ContentType=\"image/{ext}\"/>"
                );
            }
        }
        types.push_str(CONTENT_TYPES_TAIL);
        put("[Content_Types].xml", types.as_bytes())?;
        put("_rels/.rels", PACKAGE_RELS.as_bytes())?;
        let title = escape(self.title.as_deref().unwrap_or(""));
        put(
            "docProps/core.xml",
            CORE.replace("{title}", &title).as_bytes(),
        )?;

        let mut rels = String::from(DOC_RELS_HEAD);
        for (id, kind, target, external) in &self.rels {
            let mode = if *external {
                " TargetMode=\"External\""
            } else {
                ""
            };
            let _ = write!(
                rels,
                "<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{}\"{mode}/>",
                escape(target)
            );
        }
        rels.push_str("</Relationships>");
        put("word/_rels/document.xml.rels", rels.as_bytes())?;

        let document = format!(
            "{DOCUMENT_HEAD}{}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>",
            self.body
        );
        put("word/document.xml", document.as_bytes())?;
        put("word/styles.xml", STYLES.as_bytes())?;

        let mut numbering = numbering_head();
        for (i, kind) in self.nums.iter().enumerate() {
            let abstract_id = *kind as usize;
            let _ = write!(
                numbering,
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{abstract_id}\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>",
                i + 1
            );
        }
        numbering.push_str("</w:numbering>");
        put("word/numbering.xml", numbering.as_bytes())?;

        for (name, bytes) in &self.media {
            put(&format!("word/media/{name}"), bytes)?;
        }
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }
}

/// Runs of whitespace as one space, as a browser reads them; none at a
/// paragraph's start.
fn collapse(text: &str, at_start: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = at_start;
    for c in text.chars() {
        if c.is_whitespace() {
            if !space {
                out.push(' ');
                space = true;
            }
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

fn has_blocks(el: &HtmlElement) -> bool {
    el.children
        .iter()
        .any(|c| matches!(c, HtmlNode::Element(e) if is_block(e)))
}

fn is_block(el: &HtmlElement) -> bool {
    BLOCK_TAGS.contains(&tag(el).as_str())
}

fn find_title(el: &HtmlElement) -> Option<String> {
    el.children.iter().find_map(|c| match c {
        HtmlNode::Element(e) if tag(e) == "title" => Some(text_of(e)),
        _ => None,
    })
}

fn text_of(el: &HtmlElement) -> String {
    let mut out = String::new();
    for c in &el.children {
        match c {
            HtmlNode::Text(t, _) => out.push_str(t),
            HtmlNode::Element(e) => out.push_str(&text_of(e)),
            _ => {}
        }
    }
    out
}

fn collect_rows<'a>(el: &'a HtmlElement, rows: &mut Vec<Vec<(bool, &'a HtmlElement)>>) {
    for child in &el.children {
        let HtmlNode::Element(c) = child else {
            continue;
        };
        match tag(c).as_str() {
            "tr" => rows.push(
                c.children
                    .iter()
                    .filter_map(|n| match n {
                        HtmlNode::Element(cell) if matches!(tag(cell).as_str(), "td" | "th") => {
                            Some((tag(cell) == "th", cell))
                        }
                        _ => None,
                    })
                    .collect(),
            ),
            "thead" | "tbody" | "tfoot" => collect_rows(c, rows),
            _ => {}
        }
    }
}

/// The format and bytes of a `data:` URI with base64 content.
fn data_uri(src: &str) -> Option<(&'static str, Vec<u8>)> {
    let rest = src.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let ext = match meta.split(';').next()? {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpeg",
        "image/gif" => "gif",
        _ => return None,
    };
    if !meta.ends_with(";base64") {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .ok()?;
    Some((ext, bytes))
}

/// A picture's size in pixels, read from its header.
fn pixel_size(ext: &str, b: &[u8]) -> Option<(u32, u32)> {
    match ext {
        "png" if b.len() >= 24 && &b[..8] == b"\x89PNG\r\n\x1a\n" => Some((
            u32::from_be_bytes(b[16..20].try_into().ok()?),
            u32::from_be_bytes(b[20..24].try_into().ok()?),
        )),
        "gif" if b.len() >= 10 && &b[..3] == b"GIF" => Some((
            u32::from(u16::from_le_bytes([b[6], b[7]])),
            u32::from(u16::from_le_bytes([b[8], b[9]])),
        )),
        "jpeg" => {
            // Walk the markers to the first start-of-frame.
            let mut i = 2;
            while i + 9 < b.len() {
                if b[i] != 0xFF {
                    return None;
                }
                let marker = b[i + 1];
                let len = usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
                if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
                    let h = u32::from(u16::from_be_bytes([b[i + 5], b[i + 6]]));
                    let w = u32::from(u16::from_be_bytes([b[i + 7], b[i + 8]]));
                    return Some((w, h));
                }
                i += 2 + len;
            }
            None
        }
        _ => None,
    }
}

const REL_LINK: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

const CONTENT_TYPES_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#;
const CONTENT_TYPES_TAIL: &str = r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;

const PACKAGE_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

const CORE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title></cp:coreProperties>"#;

const DOC_RELS_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rNumbering" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#;

const DOCUMENT_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><w:body>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:rPr><w:sz w:val="52"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="36"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="30"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="3"/></w:pPr><w:rPr><w:b/><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading5"><w:name w:val="heading 5"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="4"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/><w:contextualSpacing/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="ListContinue"><w:name w:val="List Continue"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:left="720"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Caption"><w:name w:val="caption"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:rPr><w:i/><w:sz w:val="20"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Figure"><w:name w:val="Figure"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:jc w:val="center"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:ind w:left="720" w:right="720"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="CodeBlock"><w:name w:val="Code Block"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="20"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Rule"><w:name w:val="Rule"/><w:basedOn w:val="Normal"/><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="auto"/></w:pBdr></w:pPr></w:style>
<w:style w:type="character" w:styleId="Code"><w:name w:val="Code"/><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>
<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:left w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:right w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="auto"/></w:tblBorders></w:tblPr></w:style>
</w:styles>"#;

/// Bullets, numbers and plain indents, nine levels each.
fn numbering_head() -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
    );
    const BULLETS: [&str; 3] = ["\u{2022}", "\u{25e6}", "\u{25aa}"];
    const NUMBERS: [&str; 3] = ["decimal", "lowerLetter", "lowerRoman"];
    for kind in [ListKind::Bullet, ListKind::Number, ListKind::Plain] {
        let _ = write!(
            out,
            "<w:abstractNum w:abstractNumId=\"{}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>",
            kind as usize
        );
        for level in 0..9 {
            let (format, text, indent) = match kind {
                ListKind::Bullet => ("bullet", BULLETS[level % 3].to_owned(), "w:hanging=\"360\""),
                ListKind::Number => (
                    NUMBERS[level % 3],
                    format!("%{}.", level + 1),
                    "w:hanging=\"360\"",
                ),
                ListKind::Plain => ("none", String::new(), "w:firstLine=\"0\""),
            };
            let left = match kind {
                ListKind::Plain => 360 * level,
                _ => 720 * (level + 1),
            };
            let _ = write!(
                out,
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" {indent}/></w:pPr></w:lvl>"
            );
        }
        out.push_str("</w:abstractNum>");
    }
    out
}
