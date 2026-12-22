// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a cursor in the source is on the pages, to the letter. Typst's own
//! answer is where the piece of source it is in starts, which in most
//! writing is the start of the paragraph.

use typst::layout::{Abs, Frame, FrameItem, Point, Transform};
use typst::syntax::{LinkedNode, Side, Source, Span, SyntaxKind};
use typst_layout::PagedDocument;

use crate::PagePoint;

/// A letter from the piece of source asked about.
struct Letter {
    /// Where it starts in that piece.
    start: usize,
    page: usize,
    left: Point,
    right: Point,
}

/// The letters on the pages that `span` wrote.
fn letters(document: &PagedDocument, span: Span) -> Vec<Letter> {
    fn walk(frame: &Frame, page: usize, onto: Transform, span: Span, out: &mut Vec<Letter>) {
        for (pos, item) in frame.items() {
            let onto = onto.pre_concat(Transform::translate(pos.x, pos.y));
            match item {
                FrameItem::Group(group) => {
                    walk(
                        &group.frame,
                        page,
                        onto.pre_concat(group.transform),
                        span,
                        out,
                    );
                }
                FrameItem::Text(text) => {
                    let mut x = Abs::zero();
                    for glyph in &text.glyphs {
                        let next = x + glyph.x_advance.at(text.size);
                        if glyph.span.0 == span {
                            out.push(Letter {
                                start: usize::from(glyph.span.1),
                                page,
                                left: Point::with_x(x).transform(onto),
                                right: Point::with_x(next).transform(onto),
                            });
                        }
                        x = next;
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (page, drawn) in document.pages().iter().enumerate() {
        walk(&drawn.frame, page, Transform::identity(), span, &mut out);
    }
    out
}

/// Where a cursor `at` bytes into the piece of source `span` is: once for
/// each place the piece is drawn, as a heading is in a list of contents.
fn places(document: &PagedDocument, span: Span, at: usize) -> Vec<PagePoint> {
    let letters = letters(document, span);
    // Before a letter is where it starts, on whichever line that is. After
    // the last one is where that ends.
    let before = letters.iter().map(|l| l.start).filter(|s| *s < at).max();
    let on = letters.iter().any(|l| l.start == at);
    let nearest = before.or_else(|| letters.iter().map(|l| l.start).min());
    let mut out: Vec<PagePoint> = Vec::new();
    for letter in &letters {
        let point = if on && letter.start == at {
            letter.left
        } else if !on && Some(letter.start) == nearest {
            if letter.start < at {
                letter.right
            } else {
                letter.left
            }
        } else {
            continue;
        };
        out.push(PagePoint {
            page: letter.page,
            x: point.x.to_pt(),
            y: point.y.to_pt(),
        });
    }
    out
}

/// Where a cursor at `offset` of `source` is on the pages.
pub(crate) fn on_pages(document: &PagedDocument, source: &Source, offset: usize) -> Vec<PagePoint> {
    let root = LinkedNode::new(source.root());
    let before = root.leaf_at(offset, Side::Before);
    let after = root.leaf_at(offset, Side::After);
    // The space someone has just typed at the end of a line is not drawn.
    let space = before
        .iter()
        .filter(|n| n.kind() == SyntaxKind::Space)
        .filter_map(LinkedNode::prev_leaf)
        .map(|n| (n.range().end, n))
        .next();
    before
        .into_iter()
        .chain(after)
        .map(|n| (offset, n))
        .chain(space)
        .map(|(at, n)| places(document, n.span(), at - n.offset()))
        .find(|found| !found.is_empty())
        .unwrap_or_default()
}
