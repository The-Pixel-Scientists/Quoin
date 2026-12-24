// SPDX-License-Identifier: AGPL-3.0-or-later
//! A PDF for a print shop (#310): paper larger than the page, with marks for
//! where to cut, and colour and pictures that go on past the cut so that no
//! white shows when it falls a little out of place.
//!
//! A document says nothing of what goes past its pages, unless it sets a bleed
//! of its own. So each page is drawn mirrored over its own four edges first, as
//! print shops do, and then as it is. What touches an edge goes on past it, and
//! what a document has there itself lies on top.

use std::fmt::Write as _;

use typst::layout::Abs;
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
        let bleed = [own.left, own.right, own.top, own.bottom]
            .into_iter()
            .fold(Abs::mm(BLEED), Abs::max)
            .to_pt();
        let bled = cut.out(bleed);
        let paper = bled.out(Abs::mm(MARK + BEYOND).to_pt());

        let (head, bytes) = pdf.stream(drawn)?;
        let mut form = format!(
            "<<{head}/Type/XObject/Subtype/Form/BBox{}/Resources {resources}>>\nstream\n",
            bled.list()
        )
        .into_bytes();
        form.extend(bytes);
        form.extend(b"\nendstream");
        let form = pdf.add(form);

        let looks = drawing(&cut, &bled, bleed);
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
    fn out(&self, by: f64) -> Self {
        Self {
            left: self.left - by,
            bottom: self.bottom - by,
            right: self.right + by,
            top: self.top + by,
        }
    }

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

fn drawing(cut: &Edges, bled: &Edges, bleed: f64) -> String {
    // Each way: the strip outside that edge, and what turns the page over it.
    let across = [
        (bled.left, cut.left, -1.0, 2.0 * cut.left),
        (cut.left, cut.right, 1.0, 0.0),
        (cut.right, bled.right, -1.0, 2.0 * cut.right),
    ];
    let up = [
        (bled.bottom, cut.bottom, -1.0, 2.0 * cut.bottom),
        (cut.bottom, cut.top, 1.0, 0.0),
        (cut.top, bled.top, -1.0, 2.0 * cut.top),
    ];
    let mut out = String::from("q\n");
    for (left, right, x, dx) in across {
        for (bottom, top, y, dy) in up {
            if x == 1.0 && y == 1.0 {
                continue;
            }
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
    let _ = write!(out, "{}/Page Do\nQ\n", bled.clip());

    // In all four inks, so that every plate has them.
    out.push_str("q\n1 1 1 1 K 0.25 w\n");
    let far = bleed + Abs::mm(MARK).to_pt();
    let mut line = |x: f64, y: f64, to_x: f64, to_y: f64| {
        let _ = writeln!(out, "{x:.3} {y:.3} m {to_x:.3} {to_y:.3} l S");
    };
    for (x, way) in [(cut.left, -1.0), (cut.right, 1.0)] {
        for y in [cut.bottom, cut.top] {
            line(x + way * bleed, y, x + way * far, y);
        }
    }
    for (y, way) in [(cut.bottom, -1.0), (cut.top, 1.0)] {
        for x in [cut.left, cut.right] {
            line(x, y + way * bleed, x, y + way * far);
        }
    }
    out.push_str("Q\n");
    out
}
