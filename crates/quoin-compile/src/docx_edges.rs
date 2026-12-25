//! The header and footer of a Word document: the words and page number that
//! run along every page, from the document's own settings.

use std::fmt::Write as _;

use quoin_source::{Config, Document, Running, Side};
use typst::World;
use typst::model::Numbering;
use typst_layout::PagedDocument;

use crate::dom::escape;

/// What runs along the pages of `world`'s document. A number that a template
/// asks for is only known from the pages as they were last drawn.
pub(crate) fn running(world: &dyn World, drawn: Option<&PagedDocument>) -> Running {
    let source = world.source(world.main());
    let text = source.map_or(String::new(), |s| s.text().to_string());
    let mut out = Document::open(text, Config::default()).running();
    let none = Running {
        look: out.look.clone(),
        later: out.later,
        mark: out.mark.clone(),
        mark_by_hand: out.mark_by_hand,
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
pub(crate) fn edges(running: &Running, width: usize, side: usize) -> [Option<String>; 2] {
    let [mut header, footer] = words(running, width);
    if !running.mark.is_empty() {
        let mark = mark(&running.mark, side);
        match &mut header {
            Some(header) => header.insert_str(header.len() - "</w:p>".len(), &mark),
            None => header = Some(only(&running.mark, side)),
        }
    }
    [header, footer]
}

/// The inside of a header with nothing in it but the words across the page.
pub(crate) fn only(words: &str, side: usize) -> String {
    format!(
        "<w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr>{}</w:p>",
        mark(words, side)
    )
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

fn words(running: &Running, width: usize) -> [Option<String>; 2] {
    let number = running.numbers.as_deref().map(fields);
    [(true, &running.header), (false, &running.footer)].map(|(top, words)| {
        // One written by hand may be anything, a number or none of it.
        if [running.footer_by_hand, running.header_by_hand][usize::from(top)] {
            return None;
        }
        let style = if top { "Header" } else { "Footer" };
        let number = number.as_deref().filter(|_| running.top == top);
        let (align, inside) = match (words.is_empty(), number) {
            (true, None) => return None,
            (false, None) => ("", run(words)),
            (true, Some(number)) => {
                let align = match running.side {
                    Side::Left => "",
                    Side::Center => "<w:jc w:val=\"center\"/>",
                    Side::Right => "<w:jc w:val=\"right\"/>",
                };
                (align, number.to_string())
            }
            // The styles have a tab stop in the middle and one at the end.
            (false, Some(number)) => (
                "",
                match running.side {
                    Side::Left => format!("{number}{TAB}{TAB}{}", run(words)),
                    Side::Center => format!("{}{TAB}{number}", run(words)),
                    Side::Right => format!("{}{TAB}{TAB}{number}", run(words)),
                },
            ),
        };
        let tabs = match inside.contains(TAB) && width != STYLED {
            true => format!(
                "<w:tabs><w:tab w:val=\"clear\" w:pos=\"{}\"/><w:tab w:val=\"clear\" w:pos=\"{STYLED}\"/><w:tab w:val=\"center\" w:pos=\"{}\"/><w:tab w:val=\"right\" w:pos=\"{width}\"/></w:tabs>",
                STYLED / 2,
                width / 2
            ),
            false => String::new(),
        };
        Some(format!(
            "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/>{tabs}{align}</w:pPr>{inside}</w:p>"
        ))
    })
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

/// A Typst numbering as Word's fields: the first number of a pattern is the
/// page and the second is how many there are.
fn fields(numbering: &str) -> String {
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
        let _ = write!(
            out,
            "<w:fldSimple w:instr=\" {name} \\* {format} \"><w:r><w:t>{c}</w:t></w:r></w:fldSimple>"
        );
    }
    if !text.is_empty() {
        out.push_str(&run(&text));
    }
    out
}
