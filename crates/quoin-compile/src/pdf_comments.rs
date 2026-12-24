// SPDX-License-Identifier: AGPL-3.0-or-later
//! A document's comments in its PDF (issue #287). Typst's writer makes no
//! annotations but links, so these are added to the file it has made, as a
//! second part after the first: every byte of what Typst wrote stays.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::ops::Range;

use quoin_source::NOT_HERE;
use typst::layout::{Abs, Frame, FrameItem, Point, Transform};
use typst::syntax::{FileId, Span};
use typst::{World, WorldExt};
use typst_layout::PagedDocument;

use crate::pdf_update::Update;
use crate::remarks::{Remark, date};
use crate::{PagePoint, caret, file_name};

/// The four corners of a stretch of words: top left, top right, bottom left
/// and bottom right, from the top of the page.
type Quad = [Point; 4];

/// Where the words of a comment are.
struct Place {
    page: usize,
    quads: Vec<Quad>,
}

/// Where a letter is from: the source of its text, and how far into that. A
/// text that Typst works out can be longer than its source.
type Origin = (usize, usize);

/// One stretch of a run of text, or a picture, and what it is from.
struct Piece {
    page: usize,
    first: Origin,
    last: Origin,
    quad: Quad,
}

/// The pieces of the pages that are from the parts of the files the comments
/// are on, by the number of the comment.
struct Search<'a> {
    world: &'a dyn World,
    remarks: &'a [Remark],
    spans: HashMap<Span, Option<(FileId, Range<usize>)>>,
    names: HashMap<FileId, String>,
    found: Vec<Vec<Piece>>,
}

impl Search<'_> {
    /// Where `span` is written.
    fn written(&mut self, span: Span) -> Option<(FileId, Range<usize>)> {
        let world = self.world;
        self.spans
            .entry(span)
            .or_insert_with(|| Some((span.id()?, world.range(span)?)))
            .clone()
    }

    /// Whether the source of `id` has `letters` at `from`.
    fn reads(&self, id: FileId, from: usize, letters: &str) -> bool {
        let source = self.world.source(id).ok();
        source.is_some_and(|s| s.text().get(from..).is_some_and(|t| t.starts_with(letters)))
    }

    /// The comments on the source `at` in `id`.
    fn on(&mut self, id: FileId, at: &Range<usize>) -> Vec<usize> {
        let name = self.names.entry(id).or_insert_with(|| file_name(id));
        let meets = |r: &Remark| {
            r.file == *name
                && r.at
                    .is_some_and(|(from, to)| at.start < to && from < at.end)
        };
        let all = self.remarks.iter().enumerate();
        all.filter(|(_, r)| meets(r)).map(|(n, _)| n).collect()
    }

    fn walk(&mut self, frame: &Frame, page: usize, onto: Transform) {
        for (pos, item) in frame.items() {
            let onto = onto.pre_concat(Transform::translate(pos.x, pos.y));
            let quad = |x: Range<Abs>, y: Range<Abs>| {
                [
                    (x.start, y.start),
                    (x.end, y.start),
                    (x.start, y.end),
                    (x.end, y.end),
                ]
                .map(|(x, y)| Point::new(x, y).transform(onto))
            };
            match item {
                FrameItem::Group(group) => {
                    self.walk(&group.frame, page, onto.pre_concat(group.transform));
                }
                FrameItem::Image(_, size, span) => {
                    let Some((id, at)) = self.written(*span) else {
                        continue;
                    };
                    for n in self.on(id, &at) {
                        let quad = quad(Abs::zero()..size.x, Abs::zero()..size.y);
                        self.found[n].push(Piece {
                            page,
                            first: (at.start, 0),
                            last: (at.start, 0),
                            quad,
                        });
                    }
                }
                FrameItem::Text(text) => {
                    let metrics = text.font.metrics();
                    let y = -metrics.ascender.at(text.size)..-metrics.descender.at(text.size);
                    // What of each comment is being read along the line.
                    let mut open: BTreeMap<usize, (Range<Abs>, Origin, Origin)> = BTreeMap::new();
                    let mut x = Abs::zero();
                    for glyph in &text.glyphs {
                        let next = x + glyph.x_advance.at(text.size);
                        let (span, into) = glyph.span;
                        let mut here = Vec::new();
                        if let Some((id, whole)) = self.written(span) {
                            let origin = (whole.start, usize::from(into));
                            let from = origin.0 + origin.1;
                            // What Typst worked out, such as a number, is from all of its
                            // source. A letter on its own can be that, or one the source
                            // has and another font draws.
                            let as_written = text.glyphs.len() > 1
                                || self.reads(id, from, &text.text[glyph.range()]);
                            let at = if as_written && from < whole.end {
                                from..from + 1
                            } else {
                                whole
                            };
                            here = self.on(id, &at);
                            for n in &here {
                                let begun = || (x..next, origin, origin);
                                let (across, first, last) = open.entry(*n).or_insert_with(begun);
                                across.end = next;
                                *first = origin.min(*first);
                                *last = origin.max(*last);
                            }
                        }
                        open.retain(|n, (across, first, last)| {
                            let on = here.contains(n);
                            if !on {
                                self.found[*n].push(Piece {
                                    page,
                                    first: *first,
                                    last: *last,
                                    quad: quad(across.clone(), y.clone()),
                                });
                            }
                            on
                        });
                        x = next;
                    }
                    for (n, (across, first, last)) in open {
                        self.found[n].push(Piece {
                            page,
                            first,
                            last,
                            quad: quad(across, y.clone()),
                        });
                    }
                }
                _ => {}
            }
        }
    }
}

/// Where the words of each comment are drawn. Words that are drawn more than
/// once, as a heading is in a list of contents, are found in the writing.
fn places(document: &PagedDocument, world: &dyn World, remarks: &[Remark]) -> Vec<Vec<Place>> {
    let mut search = Search {
        world,
        remarks,
        spans: HashMap::new(),
        names: HashMap::new(),
        found: remarks.iter().map(|_| Vec::new()).collect(),
    };
    for (page, drawn) in document.pages().iter().enumerate() {
        search.walk(&drawn.frame, page, Transform::identity());
    }
    let mut out = Vec::new();
    for (pieces, remark) in search.found.into_iter().zip(remarks) {
        // Each time the words are drawn. A letter that comes again is of another
        // time, and what follows goes on with the time that has the words just
        // before it: a heading repeated at the top of a page ends nothing.
        let mut times: Vec<Vec<Piece>> = Vec::new();
        for piece in pieces {
            let again = |p: &Piece| p.first <= piece.last && piece.first <= p.last;
            let mut open: Vec<&mut Vec<Piece>> =
                times.iter_mut().filter(|t| !t.iter().any(again)).collect();
            // Of two that have the same words before it, the later one.
            let before =
                |t: &Vec<Piece>| t.iter().map(|p| p.last).filter(|l| *l < piece.first).max();
            open.sort_by_key(|t| before(t));
            match open.pop() {
                Some(time) => time.push(piece),
                None => times.push(vec![piece]),
            }
        }
        // Words that start in the middle of the comment, as after a note
        // among them, are less of it.
        let from = remark.at.map_or(0, |(from, _)| from);
        let start = |t: &Vec<Piece>| t.iter().map(|p| p.first.0.max(from)).min();
        let first = times.iter().filter_map(start).min();
        times.retain(|t| start(t) == first);
        let time = match times.len() {
            0 | 1 => times.pop(),
            _ => {
                let corner = |t: &Vec<Piece>| PagePoint {
                    page: t[0].page,
                    x: t[0].quad[0].x.to_pt(),
                    y: t[0].quad[0].y.to_pt(),
                };
                let mut points: Vec<PagePoint> = times.iter().map(corner).collect();
                let id = crate::project_file(&remark.file).ok();
                if let Some(source) = id.and_then(|id| world.source(id).ok()) {
                    caret::writing_first(document, &source, from, &mut points);
                }
                let best = times.iter().position(|t| corner(t) == points[0]);
                best.map(|i| times.swap_remove(i))
            }
        };
        // A highlight is on one page, so words over two have two.
        let mut on: Vec<Place> = Vec::new();
        for piece in time.unwrap_or_default() {
            match on.last_mut() {
                Some(place) if place.page == piece.page => place.quads.push(piece.quad),
                _ => on.push(Place {
                    page: piece.page,
                    quads: vec![piece.quad],
                }),
            }
        }
        out.push(on);
    }
    out
}

/// `text` as a PDF has words in any script.
fn words(text: &str) -> String {
    let mut out = String::from("<FEFF");
    for unit in text.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out.push('>');
    out
}

impl Update {
    /// Puts the annotations `ids` on the page that is the object `page`.
    fn annotate(&mut self, page: usize, ids: &[usize]) -> Option<()> {
        let object = self.object(page)?;
        let list: String = ids.iter().map(|id| format!(" {id} 0 R")).collect();
        let now = if let Some(at) = object.find("/Annots[") {
            let end = at + object[at..].find(']')?;
            format!("{}{list}{}", &object[..end], &object[end..])
        } else if object.contains("/Annots") {
            return None;
        } else {
            format!("{}/Annots[{}]>>", object.strip_suffix(">>")?, list.trim())
        };
        self.put(page, now);
        Some(())
    }
}

/// How much paper a drawn highlight may go beyond its words, for a pen's width.
const EDGE: f64 = 0.5;

/// The PDF `file` of `document` with `remarks` on the words they belong to.
/// `aside` answers where the words of one are that are drawn from elsewhere
/// than their source, as those in linked frames are.
pub(crate) fn add(
    file: Vec<u8>,
    document: &PagedDocument,
    world: &dyn World,
    remarks: &[Remark],
    aside: &dyn Fn(&Remark) -> Option<PagePoint>,
) -> Result<Vec<u8>, String> {
    if remarks.is_empty() {
        return Ok(file);
    }
    let refused = || "its comments could not be added to it".to_owned();
    let mut pdf = Update::read(file).ok_or_else(refused)?;
    let pages = pdf.pages().ok_or_else(refused)?;
    if pages.len() != document.pages().len() || pages.is_empty() {
        return Err(refused());
    }
    // A PDF counts from the bottom, and from the edge of what is trimmed off.
    let heights: Vec<f64> = document
        .pages()
        .iter()
        .map(|p| (p.frame.height() + p.bleed.bottom).to_pt())
        .collect();
    let lefts: Vec<f64> = document
        .pages()
        .iter()
        .map(|p| p.bleed.left.to_pt())
        .collect();
    let nothing =
        pdf.add("<</Type/XObject/Subtype/Form/BBox[0 0 0 0]/Length 0>>\nstream\n\nendstream");
    let mut on: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut lost = 0;
    for (n, (remark, places)) in remarks
        .iter()
        .zip(places(document, world, remarks))
        .enumerate()
    {
        let Some(first) = remark.messages.first() else {
            continue;
        };
        let said = |text: &str, name: String, by: &str, at: &str| {
            let mut out = format!("/Contents{}/NM({name})/T{}", words(text), words(by));
            if let Some(date) = date(at) {
                let digits: String = date.chars().filter(char::is_ascii_digit).collect();
                let _ = write!(out, "/M(D:{digits}Z)/CreationDate(D:{digits}Z)");
            }
            out
        };
        let author = |who: &str| match who.trim() {
            "" => "Someone".to_owned(),
            who => who.to_owned(),
        };
        // Highlights on later pages point back at the first, which has the words.
        let mut root = None;
        for place in &places {
            let (left, height) = (lefts[place.page], heights[place.page]);
            let flat = |p: &Point| (left + p.x.to_pt(), height - p.y.to_pt());
            let corners: Vec<[(f64, f64); 4]> =
                place.quads.iter().map(|q| q.each_ref().map(flat)).collect();
            let all = || corners.iter().flatten();
            let least = |f: fn(&(f64, f64)) -> f64| all().map(f).fold(f64::INFINITY, f64::min);
            let most = |f: fn(&(f64, f64)) -> f64| all().map(f).fold(f64::NEG_INFINITY, f64::max);
            let rect = format!(
                "[{:.2} {:.2} {:.2} {:.2}]",
                least(|p| p.0) - EDGE,
                least(|p| p.1) - EDGE,
                most(|p| p.0) + EDGE,
                most(|p| p.1) + EDGE
            );
            let colour = if remark.resolved {
                ".85 .87 .85"
            } else {
                "1 .86 .3"
            };
            let mut quads = String::new();
            let mut drawn = format!("/M gs {colour} rg\n");
            for [a, b, c, d] in &corners {
                for (x, y) in [a, b, c, d] {
                    let _ = write!(quads, "{x:.2} {y:.2} ");
                }
                for ((x, y), then) in [(a, "m"), (b, "l"), (d, "l"), (c, "l")] {
                    let _ = write!(drawn, "{x:.2} {y:.2} {then} ");
                }
                drawn.push_str("h f\n");
            }
            let look = pdf.add(format!(
                "<</Type/XObject/Subtype/Form/BBox{rect}/Resources<</ExtGState<</M<</BM/Multiply>>>>>>/Length {}>>\nstream\n{drawn}\nendstream",
                drawn.len()
            ));
            let page = pages[place.page];
            let words = match root {
                None => said(
                    &first.text,
                    format!("quoin-{n}"),
                    &author(&first.author),
                    &first.at,
                ),
                Some(root) => format!("/NM(quoin-{n}-p{})/IRT {root} 0 R/RT/Group", place.page),
            };
            let id = pdf.add(format!(
                "<</Type/Annot/Subtype/Highlight/F 4/P {page} 0 R/Rect{rect}/QuadPoints[{}]/C[{colour}]/AP<</N {look} 0 R>>{words}>>",
                quads.trim_end()
            ));
            root.get_or_insert(id);
            on.entry(place.page).or_default().push(id);
        }
        let (page, id) = match (root, places.first()) {
            (Some(id), Some(place)) => (place.page, id),
            _ => {
                // A note in the margin, by the words or at the very start.
                let beside = remark.at.and_then(|_| aside(remark));
                let quote: Vec<&str> = remark.quote.split_whitespace().collect();
                let text = if beside.is_some() || quote.is_empty() {
                    first.text.clone()
                } else {
                    format!("{NOT_HERE}“{}”\n{}", quote.join(" "), first.text)
                };
                let (page, x, y) = beside.map_or_else(
                    || {
                        lost += 1;
                        (0, 12.0, 12.0 + 24.0 * f64::from(lost - 1))
                    },
                    |p| {
                        (
                            p.page.min(pages.len() - 1),
                            (p.x - 24.0).max(2.0),
                            p.y - 12.0,
                        )
                    },
                );
                let (x, top) = (lefts[page] + x, (heights[page] - y).max(20.0));
                let words = said(
                    &text,
                    format!("quoin-{n}"),
                    &author(&first.author),
                    &first.at,
                );
                let id = pdf.add(format!(
                    "<</Type/Annot/Subtype/Text/Name/Comment/F 28/P {} 0 R/Rect[{x:.2} {:.2} {:.2} {top:.2}]/C[1 .86 .3]{words}>>",
                    pages[page],
                    top - 20.0,
                    x + 20.0
                ));
                on.entry(page).or_default().push(id);
                (page, id)
            }
        };
        let corner = places.first().map_or((0.0, 0.0), |place| {
            let last = &place.quads[place.quads.len() - 1][1];
            (lefts[page] + last.x.to_pt(), heights[page] - last.y.to_pt())
        });
        let mut answer = |words: String| {
            let (x, y) = corner;
            let id = pdf.add(format!(
                "<</Type/Annot/Subtype/Text/F 28/P {} 0 R/Rect[{x:.2} {y:.2} {x:.2} {y:.2}]/AP<</N {nothing} 0 R>>/IRT {id} 0 R{words}>>",
                pages[page]
            ));
            on.entry(page).or_default().push(id);
        };
        for (m, message) in remark.messages.iter().enumerate().skip(1) {
            let by = author(&message.author);
            answer(format!(
                "/RT/R{}",
                said(&message.text, format!("quoin-{n}-{m}"), &by, &message.at)
            ));
        }
        if remark.resolved {
            // Who settled it is not kept, so the last to speak is named.
            let last = &remark.messages[remark.messages.len() - 1];
            let words = said(
                "Settled",
                format!("quoin-{n}-settled"),
                &author(&last.author),
                &last.at,
            );
            answer(format!("/RT/R/StateModel(Review)/State(Completed){words}"));
        }
    }
    for (page, ids) in on {
        pdf.annotate(pages[page], &ids).ok_or_else(refused)?;
    }
    pdf.finish().ok_or_else(refused)
}
