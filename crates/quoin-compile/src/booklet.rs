// SPDX-License-Identifier: AGPL-3.0-or-later
//! A booklet to print and fold (#443): two pages side by side on each side of a
//! sheet, in the order that is right once the sheets lie in each other and are
//! folded down the middle.

use typst::layout::{Abs, Dir, Frame, FrameItem, GroupItem, Point, Ratio, Size, Transform};
use typst::model::Document as _;
use typst::visualize::{Curve, Geometry};
use typst_layout::{Page, PagedDocument};

use crate::pdf_update::Update;

/// The document with its pages on sheets. There are always as many as sheets
/// need, so the last few may be blank.
pub(crate) fn folded(document: &PagedDocument) -> PagedDocument {
    let pages = document.pages();
    let sheet = pages
        .first()
        .map_or(Size::zero(), |p| sheet(p.frame.size()));
    // A language that is read from the right has its first page on the left of
    // the fold, and opens from there.
    let locale = document.info().locale;
    let from_right = !locale.is_auto() && locale.unwrap_or_default().lang.dir() == Dir::RTL;
    let sides = order(pages.len()).map(|(left, right)| {
        let (left, right) = if from_right {
            (right, left)
        } else {
            (left, right)
        };
        let mut frame = Frame::hard(sheet);
        for (page, on_right) in [(left, false), (right, true)] {
            if let Some(page) = pages.get(page) {
                put(&mut frame, page, on_right);
            }
        }
        sheet_of(frame)
    });
    PagedDocument::new(sides.collect(), document.info().clone())
}

/// The pages on each side of the sheets, left and right, counted from 0: first
/// the outside of the first sheet and then its inside.
fn order(pages: usize) -> impl Iterator<Item = (usize, usize)> {
    let all = pages.div_ceil(4) * 4;
    (0..all / 2).map(move |side| {
        let (early, late) = (side, all - 1 - side);
        // The outside has the later page on the left, the inside on the right.
        if side % 2 == 0 {
            (late, early)
        } else {
            (early, late)
        }
    })
}

/// The paper that people have for pages of this size, on its side.
fn sheet(page: Size) -> Size {
    let inches = |n: f64| Abs::inches(n);
    let american = [(8.5, 11.0), (8.5, 14.0), (5.5, 8.5)];
    let near = |a: Abs, b: Abs| (a - b).abs() < Abs::mm(1.0);
    let american = american.iter().any(|&(short, long)| {
        near(page.x.min(page.y), inches(short)) && near(page.x.max(page.y), inches(long))
    });
    if american {
        Size::new(inches(11.0), inches(8.5))
    } else {
        Size::new(Abs::mm(297.0), Abs::mm(210.0))
    }
}

/// Puts `page` on its half of the sheet, smaller if it has to be.
fn put(sheet: &mut Frame, page: &Page, on_right: bool) {
    let half = Size::new(sheet.width() / 2.0, sheet.height());
    let size = page.frame.size();
    let scale = (half.x / size.x).min(half.y / size.y).min(1.0);
    let (width, height) = (size.x * scale, size.y * scale);
    // One that is smaller than its half lies against the fold, so that the
    // rest can be cut off. One that was made smaller is in the middle.
    let spare = half.x - width;
    let x = match (on_right, scale < 1.0) {
        (false, true) => spare / 2.0,
        (true, true) => half.x + spare / 2.0,
        (false, false) => spare,
        (true, false) => half.x,
    };
    let at = Point::new(x, (half.y - height) / 2.0);
    sheet.push(at, whole(page, scale));
}

/// `page` as a thing on a larger one, with its colour behind it and nothing
/// that goes past its edges.
pub(crate) fn whole(page: &Page, scale: f64) -> FrameItem {
    let size = page.frame.size();
    let mut whole = Frame::hard(size);
    if let Some(fill) = page.fill_or_transparent() {
        let paper = Geometry::Rect(size).filled(fill);
        whole.push(
            Point::zero(),
            FrameItem::Shape(paper, typst::syntax::Span::detached()),
        );
    }
    whole.push_frame(Point::zero(), page.frame.clone());
    FrameItem::Group(GroupItem {
        transform: Transform::scale(Ratio::new(scale), Ratio::new(scale)),
        clip: Some(Curve::rect(size)),
        ..GroupItem::new(whole)
    })
}

/// A sheet of paper with `frame` on it.
pub(crate) fn sheet_of(frame: Frame) -> Page {
    Page {
        frame,
        bleed: Default::default(),
        fill: Default::default(),
        numbering: None,
        supplement: Default::default(),
        number: 0,
    }
}

/// The PDF `file`, asking for both sides of the paper, turned over the short
/// edge. A program that prints it need not listen, so nothing depends on it.
pub(crate) fn both_sides(file: Vec<u8>) -> Vec<u8> {
    let asked = |file: Vec<u8>| {
        let mut pdf = Update::read(file)?;
        let root = pdf.root()?;
        let (before, after) = pdf.object(root)?.split_once("/ViewerPreferences<<")?;
        let now = format!("{before}/ViewerPreferences<</Duplex/DuplexFlipShortEdge{after}");
        pdf.put(root, now);
        pdf.finish()
    };
    asked(file.clone()).unwrap_or(file)
}

#[cfg(test)]
mod tests {
    use super::order;

    #[test]
    fn pages_follow_each_other_once_folded() {
        let sides = |pages| order(pages).collect::<Vec<_>>();
        assert_eq!(sides(4), [(3, 0), (1, 2)]);
        assert_eq!(sides(1), [(3, 0), (1, 2)]);
        assert_eq!(sides(8), [(7, 0), (1, 6), (5, 2), (3, 4)]);
        assert_eq!(sides(0), []);
    }
}
