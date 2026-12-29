// SPDX-License-Identifier: AGPL-3.0-or-later
//! What every reader produces and the Typst writer takes: a document as
//! blocks and runs, with nothing in it about the format it came from.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use quoin_source::{
    BLANK, DOTS, Entry, Language, Lines, NextPage, Restart, Room, Running, Shades, StyleLook,
    TO_RIGHT, Way, is_dark,
};

pub use crate::headings::Pattern;
pub use crate::numbers::Form;

/// A document read from another format.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Doc {
    /// The document's title, when it is kept apart from the headings.
    pub title: Option<Vec<Inline>>,
    /// Whether some cells are dark enough for white words.
    pub dark_cells: bool,
    /// The title among the file's own details, which its pages may not show.
    pub detail: Option<String>,
    /// What to call a document that has no title and no heading.
    pub name: Option<String>,
    pub authors: Vec<String>,
    /// Shows the authors and date under the title, for a format that sets
    /// them there itself.
    pub byline: bool,
    /// As written: it is shown, never read as a date.
    pub date: Option<String>,
    /// A language tag such as `en-GB`.
    pub language: Option<String>,
    pub page: Page,
    /// The size of body text, in points.
    pub text_size: Option<f64>,
    pub justified: bool,
    /// Whether long words are broken at the ends of lines, where the file
    /// says and it is not what Typst does.
    pub hyphens: Option<bool>,
    /// How far in a paragraph that follows another starts, in ems. There is
    /// no space between them then.
    pub indent: Option<f64>,
    /// Whether every other paragraph does so too.
    pub all_indented: bool,
    /// How far apart its lines are.
    pub apart: Apart,
    /// Numbers the headings: all of them, or those below the title.
    pub numbered: bool,
    /// How the numbers of headings show, when it is not `1.1`.
    pub pattern: Option<Pattern>,
    /// The title stands in the middle.
    pub centred_title: bool,
    /// The levels of heading that do not stand where lines start.
    pub heading_sides: BTreeMap<u8, Align>,
    /// Each main heading has a line under it.
    pub ruled: bool,
    /// The captions of its tables are above them.
    pub captions_above: bool,
    /// Six hexadecimal digits.
    pub heading_colour: Option<String>,
    /// The sign of its bulleted lists, where it is none of the usual ones.
    pub bullet: Option<char>,
    pub equations: Equations,
    /// Each main heading starts a page, and whether that is one on the right.
    pub chapters: bool,
    pub right_hand: bool,
    /// The document's own styles, in the order they are first used.
    pub styles: Vec<Style>,
    /// Words are marked for the index.
    pub index: bool,
    /// It has charts, which read their numbers from files.
    pub charts: bool,
    /// References point at numbered items.
    pub items: bool,
    /// The numbered lists count under their headings from the first one on.
    pub clauses: bool,
    pub blocks: Vec<Block>,
}

impl Doc {
    /// The style of paragraphs whose lines after the first are `cm` further
    /// in, as in a list of references (issue #435), and all of them `left`.
    pub fn hanging_style(&mut self, cm: f64, left: Option<f64>) -> String {
        const NAME: &str = "hanging-indent";
        let round = |cm: f64| (cm * 100.0).round() / 100.0;
        let look = StyleLook {
            hang: Some(round(cm)),
            indent: left.map(round),
            ..StyleLook::default()
        };
        self.style(NAME, look)
    }

    /// Leaves out the names of footnotes that only one place marks, and the
    /// marks of those that did not come in, at which Typst would stop.
    pub fn settle_notes(&mut self) {
        let mut again = HashSet::new();
        let mut there = HashSet::new();
        let mut each = |f: &mut dyn FnMut(&mut Inline)| {
            each_run(self.title.as_deref_mut().unwrap_or_default(), f);
            each_runs(&mut self.blocks, &mut |runs| each_run(runs, f));
        };
        each(&mut |run| {
            match run {
                Inline::FootnoteAgain(name) => again.insert(name.clone()),
                Inline::Footnote { name, .. } => there.insert(name.clone()),
                _ => false,
            };
        });
        each(&mut |run| match run {
            Inline::Footnote { name, .. } if !again.contains(name) => name.clear(),
            Inline::FootnoteAgain(name) if !there.contains(name) => {
                *run = Inline::Text(String::new());
            }
            _ => {}
        });
    }

    /// Has the document say once that each main heading starts a page, where
    /// there is a break before every one of them.
    pub fn settle_chapters(&mut self) {
        if self.page.running.numbers.is_none() {
            // Nothing shows how the pages count.
            for b in &mut self.blocks {
                if let Block::NewPage(_, count) = b {
                    *count = None;
                }
            }
        }
        let starts = |b: &Block| match b {
            Block::Heading { level: 1, .. } | Block::Outline { .. } => true,
            Block::Bibliography { titled, .. } => *titled,
            _ => false,
        };
        let broken = |n: usize| match n.checked_sub(1) {
            Some(before) => matches!(self.blocks[before], Block::PageBreak | Block::NewPage(..)),
            None => self.title.is_none() && !self.byline,
        };
        let all = |b: &Block| matches!(b, Block::Heading { level: 1, .. });
        let mut places = (0..self.blocks.len()).filter(|n| starts(&self.blocks[*n]));
        let many = self.blocks.iter().filter(|b| all(b)).count() > 1;
        if many && !self.chapters && places.clone().all(broken) {
            self.chapters = true;
            let right = |n: usize| match n.checked_sub(1) {
                Some(before) => matches!(self.blocks[before], Block::NewPage(NextPage::Odd, _)),
                None => true,
            };
            let odd = Block::NewPage(NextPage::Odd, None);
            self.right_hand |= self.blocks.contains(&odd) && places.all(right);
        }
        if self.chapters {
            // Where numbers start again there is a break of its own.
            let plain = |b: &Block| matches!(b, Block::PageBreak | Block::NewPage(_, None));
            let mut next = self.blocks.iter().skip(1);
            let gone: Vec<bool> = (self.blocks.iter())
                .map(|b| next.next().is_some_and(starts) && plain(b))
                .collect();
            let mut gone = gone.into_iter();
            self.blocks.retain(|_| !gone.next().unwrap_or(false));
        }
    }

    /// Takes out empty space that holds nothing apart: at the end, before a
    /// new page, and between the title and the first words, where the
    /// template has its own. What a page has left stays at its end where
    /// there is some further up too: they share it, and the words between
    /// them are in the middle.
    pub fn settle_spaces(&mut self) {
        let mut out: Vec<Block> = Vec::with_capacity(self.blocks.len());
        let is_space = |b: &Block| matches!(b, Block::Space(_));
        let starts_page =
            |b: &Block| matches!(b, Block::PageBreak | Block::NewPage(..) | Block::Turn(_));
        let is_rest = |b: &Block| matches!(b, Block::Space(Space::Rest(_)));
        let ends = |out: &mut Vec<Block>| {
            let before = out.iter().rposition(|b| !is_space(b)).map_or(0, |n| n + 1);
            let page = out[..before].iter().rposition(starts_page).unwrap_or(0);
            let shared = out[page..before].iter().any(is_rest);
            let mut n = 0;
            out.retain(|b| {
                n += 1;
                n <= before || shared && is_rest(b)
            });
        };
        for b in self.blocks.drain(..) {
            if is_space(&b) && out.is_empty() && self.title.is_some() {
                continue;
            }
            if starts_page(&b) {
                ends(&mut out);
            }
            out.push(b);
        }
        ends(&mut out);
        self.blocks = out;
    }

    /// Finds the cells with a dark colour behind them, whose words are white by
    /// a rule, and takes the white off those that have it themselves.
    pub fn settle_dark_cells(&mut self) {
        let mut any = false;
        each_cell(&mut self.blocks, &mut |cell, behind| {
            if !behind.is_some_and(is_dark) {
                return;
            }
            any = true;
            each_runs(&mut cell.blocks, &mut |runs| {
                all_runs(runs, &mut |runs| {
                    let white = |r: &Inline| matches!(r, Inline::Coloured(c, _) if c.eq_ignore_ascii_case(WHITE));
                    if runs.iter().any(white) {
                        let plain = std::mem::take(runs).into_iter().flat_map(|r| match r {
                            Inline::Coloured(c, inside) if c.eq_ignore_ascii_case(WHITE) => inside,
                            other => vec![other],
                        });
                        *runs = plain.collect();
                    }
                });
            });
        });
        self.dark_cells = any;
    }

    /// Has the table of contents list `levels` of headings and no more.
    /// Typst lists them all, which is the same when none are deeper.
    pub fn list_contents_to(&mut self, levels: usize) {
        let deeper =
            |b: &Block| matches!(b, Block::Heading { level, .. } if usize::from(*level) > levels);
        if levels == 0 || !on_page(&self.blocks).any(deeper) {
            return;
        }
        for b in &mut self.blocks {
            if let Block::Outline { depth, .. } = b {
                *depth = Some(levels);
            }
        }
    }
}

/// The blocks on the page, with those in a box in its place.
pub fn on_page(blocks: &[Block]) -> Box<dyn Iterator<Item = &Block> + '_> {
    Box::new(blocks.iter().flat_map(|block| match block {
        Block::Boxed(_, inside) => on_page(inside),
        _ => Box::new(std::iter::once(block)),
    }))
}

/// The same, to change them.
pub fn on_page_mut(blocks: &mut [Block]) -> Box<dyn Iterator<Item = &mut Block> + '_> {
    Box::new(blocks.iter_mut().flat_map(|block| match block {
        Block::Boxed(_, inside) => on_page_mut(inside),
        _ => Box::new(std::iter::once(block)) as Box<dyn Iterator<Item = &mut Block>>,
    }))
}

/// How far apart the lines of the text are, of those that Quoin has a name for.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Apart {
    #[default]
    Single,
    OneAndAHalf,
    Double,
}

impl Apart {
    /// The nearest to `times` as far as usual.
    pub fn nearest(times: f64) -> Self {
        match times {
            t if t >= 1.75 => Self::Double,
            t if t >= 1.3 => Self::OneAndAHalf,
            _ => Self::Single,
        }
    }

    /// The space between two lines and between two paragraphs, in ems, as
    /// the interface's settings write them.
    pub fn ems(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Single => None,
            Self::OneAndAHalf => Some(("1.1em", "1.65em")),
            Self::Double => Some(("1.7em", "2.25em")),
        }
    }
}

/// Which equations on their own lines have a number.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Equations {
    #[default]
    Unnumbered,
    Numbered,
    /// Only those with a label.
    Labelled,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub size: PageSize,
    /// Top, right, bottom and left, in centimetres.
    pub margins: Option<[f64; 4]>,
    /// The left is the inside of an open book, and the right its outside.
    pub facing: bool,
    /// The header, the footer and the page number.
    pub running: Running,
    /// How many the text is in, from 1.
    pub columns: usize,
    /// The title runs across them.
    pub title_across: bool,
    /// The lines are numbered.
    pub lines: bool,
    /// The colour of the paper, as six digits.
    pub fill: Option<String>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            size: PageSize::Named("a4", false),
            margins: None,
            facing: false,
            running: Running {
                numbers: Some("\"1\"".into()),
                ..Running::default()
            },
            columns: 1,
            title_across: false,
            lines: false,
            fill: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PageSize {
    /// A paper size Typst knows, and whether it lies on its side.
    Named(&'static str, bool),
    /// Width and height in centimetres.
    Custom(f64, f64),
}

/// A named style: a function in the document that the visual editor offers
/// by name (docs/HOUSE-SUBSET.md).
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub name: String,
    /// For runs, not whole paragraphs.
    pub character: bool,
    pub look: StyleLook,
    /// The one that comes after it, where that is another or none.
    pub next: Option<String>,
}

/// How much empty space there is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Space {
    Lines(usize),
    /// In centimetres.
    High(f64),
    /// A share of what the page has left.
    Rest(f64),
}

impl Block {
    /// The table of contents, as Typst writes it.
    pub fn contents() -> Self {
        Self::Outline {
            depth: None,
            title: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Heading {
        /// 1 to 6.
        level: u8,
        body: Vec<Inline>,
        /// What links in the document call this heading.
        label: Option<String>,
        /// Has no number in a document that numbers its headings.
        unnumbered: bool,
    },
    List {
        /// The first number of a numbered list, or `None` for bullets.
        start: Option<u64>,
        /// How a numbered list shows its numbers.
        form: Form,
        /// Set with space between the items.
        loose: bool,
        items: Vec<Vec<Block>>,
    },
    /// Terms and what each means.
    Terms(Vec<(Vec<Inline>, Vec<Block>)>),
    Quote(Vec<Block>),
    Code {
        language: Option<String>,
        text: String,
    },
    Table(Table),
    /// A picture on its own line.
    Picture(Picture),
    /// A picture, a table or anything else with a caption.
    Figure {
        content: Box<Block>,
        /// `None` when it has neither a caption nor a number.
        caption: Option<Vec<Inline>>,
        label: Option<String>,
        /// What the caption calls it, such as "Map", when that is not what
        /// Typst calls such a thing.
        kind: Option<String>,
        /// It runs across all the columns of the page.
        across: bool,
    },
    /// An equation on its own line, already in Typst.
    Math {
        typst: String,
        label: Option<String>,
    },
    /// A paragraph in one of the document's own styles.
    Styled {
        style: String,
        body: Vec<Inline>,
    },
    /// One of the document's own styles round several blocks (#454).
    Boxed(String, Vec<Block>),
    Aligned(Align, Vec<Block>),
    /// How numbered lists from here on count, as Typst's rule has it.
    Numbers(String),
    Rule,
    /// Empty space down the page.
    Space(Space),
    PageBreak,
    /// What comes next starts the next column.
    ColumnBreak,
    /// A new page on a certain side, or one that the numbers of the pages
    /// start again on.
    NewPage(NextPage, Option<Restart>),
    /// The pages from here on lie on their side, or stand upright again.
    Turn(bool),
    /// The table of contents, to this level when there are headings below it.
    Outline {
        depth: Option<usize>,
        /// Typst writes one in the document's language where there is none.
        title: Option<String>,
    },
    /// The list of figures, of tables or of another kind of thing.
    Captions {
        of: Captioned,
        /// None stands over it when there is no title.
        title: Option<String>,
    },
    /// The headings from here on count A, B, C.
    Appendix,
    /// The index, in this many columns, of the words marked for it.
    Index(u8),
    /// The works cited, from a file in the document folder.
    Bibliography {
        path: String,
        /// The name Typst knows the style by.
        style: String,
        /// Typst writes a heading over it.
        titled: bool,
        /// Lists works that are not cited too.
        full: bool,
    },
}

/// What has captions that are listed together.
#[derive(Debug, Clone, PartialEq)]
pub enum Captioned {
    Pictures,
    Tables,
    /// What the captions call them.
    Named(String),
}

/// Columns that are `widths` wide as shares, the least of which is 1.
pub(crate) fn shares(widths: &[f64]) -> Vec<f64> {
    let least = widths.iter().copied().fold(f64::MAX, f64::min);
    let share = |w: &f64| (w / least * 100.0).round() / 100.0;
    widths.iter().map(share).collect()
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Table {
    /// One for each column.
    pub align: Vec<Align>,
    /// Shares of the text's width, or empty for columns that fit what is
    /// in them.
    pub widths: Vec<f64>,
    /// It only sets what is in it side by side, and has no lines.
    pub beside: bool,
    pub lines: Lines,
    pub shades: Shades,
    /// What those are in, where it isn't grey.
    pub colour: Option<[u8; 3]>,
    pub room: Room,
    /// Rows repeated at the top of each page.
    pub header: Vec<Vec<Cell>>,
    /// A row lists the cells that start in it. A cell that spans rows or
    /// columns appears once.
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub blocks: Vec<Block>,
    pub columns: usize,
    pub rows: usize,
    pub align: Align,
    /// The colour behind it.
    pub fill: Option<[u8; 3]>,
    /// Lines of its own at the top, right, bottom and left, in a table with
    /// none.
    pub lines: [bool; 4],
    /// Which way its words read, where they are on their side.
    pub turned: Option<Way>,
}

impl Cell {
    pub fn new(blocks: Vec<Block>) -> Self {
        Self {
            blocks,
            columns: 1,
            rows: 1,
            align: Align::Auto,
            fill: None,
            lines: [false; 4],
            turned: None,
        }
    }
}

/// The shades that Quoin has for a table that are those of its cells, each by
/// its row and the colour behind it, and what they are in where it isn't grey
/// (issue #564). `None` where they have none, or others.
pub(crate) fn known_shades(
    cells: &[(usize, Option<[u8; 3]>)],
) -> Option<(Shades, Option<[u8; 3]>)> {
    let first = |rows: &[usize]| cells.iter().find(|(r, _)| rows.contains(r))?.1;
    let of_top = first(&[0]);
    let of_rows = first(&[2]).or(first(&[1]));
    let colour = of_top.or(of_rows.map(of_pale))?;
    let rows = cells.iter().map(|(row, _)| *row).max()? + 1;
    let as_known = |s: Shades, colour: Option<[u8; 3]>| {
        // Word begins with the row right under the first one.
        [0, 1].into_iter().any(|from| {
            cells.iter().all(|(row, fill)| {
                let as_ours = if *row == 0 { 0 } else { row + from };
                match (fill, s.behind(as_ours, colour)) {
                    (Some(fill), Some(ours)) => {
                        let near = |(a, b): (&u8, u8)| a.abs_diff(b) <= 14;
                        fill.iter().zip(ours).all(near)
                    }
                    (fill, ours) => fill.is_none() && ours.is_none(),
                }
            })
        })
    };
    let all = [Shades::Top, Shades::Rows, Shades::Both];
    let grey = all.into_iter().find(|s| as_known(*s, None));
    let known = |s: &Shades| {
        let least = if *s == Shades::Top { 2 } else { 3 };
        rows >= least && as_known(*s, Some(colour))
    };
    (grey.map(|s| (s, None))).or_else(|| Some((all.into_iter().find(known)?, Some(colour))))
}

/// The colour that `pale` is a pale one of, as `quoin_source::pale` makes it.
pub(crate) fn of_pale(pale: [u8; 3]) -> [u8; 3] {
    pale.map(|part| (255.0 - f64::from(255 - part) * 5.0).max(0.0) as u8)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    #[default]
    Auto,
    Left,
    Centre,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// Relative to the document folder.
    pub path: String,
    pub alt: String,
    /// When the document says.
    pub width: Option<Width>,
    /// Where across the page it is, on its own there and in no figure.
    pub side: Align,
    /// The call that draws it, where that is a chart (issue #554).
    pub chart: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Width {
    /// In centimetres.
    Cm(f64),
    /// A share of the text's width, in hundredths.
    Percent(f64),
}

/// How a reference to a heading, figure or equation reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reference {
    /// "Figure 2"
    Full,
    /// "2"
    Number,
    /// "page 7"
    Page,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    /// Words in one of the marks.
    Marked(Mark, Vec<Inline>),
    Code(String),
    /// An equation in the line, already in Typst.
    Math(String),
    /// An equation on its own line in the middle of a paragraph.
    DisplayMath(String),
    Link {
        url: String,
        body: Vec<Inline>,
    },
    /// A link to a heading's label.
    Jump {
        label: String,
        body: Vec<Inline>,
        /// The words are the number of the page that it is on.
        page: bool,
    },
    /// A footnote where it is first marked. The name lets later marks
    /// point at the same note.
    Footnote {
        name: String,
        body: Vec<Block>,
    },
    FootnoteAgain(String),
    /// A call in Typst that prints no words where it stands, with no `#`. None
    /// of it is taken from a file.
    Call(String),
    /// "Figure 2" and the like, written by Typst from the label.
    Reference(String, Reference),
    /// A work in the bibliography.
    Cite {
        key: String,
        how: Cited,
        /// Such as the page.
        detail: Vec<Inline>,
    },
    /// Words in one of the document's own styles.
    Styled {
        style: String,
        body: Vec<Inline>,
    },
    /// Words in a colour, as six hexadecimal digits.
    Coloured(String, Vec<Inline>),
    Picture(Picture),
    LineBreak,
    /// What follows starts at the next stop.
    Tab,
    /// The name that references have for the numbered item it is in.
    Name(String),
}

/// Gives the numbered item that starts with `runs` the name `name`, which
/// goes after the last of its words, so that it is not that of a footnote or
/// an equation. There has to be something it can be of.
pub fn named(runs: &mut Vec<Inline>, name: String) {
    let words = |r: &Inline| match r {
        Inline::Text(t) => !t.trim().is_empty(),
        Inline::Marked(..) | Inline::Code(_) | Inline::Link { .. } | Inline::Coloured(..) => true,
        _ => false,
    };
    if let Some(at) = runs.iter().rposition(words) {
        runs.insert(at + 1, Inline::Name(name));
    }
}

/// How a citation reads.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Cited {
    /// As its style has it.
    #[default]
    Plain,
    /// Names the authors as part of the sentence.
    Prose,
    /// The year alone, after a sentence that names the authors.
    Year,
    /// All there is to say of the work.
    Full,
    /// Only the authors, or only the year, with nothing round them.
    OnlyAuthors,
    OnlyYear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Strong,
    Emphasis,
    Underline,
    Strike,
    Highlight,
    Superscript,
    Subscript,
    SmallCaps,
    /// Words given a colour in Quoin, copied and pasted there. A file that is
    /// brought in leaves its colours behind.
    Colour([u8; 3]),
    /// Words larger or smaller than those around them, in hundredths (#475).
    Size(u16),
    /// Words of another language than the document's (#497).
    Language(Language),
}

/// The mark that puts a word in the index (#307), from the word and what goes
/// under it. Quoin's index goes no deeper than that.
pub fn index_mark(levels: &[String]) -> Option<Inline> {
    let levels: Vec<&str> = levels.iter().map(|l| l.trim()).collect();
    let (first, below) = levels.split_first()?;
    let below: Vec<&str> = below.iter().copied().filter(|l| !l.is_empty()).collect();
    let entry = if below.is_empty() {
        Entry::Index {
            word: (*first).into(),
            under: None,
        }
    } else {
        Entry::Index {
            word: below.join(", "),
            under: Some((*first).into()),
        }
    };
    entry.to_call().map(Inline::Call)
}

/// Puts a line to write on at the end of `runs`, up to the side of the page.
/// Tabs one after the other make one such line.
pub fn push_blank(runs: &mut Vec<Inline>) {
    let blank = Inline::Call(BLANK.into());
    if runs.last() != Some(&blank) {
        runs.push(blank);
    }
}

/// Whether `run` puts what follows it at the right of the line, in whatever
/// look.
pub fn is_gap(run: &Inline) -> bool {
    match run {
        Inline::Call(call) => call == TO_RIGHT || call == DOTS,
        Inline::Marked(_, body) | Inline::Coloured(_, body) | Inline::Styled { body, .. } => {
            !body.is_empty() && body.iter().all(is_gap)
        }
        _ => false,
    }
}

/// Makes real links of the addresses in `runs` that only look like one, with a
/// line under them.
pub fn settle_addresses(runs: &mut [Inline]) {
    fn lined(run: &Inline) -> bool {
        match run {
            Inline::Marked(Mark::Underline, _) => true,
            Inline::Marked(_, body) | Inline::Coloured(_, body) => {
                matches!(body.as_slice(), [one] if lined(one))
            }
            _ => false,
        }
    }
    for run in runs {
        if lined(run)
            && let words = plain(std::slice::from_ref(run))
            && let Some(url) = address(words.trim())
        {
            let body = vec![Inline::Text(words)];
            *run = Inline::Link { body, url };
        }
    }
}

/// Where `words` go, if they are an address on the web or of email.
fn address(words: &str) -> Option<String> {
    let bare = |c: char| !c.is_whitespace() && !"<>\"(),;".contains(c);
    if !words.chars().all(bare) || !words.ends_with(|c: char| c.is_alphanumeric() || c == '/') {
        return None;
    }
    let named = |site: &str| {
        let site = site.split(['/', '?', '#']).next().unwrap_or_default();
        let parts: Vec<&str> = site.split('.').collect();
        parts.len() > 1 && parts.iter().all(|p| !p.is_empty())
    };
    if let Some(site) = ["https://", "http://"]
        .iter()
        .find_map(|s| words.strip_prefix(s))
    {
        return named(site).then(|| words.to_string());
    }
    if words.starts_with("www.") {
        return named(words).then(|| format!("https://{words}"));
    }
    let (who, site) = words.split_once('@')?;
    let email = !who.is_empty() && !site.contains(['@', '/', ':']) && !who.contains([':', '/']);
    (email && named(site)).then(|| format!("mailto:{words}"))
}

/// Has the gaps in `runs` be spaces where nothing is there to go to the right,
/// and between pictures. Those with no words between them are one. Dots with
/// nothing after them are a line to write on.
pub fn settle_gaps(runs: &mut [Inline]) {
    for line in runs.split_mut(|r| *r == Inline::LineBreak) {
        let nothing = |r: &Inline| matches!(r, Inline::Text(t) if t.trim().is_empty());
        if let Some(last) = line.iter().rposition(|r| !nothing(r))
            && line[last] == Inline::Call(DOTS.into())
        {
            line[last] = Inline::Call(BLANK.into());
        }
        let shows = |r: &Inline| match r {
            Inline::Text(t) => !t.trim().is_empty(),
            Inline::Name(_) => false,
            r => !is_gap(r),
        };
        let mut words = true;
        for run in line.iter_mut() {
            if !is_gap(run) {
                words |= shows(run);
            } else if !std::mem::take(&mut words) {
                *run = Inline::Text(" ".into());
            }
        }
        let gaps = line.iter().filter(|r| is_gap(r)).count();
        let last = line.iter().rposition(is_gap);
        let after = last.is_some_and(|at| line[at..].iter().any(shows));
        let picture = line.iter().any(|r| matches!(r, Inline::Picture(_)));
        // One at each side has the words in the middle.
        if picture || !(after || gaps > 1 && line.iter().any(shows)) {
            for run in line.iter_mut().filter(|r| is_gap(r)) {
                *run = Inline::Text(" ".into());
            }
        }
    }
}

/// Has the dots or underscores at the end of each line in `runs`, typed there
/// for something to be written on, be a line to write on.
pub fn settle_rules(runs: &mut Vec<Inline>) {
    let mut at = 0;
    let mut line = 0;
    while at < runs.len() {
        if runs[at] == Inline::LineBreak {
            line = at + 1;
        }
        let ends = (runs[at + 1..].iter())
            .find(|r| !matches!(r, Inline::Text(t) if t.trim().is_empty()))
            .is_none_or(|r| *r == Inline::LineBreak);
        if let Inline::Text(text) = &mut runs[at]
            && ends
            && let Some(words) = before_rule(text)
        {
            text.truncate(words);
            let empty = text.is_empty();
            runs.insert(at + 1, Inline::Call(BLANK.into()));
            if empty {
                runs.remove(at);
            }
            // Those before it on the line are no different.
            let rule = if empty { at } else { at + 1 };
            let before = runs.splice(line..rule, []).collect::<Vec<_>>();
            let before: Vec<Inline> = before.into_iter().flat_map(among).collect();
            at = line + before.len();
            runs.splice(line..line, before);
        }
        at += 1;
    }
}

/// A run with each row of underscores or dots in it a line to write on.
fn among(run: Inline) -> Vec<Inline> {
    let Inline::Text(text) = &run else {
        return vec![run];
    };
    let mut out = Vec::new();
    let mut rest = text.as_str();
    while let Some(rule) = first_rule(rest) {
        let words = &rest[..rule.start];
        if !words.is_empty() {
            out.push(Inline::Text(words.into()));
        }
        out.push(Inline::Call(BLANK.into()));
        rest = &rest[rule.end..];
    }
    if !rest.is_empty() {
        out.push(Inline::Text(rest.into()));
    }
    out
}

/// Where the first row of underscores or dots in `text` is, with enough of
/// them to write on.
fn first_rule(text: &str) -> Option<Range<usize>> {
    let mut from = 0;
    while let Some(at) = text[from..].find(['_', '.', '…']) {
        let start = from + at;
        let line = text[start..].starts_with('_');
        let goes = |c: char| if line { c == '_' } else { ".…".contains(c) };
        let row = &text[start..];
        let row = &row[..row.find(|c| !goes(c)).unwrap_or(row.len())];
        let long: usize = row.chars().map(|c| if c == '…' { 3 } else { 1 }).sum();
        from = start + row.len();
        if long >= 6 {
            return Some(start..from);
        }
    }
    None
}

/// Has the tabs in `runs` be spaces where a line to write on comes before them.
/// It takes the room there is, so it leaves none to the next stop.
pub fn settle_after_rules(runs: &mut [Inline]) {
    for line in runs.split_mut(|r| *r == Inline::LineBreak) {
        let rule = line
            .iter()
            .position(|r| matches!(r, Inline::Call(c) if c == BLANK));
        for run in line.iter_mut().skip(rule.unwrap_or(usize::MAX)) {
            if *run == Inline::Tab {
                *run = Inline::Text(" ".into());
            }
        }
    }
}

/// How much of `text` comes before the dots or underscores that it ends in,
/// where there are enough for more than the end of a sentence.
fn before_rule(text: &str) -> Option<usize> {
    let all = text.trim_end();
    ["_", ".…"].iter().find_map(|signs| {
        let words = all.trim_end_matches(|c| signs.contains(c) || c == ' ');
        let rule = &all[words.len()..];
        let long: usize = (rule.chars())
            .map(|c| match c {
                ' ' => 0,
                '…' => 3,
                _ => 1,
            })
            .sum();
        // One space before the line stays.
        let kept = words.len() + usize::from(rule.starts_with(' ') && !words.is_empty());
        (long >= 6).then_some(kept)
    })
}

/// Has three spaces or more between two words be a tab, as Typst makes one
/// space of any number. People put them between boxes to tick.
pub fn settle_spaces(runs: &mut Vec<Inline>) {
    const WIDE: &str = "   ";
    // These hold the words apart themselves.
    const SIGNS: [char; 4] = ['|', '·', '•', '–'];
    let mut out = Vec::with_capacity(runs.len());
    // Whether there are words before it on the line, and any after it.
    let mut words = false;
    let count = runs.len();
    for (n, run) in std::mem::take(runs).into_iter().enumerate() {
        let last = n + 1 == count;
        match run {
            Inline::Text(text) if text.contains(WIDE) => {
                let mut rest = text.as_str();
                while let Some(at) = rest.find(WIDE) {
                    let (before, after) = rest.split_at(at);
                    let next = after.trim_start_matches(' ');
                    words |= !before.trim().is_empty();
                    // More than usual after a sentence is no gap.
                    let ends = before.ends_with(['.', '!', '?']);
                    let apart = |t: &str| t.starts_with(SIGNS) || t.ends_with(SIGNS);
                    let ends = ends || apart(before) || apart(next);
                    let gap = words && !ends && !(last && next.is_empty());
                    if !before.is_empty() {
                        out.push(Inline::Text(before.into()));
                    }
                    out.push(if gap {
                        Inline::Tab
                    } else {
                        Inline::Text(" ".into())
                    });
                    rest = next;
                }
                if !rest.is_empty() {
                    out.push(Inline::Text(rest.into()));
                }
                words = true;
            }
            Inline::Marked(mark, mut body) if mark != Mark::Underline => {
                settle_spaces(&mut body);
                out.push(Inline::Marked(mark, body));
                words = true;
            }
            other => {
                words = other != Inline::LineBreak;
                out.push(other);
            }
        }
    }
    *runs = out;
}

/// Has the tabs in `runs` be spaces where nothing comes after them, and the
/// only one before its first words, which sets in the first line.
pub fn settle_tabs(runs: &mut [Inline]) {
    fn each(runs: &mut [Inline], see: &mut impl FnMut(&mut Inline)) {
        for run in runs {
            match run {
                Inline::Marked(_, body)
                | Inline::Coloured(_, body)
                | Inline::Link { body, .. }
                | Inline::Jump { body, .. }
                | Inline::Styled { body, .. } => each(body, see),
                run => see(run),
            }
        }
    }
    let (mut before, mut open, mut words) = (0, 0, false);
    let mut tabs = 0;
    each(runs, &mut |run| match run {
        Inline::Tab => {
            tabs += 1;
            open += 1;
        }
        Inline::Text(t) if t.trim().is_empty() => {}
        Inline::Name(_) | Inline::LineBreak => {}
        _ => {
            if !std::mem::replace(&mut words, true) {
                before = open;
            }
            open = 0;
        }
    });
    let kept = usize::from(before == 1)..tabs - open;
    let mut n = 0;
    each(runs, &mut |run| {
        if *run == Inline::Tab {
            if !kept.contains(&n) {
                *run = Inline::Text(" ".into());
            }
            n += 1;
        }
    });
}

/// The signs for a box to tick, the first of which is not ticked.
pub const BOXES: [char; 3] = ['☐', '☑', '☒'];

/// What an item to tick off starts with.
pub fn tick_box(done: bool) -> Inline {
    Inline::Text(format!("{} ", BOXES[usize::from(done)]))
}

/// Has the ticked boxes among words be crossed ones, as Word has them. Typst
/// takes the others from a font of coloured pictures, which a list of things
/// to do has a rule against.
pub fn cross_boxes(runs: &mut [Inline]) {
    for run in runs {
        match run {
            Inline::Text(words) if words.contains(BOXES[1]) => {
                *words = words.replace(BOXES[1], &BOXES[2].to_string());
            }
            Inline::Marked(_, body)
            | Inline::Coloured(_, body)
            | Inline::Link { body, .. }
            | Inline::Styled { body, .. } => cross_boxes(body),
            _ => {}
        }
    }
}

/// Has the item that is `blocks` start with a box to tick.
pub fn boxed_item(done: bool, blocks: &mut Vec<Block>) {
    match blocks.first_mut() {
        Some(Block::Paragraph(runs)) => runs.insert(0, tick_box(done)),
        _ => blocks.insert(0, Block::Paragraph(vec![tick_box(done)])),
    }
}

/// Takes the box to tick off the start of `runs`, and says whether it is
/// ticked.
pub fn take_box(runs: &mut Vec<Inline>) -> Option<bool> {
    let first = plain(runs.get(..1)?);
    let words = first.trim_start();
    let sign = words.chars().next().filter(|c| BOXES.contains(c))?;
    let rest = words[sign.len_utf8()..].trim_start().to_string();
    match &mut runs[0] {
        Inline::Text(words) if !rest.is_empty() => *words = rest,
        _ if rest.is_empty() => {
            runs.remove(0);
            while runs.first() == Some(&Inline::Tab) {
                runs.remove(0);
            }
            if let Some(Inline::Text(words)) = runs.first_mut() {
                *words = words.trim_start().to_string();
            }
        }
        _ => return None,
    }
    Some(sign != BOXES[0])
}

/// The words of `inlines` with the marks taken off.
pub fn plain(inlines: &[Inline]) -> String {
    let mut out = String::new();
    push_plain(inlines, &mut out);
    out
}

fn push_plain(inlines: &[Inline], out: &mut String) {
    for i in inlines {
        match i {
            Inline::Text(t) | Inline::Code(t) | Inline::Math(t) | Inline::DisplayMath(t) => {
                out.push_str(t)
            }
            Inline::Marked(_, body)
            | Inline::Coloured(_, body)
            | Inline::Link { body, .. }
            | Inline::Jump { body, .. }
            | Inline::Styled { body, .. } => push_plain(body, out),
            Inline::Picture(p) => out.push_str(&p.alt),
            Inline::LineBreak | Inline::Tab => out.push(' '),
            Inline::Footnote { .. }
            | Inline::FootnoteAgain(_)
            | Inline::Call(_)
            | Inline::Reference(..)
            | Inline::Name(_)
            | Inline::Cite { .. } => {}
        }
    }
}

/// Calls `f` on every list of runs in `blocks`, in reading order.
pub fn each_runs(blocks: &mut [Block], f: &mut dyn FnMut(&mut Vec<Inline>)) {
    for b in blocks {
        match b {
            Block::Paragraph(body) | Block::Heading { body, .. } | Block::Styled { body, .. } => {
                f(body)
            }
            Block::List { items, .. } => items.iter_mut().for_each(|i| each_runs(i, f)),
            Block::Terms(items) => {
                for (term, meaning) in items {
                    f(term);
                    each_runs(meaning, f);
                }
            }
            Block::Quote(body) | Block::Aligned(_, body) | Block::Boxed(_, body) => {
                each_runs(body, f)
            }
            Block::Table(t) => {
                for cell in t.header.iter_mut().chain(&mut t.rows).flatten() {
                    each_runs(&mut cell.blocks, f);
                }
            }
            Block::Figure {
                content, caption, ..
            } => {
                each_runs(std::slice::from_mut(content), f);
                if let Some(caption) = caption {
                    f(caption);
                }
            }
            Block::Picture(_)
            | Block::Code { .. }
            | Block::Math { .. }
            | Block::Bibliography { .. }
            | Block::Numbers(_)
            | Block::Rule
            | Block::Space(_)
            | Block::PageBreak
            | Block::ColumnBreak
            | Block::NewPage(..)
            | Block::Turn(_)
            | Block::Outline { .. }
            | Block::Captions { .. }
            | Block::Appendix
            | Block::Index(_) => {}
        }
    }
}

/// As the colour of words is given.
const WHITE: &str = "ffffff";

/// Calls `f` on every cell of the tables in `blocks`.
/// Calls `f` on every cell of every table, with the colour behind it.
fn each_cell(blocks: &mut [Block], f: &mut dyn FnMut(&mut Cell, Option<[u8; 3]>)) {
    for b in blocks {
        match b {
            Block::List { items, .. } => items.iter_mut().for_each(|i| each_cell(i, f)),
            Block::Terms(items) => items.iter_mut().for_each(|i| each_cell(&mut i.1, f)),
            Block::Quote(body) | Block::Aligned(_, body) | Block::Boxed(_, body) => {
                each_cell(body, f)
            }
            Block::Table(t) => {
                for (n, row) in t.header.iter_mut().chain(&mut t.rows).enumerate() {
                    let behind = t.shades.behind(n, t.colour);
                    for cell in row {
                        f(cell, cell.fill.or(behind));
                        each_cell(&mut cell.blocks, f);
                    }
                }
            }
            Block::Figure { content, .. } => each_cell(std::slice::from_mut(content), f),
            _ => {}
        }
    }
}

/// Calls `f` on every run, outside in.
pub fn each_run(runs: &mut [Inline], f: &mut dyn FnMut(&mut Inline)) {
    for i in runs {
        f(i);
        match i {
            Inline::Marked(_, body)
            | Inline::Coloured(_, body)
            | Inline::Link { body, .. }
            | Inline::Jump { body, .. }
            | Inline::Styled { body, .. } => each_run(body, f),
            Inline::Footnote { body, .. } => each_runs(body, &mut |r| each_run(r, f)),
            _ => {}
        }
    }
}

/// Calls `f` on `runs` and on the runs in them.
pub fn all_runs(runs: &mut Vec<Inline>, f: &mut dyn FnMut(&mut Vec<Inline>)) {
    f(runs);
    for r in runs {
        match r {
            Inline::Marked(_, body)
            | Inline::Coloured(_, body)
            | Inline::Link { body, .. }
            | Inline::Jump { body, .. }
            | Inline::Styled { body, .. } => all_runs(body, f),
            Inline::Footnote { body, .. } => each_runs(body, &mut |r| all_runs(r, f)),
            _ => {}
        }
    }
}

/// What captions call a kind of thing that is neither a figure nor a table.
/// Word has no spaces in the names that it counts by, but lines.
pub fn own_name(name: &str) -> Option<String> {
    let name = name.replace('_', " ").trim().to_string();
    let usual = ["figure", "fig", "fig.", "table", "tab", "tab.", "equation"];
    let letters = |c: char| c.is_alphabetic() || c == ' ';
    (!usual.contains(&name.to_lowercase().as_str())
        && name.starts_with(char::is_alphabetic)
        && name.chars().all(letters))
    .then_some(name)
}

/// `runs` without `mark` anywhere in them.
pub fn without_mark(runs: Vec<Inline>, mark: Mark) -> Vec<Inline> {
    runs.into_iter()
        .flat_map(|r| match r {
            Inline::Marked(m, body) if m == mark => without_mark(body, mark),
            Inline::Marked(m, body) => vec![Inline::Marked(m, without_mark(body, mark))],
            other => vec![other],
        })
        .collect()
}

/// Calls `f` on every label a block has, also in footnotes.
pub fn each_label(blocks: &mut [Block], f: &mut dyn FnMut(&mut Option<String>)) {
    for b in blocks.iter_mut() {
        match b {
            Block::Heading { label, .. } | Block::Math { label, .. } => f(label),
            Block::Figure { label, content, .. } => {
                f(label);
                each_label(std::slice::from_mut(content), f);
            }
            Block::Quote(inner) | Block::Aligned(_, inner) | Block::Boxed(_, inner) => {
                each_label(inner, f)
            }
            Block::List { items, .. } => items.iter_mut().for_each(|i| each_label(i, f)),
            Block::Terms(items) => items.iter_mut().for_each(|(_, m)| each_label(m, f)),
            Block::Table(t) => {
                for cell in t.header.iter_mut().chain(&mut t.rows).flatten() {
                    each_label(&mut cell.blocks, f);
                }
            }
            _ => {}
        }
    }
}
