// SPDX-License-Identifier: AGPL-3.0-or-later
//! A PDF for a print shop (#310): paper larger than the page, with marks for
//! where to cut, and colour and pictures that go on past the cut so that no
//! white shows when it falls a little out of place.
//!
//! A document says nothing of what goes past its pages, unless it sets a bleed
//! of its own. So each page is drawn mirrored over its own four edges, as print
//! shops do, and what touches an edge goes on past it. A side where the document
//! sets a bleed that is wide enough shows what the document has there.

use std::fmt::Write as _;

use typst::layout::{Abs, Sides};
use typst_layout::PagedDocument;

use crate::pdf_update::Update;

/// How far past the cut a page goes. Print shops ask for 3 mm.
const BLEED: f64 = 3.0;
/// How long a mark is, and the paper left beyond it.
const MARK: f64 = 5.0;
const BEYOND: f64 = 1.0;

/// The PDF `file` of `document` with room round each page and crop marks.
/// `None` when it is not written the way Typst writes one.
pub(crate) fn marked(file: Vec<u8>, document: &PagedDocument) -> Option<Vec<u8>> {
    let mut pdf = Update::read(file)?;
    let pages = pdf.pages()?;
    if pages.len() != document.pages().len() {
        return None;
    }
    for (id, page) in pages.into_iter().zip(document.pages()) {
        let now = pdf.object(id)?;
        let parent = value(now, "/Parent")?.to_owned();
        let resources = value(now, "/Resources")?.to_owned();
        let drawn = crate::pdf_update::reference(now, "/Contents")?;

        // The page itself, in the points of the PDF. Typst puts a bleed that
        // the document sets round it.
        let own = page.bleed;
        let cut = Edges {
            left: own.left.to_pt(),
            bottom: own.bottom.to_pt(),
            right: (own.left + page.frame.width()).to_pt(),
            top: (own.bottom + page.frame.height()).to_pt(),
        };
        let bleed = own.map(|side| side.max(Abs::mm(BLEED)).to_pt());
        let bled = Edges {
            left: cut.left - bleed.left,
            bottom: cut.bottom - bleed.bottom,
            right: cut.right + bleed.right,
            top: cut.top + bleed.top,
        };
        let beyond = Abs::mm(MARK + BEYOND).to_pt();
        let paper = Edges {
            left: bled.left - beyond,
            bottom: bled.bottom - beyond,
            right: bled.right + beyond,
            top: bled.top + beyond,
        };

        let (head, bytes) = pdf.stream(drawn)?;
        let mut form = format!(
            "<<{head}/Type/XObject/Subtype/Form/BBox{}/Resources {resources}>>\nstream\n",
            bled.list()
        )
        .into_bytes();
        form.extend(bytes);
        form.extend(b"\nendstream");
        let form = pdf.add(form);

        let mirrored = own.map(|side| side < Abs::mm(BLEED));
        let looks = drawing(&cut, &bled, &mirrored);
        let looks = pdf.add(format!(
            "<</Length {}>>\nstream\n{looks}endstream",
            looks.len()
        ));
        // Links are for a screen, and a print shop's checks object to them.
        pdf.put(
            id,
            format!(
                "<</Type/Page/Parent {parent}/MediaBox{}/BleedBox{}/TrimBox{}/Resources<</XObject<</Page {form} 0 R>>>>/Contents {looks} 0 R>>",
                paper.list(),
                bled.list(),
                cut.list()
            ),
        );
    }
    pdf.finish()
}

/// What follows `key` in a dictionary, when it is a reference: `106 0 R`.
fn value<'a>(object: &'a str, key: &str) -> Option<&'a str> {
    crate::pdf_update::reference(object, key)?;
    let rest = &object[object.find(key)? + key.len()..];
    Some(rest[..=rest.find('R')?].trim())
}

struct Edges {
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

impl Edges {
    fn list(&self) -> String {
        format!(
            "[{:.3} {:.3} {:.3} {:.3}]",
            self.left, self.bottom, self.right, self.top
        )
    }

    fn clip(&self) -> String {
        format!(
            "{:.3} {:.3} {:.3} {:.3} re W n\n",
            self.left,
            self.bottom,
            self.right - self.left,
            self.top - self.bottom
        )
    }
}

/// What goes on the paper: the page mirrored over those of its edges that are
/// `mirrored`, the page, and the marks. The other sides have a bleed that the
/// document set, and show what it put there. Nothing is drawn over a copy of
/// itself: colour that can be seen through would come out darker.
fn drawing(cut: &Edges, bled: &Edges, mirrored: &Sides<bool>) -> String {
    // Each way: the strips to draw, and what turns the page over an edge.
    let ways = |before: bool, after: bool, [out, from, to, end]: [f64; 4]| {
        [
            before.then_some((out, from, -1.0, 2.0 * from)),
            Some((
                if before { from } else { out },
                if after { to } else { end },
                1.0,
                0.0,
            )),
            after.then_some((to, end, -1.0, 2.0 * to)),
        ]
    };
    let across = ways(
        mirrored.left,
        mirrored.right,
        [bled.left, cut.left, cut.right, bled.right],
    );
    let up = ways(
        mirrored.bottom,
        mirrored.top,
        [bled.bottom, cut.bottom, cut.top, bled.top],
    );
    let mut out = String::from("q\n");
    for (left, right, x, dx) in across.into_iter().flatten() {
        for (bottom, top, y, dy) in up.into_iter().flatten() {
            let strip = Edges {
                left,
                bottom,
                right,
                top,
            };
            let _ = write!(
                out,
                "q\n{}{x} 0 0 {y} {dx:.3} {dy:.3} cm\n/Page Do\nQ\n",
                strip.clip()
            );
        }
    }
    out.push_str("Q\n");

    // In all four inks, so that every plate has them.
    out.push_str("q\n1 1 1 1 K 0.25 w\n");
    let long = Abs::mm(MARK).to_pt();
    let mut line = |x: f64, y: f64, to_x: f64, to_y: f64| {
        let _ = writeln!(out, "{x:.3} {y:.3} m {to_x:.3} {to_y:.3} l S");
    };
    for (from, way) in [(bled.left, -1.0), (bled.right, 1.0)] {
        for y in [cut.bottom, cut.top] {
            line(from, y, from + way * long, y);
        }
    }
    for (from, way) in [(bled.bottom, -1.0), (bled.top, 1.0)] {
        for x in [cut.left, cut.right] {
            line(x, from, x, from + way * long);
        }
    }
    out.push_str("Q\n");
    out
}
