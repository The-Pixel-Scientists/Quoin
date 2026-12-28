// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words of a header or footer and where they are. A template made from
//! a Word file keeps how they look as well (`template/edges.rs`).

use quoin_source::Side;
use roxmltree::{Document, Node};

use super::behind;
use super::runs::{instruction, outermost};
use super::styles::Styles;
use crate::edges::{Edge, HEADING, PAGE, PAGES, Under};
use crate::model::Align;
use crate::xml::{attr, child, elements, is_on};

/// Tables in boxes in tables, nested deeper than this, are left out.
const MAX_DEPTH: usize = 40;

/// What Word's own header style has: a tab to the middle and one to the
/// right, in twentieths of a point.
const STOPS: [(i64, Side); 2] = [(4513, Side::Center), (9026, Side::Right)];

impl Edge {
    /// Reads the part of the file that a header or footer is in.
    pub(super) fn read(text: &str, styles: &Styles) -> Self {
        let Ok(tree) = Document::parse(text) else {
            return Self::default();
        };
        let mut reader = Reader {
            styles,
            parts: Vec::new(),
            fields: Vec::new(),
            tabs: 0,
            stops: Vec::new(),
            pictures: false,
            watermark: None,
            behind: None,
        };
        reader.story(tree.root_element(), None, 0);
        Self {
            pictures: reader.pictures,
            watermark: reader.watermark,
            behind: reader.behind,
            ..Self::of(reader.parts)
        }
    }
}

/// The words of a drawing made of letters, as watermarks are. The kind of
/// shape it is has a line for letters as well, with no words.
pub(super) fn letters<'a>(drawing: Node<'a, '_>) -> Option<&'a str> {
    let mut lines = drawing.descendants();
    lines.find_map(|n| attr(n, "string").filter(|_| n.tag_name().name() == "textpath"))
}

struct Field {
    instruction: String,
    /// The words Word kept of it are read, or not: those of a page number
    /// are of one page.
    showing: bool,
}

struct Reader<'a> {
    styles: &'a Styles,
    /// The words in each place.
    parts: Vec<(Side, String)>,
    fields: Vec<Field>,
    /// How many the paragraph being read has had, and where they lead.
    tabs: usize,
    stops: Vec<Side>,
    pictures: bool,
    watermark: Option<String>,
    behind: Option<Under>,
}

impl Reader<'_> {
    /// `side` is where a cell of a table is.
    fn story(&mut self, node: Node, side: Option<Side>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for n in elements(node) {
            match n.tag_name().name() {
                "p" => self.paragraph(n, side, depth),
                "tr" => {
                    let is_cell = |c: &Node| c.tag_name().name() == "tc";
                    let last = elements(n).filter(is_cell).count().saturating_sub(1);
                    for (i, cell) in elements(n).filter(is_cell).enumerate() {
                        let at = match i {
                            0 => Side::Left,
                            i if i == last => Side::Right,
                            _ => Side::Center,
                        };
                        self.story(cell, (last > 0).then_some(at), depth + 1);
                    }
                }
                "tbl" | "sdt" | "sdtContent" | "ins" | "customXml" | "smartTag" => {
                    self.story(n, side, depth + 1);
                }
                _ => {}
            }
        }
    }

    fn paragraph(&mut self, node: Node, cell: Option<Side>, depth: usize) {
        let settings = child(node, "pPr");
        let get = |of: &str, name: &str| -> Option<String> {
            attr(child(settings?, of)?, name).map(str::to_string)
        };
        let style = get("pStyle", "val");
        let aligned = get("jc", "val").map(|jc| match jc.as_str() {
            "center" => Side::Center,
            "right" | "end" => Side::Right,
            _ => Side::Left,
        });
        let styled = || match self.styles.look(style.as_deref()?).align? {
            Align::Centre => Some(Side::Center),
            Align::Right => Some(Side::Right),
            _ => None,
        };
        // Word puts a page number in a frame of its own.
        let framed = get("framePr", "xAlign").and_then(|x| match x.as_str() {
            "center" => Some(Side::Center),
            "right" | "outside" => Some(Side::Right),
            _ => None,
        });
        let own = aligned.or_else(styled).filter(|s| *s != Side::Left);
        let side = framed.or(own).or(cell).unwrap_or(Side::Left);

        // One paragraph may hold another, in a box.
        let outer = (self.tabs, std::mem::take(&mut self.stops));
        let mut stops = STOPS.to_vec();
        for t in settings
            .and_then(|s| child(s, "tabs"))
            .into_iter()
            .flat_map(elements)
        {
            let Some(at) = attr(t, "pos").and_then(|p| p.parse::<i64>().ok()) else {
                continue;
            };
            stops.retain(|(there, _)| (there - at).abs() > 20);
            match attr(t, "val") {
                Some("center") => stops.push((at, Side::Center)),
                Some("right" | "end" | "decimal") => stops.push((at, Side::Right)),
                Some("left" | "start") => stops.push((at, Side::Left)),
                _ => {}
            }
        }
        stops.sort_by_key(|(at, _)| *at);
        self.stops = stops.into_iter().map(|(_, side)| side).collect();
        self.tabs = 0;
        self.parts.push((side, String::new()));
        let at = self.parts.len() - 1;
        self.runs(node, depth);
        // Left is where a line starts, which may be on the right.
        let own = settings.and_then(|s| child(s, "bidi")).map(is_on);
        let styled = || self.styles.look(style.as_deref()?).from_right;
        let from_right = own.or_else(styled).unwrap_or(self.styles.from_right);
        if from_right && self.tabs == 0 && framed.is_none() && cell.is_none() {
            let side = &mut self.parts[at].0;
            *side = match *side {
                Side::Left => Side::Right,
                Side::Center => Side::Center,
                Side::Right => Side::Left,
            };
        }
        (self.tabs, self.stops) = outer;
    }

    fn runs(&mut self, node: Node, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for n in elements(node) {
            match n.tag_name().name() {
                "r" if !is_hidden(n) => self.run(n, depth),
                "hyperlink" | "ins" | "smartTag" | "customXml" | "dir" | "bdo" | "sdt"
                | "sdtContent" => self.runs(n, depth + 1),
                "fldSimple" => {
                    self.fields.push(Field {
                        instruction: attr(n, "instr").unwrap_or_default().to_string(),
                        showing: true,
                    });
                    self.field_shows();
                    self.runs(n, depth + 1);
                    self.fields.pop();
                }
                _ => {}
            }
        }
    }

    fn run(&mut self, node: Node, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for n in elements(node) {
            match n.tag_name().name() {
                "t" => self.words(n.text().unwrap_or_default()),
                "noBreakHyphen" => self.words("-"),
                "br" | "cr" => self.words(" "),
                "tab" | "ptab" if self.shown() => {
                    let side = match attr(n, "alignment") {
                        Some("center") => Some(Side::Center),
                        Some("right") => Some(Side::Right),
                        Some(_) => Some(Side::Left),
                        None => self.stops.get(self.tabs).or(self.stops.last()).copied(),
                    };
                    self.tabs += 1;
                    self.parts.push((side.unwrap_or_default(), String::new()));
                }
                "fldChar" => match attr(n, "fldCharType") {
                    Some("begin") => self.fields.push(Field {
                        instruction: String::new(),
                        showing: false,
                    }),
                    Some("separate") => self.field_shows(),
                    Some("end") => {
                        // One that has never been worked out has no words.
                        if self
                            .fields
                            .last()
                            .is_some_and(|f| !f.instruction.is_empty())
                        {
                            self.field_shows();
                        }
                        self.fields.pop();
                    }
                    _ => {}
                },
                "instrText" => {
                    if let Some(f) = self.fields.last_mut() {
                        f.instruction.push_str(n.text().unwrap_or_default());
                    }
                }
                "AlternateContent" => {
                    if let Some(inside) = child(n, "Choice").or_else(|| child(n, "Fallback")) {
                        self.run(inside, depth + 1);
                    }
                }
                "drawing" | "pict" | "object" => self.drawing(n, depth),
                _ => {}
            }
        }
    }

    /// The words of a text box, or that there is a picture.
    fn drawing(&mut self, node: Node, depth: usize) {
        // Those inside another are read with it.
        let mut boxes = Vec::new();
        outermost(node, &mut |n| {
            let is_box = n.tag_name().name() == "txbxContent";
            if is_box {
                boxes.push(n);
            }
            is_box
        });
        if boxes.is_empty() {
            match letters(node) {
                Some(words) => self.watermark = Some(words.trim().to_string()),
                None => match behind::under(node).filter(|_| self.behind.is_none()) {
                    Some(under) => self.behind = Some(under),
                    None => self.pictures = true,
                },
            }
            return;
        }
        // Where it goes on the page, where it says so in words.
        let side = node
            .descendants()
            .find(|n| n.tag_name().name() == "positionH")
            .and_then(|p| child(p, "align"))
            .and_then(|a| match a.text()?.trim() {
                "center" => Some(Side::Center),
                "right" | "outside" => Some(Side::Right),
                _ => None,
            });
        let here = self.parts.last().map(|(side, _)| *side);
        for b in boxes {
            self.story(b, side, depth + 1);
        }
        // What comes after it in the line is not in the box.
        self.parts.push((here.unwrap_or_default(), String::new()));
    }

    fn shown(&self) -> bool {
        self.fields.iter().all(|f| f.showing)
    }

    fn words(&mut self, text: &str) {
        if self.shown()
            && let Some((_, words)) = self.parts.last_mut()
        {
            words.extend(text.chars().filter(|c| ![PAGE, PAGES, HEADING].contains(c)));
        }
    }

    /// Reads a field by what it is, where that differs from page to page,
    /// and by the words that Word kept of it otherwise.
    fn field_shows(&mut self) {
        let Some(field) = self.fields.last_mut() else {
            return;
        };
        let name = instruction(&field.instruction);
        let sign = match name.first().map(|n| n.to_ascii_uppercase()).as_deref() {
            Some("PAGE") => PAGE,
            Some("NUMPAGES" | "SECTIONPAGES") => PAGES,
            Some("STYLEREF") if name.get(1).is_some_and(|n| is_main(n)) => HEADING,
            _ => {
                field.showing = true;
                return;
            }
        };
        field.instruction.clear();
        field.showing = false;
        if self.fields.iter().rev().skip(1).all(|f| f.showing)
            && let Some((_, words)) = self.parts.last_mut()
        {
            words.push(sign);
        }
    }
}

/// Whether a field that asks for the words of a style asks for main headings.
fn is_main(style: &str) -> bool {
    style == "1" || style.eq_ignore_ascii_case("heading 1")
}

fn is_hidden(run: Node) -> bool {
    child(run, "rPr")
        .and_then(|r| child(r, "vanish"))
        .is_some_and(is_on)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(inside: &str) -> Edge {
        Edge::read(
            &format!(r#"<w:hdr xmlns:w="w" xmlns:a="a">{inside}</w:hdr>"#),
            &Styles::default(),
        )
    }

    fn t(words: &str) -> String {
        format!(r#"<w:r><w:t xml:space="preserve">{words}</w:t></w:r>"#)
    }

    /// A field as Word writes one, with what it showed last.
    fn field(name: &str) -> String {
        let sign = |k: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{k}"/></w:r>"#);
        let (begin, separate, end) = (sign("begin"), sign("separate"), sign("end"));
        let asks = format!("<w:r><w:instrText> {name} \\* MERGEFORMAT </w:instrText></w:r>");
        format!("{begin}{asks}{separate}{}{end}", t("7"))
    }

    const TAB: &str = "<w:r><w:tab/></w:r>";

    fn of(inside: &str) -> (String, Option<(Side, bool)>, bool) {
        let e = read(inside);
        (e.words, e.number, e.joined)
    }

    #[test]
    fn a_number_is_read_with_its_place_and_without_its_words() {
        let (page, pages) = (field("PAGE"), field("NUMPAGES"));
        let p = |inside: &str| format!("<w:p>{inside}</w:p>");
        let centre = r#"<w:pPr><w:jc w:val="center"/></w:pPr>"#;
        assert_eq!(of(&p(&page)), ("".into(), Some((Side::Left, false)), false));
        for (of_all, start) in [("of", "Page "), ("/", ""), ("von", "Seite ")] {
            let line = [centre, &t(start), &page, &t(&format!(" {of_all} ")), &pages].concat();
            assert_eq!(
                of(&p(&line)),
                ("".into(), Some((Side::Center, true)), false)
            );
        }
        // Dashes round it, and words on the other sides.
        assert_eq!(
            of(&p(&[&t("- "), page.as_str(), &t(" -")].concat())),
            ("".into(), Some((Side::Left, false)), false)
        );
        let line = [&t("Harbour Trust"), TAB, TAB, &t("Page "), &page].concat();
        assert_eq!(
            of(&p(&line)),
            ("Harbour Trust".into(), Some((Side::Right, false)), false)
        );
        let line = [&t("Draft | p. "), page.as_str(), &t(" / "), &pages].concat();
        assert_eq!(
            of(&p(&line)),
            ("Draft".into(), Some((Side::Left, true)), false)
        );
        // Tabs of its own in place of the usual two.
        let tabs = r#"<w:pPr><w:tabs><w:tab w:val="clear" w:pos="4513"/><w:tab w:val="clear" w:pos="9026"/><w:tab w:val="right" w:pos="9600"/></w:tabs></w:pPr>"#;
        let line = [tabs, &t("One"), TAB, &page].concat();
        assert_eq!(of(&p(&line)).1, Some((Side::Right, false)));
        // In a field written short, in a control, and in a frame.
        let short = r#"<w:sdt><w:sdtContent><w:p><w:pPr><w:framePr w:xAlign="right"/></w:pPr><w:fldSimple w:instr="PAGE"><w:r><w:t>3</w:t></w:r></w:fldSimple></w:p></w:sdtContent></w:sdt>"#;
        assert_eq!(of(short), ("".into(), Some((Side::Right, false)), false));
    }

    #[test]
    fn words_in_several_places_go_on_one_line() {
        let cell = |inside: &str| format!("<w:tc><w:p>{inside}</w:p></w:tc>");
        let table = format!(
            "<w:tbl><w:tr>{}{}{}</w:tr></w:tbl><w:p/>",
            cell(&t("Harbour Trust")),
            cell(&field("PAGE")),
            cell(&t("May 2027"))
        );
        assert_eq!(
            of(&table),
            (
                "Harbour Trust · May 2027".into(),
                Some((Side::Center, false)),
                true
            )
        );
        // What a field that is not a number shows is kept, hidden words are not.
        let line = [
            field("STYLEREF Title"),
            "<w:r><w:rPr><w:vanish/></w:rPr><w:t>no</w:t></w:r>".into(),
        ];
        assert_eq!(of(&format!("<w:p>{}</w:p>", line.concat())).0, "7");
    }

    #[test]
    fn a_box_in_a_box_is_read_once() {
        let boxes = (0..30).fold(t("Trust"), |inside, _| {
            format!("<w:r><w:drawing><w:txbxContent><w:p>{inside}</w:p></w:txbxContent></w:drawing></w:r>")
        });
        assert!(
            of(&format!("<w:p>{boxes}</w:p>"))
                .0
                .matches("Trust")
                .count()
                < 2
        );
        let two = "<w:r><w:drawing><w:txbxContent><w:p><w:r><w:drawing><w:txbxContent><w:p><w:r><w:t>Trust</w:t></w:r></w:p></w:txbxContent></w:drawing></w:r></w:p></w:txbxContent></w:drawing></w:r>";
        assert_eq!(of(&format!("<w:p>{two}</w:p>")).0, "Trust");
    }

    #[test]
    fn boxes_are_read_once_and_pictures_said() {
        let words = format!(
            "<w:txbxContent><w:p>{}</w:p></w:txbxContent>",
            field("PAGE")
        );
        let drawn = format!(
            "<w:p><w:r><AlternateContent><Choice><w:drawing><positionH><align>right</align></positionH>{words}</w:drawing></Choice><Fallback><w:pict>{words}</w:pict></Fallback></AlternateContent></w:r>{}</w:p>",
            t("After")
        );
        assert_eq!(
            of(&drawn),
            ("After".into(), Some((Side::Right, false)), false)
        );
        let logo = read("<w:p><w:r><w:drawing><blip/></w:drawing></w:r></w:p>");
        assert!(logo.pictures && logo.words.is_empty());
        let mark = read(
            r#"<w:p><w:r><w:pict><shapetype><textpath on="t"/></shapetype><shape><textpath string="DRAFT"/></shape></w:pict></w:r></w:p>"#,
        );
        assert_eq!(mark.watermark.as_deref(), Some("DRAFT"));
        assert!(!mark.pictures);
    }
}
