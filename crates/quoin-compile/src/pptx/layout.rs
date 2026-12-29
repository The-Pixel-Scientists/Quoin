// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Which slide each piece of the document goes on.

use super::{Beside, Kind, Para, Piece, Run, Section, Table, width};
use crate::drawn::Picture;
use crate::table_look;

// Places on the slide in points, 960 by 540: left, top, width, height.
pub(super) type Place = (f64, f64, f64, f64);
pub(super) const TITLE: Place = (57.6, 28.0, 844.8, 72.0);
pub(super) const BODY: Place = (57.6, 114.0, 844.8, 372.0);
pub(super) const LEFT: Place = (57.6, 114.0, 408.0, 372.0);
pub(super) const RIGHT: Place = (494.4, 114.0, 408.0, 372.0);
/// A line of the slide's text, and what a caption takes, in points.
pub(super) const LINE: f64 = 28.0;
pub(super) const CAPTION: f64 = 40.0;
/// Letters in a table are this wide, its lines this high, and each cell
/// has this much room round its words.
pub(super) const LETTER: f64 = 7.4;
pub(super) const ROW_LINE: f64 = 17.5;
pub(super) const PAD: f64 = 15.0;

/// Between pictures side by side.
pub(super) const APART: f64 = 24.0;

/// Lines of text a slide holds under its title, and letters to a line.
pub(super) const LINES: f64 = 14.5;
pub(super) const ACROSS: f64 = 82.0;
/// How many more letters of code fit on a line than of text.
pub(super) const CODE_ACROSS: f64 = 1.15;
/// Letters to a line when a picture has the other half.
pub(super) const HALF: f64 = 38.0;
/// The most text that may stand over a table.
pub(super) const OVER: f64 = 3.5;

pub(super) enum Thing {
    Picture(Picture, String),
    /// The table, and how much of the height is left for it.
    Table(Table),
    /// Pictures side by side, and how much of a row each column has.
    Row(Vec<Beside>, Vec<f64>),
}

impl Thing {
    /// The words in it.
    pub(super) fn paras(&self) -> Vec<&Para> {
        match self {
            Thing::Picture(..) => Vec::new(),
            Thing::Table(t) => t.rows.iter().flatten().flat_map(|c| &c.paras).collect(),
            Thing::Row(row, _) => row.iter().filter_map(|b| b.caption.as_ref()).collect(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Shape {
    Title,
    Divider,
    Content,
}

pub(super) struct Slide {
    pub(super) shape: Shape,
    pub(super) title: Option<Para>,
    /// Which part of a run of slides with the same title this is.
    pub(super) part: Option<(usize, usize)>,
    pub(super) text: Vec<Para>,
    pub(super) thing: Option<Thing>,
    pub(super) caption: Option<Para>,
}

impl Slide {
    fn new(title: Option<Para>) -> Self {
        Slide {
            shape: Shape::Content,
            title,
            part: None,
            text: Vec::new(),
            thing: None,
            caption: None,
        }
    }

    pub(super) fn lines(&self, across: f64) -> f64 {
        self.text.iter().map(|p| p.lines(across)).sum()
    }
}

pub(super) fn lay_out(sections: Vec<Section>, title: &str, authors: &str) -> Vec<Slide> {
    let mut slides = Vec::new();
    let titled = sections.iter().any(|s| s.level == 0 && s.title.is_some());
    let named = |text: &str| (!text.is_empty()).then(|| Para::plain(Kind::Heading, text));
    if !titled && !title.is_empty() {
        let mut slide = Slide::new(named(title));
        slide.shape = Shape::Title;
        slide.text.extend(named(authors));
        slides.push(slide);
    }
    let levels: Vec<u8> = sections.iter().map(|s| s.level).collect();
    for (i, section) in sections.into_iter().enumerate() {
        let Section {
            level,
            title: heading,
            mut pieces,
        } = section;
        if heading.is_none() && pieces.is_empty() {
            continue;
        }
        if level == 0 && heading.is_some() {
            // The lines under a title, such as who wrote it, go with it.
            let mut slide = Slide::new(heading.clone());
            slide.shape = Shape::Title;
            let short = pieces
                .iter()
                .all(|p| matches!(p, Piece::Text(p) if p.width() < 160.0))
                && pieces.len() <= 4;
            if short {
                for piece in pieces.drain(..) {
                    if let Piece::Text(para) = piece {
                        slide.text.push(para);
                    }
                }
            }
            if slide.text.is_empty() {
                slide.text.extend(named(authors));
            }
            slides.push(slide);
            if pieces.is_empty() {
                continue;
            }
        }
        if pieces.is_empty() {
            let mut slide = Slide::new(heading);
            if levels.get(i + 1).is_some_and(|next| *next > level) {
                slide.shape = Shape::Divider;
            }
            slides.push(slide);
            continue;
        }
        slides.extend(fill(heading.or_else(|| named(title)), pieces));
    }
    if slides.is_empty() {
        slides.push(Slide::new(None));
    }
    slides
}

/// The slides one heading's text takes.
pub(super) fn fill(title: Option<Para>, pieces: Vec<Piece>) -> Vec<Slide> {
    let mut slides = vec![Slide::new(title.clone())];
    // Another slide with the same title, which only the first is a target for.
    let more = |slides: &mut Vec<Slide>| {
        let mut again = title.clone();
        if let Some(para) = &mut again {
            para.ids.clear();
            para.notes.clear();
        }
        let mut next = Slide::new(again);
        // A small heading goes with what it heads.
        let last = slides.last_mut().unwrap();
        if last.text.len() > 1 && last.text.last().is_some_and(|p| p.kind == Kind::Heading) {
            next.text.extend(last.text.pop());
        }
        slides.push(next);
    };
    for piece in pieces {
        match piece {
            Piece::Text(para) => {
                if slides.last().unwrap().thing.is_some() {
                    more(&mut slides);
                }
                let mut rest = Some(para);
                while let Some(para) = rest.take() {
                    let slide = slides.last_mut().unwrap();
                    let room = LINES - slide.lines(ACROSS);
                    let needs = para.lines(ACROSS);
                    if needs <= room {
                        slide.text.push(para);
                    } else if needs <= LINES && !slide.text.is_empty() {
                        more(&mut slides);
                        rest = Some(para);
                    } else {
                        let (now, later) = split(para, room);
                        match now {
                            Some(now) => slide.text.push(now),
                            // Not even a line of it fits here.
                            None if slide.text.is_empty() => {
                                slide.text.extend(later);
                                continue;
                            }
                            None => {}
                        }
                        if later.is_some() {
                            more(&mut slides);
                        }
                        rest = later;
                    }
                }
            }
            Piece::Picture(picture, alt, caption) => {
                let slide = slides.last().unwrap();
                if slide.thing.is_some() || slide.lines(HALF) > LINES {
                    more(&mut slides);
                }
                let slide = slides.last_mut().unwrap();
                slide.thing = Some(Thing::Picture(picture, alt));
                slide.caption = caption;
            }
            Piece::Row(row, shares, caption) => {
                let slide = slides.last().unwrap();
                if slide.thing.is_some() || slide.lines(ACROSS) > OVER {
                    more(&mut slides);
                }
                let slide = slides.last_mut().unwrap();
                slide.thing = Some(Thing::Row(row, shares));
                slide.caption = caption;
            }
            Piece::Table(table, caption) => {
                let slide = slides.last().unwrap();
                if slide.thing.is_some() || slide.lines(ACROSS) > OVER {
                    more(&mut slides);
                }
                let over = slides.last().unwrap().lines(ACROSS);
                let parts = cut(table, table_height(over, caption.is_some()));
                for (i, part) in parts.into_iter().enumerate() {
                    if i > 0 {
                        more(&mut slides);
                    }
                    let slide = slides.last_mut().unwrap();
                    slide.thing = Some(Thing::Table(part));
                    slide.caption = caption.clone();
                    if i > 0
                        && let Some(caption) = &mut slide.caption
                    {
                        caption.ids.clear();
                    }
                }
            }
        }
    }
    let of = slides.len();
    if of > 1 {
        for (i, slide) in slides.iter_mut().enumerate() {
            slide.part = Some((i + 1, of));
        }
    }
    slides
}

/// Cuts a paragraph too long for any slide after `room` lines: between
/// sentences if it can, or words, and code between lines.
pub(super) fn split(para: Para, room: f64) -> (Option<Para>, Option<Para>) {
    if para.kind == Kind::Maths {
        return (None, Some(para));
    }
    let code = para.kind == Kind::Code;
    let text: String = para.runs.iter().map(|r| r.text.as_str()).collect();
    let mut at = 0;
    if code {
        let mut used = 0.4;
        for line in text.split_inclusive('\n') {
            used += 0.75 * (width(line) / (ACROSS * CODE_ACROSS)).ceil().max(1.0);
            if used > room {
                break;
            }
            at += line.len();
        }
    } else {
        let letters = (room - 0.35).floor() * (ACROSS - 4.0 * para.kind.level() as f64);
        if letters < ACROSS {
            return (None, Some(para));
        }
        let mut used = 0.0;
        let mut end = 0;
        let (mut word, mut sentence) = (0, 0);
        let mut before = ' ';
        for (i, c) in text.char_indices() {
            used += width(c.encode_utf8(&mut [0; 4]));
            if used > letters {
                break;
            }
            end = i + c.len_utf8();
            if c == ' ' {
                word = end;
                if matches!(before, '.' | '?' | '!' | ':') {
                    sentence = end;
                }
            } else if matches!(c, '。' | '？' | '！') {
                word = end;
                sentence = end;
            }
            before = c;
        }
        at = if sentence > end / 2 {
            sentence
        } else if word > 0 {
            word
        } else {
            end
        };
    }
    if at == 0 {
        return (None, Some(para));
    }
    if at >= text.len() {
        return (Some(para), None);
    }
    let mut now = Para {
        runs: Vec::new(),
        ..para.clone()
    };
    let mut later = Para::new(match para.kind {
        Kind::Bullet { level } | Kind::Number { level, .. } => Kind::Under { level },
        kind => kind,
    });
    let mut passed = 0;
    for run in para.runs {
        let len = run.text.len();
        if passed + len <= at {
            now.runs.push(run);
        } else if passed >= at || run.maths.is_some() {
            later.runs.push(run);
        } else {
            let (a, b) = run.text.split_at(at - passed);
            now.runs.push(Run {
                text: a.trim_end().to_owned(),
                ..run.clone()
            });
            later.runs.push(Run {
                text: b.to_owned(),
                ..run
            });
        }
        passed += len;
    }
    (Some(now), Some(later))
}

/// Points a table may be high, under `over` lines of text.
pub(super) fn table_height(over: f64, caption: bool) -> f64 {
    BODY.3 - over * LINE - if caption { CAPTION } else { 0.0 }
}

impl Table {
    fn columns(&self) -> usize {
        let mut most = 0;
        let mut held: Vec<usize> = Vec::new();
        for row in &self.rows {
            let mut at = 0;
            let mut next = Vec::new();
            for cell in row {
                while held.get(at).is_some_and(|left| *left > 0) {
                    at += 1;
                }
                for i in at..at + cell.across {
                    if next.len() <= i {
                        next.resize(i + 1, 0);
                    }
                    next[i] = cell.down;
                }
                at += cell.across;
            }
            most = most
                .max(at)
                .max(held.iter().rposition(|l| *l > 0).map_or(0, |i| i + 1));
            let len = held.len().max(next.len());
            held.resize(len, 0);
            next.resize(len, 0);
            for (h, n) in held.iter_mut().zip(next) {
                *h = if n > 0 { n - 1 } else { h.saturating_sub(1) };
            }
        }
        most
    }

    /// Each column's width in points: as wide as its words ask, all of
    /// them together no wider than the slide.
    pub(super) fn widths(&self) -> Vec<f64> {
        let columns = self.columns();
        let mut widths = vec![4.0f64; columns];
        for row in &self.rows {
            // Cells that span would need the grid; the others say enough.
            if row.len() != columns {
                continue;
            }
            for (w, cell) in widths.iter_mut().zip(row) {
                if cell.vert.is_some() {
                    continue;
                }
                let longest = cell.paras.iter().map(Para::width).fold(0.0, f64::max);
                *w = w.max(longest.min(60.0));
            }
        }
        if let Some(own) = self.widths.as_ref().filter(|w| w.len() == columns) {
            let fits: Vec<f64> = widths.iter().map(|w| (w + 1.0) * LETTER + PAD).collect();
            return table_look::laid(own, BODY.2, &fits);
        }
        let asked: f64 = widths.iter().map(|w| (w + 1.0) * LETTER + PAD).sum();
        let total = asked.clamp(BODY.2 * 0.5, BODY.2);
        widths
            .iter()
            .map(|w| ((w + 1.0) * LETTER + PAD) / asked * total)
            .collect()
    }

    /// How high the row `n` is.
    pub(super) fn row_height(&self, n: usize, widths: &[f64]) -> f64 {
        let row = &self.rows[n];
        let least = self.heights.get(n).copied().flatten().unwrap_or(0.0);
        let even = widths.iter().sum::<f64>() / widths.len().max(1) as f64;
        let lines = row
            .iter()
            .enumerate()
            .filter(|(_, cell)| cell.vert.is_none())
            .map(|(i, cell)| {
                let wide = if row.len() == widths.len() {
                    widths[i]
                } else {
                    even * cell.across as f64
                };
                let across = ((wide - PAD) / LETTER).max(1.0);
                cell.paras
                    .iter()
                    .map(|p| (p.width() / across).ceil().max(1.0))
                    .sum::<f64>()
                    .max(1.0)
            })
            .fold(1.0, f64::max);
        (lines * ROW_LINE + 9.0).max(least)
    }
}

/// Cuts a table into parts no higher than `room` points, each with the
/// header rows. Rows joined by a cell that spans them stay together.
pub(super) fn cut(table: Table, room: f64) -> Vec<Table> {
    let widths = table.widths();
    let heads = table
        .rows
        .iter()
        .take_while(|r| !r.is_empty() && r.iter().all(|c| c.head))
        .count();
    let heights = 0..table.rows.len();
    let heights: Vec<f64> = heights.map(|n| table.row_height(n, &widths)).collect();
    let head: f64 = heights[..heads].iter().sum();
    let mut parts: Vec<Vec<usize>> = vec![Vec::new()];
    let mut used = head;
    let mut joined = 0;
    for (i, row) in table.rows.iter().enumerate().skip(heads) {
        if joined == 0 && used + heights[i] > room && !parts.last().unwrap().is_empty() {
            parts.push(Vec::new());
            used = head;
        }
        used += heights[i];
        parts.last_mut().unwrap().push(i);
        let down = row.iter().map(|c| c.down).max().unwrap_or(1);
        joined = joined.max(down).saturating_sub(1);
    }
    if parts.len() == 1 {
        return vec![table];
    }
    let part = |rows: &Vec<usize>| {
        let rows = (0..heads).chain(rows.iter().copied());
        Table {
            rows: rows.clone().map(|i| table.rows[i].clone()).collect(),
            widths: table.widths.clone(),
            heights: rows
                .map(|i| table.heights.get(i).copied().flatten())
                .collect(),
        }
    };
    parts.iter().map(part).collect()
}
