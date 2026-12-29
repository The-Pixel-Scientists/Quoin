//! The header and footer of a Word document: the words and page number that
//! run along every page, from the document's own settings.

use std::fmt::Write as _;

use quoin_source::{Config, Document, Frame, Running, Side};
use typst::World;
use typst::model::Numbering;
use typst_layout::PagedDocument;

use crate::docx;
use crate::dom::escape;
use crate::drawn::Picture;
use crate::letterhead::{Letterhead, Line, Part, Run, Words};
use crate::look;
use crate::turns;

/// What runs along the pages of `world`'s document. A number that a template
/// asks for is only known from the pages as they were last drawn.
pub(crate) fn running(world: &dyn World, drawn: Option<&PagedDocument>) -> Running {
    let source = world.source(world.main());
    let text = source.map_or(String::new(), |s| s.text().to_string());
    let mut out = Document::open(&*text, Config::default()).running();
    // What the last page has is not what the others have.
    if out.numbers.is_some() && turns::counts_again(&text) {
        return out;
    }
    let none = Running {
        look: out.look.clone(),
        later: out.later,
        mark: out.mark.clone(),
        mark_by_hand: out.mark_by_hand,
        frame: out.frame,
        frame_colour: out.frame_colour.clone(),
        behind: out.behind.clone(),
        frame_by_hand: out.frame_by_hand,
        bare_first: out.bare_first,
        ..Running::default()
    };
    if out.numbers.is_some() || out == none {
        // The last of them, where the first pages have their own.
        let pages = drawn.map_or(&[][..], |d| d.pages());
        let last = pages.iter().rev().find_map(|p| p.numbering.as_ref());
        let shown = last.map(|numbering| match numbering {
            Numbering::Pattern(pattern) => {
                let pieces = pattern.pieces.iter();
                let shown: String = pieces
                    .map(|(before, kind)| format!("{before}{}", kind.shorthand().unwrap_or("1")))
                    .collect();
                quoin_source::quote(&format!("{shown}{}", pattern.suffix))
            }
            Numbering::Func(_) => "\"1\"".into(),
        });
        out.numbers = shown.or(out.numbers);
    }
    out
}

/// The inside of the header and of the footer, where there is one, over
/// `width` of words, on paper whose shorter side is `side`.
/// With `counted`, each section says how its numbers look.
pub(crate) fn edges(
    running: &Running,
    width: usize,
    side: usize,
    counted: bool,
) -> [Option<String>; 2] {
    let [mut header, footer] = words(running, width, counted);
    if !running.mark.is_empty() {
        let mark = mark(&running.mark, side);
        match &mut header {
            Some(header) => header.insert_str(header.len() - "</w:p>".len(), &mark),
            None => header = Some(only(&running.mark, side)),
        }
    }
    [header, footer]
}

/// The line round the pages, for the settings of a section. Word counts how
/// thick it is in eighths of a point, and how far in it is in points.
pub(crate) fn borders(running: &Running) -> String {
    let Some(frame) = running.frame else {
        return String::new();
    };
    let (kind, thick) = match frame {
        Frame::Double => ("double", frame.stroke()),
        Frame::Thin | Frame::Thick => ("single", frame.stroke()),
    };
    let colour = running.frame_colour.as_deref();
    let colour = colour.map_or("auto".into(), |c| c[1..].to_uppercase());
    let sides = ["top", "left", "bottom", "right"].map(|side| {
        format!(
            "<w:{side} w:val=\"{kind}\" w:sz=\"{:.0}\" w:space=\"28\" w:color=\"{colour}\"/>",
            thick * 8.0
        )
    });
    format!(
        "<w:pgBorders w:offsetFrom=\"page\">{}</w:pgBorders>",
        sides.concat()
    )
}

/// The inside of a header with nothing in it but the words across the page.
fn only(words: &str, side: usize) -> String {
    empty(&mark(words, side))
}

/// The inside of a header with no words, only what stands at a place on the
/// page.
fn empty(placed: &str) -> String {
    format!("<w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr>{placed}</w:p>")
}

/// The header and the footer of the first page, where they are not as the
/// `rest`, on paper whose shorter side is `side`.
pub(crate) fn first(
    running: &Running,
    rest: &[Option<String>; 2],
    side: usize,
    behind: bool,
) -> [Option<String>; 2] {
    // What is across the pages is across the first one too.
    let mark = Some(&running.mark).filter(|m| !m.is_empty());
    match running.bare_first {
        true => [mark.map(|m| only(m, side)), None],
        // With a picture of its own it still has the words of the rest.
        false if behind => rest.clone(),
        false => [None, None],
    }
}

/// Puts the picture `placed` behind the words of `header`.
pub(crate) fn put_behind(header: &mut Option<String>, placed: &str) {
    match header {
        Some(header) => header.insert_str(header.len() - "</w:p>".len(), placed),
        None => *header = Some(empty(placed)),
    }
}

/// `words` across the page, as Word makes a watermark itself, so that
/// **Design > Watermark** finds it. `side` is the shorter of the page's.
fn mark(words: &str, side: usize) -> String {
    // In points. At 45 degrees its width and its height together may be as
    // much as the side is across, less some room at the edges.
    let letters = words.chars().count() as f64;
    let across = side as f64 / 20.0 * std::f64::consts::SQRT_2 * 0.85;
    let high = (across / (0.75 * letters + 1.0)).min(across / 4.0);
    let wide = 0.75 * letters * high;
    format!(
        "<w:r><w:rPr><w:noProof/></w:rPr><w:pict>{ART}<v:shape id=\"PowerPlusWaterMarkObject1\" o:spid=\"_x0000_s2049\" type=\"#_x0000_t136\" alt=\"\" style=\"position:absolute;margin-left:0;margin-top:0;width:{wide:.0}pt;height:{high:.0}pt;rotation:315;z-index:-251658752;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin\" o:allowincell=\"f\" fillcolor=\"silver\" stroked=\"f\"><v:fill opacity=\".5\"/><v:textpath style=\"font-family:&quot;Calibri&quot;;font-size:1pt;font-weight:bold\" string=\"{}\"/></v:shape></w:pict></w:r>",
        escape(words)
    )
}

/// Word's own description of a line of letters stretched to a shape.
const ART: &str = r##"<v:shapetype id="_x0000_t136" coordsize="21600,21600" o:spt="136" adj="10800" path="m@7,l@8,m@5,21600l@6,21600e"><v:formulas><v:f eqn="sum #0 0 10800"/><v:f eqn="prod #0 2 1"/><v:f eqn="sum 21600 0 @1"/><v:f eqn="sum 0 0 @2"/><v:f eqn="sum 21600 0 @3"/><v:f eqn="if @0 @3 0"/><v:f eqn="if @0 21600 @1"/><v:f eqn="if @0 0 @2"/><v:f eqn="if @0 @4 21600"/><v:f eqn="mid @5 @6"/><v:f eqn="mid @8 @5"/><v:f eqn="mid @7 @8"/><v:f eqn="mid @6 @7"/><v:f eqn="sum @6 0 @5"/></v:formulas><v:path textpathok="t" o:connecttype="custom" o:connectlocs="@9,0;@10,10800;@11,21600;@12,10800" o:connectangles="270,180,90,0"/><v:textpath on="t" fitshape="t"/><v:handles><v:h position="#0,bottomRight" xrange="6629,14971"/></v:handles><o:lock v:ext="edit" text="t" shapetype="t"/></v:shapetype>"##;

fn words(running: &Running, width: usize, counted: bool) -> [Option<String>; 2] {
    let number = running.numbers.as_deref().map(|n| fields(n, counted));
    [(true, &running.header), (false, &running.footer)].map(|(top, words)| {
        // One written by hand may be anything, a number or none of it.
        if [running.footer_by_hand, running.header_by_hand][usize::from(top)] {
            return None;
        }
        let style = if top { "Header" } else { "Footer" };
        let number = number.as_deref().filter(|_| running.top == top);
        let (align, inside) = match (words.is_empty(), number) {
            _ if top && running.chapter => {
                let slots = beside_chapter(running).map(|slot| match slot {
                    Some(Slot::Words) => run(words),
                    Some(Slot::Number) => number.unwrap_or_default().to_string(),
                    Some(Slot::Chapter) => HEADING.to_string(),
                    None => String::new(),
                });
                let inside = slots.join(TAB);
                ("", inside.trim_end_matches(TAB).to_string())
            }
            (true, None) => return None,
            (false, None) => ("", run(words)),
            (true, Some(number)) => (jc(running.side), number.to_string()),
            (false, Some(number)) if running.beside => {
                (jc(running.side), run(&format!("{words} ")) + number)
            }
            // There is a tab stop in the middle and one at the end.
            (false, Some(number)) => (
                "",
                match running.side {
                    Side::Left => format!("{number}{TAB}{TAB}{}", run(words)),
                    Side::Center => format!("{}{TAB}{number}", run(words)),
                    Side::Right => format!("{}{TAB}{TAB}{number}", run(words)),
                },
            ),
        };
        // With nothing in the middle there is no stop there: long words go
        // past it, and the number would land on a line of its own.
        let open = inside.contains(&TAB.repeat(2));
        let inside = inside.replace(&TAB.repeat(2), TAB);
        let middle = match open {
            true => String::new(),
            false => format!("<w:tab w:val=\"center\" w:pos=\"{}\"/>", width / 2),
        };
        let tabs = match inside.contains(TAB) && (open || width != STYLED) {
            true => format!(
                "<w:tabs><w:tab w:val=\"clear\" w:pos=\"{}\"/><w:tab w:val=\"clear\" w:pos=\"{STYLED}\"/>{middle}<w:tab w:val=\"right\" w:pos=\"{width}\"/></w:tabs>",
                STYLED / 2,
            ),
            false => String::new(),
        };
        Some(format!(
            "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/>{tabs}{align}</w:pPr>{inside}</w:p>"
        ))
    })
}

/// What puts a paragraph at a side.
fn jc(side: Side) -> &'static str {
    match side {
        // Not where every language starts.
        Side::Left => "<w:jc w:val=\"left\"/>",
        Side::Center => "<w:jc w:val=\"center\"/>",
        Side::Right => "<w:jc w:val=\"right\"/>",
    }
}

/// The field for the first main heading on a page, or the last one before it.
const HEADING: &str = "<w:fldSimple w:instr=\" STYLEREF 1 \"><w:r><w:t></w:t></w:r></w:fldSimple>";

/// What a header has.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Slot {
    Words,
    Number,
    Chapter,
}

/// What a header with the main heading in it has at the left, in the middle
/// and at the right.
pub(crate) fn beside_chapter(running: &Running) -> [Option<Slot>; 3] {
    let words = (!running.header.is_empty()).then_some(Slot::Words);
    let (number, chapter) = (Some(Slot::Number), Some(Slot::Chapter));
    let side = running.numbers.as_ref().filter(|_| running.top);
    match (side.map(|_| running.side), words) {
        (None, None) => [chapter, None, None],
        (None, words) => [words, None, chapter],
        (Some(Side::Left), words) => [number, words, chapter],
        (Some(Side::Center), words) => [words, number, chapter],
        (Some(Side::Right), None) => [chapter, None, number],
        (Some(Side::Right), words) => [words, chapter, number],
    }
}

/// How far across the last tab stop of the styles is.
const STYLED: usize = 9026;

const TAB: &str = "<w:r><w:tab/></w:r>";

fn run(words: &str) -> String {
    format!(
        "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
        escape(words)
    )
}

/// How the page's own number in `numbering` looks, as Word's name for it.
fn format(numbering: Option<&str>) -> &'static str {
    let pattern = numbering.map_or("1", |l| l.trim_matches('"'));
    let known = pattern.chars().find_map(|c| match c {
        '1' => Some("decimal"),
        'i' => Some("lowerRoman"),
        'I' => Some("upperRoman"),
        'a' => Some("lowerLetter"),
        'A' => Some("upperLetter"),
        _ => None,
    });
    known.unwrap_or("decimal")
}

/// Whether the sections of a document say how its numbers look, so that a
/// list of contents has them so too.
pub(crate) fn counted(running: &Running, again: bool) -> bool {
    again || format(running.numbers.as_deref()) != "decimal"
}

/// A Typst numbering as Word's fields: the first number of a pattern is the
/// page and the second is how many there are. With `counted`, the section says
/// how that of the page looks.
fn fields(numbering: &str, counted: bool) -> String {
    let pattern = numbering.trim_matches('"');
    let pattern = if pattern.len() + 2 == numbering.len() {
        pattern
    } else {
        "1"
    };
    let mut out = String::new();
    let mut text = String::new();
    let mut names = ["PAGE", "NUMPAGES"].into_iter();
    for c in pattern.chars() {
        let format = match c {
            '1' => "Arabic",
            'i' => "roman",
            'I' => "ROMAN",
            'a' => "alphabetic",
            'A' => "ALPHABETIC",
            _ => {
                text.push(c);
                continue;
            }
        };
        let Some(name) = names.next() else {
            continue;
        };
        if !text.is_empty() {
            out.push_str(&run(&std::mem::take(&mut text)));
        }
        let format = match counted && name == "PAGE" {
            true => String::new(),
            false => format!("\\* {format} "),
        };
        let _ = write!(
            out,
            "<w:fldSimple w:instr=\" {name} {format}\"><w:r><w:t>{c}</w:t></w:r></w:fldSimple>"
        );
    }
    if !text.is_empty() {
        out.push_str(&run(&text));
    }
    out
}

/// How the numbers of a section look, and what they start at if that is not
/// after those before it.
pub(crate) fn numbered(look: Option<&str>, from: Option<usize>) -> String {
    let start = from.map_or(String::new(), |n| format!(" w:start=\"{n}\""));
    format!("<w:pgNumType w:fmt=\"{}\"{start}/>", format(look))
}

/// A header or footer that a template draws, and the pictures in it.
pub(crate) struct Drawn {
    /// Word's name for the pages it is on.
    pub(crate) pages: &'static str,
    pub(crate) top: bool,
    pub(crate) inside: String,
    /// The number of the first of its pictures.
    pub(crate) from: usize,
    pub(crate) pictures: Vec<Picture>,
}

/// Every header and footer of `letterhead`, on paper with words from `left`
/// to `right` in points, and how far the header is from the top of the page
/// and the footer from its foot. `mark` goes across the pages.
pub(crate) fn drawn(
    letterhead: &Letterhead,
    [left, right]: [f64; 2],
    (mark_words, side): (&str, usize),
) -> (Vec<Drawn>, [u32; 2]) {
    let kinds = [
        ("default", Some(&letterhead.rest)),
        ("first", letterhead.first.as_ref()),
        ("even", letterhead.even.as_ref()),
    ];
    // Word has one distance for all of them.
    let sheets = || kinds.iter().filter_map(|(_, s)| *s);
    let above = sheets().filter_map(|s| s.edges[0].first().map(over));
    let below = sheets().filter_map(|s| s.edges[1].last().map(|l| s.height - under(l)));
    let least =
        |all: &mut dyn Iterator<Item = f64>| all.reduce(f64::min).map_or(35.4, |n| n.max(0.0));
    let distances = [least(&mut above.into_iter()), least(&mut below.into_iter())];
    let mut out: Vec<Drawn> = Vec::new();
    let mut from = 1;
    for (pages, sheet) in kinds {
        let Some(sheet) = sheet else {
            continue;
        };
        for (top, lines) in [(true, &sheet.edges[0]), (false, &sheet.edges[1])] {
            // The rest of the way there.
            let more = match top {
                true => lines.first().map(|l| over(l) - distances[0]),
                false => lines.last().map(|l| sheet.height - under(l) - distances[1]),
            };
            let more = more.map_or(0.0, |n| n.max(0.0));
            let mut inside = flow(lines, [left, right], top, more);
            let mut pictures = Vec::new();
            if top {
                // They stand at places on the page, so either would do.
                let mut anchors = String::new();
                for (n, (x, y, picture)) in sheet.drawings.iter().enumerate() {
                    anchors.push_str(&docx::placed(picture, from + n, [*x, *y]));
                    pictures.push(picture.clone());
                }
                if !mark_words.is_empty() {
                    anchors.push_str(&mark(mark_words, side));
                }
                inside.insert_str(inside.rfind("</w:p>").unwrap_or(0), &anchors);
            }
            let count = pictures.len();
            out.push(Drawn {
                pages,
                top,
                inside,
                from,
                pictures,
            });
            from += count;
        }
    }
    let twips = |points: f64| (points * 20.0).round() as u32;
    (out, distances.map(twips))
}

/// Where the top of a line is and where it ends, in points from the top of
/// the page. Word puts about a fifth of it under the letters.
fn over(line: &Line) -> f64 {
    line.base - line.size * 0.95
}

fn under(line: &Line) -> f64 {
    line.base + line.size * 0.25
}

/// `lines` as Word's paragraphs. Where words stand side by side on lines of
/// their own, all but the first lot go in frames at places on the page.
/// `more` is left over a header or under a footer.
fn flow(lines: &[Line], sides: [f64; 2], top: bool, more: f64) -> String {
    let clash = |l: &[Line]| l[1].base - l[0].base < l[1].size.min(l[0].size) * 0.9;
    let style = if top { "Header" } else { "Footer" };
    if lines.is_empty() {
        return format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr></w:p>");
    }
    if !lines.windows(2).any(clash) {
        return paragraphs(lines, sides, style, Err(more));
    }
    let mut out = String::new();
    let mut own = String::new();
    for (n, block) in side_by_side(lines).iter().enumerate() {
        let parts = || block.iter().flat_map(|l| &l.parts);
        let start = parts().map(|p| p.start).fold(f64::MAX, f64::min);
        let end = parts().map(|p| p.end).fold(0.0, f64::max);
        if n == 0 {
            let first = lines.first().map_or(0.0, over);
            let less = block.first().map_or(0.0, over) - first;
            let more = if top { more + less } else { more };
            own = paragraphs(block, sides, style, Err(more));
            continue;
        }
        let from = block.first().map_or(0.0, over);
        // Another font may be wider.
        let more = (end - start) * 0.15 + 4.0;
        let ragged = parts().any(|p| (p.end - end).abs() > 1.5);
        let (start, end) = match ragged || block.len() == 1 && start < sides[1] / 2.0 {
            true => (start, end + more),
            false => (start - more, end),
        };
        let place = format!(
            "<w:framePr w:w=\"{:.0}\" w:hSpace=\"0\" w:wrap=\"around\" w:vAnchor=\"page\" w:hAnchor=\"page\" w:x=\"{:.0}\" w:y=\"{:.0}\"/>",
            (end - start) * 20.0,
            start * 20.0,
            from * 20.0
        );
        out += &paragraphs(block, [start, end], style, Ok(&place));
    }
    out + &own
}

/// Parts `lines` into those that have nothing above or below each other.
fn side_by_side(lines: &[Line]) -> Vec<Vec<Line>> {
    let mut spans: Vec<[f64; 2]> = Vec::new();
    for part in lines.iter().flat_map(|l| &l.parts) {
        let mut span = [part.start, part.end];
        spans.retain(|[a, b]| {
            let apart = *b < span[0] || span[1] < *a;
            if !apart {
                span = [span[0].min(*a), span[1].max(*b)];
            }
            apart
        });
        spans.push(span);
    }
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let within = |[a, b]: &[f64; 2]| {
        let mine = |p: &&Part| p.start >= *a && p.end <= *b;
        let line = |l: &Line| {
            let parts: Vec<Part> = l.parts.iter().filter(mine).cloned().collect();
            (!parts.is_empty()).then(|| Line { parts, ..l.clone() })
        };
        lines.iter().filter_map(line).collect()
    };
    spans.iter().map(within).collect()
}

/// `lines` with words between `left` and `right`, in a frame at a place on
/// the page or with some more space before or after them.
fn paragraphs(
    lines: &[Line],
    [left, right]: [f64; 2],
    style: &str,
    place: Result<&str, f64>,
) -> String {
    let twips = |points: f64| (points * 20.0).round() as i64;
    let mut out = String::new();
    let mut last: Option<f64> = None;
    for (n, line) in lines.iter().enumerate() {
        let (start, mut end) = (over(line), under(line));
        // Lines closer than Word has them are cut short, and not moved.
        if let Some(next) = lines.get(n + 1) {
            end = end.min(over(next)).max(start + line.size);
        }
        let start = start.max(last.unwrap_or(start));
        let more = place.err().unwrap_or(0.0);
        let first = if style == "Header" { more } else { 0.0 };
        let before = last.map_or(first, |last| start - last);
        let after = match n + 1 == lines.len() && style == "Footer" {
            true => more,
            false => 0.0,
        };
        last = Some(end);
        let (mut tabs, mut indent, mut align) = (String::new(), 0, "");
        let mut inside = String::new();
        for (i, part) in line.parts.iter().enumerate() {
            let middle = (part.start + part.end) / 2.0 - (left + right) / 2.0;
            // Lines that start under each other are not centred, even one
            // as long as there is room for.
            let under = |l: &Line| {
                let [other] = &l.parts[..] else {
                    return false;
                };
                (other.start - part.start).abs() < 0.5 && (other.end - part.end).abs() > 0.5
            };
            let near = [n.checked_sub(1), Some(n + 1)];
            let mut near = near.into_iter().flatten().filter_map(|n| lines.get(n));
            let listed = line.parts.len() == 1 && near.any(under);
            let side = if listed || i == 0 && (part.start - left).abs() < 1.5 {
                "left"
            } else if (part.end - right).abs() < 1.5 {
                "right"
            } else if middle.abs() < 1.5 {
                "center"
            } else {
                "left"
            };
            if line.parts.len() == 1 {
                if side == "left" {
                    indent = twips(part.start - left);
                } else {
                    align = side;
                }
            } else if i > 0 || side != "left" {
                let at = match side {
                    "right" => part.end,
                    "center" => (part.start + part.end) / 2.0,
                    _ => part.start,
                };
                let at = twips(at - left);
                let _ = write!(tabs, "<w:tab w:val=\"{side}\" w:pos=\"{at}\"/>");
                inside.push_str(TAB);
            } else {
                indent = twips(part.start - left);
            }
            part.runs.iter().for_each(|r| inside.push_str(&dressed(r)));
        }
        if !tabs.is_empty() {
            // Those of the style, unless one is where this has its own.
            let clear = [STYLED / 2, STYLED].iter().fold(String::new(), |out, at| {
                match tabs.contains(&format!("w:pos=\"{at}\"")) {
                    true => out,
                    false => out + &format!("<w:tab w:val=\"clear\" w:pos=\"{at}\"/>"),
                }
            });
            tabs = format!("<w:tabs>{clear}{tabs}</w:tabs>");
        }
        let _ = write!(
            out,
            "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/>{}{tabs}<w:spacing w:before=\"{}\" w:after=\"{}\" w:line=\"{}\" w:lineRule=\"exact\"/>",
            place.unwrap_or_default(),
            twips(before),
            twips(after),
            twips(end - start)
        );
        if indent != 0 {
            let _ = write!(out, "<w:ind w:left=\"{indent}\"/>");
        }
        let align = if align.is_empty() { "left" } else { align };
        let _ = write!(out, "<w:jc w:val=\"{align}\"/></w:pPr>{inside}</w:p>");
    }
    out
}

/// Words as they are on the page.
fn dressed(run: &Run) -> String {
    let mut look = match run.font.as_str() {
        look::DEFAULT => String::new(),
        font => look::fonts(font),
    };
    for (on, tag) in [(run.bold, "<w:b/>"), (run.italic, "<w:i/>")] {
        look.push_str(if on { tag } else { "" });
    }
    if let Some(colour) = &run.colour {
        let _ = write!(look, "<w:color w:val=\"{colour}\"/>");
    }
    let _ = write!(look, "<w:sz w:val=\"{}\"/>", (run.size * 2.0).round());
    let said = |words: &str| {
        format!(
            "<w:r><w:rPr>{look}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
            escape(words)
        )
    };
    let field = |name: &str, way: &str| {
        format!(
            "<w:fldSimple w:instr=\" {name} \\* {way} \">{}</w:fldSimple>",
            said("1")
        )
    };
    let words = run.words.iter().map(|w| match w {
        Words::Text(text) => said(text),
        Words::Page(way) => field("PAGE", way),
        Words::Pages => field("NUMPAGES", "Arabic"),
    });
    words.collect()
}
