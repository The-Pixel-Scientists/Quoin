// SPDX-License-Identifier: AGPL-3.0-or-later
//! Address labels, name badges and cards (#450): pages that are small, laid
//! out on the sheets that people print them on.

use typst::diag::EcoVec;
use typst::layout::{Abs, Frame, FrameItem, Point, Size};
use typst::model::{Destination, DocumentInfo};
use typst::visualize::{Color, FixedStroke, Geometry};
use typst_layout::{Page, PagedDocument};

use crate::booklet::{sheet_of, whole};
use crate::{Compiler, Diagnostic, Level, pdf_options};

/// The labels and cards that go on US Letter, across and down in inches.
const AMERICAN: [(f64, f64); 6] = [
    (2.625, 1.0),
    (4.0, 1.0),
    (4.0, 2.0),
    (4.0, 3.33),
    (3.5, 2.0),
    (4.0, 3.0),
];

/// Those that come on a sheet with space between its columns, across and down
/// in millimetres, and the space. The sheets are cut already, so these have
/// no marks to cut along.
const LABELS: [(f64, f64, f64); 11] = [
    (38.1, 21.2, 2.5),
    (63.5, 33.9, 2.5),
    (63.5, 38.1, 2.5),
    (63.5, 46.6, 2.5),
    (99.1, 38.1, 2.5),
    (99.1, 57.0, 2.5),
    (99.1, 67.7, 2.5),
    (66.675, 25.4, 3.175),
    (101.6, 25.4, 4.7625),
    (101.6, 50.8, 4.7625),
    (101.6, 84.582, 4.7625),
];

/// Where the labels go on a sheet.
struct Grid {
    sheet: Size,
    label: Size,
    columns: usize,
    rows: usize,
    /// Between two columns.
    apart: Abs,
    /// Whether somebody has to cut them out.
    to_cut: bool,
}

impl Grid {
    fn of(label: Size) -> Self {
        let near = |a: Abs, b: Abs| (a - b).abs() < Abs::mm(0.6);
        let is = |x: Abs, y: Abs| near(label.x, x) && near(label.y, y);
        let american = AMERICAN
            .iter()
            .any(|(x, y)| is(Abs::inches(*x), Abs::inches(*y)));
        let paper = match american {
            true => Size::new(Abs::inches(8.5), Abs::inches(11.0)),
            false => Size::new(Abs::mm(210.0), Abs::mm(297.0)),
        };
        let known = LABELS.iter().find(|(x, y, _)| is(Abs::mm(*x), Abs::mm(*y)));
        let apart = known.map_or(Abs::zero(), |(.., apart)| Abs::mm(*apart));
        // No labels go up to the top edge, where a printer cannot print. Of the
        // rest a little over still fits: two A5 pages are 296 mm high.
        let edge = known.map_or(Abs::zero(), |_| Abs::mm(10.0));
        let fit = |room: Abs, one: Abs, apart: Abs| {
            let many = (room + apart + Abs::mm(0.6)) / (one + apart);
            if many.is_finite() { many as usize } else { 0 }
        };
        let on = |sheet: Size| Self {
            sheet,
            label,
            columns: fit(sheet.x, label.x, apart),
            rows: fit(sheet.y - edge, label.y, Abs::zero()),
            apart,
            to_cut: known.is_none(),
        };
        let (upright, side) = (on(paper), on(Size::new(paper.y, paper.x)));
        // Bought sheets go in upright.
        if known.is_none() && side.each() > upright.each() {
            side
        } else {
            upright
        }
    }

    /// How many go on a sheet.
    fn each(&self) -> usize {
        self.columns * self.rows
    }

    /// Where the first one starts.
    fn start(&self) -> Point {
        let wide = self.label.x * self.columns as f64 + self.apart * (self.columns as f64 - 1.0);
        let high = self.label.y * self.rows as f64;
        Point::new((self.sheet.x - wide) / 2.0, (self.sheet.y - high) / 2.0)
    }

    fn place(&self, n: usize) -> Point {
        let (row, column) = (n / self.columns, n % self.columns);
        let step = Point::new(
            (self.label.x + self.apart) * column as f64,
            self.label.y * row as f64,
        );
        self.start() + step
    }

    /// Puts short lines round the outside, to cut along from edge to edge.
    fn mark(&self, frame: &mut Frame) {
        let start = self.start();
        let end = Point::new(self.sheet.x - start.x, self.sheet.y - start.y);
        let (gap, long) = (Abs::mm(1.0), Abs::mm(4.0));
        let stroke = FixedStroke::from_pair(Color::BLACK, Abs::pt(0.25));
        let mut line = |at: Point, to: Point| {
            let line = Geometry::Line(to).stroked(stroke.clone());
            frame.push(at, FrameItem::Shape(line, typst::syntax::Span::detached()));
        };
        if start.y >= gap + long {
            for n in 0..=self.columns {
                let x = start.x + self.label.x * n as f64;
                line(Point::new(x, start.y - gap - long), Point::with_y(long));
                line(Point::new(x, end.y + gap), Point::with_y(long));
            }
        }
        if start.x >= gap + long {
            for n in 0..=self.rows {
                let y = start.y + self.label.y * n as f64;
                line(Point::new(start.x - gap - long, y), Point::with_x(long));
                line(Point::new(end.x + gap, y), Point::with_x(long));
            }
        }
    }
}

/// `pages` on sheets, from the label `first` of the first one, counted from 0,
/// or where there is but one page, copies of it that `fill` the sheet. Nothing
/// where not even two of them go on one.
fn on_sheets(pages: &[Page], first: usize, fill: bool) -> Option<EcoVec<Page>> {
    let grid = Grid::of(pages.first()?.frame.size());
    let each = grid.each();
    if each < 2 {
        return None;
    }
    let first = first.min(each - 1);
    let one = fill && pages.len() == 1;
    let count = if one { each - first } else { pages.len() };
    let mut sheets = EcoVec::new();
    let mut frame = Frame::hard(grid.sheet);
    for n in 0..count {
        let place = (first + n) % each;
        if place == 0 && n > 0 {
            let full = std::mem::replace(&mut frame, Frame::hard(grid.sheet));
            sheets.push(sheet_of(full));
        }
        let page = &pages[if one { 0 } else { n }];
        frame.push(grid.place(place), whole(page, 1.0));
    }
    sheets.push(sheet_of(frame));
    if grid.to_cut {
        for sheet in sheets.make_mut() {
            grid.mark(&mut sheet.frame);
        }
    }
    for sheet in sheets.make_mut() {
        alone(&mut sheet.frame);
    }
    Some(sheets)
}

/// Takes out of `frame` what is only right on a page of its own: the same one
/// may be there many times over.
fn alone(frame: &mut Frame) {
    frame.retain(|item| {
        match item {
            FrameItem::Group(group) => {
                group.parent = None;
                alone(&mut group.frame);
            }
            FrameItem::Link(to, _) => return matches!(to, Destination::Url(_)),
            FrameItem::Tag(_) => return false,
            _ => {}
        }
        true
    });
}

impl Compiler {
    /// A PDF of `pages` on sheets, from the label `first` on, counted from 1.
    /// See [`on_sheets`] for `fill`.
    pub(crate) fn labels(
        &self,
        pages: &[Page],
        info: DocumentInfo,
        first: usize,
        fill: bool,
    ) -> Result<Vec<u8>, Vec<Diagnostic>> {
        let sheets = on_sheets(pages, first.saturating_sub(1), fill).ok_or_else(|| {
            vec![Diagnostic {
                severity: Level::Error,
                message: "These pages are too large for more than one to go on a sheet".into(),
                file: None,
                range: None,
                hints: vec![
                    "Under Paper, in Settings or in the template, choose the size of a label or a card.".into(),
                ],
                package: None,
                fix: None,
            }]
        })?;
        let options = typst_pdf::PdfOptions {
            tagged: false,
            ..pdf_options()
        };
        typst_pdf::pdf(&PagedDocument::new(sheets, info), &options)
            .map_err(|e| e.iter().map(|d| self.world.diagnostic(d)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::Grid;
    use typst::layout::{Abs, Size};

    /// Across, down, and how far the first is from the left and the top, in
    /// millimetres.
    fn grid(x: f64, y: f64) -> (usize, usize, f64, f64) {
        let grid = Grid::of(Size::new(Abs::mm(x), Abs::mm(y)));
        let round = |a: Abs| (a.to_mm() * 10.0).round() / 10.0;
        let start = grid.start();
        (grid.columns, grid.rows, round(start.x), round(start.y))
    }

    #[test]
    fn labels_go_where_they_are_on_the_sheets_that_people_buy() {
        assert_eq!(grid(63.5, 38.1), (3, 7, 7.3, 15.2));
        assert_eq!(grid(63.5, 33.9), (3, 8, 7.3, 12.9));
        assert_eq!(grid(99.1, 38.1), (2, 7, 4.7, 15.2));
        assert_eq!(grid(99.1, 67.7), (2, 4, 4.7, 13.1));
        assert_eq!(grid(99.1, 57.0), (2, 5, 4.7, 6.0));
        assert_eq!(grid(38.1, 21.2), (5, 13, 4.8, 10.7));
        // On US Letter.
        assert_eq!(grid(66.675, 25.4), (3, 10, 4.8, 12.7));
        assert_eq!(grid(101.6, 50.8), (2, 5, 4.0, 12.7));
        assert_eq!(grid(101.6, 25.4), (2, 10, 4.0, 12.7));
    }

    #[test]
    fn cards_go_on_whichever_way_has_room_for_more() {
        assert_eq!(grid(85.0, 55.0), (2, 5, 20.0, 11.0));
        assert_eq!(grid(148.0, 105.0), (2, 2, 0.5, 0.0));
        assert_eq!(grid(105.0, 148.0), (2, 2, 0.0, 0.5));
        assert_eq!(grid(210.0, 297.0).0, 1);
        assert_eq!(grid(500.0, 500.0).0, 0);
    }
}
