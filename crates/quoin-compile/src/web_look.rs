// SPDX-License-Identifier: AGPL-3.0-or-later
//! The style sheet of a web page and of an EPUB book (issue #360): a page
//! that is good to read on a screen, a phone and paper, in the fonts and
//! colours of the document and its template.
//!
//! A book's fonts and sizes are its reader's to choose, so it takes only
//! the colours, and those only where the page is light.

use std::fmt::Write as _;

use quoin_source::{Frame, Running};
use typst::World;
use typst::text::FontFlags;

use crate::docx_edges;
use crate::dress::Part;
use crate::look::{self, Look};

/// Words, and the lines in a table, where nothing gives them a colour. They
/// are dark enough for small print.
const INK: &str = "#1f2328";
const RULE: &str = "#c4ccd4";

/// The size of the text on a screen, in rems, where it is 11 points high on
/// paper.
const TEXT: f64 = 1.0625;

/// How large the headings are beside the text where no template says.
const STEPS: [f64; 6] = [2.0, 1.5, 1.2, 1.05, 1.0, 1.0];

/// What does not depend on the document.
const PAGE: &str = "\
img, svg { max-width: 100%; height: auto; }
figure { margin: 2em 0; text-align: center; }
figure table { margin: 0 auto; }
figcaption { margin-top: 0.7em; }
table { border-collapse: collapse; margin: 1.5em 0; text-align: start; font-size: 0.95em; line-height: 1.4; }
th, td { padding: 0.45em 0.8em; text-align: start; vertical-align: top; }
td > p, th > p { margin: 0 0 0.5em; }
td > p:last-child, th > p:last-child { margin-bottom: 0; }
.wide { overflow-x: auto; }
pre, code, samp, kbd { font-family: \"DejaVu Sans Mono\", ui-monospace, Menlo, Consolas, monospace; font-size: 0.9em; }
pre { overflow-x: auto; padding: 0.9em 1.1em; background: #f4f6f8; line-height: 1.45; }
pre code { font-size: 1em; }
blockquote { margin: 1.5em 0; padding-inline-start: 1.2em; border-inline-start: 3px solid; }
li { margin: 0.25em 0; }
li > p { margin: 0; }
li > p + p { margin-top: 0.75em; }
li > ul, li > ol { margin: 0.25em 0; }
dt { font-weight: bold; }
dd { margin: 0 0 0.75em 1.5em; }
.template-panel { margin: 1.6em 0; padding: 1.1em 1.4em; print-color-adjust: exact; -webkit-print-color-adjust: exact; }
.template-panel > :first-child { margin-top: 0; }
.template-panel > :last-child { margin-bottom: 0; }
nav ol { padding-inline-start: 0; }
nav ol ol { padding-inline-start: 1.5em; }
sup, sub { line-height: 0; }
[role=\"doc-endnotes\"] { margin-top: 3em; border-top: 1px solid; font-size: 0.9em; }
[role=\"doc-endnotes\"] > ol { padding: 0; list-style: none; }
[role=\"doc-endnotes\"] li > :first-child:is(sup) { margin-inline-end: 0.4em; }
math { font-size: 1.05em; }
";

/// Pages of paper have margins of their own, and no room to scroll.
const PRINTED: &str = "\
@media print {
  body { max-width: none; padding: 0; font-size: 11pt; }
  h1, h2, h3, h4, h5, h6 { break-after: avoid; }
  figure, tr, blockquote { break-inside: avoid; }
  pre { white-space: pre-wrap; }
  .wide, pre { overflow: visible; }
}
";

/// The style sheet of a web page whose headings all went `up` by as many
/// levels.
pub(crate) fn page(look: &Look, up: u32, world: &dyn World) -> String {
    let words = look.font().unwrap_or(look::DEFAULT);
    let headings = look.heading_font().unwrap_or(words);
    let size = (TEXT * look.points() / 11.0).clamp(1.0, 1.75);
    let mut out = String::from(":root { color-scheme: light; }\n");
    let paper = look.paper.as_deref().unwrap_or("fff").to_lowercase();
    let _ = writeln!(
        out,
        "body {{ max-width: 42rem; margin: 0 auto; padding: 2.5rem 1.25rem 4rem; background: #{paper}; color: {INK}; font: {}rem/1.6 {}; overflow-wrap: break-word; }}",
        trim(size),
        fonts(words, world)
    );
    let _ = writeln!(
        out,
        "h1, h2, h3, h4, h5, h6 {{ margin: 1.8em 0 0.6em; font-family: {}; line-height: 1.25; text-wrap: balance; }}\nh1 {{ margin-top: 0; }}",
        fonts(headings, world)
    );
    for (n, usual) in (1_u32..).zip(STEPS) {
        // Typst has the title at the first level, over all the headings.
        let part = match n + up {
            1 => Part::Title,
            level => Part::Heading(level as usize - 1),
        };
        let mut style = String::new();
        let letters = look.letters(part);
        let step = letters
            .as_ref()
            .map_or(usual, |l| (l.size / look.points()).clamp(1.0, 2.6));
        let _ = write!(style, "font-size: {}em;", trim(step));
        if let Some(colour) = look.heading_colour(part) {
            let _ = write!(style, " color: #{};", colour.to_lowercase());
        }
        if let Some(letters) = letters {
            if !letters.bold {
                style.push_str(" font-weight: normal;");
            }
            if letters.italic {
                style.push_str(" font-style: italic;");
            }
        }
        if look.ruled && part == Part::Heading(1) {
            style.push_str(" padding-bottom: 0.3em; border-bottom: 1px solid;");
        }
        let side = match part {
            Part::Heading(level) => look.heading_sides.get(&(level as u8)),
            _ => look.title_side.as_ref(),
        };
        if let Some(side) = side {
            let _ = write!(style, " text-align: {side};");
        }
        let _ = writeln!(out, "h{n} {{ {style} }}");
    }
    if let Some(sign) = look.bullet() {
        let _ = writeln!(out, "ul {{ list-style-type: \"{sign}  \"; }}");
    }
    let accent = look.sheet().and_then(|s| s.accent);
    if let Some(accent) = accent {
        let _ = writeln!(out, "a {{ color: #{}; }}", accent.digits().to_lowercase());
    }
    let caption = look.letters(Part::Caption);
    let step = caption
        .as_ref()
        .map_or(0.9, |l| (l.size / look.points()).clamp(0.8, 1.0));
    let _ = writeln!(
        out,
        "figcaption {{ font-size: {}em;{}{} }}",
        trim(step),
        caption
            .as_ref()
            .filter(|l| l.font != words)
            .and_then(|l| look::name(Some(l.font.clone())))
            .map_or(String::new(), |f| format!(
                " font-family: {};",
                fonts(&f, world)
            )),
        match caption.is_some_and(|l| l.italic) {
            true => " font-style: italic;",
            false => "",
        }
    );
    out.push_str(PAGE);
    out.push_str(&look.in_css());
    if look.hyphens == Some(true) {
        out.push_str("p, li { hyphens: auto; }\n");
    }
    out.push_str(&lines(look));
    out.push_str(&round(&docx_edges::running(world, None)));
    out.push_str(PRINTED);
    out
}

/// The line round the pages of the document, round all of a web page.
fn round(running: &Running) -> String {
    let line = match running.frame {
        None => return String::new(),
        Some(Frame::Thin) => "1px solid",
        Some(Frame::Thick) => "4px solid",
        Some(Frame::Double) => "5px double",
    };
    let colour = running.frame_colour.as_deref();
    let colour = colour.map_or(String::new(), |c| format!(" {c}"));
    format!("main {{ padding: clamp(1rem, 6vw, 2.5rem); border: {line}{colour}; }}\n")
}

/// What a book adds to its own style sheet.
pub(crate) fn book(look: &Look) -> String {
    let mut out = lines(look) + &look.in_css();
    let mut colours = String::new();
    for n in 1..=6 {
        let part = match n {
            1 => Part::Title,
            n => Part::Heading(n - 1),
        };
        if let Some(colour) = look.letters(part).and_then(|l| l.colour) {
            let _ = writeln!(
                colours,
                "  h{n} {{ color: #{}; }}",
                colour.digits().to_lowercase()
            );
        }
    }
    if !colours.is_empty() {
        // Many people read books at night, on a dark page.
        let _ = write!(
            out,
            "@media (prefers-color-scheme: light) {{\n{colours}}}\n"
        );
    }
    out
}

/// The lines of a table: one over it, one under its headings and one under
/// each row.
fn lines(look: &Look) -> String {
    let own = look.sheet().and_then(|s| s.lines.as_ref());
    let (over, under) = own.map_or((INK.into(), RULE.into()), |[over, under]| {
        (
            format!("#{}", over.to_lowercase()),
            format!("#{}", under.to_lowercase()),
        )
    });
    format!(
        "table {{ border-top: 1.5px solid {over}; border-bottom: 1.5px solid {over}; }}\nth, td {{ border-bottom: 1px solid {under}; }}\nthead tr:last-child > * {{ border-bottom: 1px solid {over}; }}\n"
    )
}

/// `font` with what to take where it is not there: one of the same kind that
/// most computers have.
fn fonts(font: &str, world: &dyn World) -> String {
    let book = world.book();
    let flags = book
        .select_family(&font.to_lowercase())
        .next()
        .and_then(|i| book.info(i))
        .map_or(FontFlags::empty(), |info| info.flags);
    let rest = if flags.contains(FontFlags::MONOSPACE) {
        "ui-monospace, Menlo, Consolas, monospace"
    } else if flags.contains(FontFlags::SERIF) || font == look::DEFAULT {
        "Georgia, serif"
    } else {
        "system-ui, sans-serif"
    };
    format!("\"{font}\", {rest}")
}

/// A number with no more than three places, and none that say nothing.
fn trim(n: f64) -> String {
    let text = format!("{n:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}
