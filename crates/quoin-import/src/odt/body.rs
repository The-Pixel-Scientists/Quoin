// SPDX-License-Identifier: AGPL-3.0-or-later
//! Paragraphs, headings, lists and what else follows one another in an
//! OpenDocument file, as Word has them.

use roxmltree::Node;

use super::lists::{List, Lists};
use super::look::{Look, StyleNode, Styles, over, part, shown};
use super::pages::{Break, Masters, Section};
use super::write::{Parts, escaped, field, paragraph, run, text};
use crate::xml::{attr, child, elements};

/// Tables in tables and the like, nested deeper than this, are left out.
const DEEPEST: usize = 40;

/// What the parts of a file have in common.
#[derive(Default)]
pub(super) struct Shared {
    pub(super) parts: Parts,
    pub(super) lists: Lists,
    pub(super) footnotes: Vec<String>,
    pub(super) endnotes: Vec<String>,
    pub(super) comments: String,
    /// Which comment each answers, and which are settled.
    pub(super) threads: String,
    /// The comments by the names they have, and how many there are.
    pub(super) comment_ids: Vec<Option<String>>,
    /// The pictures and formulas of the file, by path.
    pub(super) files: std::collections::HashMap<String, Vec<u8>>,
}

pub(super) struct Body<'a, 'b> {
    pub(super) styles: Styles<'a>,
    pub(super) shared: &'b mut Shared,
    /// How the headings are numbered, where they are.
    pub(super) outline: Option<StyleNode<'a>>,
    /// The pages that the words now go on. Only the text itself has any.
    pub(super) section: Option<Section<'a>>,
    pub(super) masters: Masters<'a>,
    /// The next paragraph starts a page.
    pub(super) breaks: Option<Break>,
    pub(super) depth: usize,
}

/// Where a paragraph stands in a list.
#[derive(Clone, Copy)]
struct Place {
    list: List,
    level: usize,
    /// It has the number or bullet, and doesn't only go on under it.
    signed: bool,
}

impl<'a> Body<'a, '_> {
    /// All that is in `node`, one after another.
    pub(super) fn blocks(&mut self, node: Node<'a, 'a>, out: &mut String) {
        self.depth += 1;
        if self.depth <= DEEPEST {
            for n in elements(node) {
                self.block(n, None, out);
            }
        }
        self.depth -= 1;
    }

    fn block(&mut self, n: Node<'a, 'a>, place: Option<Place>, out: &mut String) {
        match n.tag_name().name() {
            "p" | "h" => self.paragraph(n, place, out),
            "list" => self.list(n, place, out),
            "table" => self.table(n, out),
            "section" => self.section(n, out),
            "table-of-content" => self.contents(n, "TOC \\o \"1-3\" \\h", out),
            "illustration-index" => self.captions(n, "Figure", out),
            "table-index" => self.captions(n, "Table", out),
            "alphabetical-index" => self.contents(n, "INDEX \\c \"2\"", out),
            "bibliography" | "object-index" | "user-index" => {
                if let Some(body) = child(n, "index-body") {
                    self.blocks(body, out);
                }
            }
            "index-title" | "numbered-paragraph" => self.blocks(n, out),
            // Something on a page of its own accord, and not in a paragraph.
            "frame" | "g" | "custom-shape" => {
                let mut runs = self.inline(Look::new(), None);
                self.drawing(n, &mut runs);
                let (words, after) = runs.done();
                if !words.is_empty() {
                    *out += &paragraph("Standard", &Look::new(), &words);
                }
                *out += &after;
            }
            _ => {}
        }
    }

    /// The style with a name that `name` is or was made from, and what the
    /// one made for this place says over it: of paragraphs, and of words.
    pub(super) fn looks(
        &self,
        family: &str,
        name: Option<&'a str>,
    ) -> (Option<&'a str>, Look, Look) {
        let Some(style) = name.and_then(|n| self.styles.find(family, n)) else {
            return (name, Look::new(), Look::new());
        };
        if !self.styles.is_made(family, name.unwrap_or_default()) {
            return (name, Look::new(), Look::new());
        }
        let (over_all, words) = (self.styles.paragraph(style), self.styles.words(style));
        (attr(style, "parent-style-name"), over_all, words)
    }

    fn paragraph(&mut self, n: Node<'a, 'a>, place: Option<Place>, out: &mut String) {
        let name = attr(n, "style-name");
        let (style, mut look, words) = self.looks("paragraph", name);
        let style = style.unwrap_or("Standard");
        self.pages(name, out);
        // A page that starts another section starts anyway.
        match self.breaks.take() {
            Some(Break::Page) => {
                let on = "<w:pageBreakBefore/>".to_owned();
                look.insert("pageBreakBefore", on);
            }
            Some(Break::Section) => {
                look.remove("pageBreakBefore");
            }
            None => {}
        }
        if let Some(place) = place {
            match self.shared.lists.sign(place.list, place.level) {
                Some(sign) if place.signed => {
                    look.insert("numPr", sign);
                }
                // One that goes on under an item is in as far as its words.
                _ if !place.signed && !look.contains_key("ind") => {
                    let by = 360 * (place.level + 1);
                    look.insert("ind", format!("<w:ind w:left=\"{by}\" w:firstLine=\"0\"/>"));
                }
                _ => {}
            }
        }
        if n.tag_name().name() == "h" {
            let level = attr(n, "outline-level").and_then(|l| l.parse().ok());
            let level: usize = level.unwrap_or(1usize).clamp(1, 9) - 1;
            look.insert("outlineLvl", format!("<w:outlineLvl w:val=\"{level}\"/>"));
            // A style of its own with no list takes the number away.
            let mut lists = (self.styles.chain("paragraph", name).into_iter())
                .filter_map(|s| attr(s, "list-style-name"));
            let unnumbered = attr(n, "is-list-header") == Some("true") || lists.next() == Some("");
            if place.is_none()
                && !unnumbered
                && let Some(style) = self.outline
            {
                let list = self.shared.lists.headings(style);
                look.extend(self.shared.lists.sign(list, level).map(|s| ("numPr", s)));
            }
        }
        let mut runs = self.inline(words, None);
        // A picture and its caption are two paragraphs in Word.
        let picture = self.over_caption(n);
        runs.no_pictures = picture.is_some();
        self.runs(n, &mut runs);
        let (words, mut after) = runs.done();
        match picture {
            Some((whole, true)) => *out += &whole,
            Some((whole, false)) => after.insert_str(0, &whole),
            None => {}
        }
        let starts = (self.styles).said("paragraph", name, "paragraph", "break-before");
        let words = match starts {
            Some("column") => format!("<w:r><w:br w:type=\"column\"/></w:r>{words}"),
            _ => words,
        };
        // A formula on a line of its own has no need of the middle.
        let words = match words.strip_prefix("<m:oMath>") {
            Some(rest) if rest.find("</m:oMath>") == Some(rest.len() - "</m:oMath>".len()) => {
                look.remove("jc");
                format!("<m:oMathPara>{words}</m:oMathPara>")
            }
            _ => words,
        };
        // A paragraph that only holds what stands beside it is nothing itself.
        let only_holds =
            words.is_empty() && !after.is_empty() && !look.contains_key("pageBreakBefore");
        if !only_holds {
            *out += &paragraph(style, &look, &words);
        }
        *out += &after;
        let ends = self
            .styles
            .said("paragraph", name, "paragraph", "break-after");
        if ends == Some("page") {
            self.breaks = Some(Break::Page);
        }
    }

    fn list(&mut self, n: Node<'a, 'a>, around: Option<Place>, out: &mut String) {
        let own = attr(n, "style-name").and_then(|s| self.styles.find("list", s));
        let level = around.map_or(0, |p| p.level + 1);
        let list = match (own, around) {
            // One in a list mostly names the same style again.
            (Some(own), Some(p)) if !self.shared.lists.is_kind(p.list, own) => {
                Some(self.shared.lists.begin(n, own))
            }
            (_, Some(p)) => Some(p.list),
            (Some(own), None) => Some(self.shared.lists.begin(n, own)),
            // The style may be that of its paragraphs.
            (None, None) => {
                let first = n
                    .descendants()
                    .find(|d| matches!(d.tag_name().name(), "p" | "h"));
                let name = first.and_then(|p| attr(p, "style-name"));
                let chain = self.styles.chain("paragraph", name).into_iter();
                let style = chain
                    .filter_map(|s| attr(s, "list-style-name"))
                    .find(|s| !s.is_empty());
                let style = style.and_then(|s| self.styles.find("list", s));
                style.map(|style| self.shared.lists.begin(n, style))
            }
        };
        self.depth += 1;
        let near = self.depth <= DEEPEST;
        for item in elements(n).filter(|_| near) {
            let mut signed = item.tag_name().name() == "list-item";
            for inside in elements(item) {
                let place = list.map(|list| Place {
                    list,
                    level,
                    signed,
                });
                self.block(inside, place, out);
                signed &= inside.tag_name().name() == "list";
            }
        }
        self.depth -= 1;
    }

    /// A part of the text with a name, or one in columns.
    fn section(&mut self, n: Node<'a, 'a>, out: &mut String) {
        let name = attr(n, "name").unwrap_or_default();
        if attr(n, "display") == Some("none") {
            return;
        }
        // Zotero keeps what it needs to make the list of sources there.
        if name.contains("ZOTERO_BIBL") {
            let mut inside = String::new();
            self.blocks(n, &mut inside);
            let from = name.find("ZOTERO_BIBL").unwrap_or(0);
            let said = without_mark(&name[from..]);
            *out += &around_field(&format!("ADDIN {said}"), &inside);
            return;
        }
        let style = attr(n, "style-name").and_then(|s| self.styles.find("section", s));
        let columns = style
            .and_then(|s| child(part(s, "section")?, "columns"))
            .and_then(|c| attr(c, "column-count")?.parse::<usize>().ok())
            .filter(|c| (2..=9).contains(c));
        let before = columns.and_then(|c| self.enter_columns(c, out));
        self.blocks(n, out);
        if let Some(before) = before {
            self.enter_columns(before, out);
        }
    }

    /// What LibreOffice makes itself from the rest of the text, which the
    /// field `instruction` makes in Word.
    fn contents(&mut self, n: Node<'a, 'a>, instruction: &str, out: &mut String) {
        let Some(body) = child(n, "index-body") else {
            return;
        };
        if let Some(title) = child(body, "index-title") {
            self.blocks(title, out);
        }
        let first = run(&Look::new(), None, &text("1"));
        let words = field(instruction, &first);
        *out += &paragraph("Standard", &Look::new(), &words);
    }

    /// The list of what has a caption with the label that `n` says.
    fn captions(&mut self, n: Node<'a, 'a>, usual: &str, out: &mut String) {
        let source = elements(n).find(|c| c.tag_name().name().ends_with("-source"));
        let label = source.and_then(|s| attr(s, "caption-sequence-name"));
        let label = match label.unwrap_or(usual) {
            "Illustration" => "Figure",
            other => other,
        };
        self.contents(
            n,
            &format!("TOC \\h \\c \"{}\"", label.replace('"', "")),
            out,
        );
    }
}

/// `inside`, whole paragraphs, as what the field `instruction` shows.
fn around_field(instruction: &str, inside: &str) -> String {
    let whole = field(instruction, "\u{0}");
    let (begins, ends) = whole.split_once('\u{0}').unwrap_or((&whole, ""));
    let first = inside.find("</w:pPr>").map(|at| at + "</w:pPr>".len());
    let last = inside.rfind("</w:p>");
    match (first, last) {
        (Some(first), Some(last)) if first <= last => {
            let (start, words, end) = (&inside[..first], &inside[first..last], &inside[last..]);
            format!("{start}{begins}{words}{ends}{end}")
        }
        _ => inside.to_owned(),
    }
}

/// What Zotero wrote as a name, without the letters after it that make each
/// one differ.
pub(super) fn without_mark(name: &str) -> &str {
    let name = name.trim();
    match name.rsplit_once(" RND") {
        Some((said, mark)) if mark.chars().all(char::is_alphanumeric) => said,
        _ => name,
    }
}

/// The named styles, as those of a Word file.
pub(super) fn written_styles<'a>(styles: &Styles<'a>, office: StyleNode<'a>) -> String {
    let default = elements(office)
        .filter(|n| n.tag_name().name() == "default-style")
        .find(|n| attr(*n, "family") == Some("paragraph"));
    let whole = |look: Look| look.into_values().collect::<String>();
    let mut out = String::from("<w:docDefaults><w:rPrDefault><w:rPr>");
    if let Some(default) = default {
        out += &whole(styles.words(default));
        out += "</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>";
        out += &whole(styles.paragraph(default));
    } else {
        out += "</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>";
    }
    out += "</w:pPr></w:pPrDefault></w:docDefaults>";
    // Pandoc names these and doesn't say what they are.
    for id in ["TableCaption", "FigureCaption"] {
        if !styles.named.contains_key(&("paragraph", id)) {
            out += &format!(
                "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"caption\"/></w:style>"
            );
        }
    }
    for style in elements(office).filter(|n| n.tag_name().name() == "style") {
        let kind = match attr(style, "family") {
            Some("paragraph") => "paragraph",
            Some("text") => "character",
            _ => continue,
        };
        let id = attr(style, "name").unwrap_or_default();
        let mut name = super::look::words_name(&shown(style));
        // Others use these names for what the picture itself stands in.
        let above = attr(style, "parent-style-name");
        if name == "caption" && id != "Caption" && above != Some("Caption") {
            name = shown(style);
        }
        let usual = if kind == "paragraph" && name == "Normal" {
            " w:default=\"1\""
        } else {
            ""
        };
        // Those of LibreOffice's own for paragraphs say what class they are of,
        // and some come from Word.
        const WORDS: [&str; 6] = [
            "No Spacing",
            "List Paragraph",
            "Normal (Web)",
            "Normal Indent",
            "Balloon Text",
            "TOC Heading",
        ];
        let own =
            kind == "character" || attr(style, "class").is_some() || WORDS.contains(&name.as_str());
        let custom = if own || name != shown(style) {
            ""
        } else {
            " w:customStyle=\"1\""
        };
        out += &format!(
            "<w:style w:type=\"{kind}\"{usual}{custom} w:styleId=\"{}\"><w:name w:val=\"{}\"/>",
            escaped(id),
            escaped(&name)
        );
        for (setting, element) in [
            ("parent-style-name", "basedOn"),
            ("next-style-name", "next"),
        ] {
            if let Some(of) = attr(style, setting) {
                out += &format!("<w:{element} w:val=\"{}\"/>", escaped(of));
            }
        }
        let mut lies = styles.paragraph(style);
        let level = attr(style, "default-outline-level").and_then(|l| l.parse::<usize>().ok());
        if let Some(level) = level.filter(|l| (1..=9).contains(l)) {
            let level = format!("<w:outlineLvl w:val=\"{}\"/>", level - 1);
            lies.insert("outlineLvl", level);
        }
        // Where a note's number stands is up to the pages.
        if matches!(
            name.as_str(),
            "Footnote" | "Endnote" | "footnote text" | "endnote text"
        ) {
            lies.remove("ind");
        }
        let words = whole(styles.words(style));
        out += &format!(
            "<w:pPr>{}</w:pPr><w:rPr>{words}</w:rPr></w:style>",
            whole(over(&lies, &Look::new()))
        );
    }
    out
}
