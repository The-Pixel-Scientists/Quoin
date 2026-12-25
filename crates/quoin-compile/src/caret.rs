// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a cursor in the source is on the pages, to the letter. Typst's own
//! answer is where the piece of source it is in starts, which in most
//! writing is the start of the paragraph.

use std::cmp::Ordering;

use typst::layout::{Abs, Dir, Frame, FrameItem, Point, Transform};
use typst::syntax::{LinkedNode, Side, Source, Span, SyntaxKind};
use typst::text::{Glyph, TextItem};
use typst_layout::PagedDocument;

use crate::PagePoint;

/// A letter from the piece of source asked about.
struct Letter {
    /// Where it starts in that piece.
    start: usize,
    page: usize,
    /// The edges a reader comes to first and last.
    before: Point,
    after: Point,
}

/// Whether the letters of `text` are read from the right. They are listed from
/// the left all the same.
fn runs_from_right(text: &TextItem) -> bool {
    let at = |glyph: Option<&Glyph>| glyph.map(|g| g.range().start);
    let (first, last) = (at(text.glyphs.first()), at(text.glyphs.last()));
    match first.cmp(&last) {
        Ordering::Less => false,
        Ordering::Greater => true,
        Ordering::Equal => {
            text.lang.dir() == Dir::RTL && text.text.starts_with(char::is_alphabetic)
        }
    }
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
                    let from_right = runs_from_right(text);
                    for glyph in &text.glyphs {
                        let next = x + glyph.x_advance.at(text.size);
                        if glyph.span.0 == span {
                            let (before, after) = if from_right { (next, x) } else { (x, next) };
                            out.push(Letter {
                                start: usize::from(glyph.span.1),
                                page,
                                before: Point::with_x(before).transform(onto),
                                after: Point::with_x(after).transform(onto),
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
            letter.before
        } else if !on && Some(letter.start) == nearest {
            if letter.start < at {
                letter.after
            } else {
                letter.before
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

/// The pieces of source that wrote the words of `page`, in the order they are
/// drawn, each with how far into it the first of its letters there is.
pub(crate) fn written_on(document: &PagedDocument, page: usize) -> Vec<(Span, usize)> {
    fn walk(frame: &Frame, out: &mut Vec<(Span, usize)>) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => walk(&group.frame, out),
                FrameItem::Text(text) => {
                    for (span, at) in text.glyphs.iter().map(|g| g.span) {
                        let at = usize::from(at);
                        match out.last_mut().filter(|(last, _)| *last == span) {
                            // Those that run from the right come last first.
                            Some((_, first)) => *first = at.min(*first),
                            None => out.push((span, at)),
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    if let Some(page) = document.pages().get(page) {
        walk(&page.frame, &mut out);
    }
    out
}

/// Whether the piece of source `node` is words of the writing, and not of a
/// rule, such as those of a header.
pub(crate) fn is_writing(node: &LinkedNode) -> bool {
    let rule = |n: &LinkedNode| {
        matches!(
            n.kind(),
            SyntaxKind::SetRule | SyntaxKind::ShowRule | SyntaxKind::LetBinding
        )
    };
    node.kind() == SyntaxKind::Text
        && !std::iter::successors(node.parent(), |n| n.parent()).any(rule)
}

/// How many pieces of text around a cursor are looked at for one drawn once.
const LOOK_ON: usize = 12;

/// The end of the nearest words before `offset` that are drawn once.
pub(crate) fn before(
    document: &PagedDocument,
    source: &Source,
    offset: usize,
) -> Option<PagePoint> {
    let root = LinkedNode::new(source.root());
    let first = root.leaf_at(offset, Side::Before)?;
    std::iter::successors(Some(first), LinkedNode::prev_leaf)
        .filter(|n| n.kind() == SyntaxKind::Text)
        .take(LOOK_ON)
        .find_map(|n| match places(document, n.span(), n.range().len())[..] {
            [only] => Some(only),
            _ => None,
        })
}

/// Puts first the one of `points` that belongs to the writing: the last one
/// before the next words that are drawn only once, or with none to follow,
/// the first one after the words before it.
pub(crate) fn writing_first(
    document: &PagedDocument,
    source: &Source,
    offset: usize,
    points: &mut [PagePoint],
) {
    let place = |p: &PagePoint| (p.page, p.y);
    let up = |a: &PagePoint, b: &PagePoint| {
        let order = place(a).partial_cmp(&place(b));
        order.unwrap_or(Ordering::Equal)
    };
    let root = LinkedNode::new(source.root());
    let next = std::iter::successors(root.leaf_at(offset, Side::After), LinkedNode::next_leaf)
        .filter(|n| n.kind() == SyntaxKind::Text && n.offset() > offset)
        .take(LOOK_ON)
        .find_map(|n| match places(document, n.span(), 0)[..] {
            [only] => Some(only),
            _ => None,
        });
    if let Some(next) = next {
        points.sort_by(|a, b| up(b, a));
        // Stable, so those before it stay in that order.
        points.sort_by_key(|p| place(p) > place(&next));
    } else if let Some(last) = before(document, source, offset) {
        points.sort_by(up);
        points.sort_by_key(|p| place(p) < place(&last));
    } else {
        points.sort_by(|a, b| up(b, a));
    }
}
