// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words of a paragraph in an OpenDocument file, and what stands among
//! them, as the runs of a Word file.

use quoin_compile::crop::size;
use roxmltree::Node;

use super::body::{Body, without_mark};
use super::look::{Look, digits, over, points};
use super::write::{emu, escaped, field, paragraph, run, text};
use super::{chart, maths};
use crate::xml::{attr, child, elements, words};

/// The most spaces that one sign stands for.
const MOST_SPACES: usize = 200;

/// The runs of one paragraph, as they are made.
pub(super) struct Runs {
    out: String,
    /// Whole paragraphs that go after this one.
    after: String,
    look: Look,
    style: Option<String>,
    /// The last sign was a space, or there is none yet: one more counts for
    /// nothing.
    spaced: bool,
    /// Where the last words end, for as long as more may join them.
    joins: Option<usize>,
    /// The pictures are somewhere else already.
    pub(super) no_pictures: bool,
}

impl Runs {
    pub(super) fn done(self) -> (String, String) {
        (self.out, self.after)
    }

    fn put(&mut self, inside: &str) {
        self.out += &run(&self.look, self.style.as_deref(), inside);
    }

    /// Words as the file has them, where many spaces are one.
    fn words(&mut self, said: &str) {
        let mut out = String::with_capacity(said.len());
        for c in said.chars() {
            let space = matches!(c, ' ' | '\t' | '\n' | '\r');
            if !space {
                out.push(c);
            } else if !self.spaced {
                out.push(' ');
            }
            self.spaced = space;
        }
        self.say(&out);
    }

    /// Words as they are. Those that look the same are one run, as they are
    /// in Word's own files.
    fn say(&mut self, said: &str) {
        const ENDS: &str = "</w:t></w:r>";
        if said.is_empty() {
            return;
        }
        if self.joins == Some(self.out.len()) && self.out.ends_with(ENDS) {
            self.out.truncate(self.out.len() - ENDS.len());
            self.out += &escaped(said);
            self.out += ENDS;
        } else {
            self.put(&text(said));
        }
        self.joins = Some(self.out.len());
    }

    /// What `f` adds, as what the field `instruction` shows.
    fn in_field(&mut self, instruction: &str, f: impl FnOnce(&mut Self)) {
        let before = std::mem::take(&mut self.out);
        self.joins = None;
        f(self);
        self.joins = None;
        let shown = std::mem::replace(&mut self.out, before);
        self.out += &field(instruction, &shown);
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn inline(&self, look: Look, style: Option<String>) -> Runs {
        Runs {
            out: String::new(),
            after: String::new(),
            look,
            style,
            spaced: true,
            joins: None,
            no_pictures: false,
        }
    }

    /// All that is in `node`, a paragraph or something in one.
    pub(super) fn runs(&mut self, node: Node<'a, 'a>, to: &mut Runs) {
        self.depth += 1;
        if self.depth < 60 {
            for n in node.children() {
                match n.text().filter(|_| n.is_text()) {
                    Some(said) => to.words(said),
                    None if n.is_element() => self.one(n, to),
                    None => {}
                }
            }
        }
        self.depth -= 1;
    }

    fn one(&mut self, n: Node<'a, 'a>, to: &mut Runs) {
        let name = || attr(n, "name").unwrap_or_default();
        match n.tag_name().name() {
            "s" => {
                let count = attr(n, "c").and_then(|c| c.parse().ok()).unwrap_or(1);
                to.say(&" ".repeat(count.min(MOST_SPACES)));
                to.spaced = false;
            }
            "tab" => {
                to.put("<w:tab/>");
                to.spaced = false;
            }
            "line-break" => {
                to.put("<w:br/>");
                to.spaced = true;
            }
            "span" => self.span(n, to),
            "a" => self.link(n, to),
            "bookmark" | "bookmark-start" | "reference-mark" => bookmark(name(), to),
            "reference-mark-start" => match name().strip_prefix("ZOTERO_ITEM") {
                // Zotero has a citation as a name, for want of a better place.
                Some(item) => {
                    let instruction = format!("ADDIN ZOTERO_ITEM {}", without_mark(item));
                    let whole = field(&instruction, "\u{0}");
                    to.out += whole.split('\u{0}').next().unwrap_or_default();
                }
                None => bookmark(name(), to),
            },
            "reference-mark-end" if name().starts_with("ZOTERO_ITEM") => {
                to.out += "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
            }
            "bookmark-ref" | "reference-ref" | "sequence-ref" => {
                let of = attr(n, "ref-name").unwrap_or_default();
                let instruction = match attr(n, "reference-format") {
                    Some("page") => format!("PAGEREF {of} \\h"),
                    Some(f) if f.starts_with("number") => format!("REF {of} \\r \\h"),
                    _ => format!("REF {of} \\h"),
                };
                let shown = without_spaces(of);
                self.shown(n, &instruction.replace(of, &shown), to);
            }
            "sequence" => {
                bookmark(attr(n, "ref-name").unwrap_or_default(), to);
                let label = match name() {
                    "Illustration" => "Figure",
                    other => other,
                };
                self.shown(n, &format!("SEQ {} \\* ARABIC", without_spaces(label)), to);
            }
            "page-number" => self.shown(n, "PAGE", to),
            "page-count" => self.shown(n, "NUMPAGES", to),
            "chapter" => self.shown(n, "STYLEREF \"heading 1\"", to),
            "date" | "time" if attr(n, "fixed") != Some("true") => self.shown(n, "DATE", to),
            "author-name" | "author-initials" => self.shown(n, "AUTHOR", to),
            "note" => self.note(n, to),
            "annotation" => self.comment(n, to),
            "annotation-end" => {
                let ids = &self.shared.comment_ids;
                let same = |id: &Option<String>| id.as_deref() == Some(name());
                if let Some(id) = ids.iter().position(same) {
                    to.out += &format!("<w:commentRangeEnd w:id=\"{id}\"/>");
                }
            }
            "alphabetical-index-mark" | "alphabetical-index-mark-start" => {
                let shown = attr(n, "string-value").map(str::to_owned);
                let shown = shown.unwrap_or_else(|| marked(n));
                let above = ["key1", "key2"].iter().filter_map(|k| attr(n, k));
                let whole = above.chain([shown.trim()]).filter(|w| !w.is_empty());
                let whole = whole.collect::<Vec<_>>().join(":").replace('"', "");
                if !whole.is_empty() {
                    to.out += &field(&format!("XE \"{whole}\""), "");
                }
            }
            "content-control" => self.control(n, to),
            "fieldmark-start" if is_of(n, "FORMTEXT") => {
                let begins = "<w:fldChar w:fldCharType=\"begin\"><w:ffData><w:textInput/></w:ffData></w:fldChar>";
                let whole = field("FORMTEXT", "\u{0}");
                let whole = whole.split('\u{0}').next().unwrap_or_default();
                to.out += &whole.replacen("<w:fldChar w:fldCharType=\"begin\"/>", begins, 1);
            }
            "fieldmark-end" if opens(n, "FORMTEXT") => {
                to.out += "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
            }
            "fieldmark" => form_field(n, to),
            "frame" if to.no_pictures && holds(&n) => {}
            "frame" | "g" | "custom-shape" | "rect" | "ellipse" | "circle" | "line" | "path"
            | "polygon" | "polyline" | "connector" => self.drawing(n, to),
            "ruby" => {
                if let Some(base) = child(n, "ruby-base") {
                    self.runs(base, to);
                }
            }
            "soft-page-break"
            | "change"
            | "change-start"
            | "change-end"
            | "bookmark-end"
            | "reference-mark-end"
            | "alphabetical-index-mark-end"
            | "script"
            | "hidden-paragraph"
            | "tracked-changes"
            | "control" => {}
            // Fields that show words, such as the title, and what goes round some.
            _ => self.runs(n, to),
        }
    }

    /// What is in `n`, as what the field `instruction` shows.
    fn shown(&mut self, n: Node<'a, 'a>, instruction: &str, to: &mut Runs) {
        to.in_field(instruction, |to| self.runs(n, to));
    }

    fn span(&mut self, n: Node<'a, 'a>, to: &mut Runs) {
        let (style, _, own) = self.looks("text", attr(n, "style-name"));
        let look = over(&own, &to.look);
        let around = std::mem::replace(&mut to.look, look);
        let outer = to.style.clone();
        if let Some(style) = style {
            to.style = Some(style.to_owned());
        }
        to.joins = None;
        self.runs(n, to);
        to.joins = None;
        (to.look, to.style) = (around, outer);
    }

    fn link(&mut self, n: Node<'a, 'a>, to: &mut Runs) {
        let to_where = attr(n, "href").unwrap_or_default();
        let begins = match to_where.strip_prefix('#') {
            // A heading or a table by its words, which Word can't go to.
            Some(place) if place.contains('|') || place.is_empty() => None,
            Some(place) => {
                let place = escaped(&without_spaces(place));
                Some(format!("<w:hyperlink w:anchor=\"{place}\">"))
            }
            None if to_where.is_empty() => None,
            None => {
                let id = (self.shared.parts).refer("hyperlink", to_where.to_owned(), true);
                Some(format!("<w:hyperlink r:id=\"{id}\">"))
            }
        };
        to.out += begins.as_deref().unwrap_or_default();
        self.runs(n, to);
        if begins.is_some() {
            to.out += "</w:hyperlink>";
        }
    }

    fn note(&mut self, n: Node<'a, 'a>, to: &mut Runs) {
        let Some(body) = child(n, "note-body") else {
            return;
        };
        let kind = match attr(n, "note-class") {
            Some("endnote") => "endnote",
            _ => "footnote",
        };
        let mut inside = String::new();
        self.blocks(body, &mut inside);
        let all = match kind {
            "endnote" => &mut self.shared.endnotes,
            _ => &mut self.shared.footnotes,
        };
        // Word keeps the lowest numbers for the lines over the notes.
        let id = all.len() + 2;
        all.push(format!("<w:{kind} w:id=\"{id}\">{inside}</w:{kind}>"));
        to.put(&format!("<w:{kind}Reference w:id=\"{id}\"/>"));
        to.spaced = false;
    }

    fn comment(&mut self, n: Node<'a, 'a>, to: &mut Runs) {
        let name = attr(n, "name").map(str::to_owned);
        let id = self.shared.comment_ids.len();
        let said = |what: &str| child(n, what).map(words).unwrap_or_default();
        let lines: Vec<Node> = (n.descendants())
            .filter(|p| matches!(p.tag_name().name(), "p" | "h"))
            .collect();
        let last = lines.len().saturating_sub(1);
        let lines: String = (lines.iter().enumerate())
            .map(|(at, p)| {
                let mark = if at == last {
                    format!(" w:paraId=\"C{id}\"")
                } else {
                    String::new()
                };
                format!("<w:p{mark}><w:r>{}</w:r></w:p>", text(&words(*p)))
            })
            .collect();
        self.shared.comments += &format!(
            "<w:comment w:id=\"{id}\" w:author=\"{}\" w:date=\"{}\">{lines}</w:comment>",
            escaped(&said("creator")),
            escaped(&said("date"))
        );
        let answers = attr(n, "parent-name");
        let answers = answers.and_then(|p| {
            let same = |id: &Option<String>| id.as_deref() == Some(p);
            self.shared.comment_ids.iter().position(same)
        });
        let parent = answers.map(|p| format!(" w:paraIdParent=\"C{p}\""));
        self.shared.threads += &format!(
            "<w:commentEx w:paraId=\"C{id}\"{} w:done=\"{}\"/>",
            parent.unwrap_or_default(),
            u8::from(attr(n, "resolved") == Some("true"))
        );
        to.out += &format!("<w:commentRangeStart w:id=\"{id}\"/>");
        let ends =
            |e: Node| e.tag_name().name() == "annotation-end" && attr(e, "name") == name.as_deref();
        let ranged = name.is_some() && n.document().descendants().any(ends);
        if !ranged {
            to.out += &format!("<w:commentRangeEnd w:id=\"{id}\"/>");
        }
        self.shared.comment_ids.push(name);
    }

    /// A place to fill in, as those that Word has.
    fn control(&mut self, n: Node<'a, 'a>, to: &mut Runs) {
        let is = |name: &str| attr(n, name) == Some("true");
        let mut settings = String::new();
        if is("checkbox") {
            let on = u8::from(is("checked"));
            settings += &format!("<w:checkbox><w:checked w:val=\"{on}\"/></w:checkbox>");
        }
        if is("showing-place-holder") {
            settings += "<w:showingPlcHdr/>";
        }
        let items: String = elements(n)
            .filter(|i| i.tag_name().name() == "list-item")
            .map(|i| {
                let value = attr(i, "value").unwrap_or_default();
                let shown = attr(i, "display-text")
                    .filter(|t| !t.is_empty())
                    .unwrap_or(value);
                let (value, shown) = (escaped(value), escaped(shown));
                format!("<w:listItem w:displayText=\"{shown}\" w:value=\"{value}\"/>")
            })
            .collect();
        if !items.is_empty() {
            settings += &format!("<w:dropDownList>{items}</w:dropDownList>");
        }
        to.out += &format!("<w:sdt><w:sdtPr>{settings}</w:sdtPr><w:sdtContent>");
        self.runs(n, to);
        to.out += "</w:sdtContent></w:sdt>";
    }

    /// Pictures, formulas, charts and boxes with words in them.
    pub(super) fn drawing(&mut self, n: Node<'a, 'a>, to: &mut Runs) {
        if self.depth >= 60 {
            return;
        }
        let about = About::of(n);
        match n.tag_name().name() {
            "frame" => {
                if let Some(object) = child(n, "object")
                    && self.object(object, &about, to)
                {
                    return;
                }
                let images = elements(n).filter(|i| i.tag_name().name() == "image");
                let found: Vec<String> = images
                    .filter_map(|i| attr(i, "href"))
                    .map(|h| h.trim_start_matches("./").to_owned())
                    .filter(|h| self.shared.files.contains_key(h))
                    .collect();
                // The sharpest first of those that everything can show.
                let rank = |name: &String| {
                    let end = name.rsplit('.').next().unwrap_or_default();
                    ["svg", "png", "jpg", "jpeg", "gif", "webp"]
                        .iter()
                        .position(|e| end.eq_ignore_ascii_case(e))
                        .unwrap_or(9)
                };
                if let Some(best) = found.into_iter().min_by_key(rank) {
                    return self.picture(n, &best, &about, to);
                }
                match child(n, "text-box") {
                    Some(inside) => self.text_box(n, inside, to),
                    None => to.put(&about.nothing()),
                }
            }
            "g" => {
                let before = (to.out.len(), to.after.len());
                self.depth += 1;
                let held = |c: &Node| child(*c, "image").is_some() || has_words(*c);
                for c in elements(n).filter(held) {
                    self.drawing(c, to);
                }
                self.depth -= 1;
                if (to.out.len(), to.after.len()) == before {
                    to.put(&about.nothing());
                }
            }
            _ if !has_words(n) => match self.filled_with(n) {
                Some(path) => self.picture(n, &path, &about, to),
                None => to.put(&about.nothing()),
            },
            _ => self.text_box(n, n, to),
        }
    }

    fn picture(&mut self, n: Node<'a, 'a>, path: &str, about: &About, to: &mut Runs) {
        let bytes = self.shared.files.get(path).cloned().unwrap_or_default();
        let name = path.rsplit('/').next().unwrap_or(path).replace(' ', "-");
        // What LibreOffice drew of an object has no ending to its name.
        let name = match bytes.starts_with(b"\x89PNG") && !name.contains('.') {
            true => format!("{name}.png"),
            false => name,
        };
        let id = self
            .shared
            .parts
            .add("image", &format!("media/{name}"), bytes.clone());
        let among = matches!(attr(n, "anchor-type"), Some("as-char") | None);
        let style = attr(n, "style-name");
        let said = |setting: &str| self.styles.said("graphic", style, "graphic", setting);
        // What fills a shape was cut already.
        let clip = said("clip").filter(|_| n.tag_name().name() == "frame");
        let across = match said("horizontal-pos") {
            Some("center") => "<wp:align>center</wp:align>".to_owned(),
            Some("right" | "outside") => "<wp:align>right</wp:align>".to_owned(),
            Some("left" | "inside") => "<wp:align>left</wp:align>".to_owned(),
            _ => {
                let from = attr(n, "x").and_then(points).map_or(0, emu);
                format!("<wp:posOffset>{from}</wp:posOffset>")
            }
        };
        let is = |setting: &str, value: &str| said(setting) == Some(value);
        let behind = is("run-through", "background") && is("wrap", "run-through");
        let behind = u8::from(behind);
        let cut = clip
            .map(|sides| cut_away(sides, &bytes))
            .unwrap_or_default();
        let turned = attr(n, "transform").and_then(turned).unwrap_or(0);
        let form = if is_circle(n) { "ellipse" } else { "rect" };
        let inside = format!(
            "{}{}<pic:pic><pic:blipFill><a:blip r:embed=\"{id}\"/>{cut}</pic:blipFill><pic:spPr><a:xfrm rot=\"{turned}\">{}</a:xfrm><a:prstGeom prst=\"{form}\"/></pic:spPr></pic:pic>",
            about.extent(),
            about.properties(),
            about.extent().replace("wp:extent", "a:ext"),
        );
        to.put(&match among {
            true => format!("<w:drawing><wp:inline>{inside}</wp:inline></w:drawing>"),
            false => format!(
                "<w:drawing><wp:anchor behindDoc=\"{behind}\"><wp:positionH>{across}</wp:positionH>{inside}</wp:anchor></w:drawing>"
            ),
        });
        to.spaced = false;
    }

    /// The picture that fills the shape `n`, which is how LibreOffice keeps
    /// one of Word's in a circle.
    fn filled_with(&self, n: Node<'a, 'a>) -> Option<String> {
        let style = attr(n, "style-name");
        let said = |setting: &str| self.styles.said("graphic", style, "graphic", setting);
        let name = said("fill-image-name").filter(|_| said("fill") == Some("bitmap"))?;
        let path = attr(*self.styles.named.get(&("fill", name))?, "href")?;
        let path = path.trim_start_matches("./").to_owned();
        self.shared.files.contains_key(&path).then_some(path)
    }

    /// A formula or a chart, if `object` is one that can be read.
    fn object(&mut self, object: Node<'a, 'a>, about: &About, to: &mut Runs) -> bool {
        // Some files have the formula right there.
        let here = child(object, "math").and_then(maths::formula);
        let path = attr(object, "href")
            .unwrap_or_default()
            .trim_start_matches("./")
            .trim_end_matches('/');
        let bytes = self.shared.files.get(&format!("{path}/content.xml"));
        let made = here.map(Object::Formula).or_else(|| {
            let tree = String::from_utf8(bytes?.clone()).ok()?;
            let options = roxmltree::ParsingOptions {
                allow_dtd: true,
                ..Default::default()
            };
            let tree = roxmltree::Document::parse_with_options(&tree, options).ok()?;
            let root = tree.root_element();
            maths::formula(root)
                .map(Object::Formula)
                .or_else(|| chart::written(root).map(Object::Chart))
        });
        match made {
            Some(Object::Formula(formula)) => to.out += &formula,
            Some(Object::Chart(inside)) => {
                let name = format!("chart{}.xml", self.shared.parts.count());
                let id = (self.shared.parts).part("chart", &name, "chartSpace", &inside);
                to.put(&format!(
                    "<w:drawing><wp:inline>{}{}<a:chart r:id=\"{id}\"/></wp:inline></w:drawing>",
                    about.extent(),
                    about.properties()
                ));
            }
            None => return false,
        }
        to.spaced = false;
        true
    }

    /// Words in a box of their own on the page. One round a picture and its
    /// caption is there only to keep the two together.
    fn text_box(&mut self, frame: Node<'a, 'a>, inside: Node<'a, 'a>, to: &mut Runs) {
        let mut blocks = String::new();
        self.blocks(inside, &mut blocks);
        let has = |name: &str| inside.descendants().any(|d| d.tag_name().name() == name);
        if has("sequence") && (has("image") || has("table") || has("object")) {
            to.after += &blocks;
            return;
        }
        let style = attr(frame, "style-name");
        let said = |setting: &str| self.styles.said("graphic", style, "graphic", setting);
        let fill = match said("fill") {
            Some("none") => None,
            Some("solid") => digits(said("fill-color")),
            _ => digits(said("background-color")),
        };
        let fill = match fill {
            Some(colour) => format!(" fillcolor=\"#{colour}\""),
            None => " filled=\"f\"".to_owned(),
        };
        let sides = ["border", "border-left", "border-top"];
        let drawn = match frame.tag_name().name() {
            "frame" => sides.iter().any(|s| said(s).is_some_and(|b| b != "none")),
            _ => said("stroke") != Some("none"),
        };
        let stroked = if drawn { "t" } else { "f" };
        to.put(&format!(
            "<w:pict><v:shape{fill} stroked=\"{stroked}\"><v:textbox><w:txbxContent>{blocks}</w:txbxContent></v:textbox></v:shape></w:pict>"
        ));
    }

    /// The pictures in the paragraph `n` that stand there with the caption
    /// they have, as LibreOffice writes the two, or `None` where they don't.
    pub(super) fn over_caption(&mut self, n: Node<'a, 'a>) -> Option<(String, bool)> {
        if !elements(n).any(|c| holds(&c))
            || !n.descendants().any(|d| d.tag_name().name() == "sequence")
        {
            return None;
        }
        let first = n
            .children()
            .find(|c| c.is_element() || c.text().is_some_and(|t| t.trim() != ""));
        let mut runs = self.inline(Look::new(), None);
        for frame in elements(n).filter(holds) {
            self.drawing(frame, &mut runs);
        }
        let whole = paragraph("Standard", &Look::new(), &runs.done().0);
        Some((whole, first.is_some_and(|f| holds(&f))))
    }
}

/// Whether `n` is a frame with a picture or an object in it.
fn holds(n: &Node) -> bool {
    n.tag_name().name() == "frame" && (child(*n, "image").or(child(*n, "object"))).is_some()
}

/// What a drawn object can be read as.
enum Object {
    Formula(String),
    Chart(String),
}

/// How large something drawn is, and what is said of it.
struct About {
    size: Option<(i64, i64)>,
    name: String,
    alt: String,
}

impl About {
    fn of(n: Node) -> Self {
        let length = |name: &str| attr(n, name).and_then(points).map(emu);
        let said = |name: &str| child(n, name).map(words).filter(|w| !w.trim().is_empty());
        Self {
            size: length("width").zip(length("height")),
            name: attr(n, "name").unwrap_or("a drawing").to_owned(),
            alt: said("desc").or_else(|| said("title")).unwrap_or_default(),
        }
    }

    fn extent(&self) -> String {
        let written = |(x, y): (i64, i64)| format!("<wp:extent cx=\"{x}\" cy=\"{y}\"/>");
        self.size.map(written).unwrap_or_default()
    }

    fn properties(&self) -> String {
        let (name, alt) = (escaped(&self.name), escaped(&self.alt));
        format!("<wp:docPr name=\"{name}\" descr=\"{alt}\"/>")
    }

    /// A drawing that nothing here can show, which the reader tells of.
    fn nothing(&self) -> String {
        format!(
            "<w:drawing><wp:inline>{}</wp:inline></w:drawing>",
            self.properties()
        )
    }
}

/// Whether a drawing has words in it, other than those about it.
fn has_words(n: Node) -> bool {
    let is_about = |n: &Node| matches!(n.tag_name().name(), "desc" | "title");
    let mut inside = elements(n).filter(|c| !is_about(c));
    inside.any(|c| !words(c).trim().is_empty())
}

/// Whether the shape `n` is round.
fn is_circle(n: Node) -> bool {
    let kind = child(n, "enhanced-geometry").and_then(|g| attr(g, "type"));
    matches!(n.tag_name().name(), "ellipse" | "circle")
        || matches!(kind, Some("ellipse" | "ooxml-ellipse"))
}

/// How far a drawing is turned by its `transform`, as Word counts it: in
/// parts of a degree, to the right.
fn turned(transform: &str) -> Option<i64> {
    let (_, by) = transform.split_once("rotate")?;
    let by = by.trim_start().strip_prefix('(')?.split(')').next()?;
    let by: f64 = by.trim().parse().ok()?;
    Some((-by.to_degrees() * 60_000.0).round() as i64)
}

/// What `clip` leaves of the picture in `bytes`, which it says as lengths from
/// the top, the right, the bottom and the left, as Word has it.
fn cut_away(clip: &str, bytes: &[u8]) -> String {
    let sides = clip.trim().strip_prefix("rect(").unwrap_or_default();
    let sides: Vec<f64> = sides
        .trim_end_matches(')')
        .split([',', ' '])
        .filter(|s| !s.is_empty())
        .map(|s| points(s).unwrap_or(0.0))
        .collect();
    let [top, right, bottom, left] = sides[..] else {
        return String::new();
    };
    if sides.iter().all(|s| *s <= 0.0) {
        return String::new();
    }
    let Some((wide, high)) = size(bytes, 96.0) else {
        return String::new();
    };
    let share = |side: f64, of: f64| (side.max(0.0) / of * 100_000.0).round();
    format!(
        "<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>",
        share(left, wide),
        share(top, high),
        share(right, wide),
        share(bottom, high),
    )
}

/// Word has no spaces in the names of places.
fn without_spaces(name: &str) -> String {
    name.replace(char::is_whitespace, "_")
        .replace(['"', '\\'], "")
}

fn bookmark(name: &str, to: &mut Runs) {
    if !name.is_empty() {
        let name = escaped(&without_spaces(name));
        to.out += &format!("<w:bookmarkStart w:name=\"{name}\"/>");
    }
}

/// The words from the start of an index entry to its end.
fn marked(start: Node) -> String {
    let id = attr(start, "id");
    let ends =
        |n: &Node| n.tag_name().name() == "alphabetical-index-mark-end" && attr(*n, "id") == id;
    let after = start.next_siblings().skip(1).take_while(|n| !ends(n));
    after.map(words).collect()
}

/// Whether a field of a form is of the kind `kind`.
fn is_of(n: Node, kind: &str) -> bool {
    attr(n, "type").is_some_and(|t| t.ends_with(kind))
}

/// Whether the field that ends at `end` is of the kind `kind`.
fn opens(end: Node, kind: &str) -> bool {
    let starts = |n: &Node| n.tag_name().name() == "fieldmark-start";
    end.prev_siblings()
        .skip(1)
        .find(starts)
        .is_some_and(|n| is_of(n, kind))
}

/// A box to tick, or a list to choose from, in a form of the older kind.
fn form_field(n: Node, to: &mut Runs) {
    let said = |name: &str| {
        let is = |p: &Node| attr(*p, "name").is_some_and(|n| n.ends_with(name));
        let all: Vec<String> = elements(n)
            .filter(is)
            .filter_map(|p| attr(p, "value").map(escaped))
            .collect();
        all
    };
    let begins = |data: String| {
        let begins =
            format!("<w:fldChar w:fldCharType=\"begin\"><w:ffData>{data}</w:ffData></w:fldChar>");
        field("FORM", "").replacen("<w:fldChar w:fldCharType=\"begin\"/>", &begins, 1)
    };
    if is_of(n, "FORMCHECKBOX") {
        let on = said("Checkbox_Checked")
            .iter()
            .any(|v| v == "true" || v == "1");
        let on = u8::from(on);
        let data = format!("<w:checkBox><w:checked w:val=\"{on}\"/></w:checkBox>");
        to.out += &begins(data).replace(" FORM ", " FORMCHECKBOX ");
    } else if is_of(n, "FORMDROPDOWN") {
        let each = |v: &String| format!("<w:listEntry w:val=\"{v}\"/>");
        let entries: String = said("Dropdown_ListEntry").iter().map(each).collect();
        let data = format!("<w:ddList>{entries}</w:ddList>");
        to.out += &begins(data).replace(" FORM ", " FORMDROPDOWN ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_spaces_are_one() {
        let mut runs = Runs {
            out: String::new(),
            after: String::new(),
            look: Look::new(),
            style: None,
            spaced: true,
            joins: None,
            no_pictures: false,
        };
        runs.words("  The \n  quay ");
        runs.words(" at low tide");
        let said: Vec<&str> = runs.out.split("preserve\">").skip(1).collect();
        let said: Vec<&str> = said.iter().filter_map(|s| s.split('<').next()).collect();
        assert_eq!(said, ["The quay at low tide"]);
    }

    #[test]
    fn a_name_without_what_word_cannot_have() {
        assert_eq!(without_spaces("low tide \"1\""), "low_tide_1");
    }
}
