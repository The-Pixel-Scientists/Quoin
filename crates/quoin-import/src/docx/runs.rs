// SPDX-License-Identifier: AGPL-3.0-or-later
//! The runs of a paragraph: words and their marks, links, fields,
//! footnotes and pictures.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use roxmltree::Node;

use super::blocks::is_hex;
use super::charts;
use super::cite::Works;
use super::remarks::without_signs;
use super::styles::Look;
use super::tabs::Tab;
use super::{MAX_DEPTH, Word, forms, remarks, sizes};
use crate::boxes::look;
use crate::model::{
    Align, BOXES, Block, Inline, Mark, Picture, Width, index_mark, plain, push_blank,
};
use crate::notes::Kind;
use crate::omml;
use crate::pictures::{MAX_PICTURE_BYTES, PictureShown};
use crate::xml::{attr, child, elements, is_on};
use quoin_source::{DOTS, StyleLook, TO_RIGHT};

/// A field, or anything else that holds runs, being read.
pub(super) struct Field {
    pub(super) instruction: String,
    /// Past the instruction, in what the field last showed.
    pub(super) showing: bool,
    /// How many wraps were open when what it shows began.
    pub(super) wraps: usize,
    /// Among hidden text, as Word's own marks for an index are.
    pub(super) hidden: bool,
    /// What EndNote keeps out of the instruction.
    pub(super) beside: String,
    /// Prints the works cited, which Typst does again.
    pub(super) works: bool,
}

pub(super) enum Wrap {
    Link(String),
    Jump(String),
    /// The number of the page that this is on.
    Page(String),
    /// What a field shows, with nothing to add to it.
    Nothing,
    /// What it shows is made anew.
    Dropped,
}

/// The runs of one paragraph.
#[derive(Default)]
pub(super) struct Line {
    pub(super) done: Vec<Inline>,
    pub(super) open: Vec<(Wrap, Vec<Inline>)>,
    pub(super) bookmarks: Vec<String>,
    /// The name and number at the start of a caption, and how many runs
    /// they take up.
    pub(super) caption: Option<(String, usize)>,
    /// Where it goes on to another page or column, by how many runs come
    /// before that.
    pub(super) breaks: Vec<(usize, Block)>,
    /// The index begins after this many runs.
    pub(super) index: Option<usize>,
    /// The field of a table of contents that begins in it, and may end in it
    /// too.
    pub(super) contents: Option<String>,
    /// The list of works cited does.
    pub(super) works: Option<usize>,
    /// Starts of comments, waiting for the next words.
    pub(super) signs: String,
    /// Its equation has a number at its side.
    pub(super) numbered: bool,
    /// Its only tab is before its first words.
    pub(super) set_in: bool,
}

/// The last words of `inline`, inside its marks.
fn last_words(inline: &mut Inline) -> Option<&mut String> {
    match inline {
        Inline::Text(words) | Inline::Code(words) => Some(words),
        Inline::Marked(_, body)
        | Inline::Coloured(_, body)
        | Inline::Styled { body, .. }
        | Inline::Link { body, .. }
        | Inline::Jump { body, .. } => body.last_mut().and_then(last_words),
        _ => None,
    }
}

impl Line {
    pub(super) fn push(&mut self, inline: Inline) {
        match self.open.last_mut() {
            Some((_, body)) => body.push(inline),
            None => self.done.push(inline),
        }
    }

    /// The runs that the next goes after.
    fn here(&mut self) -> &mut Vec<Inline> {
        match self.open.last_mut() {
            Some((_, body)) => body,
            None => &mut self.done,
        }
    }

    /// The start of a comment's words, which goes in with the next of them
    /// so that their marks are written as they would be without it.
    pub(super) fn sign_start(&mut self, sign: &str) {
        self.signs.push_str(sign);
    }

    /// The end of a comment's words, which goes in with the last of them.
    pub(super) fn sign_end(&mut self, sign: &str) {
        self.signs_alone();
        if sign.is_empty() {
            return;
        }
        match self.here().last_mut().and_then(last_words) {
            Some(words) => words.push_str(sign),
            None => self.push(Inline::Text(sign.into())),
        }
    }

    /// Starts with no words after them.
    pub(super) fn signs_alone(&mut self) {
        if !self.signs.is_empty() {
            let signs = std::mem::take(&mut self.signs);
            self.push(Inline::Text(signs));
        }
    }

    /// Takes what is open past `count` out of the line.
    fn taken(&mut self, count: usize) -> Vec<Inline> {
        self.close_to(count + 1);
        match self.open.len() > count {
            true => self.open.pop().map(|(_, body)| body).unwrap_or_default(),
            false => Vec::new(),
        }
    }

    /// Puts citations where `shown` was, and the signs of comments that
    /// were in it around them.
    fn put_citations(&mut self, shown: &str, citations: Vec<Inline>) {
        let [start, end] = remarks::signs_in(shown);
        for i in [Inline::Text(start)]
            .into_iter()
            .chain(citations)
            .chain([Inline::Text(end)])
        {
            if i != Inline::Text(String::new()) {
                self.push(i);
            }
        }
    }

    pub(super) fn close_to(&mut self, count: usize) {
        while self.open.len() > count {
            let Some((wrap, body)) = self.open.pop() else {
                return;
            };
            match wrap {
                Wrap::Link(url) => self.push(Inline::Link {
                    url,
                    body: without_link_look(body),
                }),
                Wrap::Jump(label) => self.push(Inline::Jump {
                    label,
                    body: without_link_look(body),
                    page: false,
                }),
                Wrap::Page(label) => self.push(Inline::Jump {
                    label,
                    body,
                    page: true,
                }),
                Wrap::Nothing => body.into_iter().for_each(|i| self.push(i)),
                Wrap::Dropped => {}
            }
        }
    }
}

/// Links look like links without help, so the blue and the line under them
/// that Word writes out go.
pub(super) fn without_link_look(body: Vec<Inline>) -> Vec<Inline> {
    body.into_iter()
        .flat_map(|i| match i {
            Inline::Marked(Mark::Underline, inner) | Inline::Coloured(_, inner) => {
                without_link_look(inner)
            }
            Inline::Marked(mark, inner) => vec![Inline::Marked(mark, without_link_look(inner))],
            other => vec![other],
        })
        .collect()
}

impl Word<'_> {
    /// The sign for one end of the words the comment named by `node` is on.
    pub(super) fn sign(&self, node: Node, end: bool) -> String {
        let n = attr(node, "id").and_then(|id| self.signs.get(id));
        n.and_then(|n| remarks::sign(*n, end))
            .map(String::from)
            .unwrap_or_default()
    }

    /// Everything in a paragraph, or in something that wraps runs in one.
    pub(super) fn runs(&mut self, node: Node, line: &mut Line, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for n in elements(node) {
            match n.tag_name().name() {
                "r" => self.run(n, line),
                "hyperlink" => {
                    let url = attr(n, "id")
                        .and_then(|id| self.relations.get(id))
                        .filter(|r| r.external)
                        .map(|r| r.target.clone());
                    let wrap = match (url, attr(n, "anchor")) {
                        (Some(url), Some(anchor)) if !url.contains('#') => {
                            Wrap::Link(format!("{url}#{anchor}"))
                        }
                        (Some(url), _) => Wrap::Link(url),
                        (None, Some(anchor)) => Wrap::Jump(anchor.to_string()),
                        (None, None) => Wrap::Nothing,
                    };
                    let count = line.open.len();
                    line.open.push((wrap, Vec::new()));
                    self.runs(n, line, depth + 1);
                    line.close_to(count);
                }
                "fldSimple" => {
                    let instruction = attr(n, "instr").unwrap_or_default().to_string();
                    self.fields.push(Field {
                        instruction,
                        showing: false,
                        wraps: 0,
                        hidden: false,
                        beside: String::new(),
                        works: false,
                    });
                    self.field_shows(line);
                    self.runs(n, line, depth + 1);
                    self.field_ends(line);
                }
                "ins" | "moveTo" => {
                    self.notes.add(Kind::TrackedChanges, "");
                    self.runs(n, line, depth + 1);
                }
                "del" | "moveFrom" => self.notes.add(Kind::TrackedChanges, ""),
                name @ ("commentRangeStart" | "commentRangeEnd") => {
                    if name == "commentRangeEnd" {
                        line.sign_end(&self.sign(n, true));
                    } else {
                        line.sign_start(&self.sign(n, false));
                    }
                }
                "bookmarkStart" => {
                    if let Some(name) = attr(n, "name") {
                        line.bookmarks.push(name.to_string());
                    }
                }
                "oMath" => {
                    if let Some(m) = omml::convert(n) {
                        line.push(Inline::Math(m));
                    }
                }
                "oMathPara" => {
                    for m in elements(n).filter(|m| m.tag_name().name() == "oMath") {
                        if let Some(typst) = omml::convert(m) {
                            line.push(Inline::DisplayMath(typst));
                            line.numbered |= omml::has_number(m);
                        }
                    }
                }
                "sdt" => {
                    let Some(inside) = child(n, "sdtContent") else {
                        continue;
                    };
                    if let Some(done) = ticked(n) {
                        line.push(Inline::Text(BOXES[usize::from(done)].into()));
                        continue;
                    }
                    let tag = tag(n).filter(|t| Works::is_tag(t));
                    let count = line.open.len();
                    if tag.is_some() {
                        line.open.push((Wrap::Nothing, Vec::new()));
                    }
                    self.runs(inside, line, depth + 1);
                    if let Some(tag) = tag {
                        let body = line.taken(count);
                        let shown = plain(&body);
                        match self.works.tag(tag, &without_signs(&shown)) {
                            Some(citations) => line.put_citations(&shown, citations),
                            None => {
                                self.notes.add(Kind::Fields, "citations");
                                body.into_iter().for_each(|i| line.push(i));
                            }
                        }
                    }
                }
                "AlternateContent" => {
                    if let Some(inside) = child(n, "Choice").or_else(|| child(n, "Fallback")) {
                        self.runs(inside, line, depth + 1);
                    }
                }
                "smartTag" | "customXml" | "dir" | "bdo" => self.runs(n, line, depth + 1),
                _ => {}
            }
        }
    }

    pub(super) fn run(&mut self, node: Node, line: &mut Line) {
        let settings = child(node, "rPr");
        let mut look = Look::read(settings, None);
        let mut own = None;
        if let Some(id) = settings
            .and_then(|p| child(p, "rStyle"))
            .and_then(|s| attr(s, "val"))
            && let Some(style) = self.styles.by_id.get(id)
        {
            let name = style.name.as_str();
            // Links and note marks look the part without help, and "Char"
            // styles are the run half of a paragraph style.
            let skip = matches!(
                name,
                "hyperlink"
                    | "followedhyperlink"
                    | "footnote reference"
                    | "endnote reference"
                    | "page number"
            ) || name.ends_with(" char");
            if !skip {
                if style.custom && self.styles.look(id).mono != Some(true) {
                    own = self.own_style(id, true);
                } else {
                    look = look.over(self.styles.look(id));
                }
            }
        }
        if look.hidden == Some(true) {
            let (fields, rest): (Vec<_>, Vec<_>) = elements(node)
                .filter(|n| n.tag_name().name() != "rPr")
                .partition(|n| matches!(n.tag_name().name(), "fldChar" | "instrText"));
            if !rest.is_empty() {
                self.notes.add(Kind::HiddenText, "");
            }
            for n in fields {
                self.run_part(n, line, &mut Vec::new(), &look, None, 0);
            }
            return;
        }
        look.share = look
            .size
            .zip(self.among)
            .filter(|_| look.raised.is_none())
            .and_then(|(size, among)| sizes::share(size, among));
        look.language = self.spoken.of(node);
        let mut runs = Vec::new();
        for n in elements(node) {
            self.run_part(n, line, &mut runs, &look, own.as_deref(), 0);
        }
        flush(line, &mut runs, &look, own.as_deref());
    }

    pub(super) fn run_part(
        &mut self,
        n: Node,
        line: &mut Line,
        runs: &mut Vec<Inline>,
        look: &Look,
        own: Option<&str>,
        depth: usize,
    ) {
        let text = |t: &str| Inline::Text(t.to_string());
        match n.tag_name().name() {
            // Spaces with a line under them are there to be written on.
            "t" if look.underline == Some(true) && is_long_space(n) => {
                flush(line, runs, look, own);
                push_blank(line.here());
            }
            "t" => {
                let mut words = std::mem::take(&mut line.signs);
                match forms::instead(n, self.depth > 3) {
                    Some(blank) => words += &blank,
                    None => words += &forms::in_symbols(n),
                }
                runs.push(Inline::Text(words));
            }
            "tab" | "ptab" => {
                let tab = match look.underline {
                    Some(true) => Tab::Line,
                    _ => self.tab(n),
                };
                if tab == Tab::Space && self.keeps_tabs {
                    runs.push(Inline::Tab);
                    return;
                }
                if tab != Tab::Line {
                    runs.push(text(" "));
                }
                if tab == Tab::Space {
                    return;
                }
                flush(line, runs, look, own);
                let here = line.here();
                match tab {
                    Tab::Line => push_blank(here),
                    Tab::Dots => here.push(Inline::Call(DOTS.into())),
                    _ => here.push(Inline::Call(TO_RIGHT.into())),
                }
                if tab != Tab::Line {
                    runs.push(text(" "));
                }
            }
            "br" | "cr" => match attr(n, "type") {
                Some(on @ ("page" | "column")) => {
                    flush(line, runs, look, own);
                    // Word itself goes on to a new page where there is but
                    // one column.
                    let next = match on == "column" && self.columns > 1 {
                        true => Block::ColumnBreak,
                        false => Block::PageBreak,
                    };
                    line.breaks.push((line.done.len(), next));
                }
                _ => runs.push(Inline::LineBreak),
            },
            "noBreakHyphen" => runs.push(text("\u{2011}")),
            "softHyphen" => runs.push(text("\u{ad}")),
            "sym" => {
                let c = symbol(attr(n, "font"), attr(n, "char"));
                if c == '□' {
                    self.notes.add(Kind::Symbols, "");
                }
                runs.push(text(&c.to_string()));
            }
            "fldChar" => {
                if let Some(done) = ticked_field(n) {
                    runs.push(text(&BOXES[usize::from(done)].to_string()));
                } else if let Some(blank) = forms::blank_field(n, self.depth > 3) {
                    runs.push(text(&blank));
                }
                flush(line, runs, look, own);
                match attr(n, "fldCharType") {
                    Some("begin") => self.fields.push(Field {
                        instruction: String::new(),
                        showing: false,
                        wraps: line.open.len(),
                        hidden: look.hidden == Some(true),
                        beside: child(n, "fldData").map(beside).unwrap_or_default(),
                        works: false,
                    }),
                    Some("separate") => self.field_shows(line),
                    Some("end") => self.field_ends(line),
                    _ => {}
                }
            }
            "instrText" => {
                if let Some(f) = self.fields.last_mut().filter(|f| !f.showing) {
                    f.instruction.push_str(n.text().unwrap_or_default());
                }
            }
            name @ ("footnoteReference" | "endnoteReference") => {
                let element = name.trim_end_matches("Reference").to_string();
                if element == "endnote" {
                    self.notes.add(Kind::Endnotes, "");
                }
                let id = attr(n, "id").unwrap_or_default().to_string();
                let note = (element, id);
                if let Some(body) = self.footnotes.remove(&note) {
                    flush(line, runs, look, own);
                    let again = self.noted.values().any(|n| *n == note);
                    let name = again.then(|| self.note_name(&note));
                    line.push(Inline::Footnote {
                        name: name.unwrap_or_default(),
                        body,
                    });
                }
            }
            "commentReference" => {
                flush(line, runs, look, own);
                let sign = self.sign(n, true);
                line.sign_end(&sign);
            }
            "drawing" => {
                flush(line, runs, look, own);
                self.drawing(n, line);
            }
            "pict" | "object" => {
                flush(line, runs, look, own);
                self.old_picture(n, line);
            }
            "AlternateContent" if depth < 4 => {
                if let Some(inside) = child(n, "Choice").or_else(|| child(n, "Fallback")) {
                    for n in elements(inside) {
                        self.run_part(n, line, runs, look, own, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }

    /// What a field shows starts here; what it is says what to make of it.
    pub(super) fn field_shows(&mut self, line: &mut Line) {
        let Some(f) = self.fields.last_mut() else {
            return;
        };
        f.showing = true;
        f.wraps = line.open.len();
        let words = instruction(&f.instruction);
        let mut rest = words.iter().skip(1);
        let name = words.first().map(|w| w.to_ascii_uppercase());
        let wrap = match name.as_deref().filter(|_| !f.hidden) {
            Some("HYPERLINK") => {
                let mut url = None;
                let mut anchor = None;
                while let Some(w) = rest.next() {
                    match w.as_str() {
                        "\\l" => anchor = rest.next().cloned(),
                        "\\o" | "\\t" | "\\m" => {
                            rest.next();
                        }
                        w if w.starts_with('\\') => {}
                        w => url = Some(w.to_string()),
                    }
                }
                match (url, anchor) {
                    (Some(url), Some(a)) => Wrap::Link(format!("{url}#{a}")),
                    (Some(url), None) => Wrap::Link(url),
                    (None, Some(a)) => Wrap::Jump(a),
                    (None, None) => Wrap::Nothing,
                }
            }
            Some("REF") => match rest.next() {
                Some(name) => Wrap::Jump(name.clone()),
                None => Wrap::Nothing,
            },
            // One with `\p` may say "above" and not a number.
            Some("PAGEREF") if !words.iter().any(|w| w == "\\p") => match rest.next() {
                Some(name) => Wrap::Page(name.clone()),
                None => Wrap::Nothing,
            },
            Some("TOC") => {
                line.contents = Some(f.instruction.clone());
                Wrap::Nothing
            }
            Some("INDEX") => {
                let columns = rest.skip_while(|w| *w != "\\c").nth(1);
                match (&mut self.index, columns) {
                    (Some(index), Some(n)) => *index = n.parse().unwrap_or(1).clamp(1, 4),
                    (Some(_), None) => {}
                    (None, _) => return line.open.push((Wrap::Nothing, Vec::new())),
                }
                line.index = Some(line.done.len());
                Wrap::Dropped
            }
            Some("ADDIN" | "BIBLIOGRAPHY") if self.works.is_list(&f.instruction, self.notes) => {
                f.works = true;
                line.works = Some(line.done.len());
                Wrap::Dropped
            }
            _ => Wrap::Nothing,
        };
        line.open.push((wrap, Vec::new()));
    }

    pub(super) fn field_ends(&mut self, line: &mut Line) {
        let Some(f) = self.fields.pop() else {
            return;
        };
        let words = instruction(&f.instruction);
        let name = words.first().map(|w| w.to_ascii_uppercase());
        let cites = matches!(name.as_deref(), Some("ADDIN" | "CITATION"));
        if f.showing && cites && !f.works && !f.hidden {
            let body = line.taken(f.wraps);
            let shown = plain(&body);
            let words = without_signs(&shown);
            if let Some(citations) = self.works.field(&f.instruction, &f.beside, &words) {
                return line.put_citations(&shown, citations);
            }
            body.into_iter().for_each(|i| line.push(i));
        } else if let Some(note) = self.marked_again(&words).filter(|_| f.showing && !f.hidden) {
            let signs = remarks::signs_in(&plain(&line.taken(f.wraps)));
            let name = self.note_name(&note);
            let [start, end] = signs.map(Inline::Text);
            [start, Inline::FootnoteAgain(name), end]
                .into_iter()
                .for_each(|i| line.push(i));
            return;
        } else if f.showing {
            line.close_to(f.wraps);
        }
        if f.hidden && name.as_deref() != Some("XE") {
            return;
        }
        match name.as_deref() {
            // One that shows nothing only counts.
            Some("SEQ") if words.iter().any(|w| w.eq_ignore_ascii_case("\\h")) => {}
            Some("SEQ") if line.open.is_empty() && line.caption.is_none() => {
                let name = words.get(1).cloned().unwrap_or_default();
                line.caption = Some((name, line.done.len()));
            }
            Some("XE") => {
                if let Some(mark) = indexed(&f.instruction) {
                    self.index.get_or_insert(1);
                    line.push(mark);
                }
            }
            Some(
                "TOC" | "HYPERLINK" | "REF" | "PAGEREF" | "SEQ" | "STYLEREF" | "PAGE" | "NUMPAGES"
                | "INDEX" | "TC" | "RD" | "SYMBOL" | "FORMTEXT" | "FORMCHECKBOX" | "FORMDROPDOWN"
                | "=",
            )
            | None => {}
            // Made again, or only what EndNote keeps for the one around it.
            Some("ADDIN" | "BIBLIOGRAPHY") if f.works || !f.showing => {}
            Some("CITATION" | "ADDIN" | "BIBLIOGRAPHY") => {
                self.notes.add(Kind::Fields, "citations")
            }
            Some("DATE" | "TIME" | "CREATEDATE" | "SAVEDATE" | "PRINTDATE") => {
                self.notes.add(Kind::Fields, "dates")
            }
            Some("AUTHOR" | "USERNAME" | "USERINITIALS" | "LASTSAVEDBY") => {
                self.notes.add(Kind::Fields, "names")
            }
            Some(_) => self.notes.add(Kind::Fields, "other values"),
        }
    }

    /// The note that a field of these `words` marks once more (issue #582).
    /// One without `\f` is a number among the words, as in "see note 3".
    fn marked_again(&self, words: &[String]) -> Option<(String, String)> {
        let is = words.first()?.eq_ignore_ascii_case("NOTEREF");
        let marks = is && words.iter().any(|w| w.eq_ignore_ascii_case("\\f"));
        marks.then(|| self.noted.get(words.get(1)?).cloned())?
    }

    /// The label of a note that is marked more than once.
    fn note_name(&mut self, note: &(String, String)) -> String {
        // No bookmark has a space in its name.
        let key = format!("{} {}", note.0, note.1);
        if let Some((label, _)) = self.labels.get(&key) {
            return label.clone();
        }
        self.label("note", super::Target::Place, &[key])
    }

    pub(super) fn drawing(&mut self, node: Node, line: &mut Line) {
        let find = |name: &str| node.descendants().find(|n| n.tag_name().name() == name);
        let about = find("docPr");
        let alt = about
            .and_then(|d| attr(d, "descr").or_else(|| attr(d, "title")))
            .unwrap_or_default()
            .to_string();
        let length = |n: Node| {
            let across: f64 = attr(n, "cx")?.parse().ok()?;
            Some(across / 360_000.0).filter(|w| *w > 0.05)
        };
        // A group may hold several pictures and boxes.
        let mut pictures = Vec::new();
        let mut boxes = Vec::new();
        outermost(node, &mut |n| match n.tag_name().name() {
            "blip" => {
                pictures.push(n);
                true
            }
            "txbxContent" => {
                boxes.push(n);
                true
            }
            _ => false,
        });
        let one = pictures.len() == 1;
        for blip in &pictures {
            // The sharp version first, where Word keeps two.
            let sharp = blip
                .descendants()
                .find(|n| n.tag_name().name() == "svgBlip");
            let shown = shown_of(*blip);
            // Quoin crops and turns pictures of dots only.
            let sharp = sharp.filter(|_| shown == PictureShown::default());
            let ids: Vec<String> = sharp
                .into_iter()
                .chain([*blip])
                .filter_map(|b| attr(b, "embed").or_else(|| attr(b, "link")))
                .map(str::to_string)
                .collect();
            let own = blip
                .ancestors()
                .find(|n| n.tag_name().name() == "pic")
                .and_then(|p| child(p, "spPr"))
                .and_then(|p| child(p, "xfrm"))
                .and_then(|x| child(x, "ext"))
                .and_then(length);
            let whole = find("extent").and_then(length);
            let width = if one && boxes.is_empty() && shown.quarters == 0 {
                whole
            } else {
                own.or(whole)
            };
            let side = match one && boxes.is_empty() && self.depth <= 3 {
                true => floats(node, width, self.text_width),
                false => Align::Auto,
            };
            self.picture(&ids, alt.clone(), width, shown, side, line);
        }
        let found = !pictures.is_empty() || !boxes.is_empty();
        if !found && self.is_made_here(node, &alt, line) {
            return;
        }
        if let Some(high) = to_draw_in(node).filter(|_| pictures.is_empty()) {
            line.push(Inline::Call(quoin_source::empty_box(high)));
            return;
        }
        for text in boxes {
            self.text_box(text);
        }
        if found {
            return;
        }
        let name = about.and_then(|d| attr(d, "name")).unwrap_or("a drawing");
        self.notes.add(Kind::Drawings, name);
        if !alt.is_empty() {
            line.push(Inline::Text(alt));
        }
    }

    /// A chart, which Quoin draws from the numbers it has with it, or
    /// SmartArt, which is a list of words (issue #554).
    fn is_made_here(&mut self, node: Node, alt: &str, line: &mut Line) -> bool {
        let find = |name: &str| node.descendants().find(|n| n.tag_name().name() == name);
        let id = |name: &str, at: &str| find(name).and_then(|n| attr(n, at)).map(str::to_string);
        let mut part = |id: String| {
            let target = self.relations.get(&id).filter(|r| !r.external)?;
            let target = target.target.clone();
            Some((self.package.part(&target)?, target))
        };
        let mut put = |block: Block| line.breaks.push((line.done.len(), block));
        if let Some((words, name)) = id("chart", "id").and_then(&mut part)
            && let Some(chart) = charts::Chart::read(&words)
        {
            if let Some(title) = &chart.title {
                let title = Inline::Marked(Mark::Strong, vec![Inline::Text(title.clone())]);
                let title = vec![Block::Paragraph(vec![title])];
                put(Block::Aligned(Align::Centre, title));
            }
            let alt = match alt.is_empty() {
                true => chart.alt.clone(),
                false => alt.to_string(),
            };
            let path = self.pictures.add_numbers(&name, chart.csv.clone());
            put(Block::Picture(Picture {
                alt,
                width: None,
                side: Align::Auto,
                chart: Some(chart.call(path.clone())),
                path,
            }));
            self.notes.add(Kind::Charts, "");
            return true;
        }
        if let Some((words, _)) = id("relIds", "dm").and_then(&mut part)
            && let Some(list) = charts::smart_art(&words)
        {
            put(list);
            self.notes.add(Kind::SmartArt, "");
            return true;
        }
        false
    }

    fn text_box(&mut self, node: Node) {
        let outer = std::mem::take(&mut self.boxes);
        let blocks = self.story(node);
        self.boxes = outer;
        if !blocks.is_empty() {
            self.notes.add(Kind::TextBoxes, "");
            match shape_look(node).filter(|_| !self.cover) {
                Some(look) => {
                    let style = self.box_style(look);
                    self.boxes.push(Block::Boxed(style, blocks));
                }
                None => self.boxes.extend(blocks),
            }
        }
    }

    /// Pictures and text boxes as Word wrote them before 2010.
    pub(super) fn old_picture(&mut self, node: Node, line: &mut Line) {
        let find = |name: &str| node.descendants().find(|n| n.tag_name().name() == name);
        if let Some(id) = find("imagedata").and_then(|i| attr(i, "id")) {
            let shape = find("shape");
            let alt = shape.and_then(|s| attr(s, "alt")).unwrap_or_default();
            let width = shape.and_then(|s| attr(s, "style")).and_then(|s| {
                let value = s.split(';').find_map(|p| p.trim().strip_prefix("width:"))?;
                let points: f64 = value.trim().strip_suffix("pt")?.parse().ok()?;
                Some(points / 72.0 * 2.54)
            });
            let (shown, side) = (PictureShown::default(), Align::Auto);
            self.picture(&[id.to_string()], alt.to_string(), width, shown, side, line);
        } else if let Some(text) = find("txbxContent") {
            self.text_box(text);
        } else if find("shape").is_some() || find("group").is_some() {
            self.notes.add(Kind::Drawings, "a drawing");
        }
    }

    /// The first of `ids` that Quoin can show.
    pub(super) fn picture(
        &mut self,
        ids: &[String],
        alt: String,
        width: Option<f64>,
        shown: PictureShown,
        side: Align,
        line: &mut Line,
    ) {
        let mut missed = None;
        for id in ids {
            let Some(relation) = self.relations.get(id).cloned() else {
                continue;
            };
            if relation.external {
                self.notes.add(Kind::PictureOnline, &relation.target);
                let words = if alt.is_empty() {
                    &relation.target
                } else {
                    &alt
                };
                line.push(Inline::Link {
                    body: vec![Inline::Text(words.clone())],
                    url: relation.target,
                });
                return;
            }
            let name = relation.target;
            let path = self
                .package
                .bytes(&name, MAX_PICTURE_BYTES)
                .and_then(|b| self.pictures.add_shown(&name, b, shown));
            match path {
                Some((path, shape)) => {
                    // The file says how wide it was before it was turned.
                    let width = width.map(|w| w * shape.unwrap_or(1.0));
                    line.push(Inline::Picture(Picture {
                        path,
                        alt,
                        width: width.map(Width::Cm),
                        side,
                        chart: None,
                    }));
                    return;
                }
                None => missed = Some(name),
            }
        }
        if let Some(name) = missed {
            let name = name.rsplit('/').next().unwrap_or(&name);
            self.notes.add(Kind::PictureUnreadable, name);
            if !alt.is_empty() {
                line.push(Inline::Text(alt));
            }
        }
    }
}

/// Writes what `runs` holds into the line, looking as `look` says.
pub(super) fn flush(line: &mut Line, runs: &mut Vec<Inline>, look: &Look, own: Option<&str>) {
    if runs.is_empty() {
        return;
    }
    let mut body = std::mem::take(runs);
    let words_only = body.iter().all(|r| matches!(r, Inline::Text(_)));
    if look.mono == Some(true) && words_only && !plain(&body).trim().is_empty() {
        line.push(Inline::Code(plain(&body)));
        return;
    }
    // Always in the same order, so that neighbours in the same marks join.
    for (on, mark) in [
        (
            look.raised.is_some(),
            look.raised.unwrap_or(Mark::Superscript),
        ),
        (look.small_caps == Some(true), Mark::SmallCaps),
        (look.strike == Some(true), Mark::Strike),
        (look.underline == Some(true), Mark::Underline),
        (look.highlight == Some(true), Mark::Highlight),
        (look.italic == Some(true), Mark::Emphasis),
        (look.bold == Some(true), Mark::Strong),
    ] {
        if on {
            body = vec![Inline::Marked(mark, body)];
        }
    }
    if let Some(share) = look.share.filter(|_| !plain(&body).trim().is_empty()) {
        body = vec![Inline::Marked(Mark::Size(share), body)];
    }
    if let Some(c) = &look.colour {
        body = vec![Inline::Coloured(c.clone(), body)];
    }
    if let Some(language) = look.language {
        body = vec![Inline::Marked(Mark::Language(language), body)];
    }
    if let Some(name) = own {
        body = vec![Inline::Styled {
            style: name.to_string(),
            body,
        }];
    }
    body.into_iter().for_each(|i| line.push(i));
}

/// The tag of a content control, which only its maker reads.
pub(super) fn tag<'a>(control: Node<'a, '_>) -> Option<&'a str> {
    attr(child(child(control, "sdtPr")?, "tag")?, "val")
}

/// How the text box looks that `inside` is the words of, or nothing for one
/// that shows no more than them.
fn shape_look(inside: Node) -> Option<StyleLook> {
    let named = |names: [&str; 3]| {
        let mut around = inside.ancestors().skip(1);
        around.find(|a| names.contains(&a.tag_name().name()))
    };
    let is_off = |n: Node, name| matches!(attr(n, name), Some("f" | "false" | "0"));
    let (fill, line) = if let Some(shape) = named(["wsp", "sp", "wsp"]) {
        let looks = child(shape, "spPr")?;
        // Its own style draws it where nothing else is said.
        let styled = child(shape, "style").is_some();
        let line = match child(looks, "ln") {
            Some(line) => child(line, "noFill").is_none(),
            None => styled,
        };
        let solid = child(looks, "solidFill");
        let filled = solid.is_some() || styled && child(looks, "noFill").is_none();
        let own = solid.and_then(|s| attr(child(s, "srgbClr")?, "val"));
        (filled.then_some(own), line)
    } else {
        let shape = named(["shape", "rect", "roundrect"])?;
        let own = attr(shape, "fillcolor").and_then(|c| c.split(' ').next()?.strip_prefix('#'));
        let filled = !is_off(shape, "filled");
        (filled.then_some(own), !is_off(shape, "stroked"))
    };
    let colour = fill.flatten().filter(|c| c.len() == 6 && is_hex(c));
    let colour = colour.filter(|c| !c.eq_ignore_ascii_case("ffffff"));
    (line || colour.is_some()).then(|| look(colour, None))
}

/// Whether `t` is so many spaces that nobody typed them between words.
fn is_long_space(t: Node) -> bool {
    let words = t.text().unwrap_or_default();
    words.chars().count() > 5 && words.chars().all(char::is_whitespace)
}

/// Whether the content control `n` is a box to tick, and one that is ticked.
fn ticked(n: Node) -> Option<bool> {
    let is = child(child(n, "sdtPr")?, "checkbox")?;
    let checked = child(is, "checked").and_then(|c| attr(c, "val"));
    Some(matches!(checked, Some("1" | "true" | "on")))
}

/// Whether the field that starts at `n` is a box to tick in one of Word's
/// older forms, and one that is ticked.
fn ticked_field(n: Node) -> Option<bool> {
    let is = child(child(n, "ffData")?, "checkBox")?;
    let set = child(is, "checked").or_else(|| child(is, "default"));
    Some(set.is_some_and(is_on))
}

/// What a field keeps beside its instruction, if it is text.
fn beside(data: Node) -> String {
    let letters = data.text().unwrap_or_default();
    let letters: String = letters.split_whitespace().collect();
    let bytes = STANDARD.decode(letters).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    text.trim_end_matches('\0').to_string()
}

/// A field's instruction in words, with quoted ones whole.
pub(super) fn instruction(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' | '“' | '”' => {
                if quoted {
                    out.push(std::mem::take(&mut word));
                }
                quoted = !quoted;
            }
            c if c.is_whitespace() && !quoted => {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// The mark that an XE field is: `XE "harbour:north wall"`. One that sends the
/// reader to another word has no page, and is left out.
fn indexed(field: &str) -> Option<Inline> {
    let said = field.trim_start().get(2..)?.trim();
    let quoted = said.starts_with(['"', '“', '”']);
    let mut levels = vec![String::new()];
    let mut letters = said.chars().skip(usize::from(quoted));
    while let Some(c) = letters.next() {
        match c {
            '\\' if quoted => levels.last_mut()?.extend(letters.next()),
            ':' => levels.push(String::new()),
            '"' | '“' | '”' if quoted => break,
            c if c.is_whitespace() && !quoted => break,
            c => levels.last_mut()?.push(c),
        }
    }
    let rest: String = letters.collect();
    if rest.contains("\\t") {
        return None;
    }
    index_mark(&levels)
}

/// A character from Word's symbol fonts, which keep their pictures where
/// other fonts have letters. □ stands for one that has no match here.
pub(super) fn symbol(font: Option<&str>, code: Option<&str>) -> char {
    let Some(code) = code.and_then(|c| u32::from_str_radix(c, 16).ok()) else {
        return '□';
    };
    let low = if (0xf000..=0xf0ff).contains(&code) {
        code - 0xf000
    } else {
        code
    };
    match font.unwrap_or_default().to_ascii_lowercase().as_str() {
        "wingdings" => match low {
            0xfc => '✓',
            0xfb => '✗',
            0xfe => '☑',
            0xfd => '☒',
            0xa8 | 0x6f | 0x71 => '☐',
            0xa7 | 0x6e => '▪',
            0x6c | 0x9f => '●',
            0x4a => '☺',
            0x4c => '☹',
            0x28 => '☎',
            0x2a => '✉',
            0xe0 | 0xe8 | 0xf0 => '→',
            0xdf | 0xe7 | 0xef => '←',
            0xe1 | 0xe9 | 0xf1 => '↑',
            0xe2 | 0xea | 0xf2 => '↓',
            0xd8 => '➢',
            0x76 => '❖',
            0xab => '★',
            _ => '□',
        },
        "symbol" => match low {
            0xb7 => '•',
            0xb1 => '±',
            0xb3 => '≥',
            0xa3 => '≤',
            0xb9 => '≠',
            0xbb => '≈',
            0xb4 => '×',
            0xb0 => '°',
            0xa5 => '∞',
            0xae => '→',
            0xac => '←',
            0xde => '⇒',
            0xe5 => '∑',
            0xd6 => '√',
            0xa0 => '€',
            0x41..=0x7a => {
                // Greek, by the letters it is typed with.
                const LATIN: &str = "ABCDEFGHIKLMNOPQRSTUWXYZabcdefghiklmnopqrstuwxyz";
                const GREEK: &str = "ΑΒΧΔΕΦΓΗΙΚΛΜΝΟΠΘΡΣΤΥΩΞΨΖαβχδεφγηικλμνοπθρστυωξψζ";
                char::from_u32(low)
                    .and_then(|c| LATIN.chars().position(|l| l == c))
                    .and_then(|i| GREEK.chars().nth(i))
                    .unwrap_or('□')
            }
            _ => '□',
        },
        // An ordinary font: the character is itself.
        _ => char::from_u32(code)
            .filter(|c| !('\u{e000}'..='\u{f8ff}').contains(c) && !c.is_control())
            .unwrap_or('□'),
    }
}

/// Shows `take` everything in `node`, going no deeper into what it takes.
pub(super) fn outermost<'a, 'i>(node: Node<'a, 'i>, take: &mut impl FnMut(Node<'a, 'i>) -> bool) {
    let mut next: Vec<Node> = elements(node).collect();
    next.reverse();
    while let Some(n) = next.pop() {
        if !take(n) {
            let at = next.len();
            next.extend(elements(n));
            next[at..].reverse();
        }
    }
}

/// How high `drawing` is, in centimetres, where it is a box in the line with a
/// line round it and nothing in it, to draw or write in (issue #483).
fn to_draw_in(drawing: Node) -> Option<f64> {
    let inside = child(drawing, "inline")?;
    let is = |name: &'static str| move |n: &Node| n.tag_name().name() == name;
    let shape = inside.descendants().find(is("wsp"))?;
    let filled = ["t", "blip", "tbl", "drawing", "sym"];
    if (shape.descendants()).any(|n| filled.contains(&n.tag_name().name())) {
        return None;
    }
    let looks = child(shape, "spPr")?;
    let rect = child(looks, "prstGeom").and_then(|g| attr(g, "prst")) == Some("rect");
    let line = child(looks, "ln").is_some_and(|l| child(l, "solidFill").is_some());
    let high: f64 = attr(child(inside, "extent")?, "cy")?.parse().ok()?;
    let high = high / 360_000.0;
    (rect && line && quoin_source::BOX_HIGH.contains(&high)).then_some(high)
}

/// The part of a picture that Word shows, and how it lies there.
fn shown_of(blip: Node) -> PictureShown {
    let Some(picture) = blip.ancestors().find(|n| n.tag_name().name() == "pic") else {
        return PictureShown::default();
    };
    let cut = blip.parent().and_then(|fill| child(fill, "srcRect"));
    let share = |side: &str| {
        let said = cut.and_then(|c| attr(c, side)?.parse::<f64>().ok());
        said.unwrap_or(0.0) / 100_000.0
    };
    let looks = child(picture, "spPr");
    let degrees = looks
        .and_then(|l| attr(child(l, "xfrm")?, "rot")?.parse::<f64>().ok())
        .map(|r| r / 60_000.0);
    let form = looks.and_then(|l| attr(child(l, "prstGeom")?, "prst"));
    PictureShown {
        area: PictureShown::cut(["l", "t", "r", "b"].map(share)),
        // One at a slant is as it would be without that.
        quarters: degrees.map_or(0, |d| (d / 90.0).round().rem_euclid(4.0) as u8),
        round: form == Some("ellipse"),
    }
}

/// Where across the page a picture is that Word has the words go round, and
/// automatic for one that is among them.
fn floats(drawing: Node, width: Option<f64>, text: i64) -> Align {
    let find = |n: Node, name: &str| -> Option<String> {
        let found = n.descendants().find(|n| n.tag_name().name() == name)?;
        Some(found.text()?.trim().to_string())
    };
    // A smaller one is a sign beside some words.
    let Some(width) = width.filter(|w| *w > 1.0) else {
        return Align::Auto;
    };
    let across = child(drawing, "anchor").and_then(|a| child(a, "positionH"));
    let Some(across) = across else {
        return Align::Auto;
    };
    if let Some(side) = find(across, "align") {
        return match side.as_str() {
            "right" | "outside" => Align::Right,
            "center" => Align::Centre,
            _ => Align::Left,
        };
    }
    let start: Option<f64> = find(across, "posOffset").and_then(|o| o.parse().ok());
    let middle = start.unwrap_or(0.0) / 360_000.0 + width / 2.0;
    match middle * 567.0 / text.max(1) as f64 {
        at if at < 0.4 => Align::Left,
        at if at > 0.6 => Align::Right,
        _ => Align::Centre,
    }
}
