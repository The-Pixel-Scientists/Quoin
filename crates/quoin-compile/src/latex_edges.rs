// SPDX-License-Identifier: AGPL-3.0-or-later
//! What runs along the pages in LaTeX (issue #381): the header, the footer
//! and the number of the page, from the document's settings or as its
//! template draws them.

use std::fmt::Write as _;

use quoin_source::{Frame, Running, Side};

use crate::docx_edges::{Slot, beside_chapter};
use crate::latex::escape;
use crate::letterhead::{Letterhead, Line, Part, Run, Sheet, Words};

/// What LaTeX needs for them.
#[derive(Default)]
pub(crate) struct Edges {
    /// Before the document starts.
    pub(crate) preamble: String,
    /// The style of the first page, where that is not as the rest.
    pub(crate) first: Option<&'static str>,
    /// LaTeX's name for how the numbers of the pages look at first, where it
    /// is not `arabic`.
    pub(crate) look: Option<&'static str>,
    /// By the names they have in `preamble`.
    pub(crate) pictures: Vec<(String, Vec<u8>)>,
}

/// The line round every page, which goes under the words. What starts each
/// page is at its top left corner.
pub(crate) fn frame(running: &Running) -> String {
    let Some(frame) = running.frame else {
        return String::new();
    };
    let boxed = |less: &str| {
        format!(
            "\\fbox{{\\parbox[b][\\dimexpr\\paperheight-{less}\\relax]{{\\dimexpr\\paperwidth-{less}\\relax}}{{\\mbox{{}}}}}}"
        )
    };
    let line = frame.stroke();
    // The lines are outside of what they are round, and as much of them is
    // under where it stands.
    let (drawn, under) = match frame {
        Frame::Thin | Frame::Thick => (boxed(&format!("2cm-{}pt", line * 2.0)), line),
        Frame::Double => (
            format!(
                "\\fboxsep=2.25pt\\fbox{{\\fboxsep=0pt{}}}",
                boxed(&format!("2cm-{}pt", line * 4.0 + 4.5))
            ),
            line * 2.0 + 2.25,
        ),
    };
    let colour = running.frame_colour.as_deref();
    let colour = colour.map_or(String::new(), |c| {
        format!("\\color[HTML]{{{}}}", c[1..].to_uppercase())
    });
    format!(
        "\\AddToHook{{shipout/background}}{{\\put(1cm,\\dimexpr 1cm+{under}pt-\\paperheight\\relax){{{colour}\\fboxsep=0pt\\fboxrule={line}pt{drawn}}}}}\n"
    )
}

/// Where words can be along the head or the foot of a page.
const PLACES: [&str; 3] = ["L", "C", "R"];

/// The lines at each place, at the head and at the foot.
type Places = [[Vec<String>; 3]; 2];

/// What `running` and `letterhead` say. The words of the text are between
/// `sides`, and `points` high, with `top` over them, in points.
pub(crate) fn edges(
    running: &Running,
    letterhead: Option<&Letterhead>,
    (sides, points, top): ([f64; 2], f64, f64),
) -> Edges {
    let mut out = Edges::default();
    let sign = match letterhead {
        Some(l) => l.rest.edges.iter().flatten().find_map(sign),
        None => running.numbers.as_deref().and_then(signs),
    };
    out.look = sign.filter(|name| *name != "arabic");
    if let Some(name) = out.look {
        let _ = writeln!(out.preamble, "\\pagenumbering{{{name}}}");
    }
    let (rest, first, even) = match letterhead {
        Some(l) => {
            let mut words = |s: &Sheet| words(s, sides, points);
            let first = l.first.as_ref().map(&mut words);
            (words(&l.rest), first, l.even.as_ref().map(words))
        }
        None => (of_settings(running), None, None),
    };
    if running.bare_first && letterhead.is_none() {
        out.first = Some("empty");
    }
    let is_empty = |p: &Places| p.iter().flatten().all(Vec::is_empty);
    // LaTeX has the number in the middle of the foot by itself.
    let usual: Places = [
        Default::default(),
        [vec![], vec!["\\thepage{}".into()], vec![]],
    ];
    let whole = [Some(&rest), first.as_ref(), even.as_ref()];
    let whole: Vec<&Places> = whole.into_iter().flatten().collect();
    if whole.iter().all(|p| is_empty(p)) {
        // LaTeX has a number at the foot unless it is told not to.
        if letterhead.is_some() || !(running.header_by_hand || running.footer_by_hand) {
            out.preamble.push_str(
                "\\pagestyle{empty}\n\\makeatletter\\let\\ps@plain\\ps@empty\\makeatother\n",
            );
        }
    } else if whole != [&usual] {
        let high = whole.iter().map(|p| height(&p[0], points));
        let high = high.fold(0.0, f64::max).ceil();
        out.preamble
            .push_str("\\usepackage{fancyhdr}\n\\pagestyle{fancy}\n");
        if running.chapter {
            out.preamble
                .push_str("\\renewcommand{\\sectionmark}[1]{\\markboth{#1}{#1}}\n");
        }
        out.preamble.push_str(&placed(&rest, even.as_ref()));
        out.preamble.push_str(
            "\\renewcommand{\\headrulewidth}{0pt}\n% A page that starts with a title has them too.\n\\fancypagestyle{plain}{}\n",
        );
        if let Some(first) = &first {
            let _ = writeln!(
                out.preamble,
                "\\fancypagestyle{{first}}{{%\n{}}}",
                placed(first, None)
            );
            out.first = Some("first");
        }
        // As far over the text as Typst has it, if there is room.
        let apart = (top * 0.3).min(top - high).clamp(4.0, 25.0);
        let _ = writeln!(
            out.preamble,
            "\\geometry{{headheight={high}pt,headsep={apart:.0}pt}}"
        );
    }
    if let Some(letterhead) = letterhead {
        out.draw(letterhead, sides, points);
    }
    if out.preamble.contains(LAST) {
        out.preamble.insert_str(0, "\\usepackage{lastpage}\n");
    }
    out
}

impl Edges {
    /// Has the drawings of `letterhead` behind the words of each page.
    fn draw(&mut self, letterhead: &Letterhead, sides: [f64; 2], points: f64) {
        let mut drawn = |sheet: &Sheet| self.drawings(sheet, sides, points);
        let mut all = drawn(&letterhead.rest);
        for (sheet, which) in [
            (&letterhead.even, "\\unless\\ifodd\\value{page}"),
            (&letterhead.first, "\\ifnum\\value{page}=1"),
        ] {
            let own = sheet.as_ref().map(&mut drawn);
            if let Some(own) = own.filter(|own| *own != all) {
                all = format!("  {which}\n{own}  \\else\n{all}  \\fi\n");
            }
        }
        if !all.is_empty() {
            let _ = writeln!(
                self.preamble,
                "\\usepackage{{eso-pic}}\n\\AddToShipoutPictureBG{{\\AtPageUpperLeft{{%\n{all}}}}}"
            );
        }
    }

    fn drawings(&mut self, sheet: &Sheet, sides: [f64; 2], points: f64) -> String {
        let mut out = String::new();
        let mut put = |x: f64, y: f64, what: &str| {
            let _ = writeln!(
                out,
                "  \\put(\\LenToUnit{{{x:.1}bp}},\\LenToUnit{{{:.1}bp}}){{{what}}}%",
                -y
            );
        };
        for (x, y, picture) in &sheet.drawings {
            let ext = match picture.ext {
                "jpeg" => "jpg",
                ext => ext,
            };
            let mut known = self.pictures.iter();
            let file = match known.find(|(_, bytes)| *bytes == picture.bytes) {
                Some((name, _)) => name.clone(),
                None => {
                    let name = format!("edge{}.{ext}", self.pictures.len() + 1);
                    self.pictures.push((name.clone(), picture.bytes.clone()));
                    name
                }
            };
            let (width, height) = (picture.width, picture.height);
            let picture = format!("\\includegraphics[width={width:.1}bp]{{pictures/{file}}}");
            put(*x, y + height, &picture);
        }
        for lines in sheet.edges.iter().filter(|l| on_drawing(sheet, l)) {
            for line in lines {
                for part in &line.parts {
                    let words = dressed_all(part, points);
                    match nearest(part, sides) {
                        0 => put(part.start, line.base, &words),
                        1 => {
                            let middle = f64::midpoint(part.start, part.end);
                            put(middle, line.base, &format!("\\makebox[0pt]{{{words}}}"));
                        }
                        _ => put(
                            part.end,
                            line.base,
                            &format!("\\makebox[0pt][r]{{{words}}}"),
                        ),
                    }
                }
            }
        }
        out
    }
}

/// Whether some of `lines` are on a drawing of `sheet`, where they have to
/// stay to be read.
fn on_drawing(sheet: &Sheet, lines: &[Line]) -> bool {
    let inside = |line: &Line, part: &Part| {
        sheet.drawings.iter().any(|(x, y, p)| {
            (*y..=y + p.height).contains(&line.base) && part.start < x + p.width && part.end > *x
        })
    };
    lines.iter().any(|l| l.parts.iter().any(|p| inside(l, p)))
}

/// Which of [`PLACES`] a part of a line is at.
fn nearest(part: &Part, [left, right]: [f64; 2]) -> usize {
    let far = [
        (part.start - left).abs(),
        ((part.start + part.end - left - right) / 2.0).abs(),
        (part.end - right).abs(),
    ];
    let least = (0..3).min_by(|a, b| far[*a].total_cmp(&far[*b]));
    least.unwrap_or(0)
}

fn dressed_all(part: &Part, points: f64) -> String {
    part.runs.iter().map(|r| dressed(r, points)).collect()
}

/// The first main heading on a page, or the last one before it.
const HEADING: &str = "\\rightmark{}";

/// How many pages there are.
const LAST: &str = "\\pageref{LastPage}";

/// What the document's own settings have.
fn of_settings(running: &Running) -> Places {
    let mut out = Places::default();
    let number = running.numbers.as_deref().map(number);
    for (n, words, by_hand) in [
        (0, &running.header, running.header_by_hand),
        (1, &running.footer, running.footer_by_hand),
    ] {
        // One written by hand may be anything.
        if by_hand {
            continue;
        }
        let number = number.as_ref().filter(|_| running.top == (n == 0));
        if n == 0 && running.chapter {
            for (at, slot) in beside_chapter(running).into_iter().enumerate() {
                out[n][at].extend(slot.map(|slot| match slot {
                    Slot::Words => escape(words),
                    Slot::Number => number.cloned().unwrap_or_default(),
                    Slot::Chapter => HEADING.into(),
                }));
            }
            continue;
        }
        let side = match running.side {
            Side::Left => 0,
            Side::Center => 1,
            Side::Right => 2,
        };
        if let Some(number) = number.filter(|_| running.beside && !words.is_empty()) {
            out[n][side].push(format!("{} {number}", escape(words)));
            continue;
        }
        if let Some(number) = number {
            out[n][side].push(number.clone());
        }
        if !words.is_empty() {
            // The number has the place where words would start.
            let at = if number.is_some() && side == 0 { 2 } else { 0 };
            out[n][at].push(escape(words));
        }
    }
    out
}

/// LaTeX's name for the way `numbering` writes the first of its numbers.
/// LaTeX's name for the way that a page's number looks.
pub(crate) fn signs(numbering: &str) -> Option<&'static str> {
    let pattern = quoted(numbering)?;
    pattern.chars().find_map(|c| match c {
        '1' => Some("arabic"),
        'i' => Some("roman"),
        'I' => Some("Roman"),
        'a' => Some("alph"),
        'A' => Some("Alph"),
        _ => None,
    })
}

fn quoted(numbering: &str) -> Option<&str> {
    numbering.strip_prefix('"')?.strip_suffix('"')
}

/// A Typst numbering in LaTeX: the first number of a pattern is the page and
/// the second is how many there are.
fn number(numbering: &str) -> String {
    let mut out = String::new();
    let mut signs = ["\\thepage{}", LAST].into_iter();
    for c in quoted(numbering).unwrap_or("1").chars() {
        match c {
            '1' | 'i' | 'I' | 'a' | 'A' => out.push_str(signs.next().unwrap_or_default()),
            c => out.push_str(&escape(c.encode_utf8(&mut [0; 4]))),
        }
    }
    out
}

/// How a line that a template draws writes the number of the page.
fn sign(line: &Line) -> Option<&'static str> {
    let mut words = line.runs().flat_map(|r| &r.words);
    words.find_map(|w| match w {
        Words::Page("roman") => Some("roman"),
        Words::Page("ROMAN") => Some("Roman"),
        Words::Page(_) => Some("arabic"),
        _ => None,
    })
}

/// The words of `sheet`, by the side of the page that each part of a line is
/// nearest to.
fn words(sheet: &Sheet, sides: [f64; 2], points: f64) -> Places {
    [0, 1].map(|edge| {
        let lines = &sheet.edges[edge];
        let mut places: [Vec<String>; 3] = Default::default();
        if on_drawing(sheet, lines) {
            return places;
        }
        for (n, line) in lines.iter().enumerate() {
            for part in &line.parts {
                let place = &mut places[nearest(part, sides)];
                // As far down as the other lines have it.
                place.resize(n.max(place.len()), "\\strut".into());
                let run = dressed_all(part, points);
                match place.get_mut(n) {
                    Some(there) => *there = format!("{there} {run}"),
                    None => place.push(run),
                }
            }
        }
        // The head of a page is set from its last line up.
        if edge == 0 {
            for place in places.iter_mut().filter(|p| !p.is_empty()) {
                place.resize(lines.len(), "\\strut".into());
            }
        }
        places
    })
}

/// A run of letters that look alike, where the rest is `points` high.
fn dressed(run: &Run, points: f64) -> String {
    let mut look = String::new();
    if (run.size - points).abs() > 0.4 {
        let _ = write!(
            look,
            "\\fontsize{{{:.1}}}{{{:.1}}}\\selectfont",
            run.size,
            run.size * 1.2
        );
    }
    look.push_str(if run.bold { "\\bfseries" } else { "" });
    look.push_str(if run.italic { "\\itshape" } else { "" });
    if let Some(colour) = &run.colour {
        let _ = write!(look, "\\color[HTML]{{{}}}", colour.to_uppercase());
    }
    let words: String = run
        .words
        .iter()
        .map(|w| match w {
            Words::Text(text) => escape(text),
            Words::Page(_) => "\\thepage{}".into(),
            Words::Pages => LAST.into(),
        })
        .collect();
    match look.is_empty() {
        true => words,
        false => format!("{{{look} {words}}}"),
    }
}

/// The commands that put `places` on the pages, and `even` on those with an
/// even number.
fn placed(places: &Places, even: Option<&Places>) -> String {
    let mut out = String::from("\\fancyhf{}\n");
    let even = even.unwrap_or(places);
    for (n, command) in ["fancyhead", "fancyfoot"].into_iter().enumerate() {
        for (at, place) in PLACES.into_iter().enumerate() {
            // The brackets keep a line that starts with one of its own from
            // being read as a length.
            let [odd, even] = [places, even].map(|p| p[n][at].join("\\\\{} "));
            let words = match odd == even {
                true => odd,
                false => format!("\\ifodd\\value{{page}}{odd}\\else {even}\\fi"),
            };
            if !words.is_empty() {
                let _ = writeln!(out, "\\{command}[{place}]{{{words}}}");
            }
        }
    }
    out
}

/// How high the lines at the head of a page are, in points.
fn height(head: &[Vec<String>; 3], points: f64) -> f64 {
    let lines = head.iter().map(Vec::len).max().unwrap_or(0).max(1);
    lines as f64 * points * 1.3
}
