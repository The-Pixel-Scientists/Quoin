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
/// `width` of words.
pub(crate) fn edges(running: &Running, width: usize) -> [Option<String>; 2] {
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
