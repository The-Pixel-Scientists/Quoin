//! Clicks in text that runs on from frame to frame (#39).
//!
//! Where a paragraph or an item is cut between two frames, the helper file
//! writes both parts anew, so Typst says that they come from there. This
//! finds the words in the person's own source by reading what is around
//! them, and finds where such words of the source are on the pages.

use std::ops::Range;

use typst::World;
use typst::WorldExt;
use typst::foundations::Value;
use typst::layout::{Abs, Frame, FrameItem, Point, Transform};
use typst::text::TextItem;
use typst_layout::PagedDocument;

use crate::frames::{HELPER, notes};
use crate::{PagePoint, QuoinWorld, Target, file_name};

/// How many words on either side are read to tell the same word apart.
const AROUND: usize = 12;

/// A stretch of text the helper file wrote.
struct Run<'a> {
    page: usize,
    /// From the text's own place to the page.
    onto: Transform,
    item: &'a TextItem,
}

/// A word and where it is: in a source file, or in a run.
struct Word<'a> {
    text: &'a str,
    /// The run or the frame it is in.
    of: usize,
    range: Range<usize>,
}

/// What `text` says, without punctuation or markup.
fn words(text: &str, of: usize, start: usize) -> impl Iterator<Item = Word<'_>> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(move |w| {
            let at = start + (w.as_ptr() as usize - text.as_ptr() as usize);
            Word {
                text: w,
                of,
                range: at..at + w.len(),
            }
        })
}

/// The word of `there` that is most likely the `at`th of `here`: the same,
/// with the most of the same words around it.
fn same<'a>(here: &[Word], at: usize, there: &'a [Word<'a>]) -> Option<&'a Word<'a>> {
    let mut best: Option<(usize, usize)> = None;
    for (i, word) in there.iter().enumerate() {
        if word.text != here[at].text {
            continue;
        }
        let alike = |a: &&Word, b: &&Word| a.text == b.text;
        let after = here[at..].iter().zip(&there[i..]).take(AROUND);
        let before = here[..at]
            .iter()
            .rev()
            .zip(there[..i].iter().rev())
            .take(AROUND);
        let score = after.take_while(|(a, b)| alike(a, b)).count()
            + before.take_while(|(a, b)| alike(a, b)).count();
        if best.is_none_or(|(most, _)| score > most) {
            best = Some((score, i));
        }
    }
    best.map(|(_, i)| &there[i])
}

fn runs(document: &PagedDocument) -> Vec<Run<'_>> {
    fn walk<'a>(frame: &'a Frame, page: usize, onto: Transform, out: &mut Vec<Run<'a>>) {
        for (pos, item) in frame.items() {
            let onto = onto.pre_concat(Transform::translate(pos.x, pos.y));
            match item {
                FrameItem::Group(group) => {
                    walk(&group.frame, page, onto.pre_concat(group.transform), out);
                }
                FrameItem::Text(item) => {
                    let from = item.glyphs.first().and_then(|g| g.span.0.id());
                    if from.is_some_and(|id| file_name(id).ends_with(HELPER)) {
                        out.push(Run { page, onto, item });
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (page, drawn) in document.pages().iter().enumerate() {
        walk(&drawn.frame, page, Transform::identity(), &mut out);
    }
    out
}

/// Where the words of the linked frames are written: file, start and text.
fn written(document: &PagedDocument, world: &QuoinWorld) -> Vec<(String, usize, String)> {
    notes(document)
        .iter()
        .filter(|(_, note)| matches!(note.get("link"), Ok(Value::Str(_))))
        .filter_map(|(_, note)| {
            let Ok(Value::Content(body)) = note.get("body") else {
                return None;
            };
            let id = body.span().id()?;
            let range = world.range(body.span())?;
            let source = world.source(id).ok()?;
            let text = source.text().get(range.clone())?.to_string();
            Some((file_name(id), range.start, text))
        })
        .collect()
}

fn all_words<'a>(texts: impl Iterator<Item = (usize, &'a str)>) -> Vec<Word<'a>> {
    texts
        .enumerate()
        .flat_map(|(of, (start, text))| words(text, of, start))
        .collect()
}

/// The source of the word at a point of a page, when it is in a part that
/// was cut.
pub(crate) fn click(
    document: &PagedDocument,
    world: &QuoinWorld,
    page: usize,
    point: Point,
) -> Option<Target> {
    let runs = runs(document);
    let (hit, x) = runs.iter().enumerate().rev().find_map(|(i, run)| {
        let at = point.transform_inf(run.onto.invert().filter(|_| run.page == page)?);
        let size = run.item.size;
        (Abs::zero() <= at.x && at.x <= run.item.width() && -size <= at.y && at.y <= size * 0.3)
            .then_some((i, at.x))
    })?;
    let written = written(document, world);
    let theirs = all_words(written.iter().map(|(_, start, text)| (*start, &text[..])));
    let ours = all_words(runs.iter().map(|r| (0, r.item.text.as_str())));

    let item = runs[hit].item;
    let mut left = Abs::zero();
    let glyph = item.glyphs.iter().find(|g| {
        left += g.x_advance.at(item.size);
        x <= left
    });
    let byte = glyph.map_or(item.text.len(), |g| g.range().start);
    let at = ours
        .iter()
        .rposition(|w| w.of == hit && w.range.start <= byte)
        .or_else(|| ours.iter().position(|w| w.of == hit))?;
    let found = same(&ours, at, &theirs)?;
    let inside = byte.saturating_sub(ours[at].range.start);
    Some(Target::Source {
        file: written[found.of].0.clone(),
        offset: (found.range.start + inside).min(found.range.end),
    })
}

/// Where the word at `offset` of `file` is on the pages, when it is in a
/// part that was cut.
pub(crate) fn cursor(
    document: &PagedDocument,
    world: &QuoinWorld,
    file: &str,
    offset: usize,
) -> Option<PagePoint> {
    let written = written(document, world);
    let frame = written.iter().position(|(name, start, text)| {
        name == file && (*start..=start + text.len()).contains(&offset)
    })?;
    let theirs = all_words(written.iter().map(|(_, start, text)| (*start, &text[..])));
    let at = theirs
        .iter()
        .rposition(|w| w.of == frame && w.range.start <= offset)?;
    let runs = runs(document);
    let ours = all_words(runs.iter().map(|r| (0, r.item.text.as_str())));
    let found = same(&theirs, at, &ours)?;
    let run = &runs[found.of];
    let x: Abs = run
        .item
        .glyphs
        .iter()
        .take_while(|g| g.range().start < found.range.start)
        .map(|g| g.x_advance.at(run.item.size))
        .sum();
    let point = Point::with_x(x).transform(run.onto);
    Some(PagePoint {
        page: run.page,
        x: point.x.to_pt(),
        y: point.y.to_pt(),
    })
}
