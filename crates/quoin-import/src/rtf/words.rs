// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each command of a rich text file does.

use super::letters::language;
use super::lists::{BULLET, Level, Numbered};
use super::look::{BOTTOM, LEFT, Line, Para, RIGHT, Run, Side, TOP, Tab};
use super::pages::Pages;
use super::pictures::{Picture, Shape};
use super::story::{CellLook, Joined, RowLook, Story};
use super::{Began, Reader, Said, State, To};

/// The line that commands about lines say something of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum At {
    #[default]
    Nowhere,
    Paragraph(usize),
    Around,
    Cell(usize),
    Table(usize),
}

/// Where a command begins something that is read by itself.
fn destination(name: &str) -> Option<(To, Began)> {
    use Began as B;
    let say = |said| (To::Say(said), Began::Say(said));
    Some(match name {
        "fonttbl" => (To::Fonts, B::Other),
        "colortbl" => (To::Colours, B::Other),
        "stylesheet" => (To::Styles, B::Styles),
        "listtable" | "listoverridetable" => (To::Lists, B::Other),
        "list" => (To::Lists, B::List),
        "listlevel" => (To::Lists, B::Level),
        "listoverride" => (To::Lists, B::ListName),
        "leveltext" => say(Said::LevelShape),
        "title" => say(Said::Title),
        "author" => say(Said::Author),
        "bkmkstart" => say(Said::BookmarkStart),
        "bkmkend" => say(Said::BookmarkEnd),
        "xe" => say(Said::IndexEntry),
        "pntext" | "listtext" => say(Said::Shown),
        "pntxtb" => say(Said::Before),
        "pntxta" => say(Said::After),
        "pn" => (To::Numbered, B::Numbered),
        "field" => (To::Text, B::Field),
        "fldinst" => (To::Instruction, B::Instruction),
        "footnote" => (To::Text, B::Note),
        "header" | "headerr" => (To::Text, B::Edge("header", "default")),
        "headerl" => (To::Text, B::Edge("header", "even")),
        "headerf" => (To::Text, B::Edge("header", "first")),
        "footer" | "footerr" => (To::Text, B::Edge("footer", "default")),
        "footerl" => (To::Text, B::Edge("footer", "even")),
        "footerf" => (To::Text, B::Edge("footer", "first")),
        "annotation" => (To::Text, B::Comment),
        "atnauthor" => say(Said::Reviewer),
        "atnref" => say(Said::CommentRef),
        "atndate" => say(Said::CommentDate),
        "atrfstart" => say(Said::CommentStart),
        "atrfend" => say(Said::CommentEnd),
        "pict" => (To::Picture, B::Picture),
        "shp" | "do" => (To::Shape, B::Shape),
        "shptxt" | "dptxbxtext" => (To::Text, B::ShapeText),
        "sn" => say(Said::Name),
        "sv" => say(Said::Value),
        "mmath" => (To::Maths, B::Maths),
        _ => return None,
    })
}

/// Those whose group says something that is of no use here.
fn left_out(name: &str) -> bool {
    matches!(
        name,
        "nonshppict"
            | "shprslt"
            | "objdata"
            | "objclass"
            | "objname"
            | "filetbl"
            | "revtbl"
            | "rsidtbl"
            | "generator"
            | "keywords"
            | "comment"
            | "subject"
            | "operator"
            | "creatim"
            | "revtim"
            | "printim"
            | "buptim"
            | "company"
            | "manager"
            | "category"
            | "doccomm"
            | "hlinkbase"
            | "ftnsep"
            | "ftnsepc"
            | "ftncn"
            | "aftnsep"
            | "aftnsepc"
            | "aftncn"
            | "atnid"
            | "atnicn"
            | "tc"
            | "tcn"
            | "falt"
            | "panose"
            | "ffdata"
            | "levelnumbers"
            | "levelmarker"
            | "pnseclvl"
            | "ts"
            | "ds"
            | "expandedcolortbl"
            | "nonesttables"
    )
}

/// Those that mean something inside a group of their own, which older
/// programs are told to leave out.
fn known_after_star(name: &str) -> bool {
    matches!(
        name,
        "shppict" | "shpinst" | "picprop" | "cs" | "nesttableprops" | "ud" | "sp"
    )
}

impl Reader {
    /// A command, with its number.
    pub(super) fn word(&mut self, name: &str, number: Option<i32>) {
        let frame = self.frame();
        let first = !std::mem::replace(&mut frame.started, true);
        let star = std::mem::take(&mut frame.star);
        let to = frame.state.to;
        if to == To::Nothing {
            return;
        }
        if name == "u" {
            return self.letter(number.unwrap_or(0));
        }
        if to == To::Maths {
            return self.part_of_equation(name, first, star);
        }
        if left_out(name) && (star || first) {
            self.state().to = To::Nothing;
            return;
        }
        if let Some((goes, began)) = destination(name) {
            return self.begin(goes, began);
        }
        if star && !known_after_star(name) {
            self.state().to = To::Nothing;
            return;
        }
        let on = number != Some(0);
        let n = number.unwrap_or(0);
        if self.letter_word(name)
            || self.word_of_place(to, name, n)
            || self.word_of_run(name, on, n)
            || self.word_of_paragraph(name, on, n)
            || self.word_of_table(name, n)
        {
            return;
        }
        self.word_of_page(name, n);
    }

    /// Begins what is read by itself.
    fn begin(&mut self, goes: To, began: Began) {
        let to = self.to();
        let in_shape = matches!(to, To::Shape | To::Picture | To::Say(Said::Value));
        // Parts of a text begin only in one, and only where a group does.
        let fits = match began {
            Began::Field | Began::Note | Began::Edge(..) | Began::Comment | Began::Maths => {
                to == To::Text
            }
            Began::Instruction => to == To::Text && !self.fields.is_empty(),
            Began::ShapeText => in_shape && !self.shapes.is_empty(),
            Began::Picture => matches!(to, To::Text | To::Say(Said::Value)),
            Began::Shape => matches!(to, To::Text | To::Shape),
            _ => true,
        };
        if !fits {
            // An instruction inside another is a part of that.
            if to != To::Instruction {
                self.state().to = To::Nothing;
            }
            return;
        }
        if self.frame().began.is_some_and(|b| b != Began::Style) {
            return;
        }
        self.frame().began = Some(began);
        self.said.clear();
        match began {
            Began::Field => {
                self.fields.push(String::new());
                self.beside("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>".into());
            }
            Began::Note | Began::Edge(..) | Began::Comment | Began::ShapeText => {
                self.stories.push(Story::default());
                let plain = self.known.plain.clone();
                let state = self.state();
                *state = State {
                    run: plain,
                    instead: state.instead,
                    ..State::default()
                };
                match began {
                    Began::Note => self.at_end.push(false),
                    Began::Comment => {
                        self.comment.date.clear();
                        self.comment.id = -1;
                    }
                    _ => {}
                }
            }
            Began::Picture => self.picture = Some(Picture::default()),
            Began::Shape => self.shapes.push(Shape::default()),
            Began::Maths => self.maths = vec![Default::default()],
            Began::Numbered => {
                self.state().numbered = Some(Numbered {
                    level: Level {
                        start: 1,
                        ..Level::default()
                    },
                    ..Numbered::default()
                });
            }
            Began::List => self.list = (0, Vec::new()),
            Began::ListName => self.named = Default::default(),
            Began::Level => {
                self.list.1.push(Level {
                    start: 1,
                    ..Level::default()
                });
                let plain = self.known.plain.clone();
                (self.state().run, self.state().para) = (plain, Para::default());
            }
            Began::Say(Said::Shown) => self.shows = true,
            _ => {}
        }
        self.state().to = goes;
    }

    /// Commands that stand for a letter, or for the end of something.
    fn letter_word(&mut self, name: &str) -> bool {
        let letter = match name {
            "emdash" => "—",
            "endash" => "–",
            "lquote" => "‘",
            "rquote" => "’",
            "ldblquote" => "“",
            "rdblquote" => "”",
            "bullet" => "•",
            "emspace" => "\u{2003}",
            "enspace" => "\u{2002}",
            "qmspace" => "\u{2005}",
            "zwj" => "\u{200d}",
            "zwnj" => "\u{200c}",
            "ltrmark" => "\u{200e}",
            "rtlmark" => "\u{200f}",
            _ => "",
        };
        if !letter.is_empty() {
            self.letters(letter);
            return true;
        }
        let inside = match name {
            "tab" => "<w:tab/>",
            "line" => "<w:br/>",
            "page" => "<w:br w:type=\"page\"/>",
            "column" => "<w:br w:type=\"column\"/>",
            "chftn" => match self.at_end.last() {
                Some(true) => "<w:endnoteRef/>",
                Some(false) => "<w:footnoteRef/>",
                // The mark in the text, which the note brings.
                None => return true,
            },
            _ => "",
        };
        if !inside.is_empty() {
            self.inside(inside.into());
            return true;
        }
        let depth = self.state().para.depth.max(2);
        match name {
            "par" => self.end_paragraph(),
            "sect" => self.end_section(),
            "cell" | "nestcell" if self.to() == To::Text => {
                let para = self.paragraph();
                let depth = if name == "cell" { 1 } else { depth };
                self.story().end_cell(&para, depth);
            }
            "row" if self.to() == To::Text => {
                let look = self.rows[0].clone();
                self.story().end_row(&look, 1);
            }
            "nestrow" if self.to() == To::Text => {
                let look = self.rows[1].clone();
                self.story().end_row(&look, depth);
                self.in_inner_row = false;
            }
            "chpgn" => self.beside(crate::odt::write::field("PAGE", "")),
            "nesttableprops" => self.in_inner_row = true,
            "ftnalt" => {
                if let Some(last) = self.at_end.last_mut() {
                    *last = true;
                }
            }
            _ => return false,
        }
        true
    }

    /// Commands that mean something only where they stand.
    fn word_of_place(&mut self, to: To, name: &str, n: i32) -> bool {
        match (to, name) {
            (To::Fonts, "f") => {
                self.font = n;
                self.known.fonts.insert(n, Default::default());
            }
            (To::Fonts, "fcharset") => self.set_font_letters(n),
            (To::Fonts, "cpg") => {
                let font = self.font;
                self.known.fonts.entry(font).or_default().1 = Some(n);
            }
            (To::Colours, "red") => self.rgb[0] = Some(n),
            (To::Colours, "green") => self.rgb[1] = Some(n),
            (To::Colours, "blue") => self.rgb[2] = Some(n),
            (To::Styles, "s" | "cs") => {
                self.style.0 = n;
                self.style.1.of_words = name == "cs";
            }
            (To::Styles, "sbasedon") => self.style.1.based_on = Some(n),
            (To::Styles, "snext") => self.style.1.next = Some(n),
            (To::Lists, "listid") => {
                self.list.0 = n;
                self.named.list = n;
            }
            (To::Lists, "ls") => self.named.name = n,
            (To::Lists, "lfolevel") => self.named.level += 1,
            (To::Lists, "levelnfc" | "levelnfcn") => self.level(|l| l.counts = n),
            (To::Lists, "levelstartat") => {
                self.level(|l| l.start = n);
                let at = self.named.level - 1;
                if at >= 0 {
                    self.named.starts.push((at, n));
                }
            }
            (To::Numbered, _) => self.word_of_older_list(name, n),
            (To::Picture | To::Shape, _) => self.word_of_picture(name, n),
            _ => return false,
        }
        true
    }

    pub(super) fn level(&mut self, change: impl FnOnce(&mut Level)) {
        if let Some(level) = self.list.1.last_mut() {
            change(level);
        }
    }

    fn word_of_older_list(&mut self, name: &str, n: i32) {
        let Some(numbered) = &mut self.state().numbered else {
            return;
        };
        let level = &mut numbered.level;
        match name {
            "pnlvlblt" => level.counts = BULLET,
            "pndec" => level.counts = 0,
            "pnucrm" => level.counts = 1,
            "pnlcrm" => level.counts = 2,
            "pnucltr" => level.counts = 3,
            "pnlcltr" => level.counts = 4,
            "pnord" => level.counts = 5,
            "pncard" => level.counts = 6,
            "pnstart" => level.start = n,
            "pnf" => level.font = Some(n),
            "pnlvlcont" => self.state().numbered = None,
            _ => {}
        }
    }

    fn word_of_picture(&mut self, name: &str, n: i32) {
        if let Some(shape) = self.shapes.last_mut() {
            let edges = ["shpleft", "shptop", "shpright", "shpbottom"];
            if let Some(at) = edges.iter().position(|e| *e == name) {
                shape.edges[at] = n;
            }
        }
        let Some(picture) = &mut self.picture else {
            return;
        };
        match name {
            "pngblip" => picture.ending = "png",
            "jpegblip" => picture.ending = "jpeg",
            "emfblip" => picture.ending = "emf",
            "wmetafile" => picture.ending = "wmf",
            "dibitmap" | "wbitmap" => picture.ending = "bmp",
            "picw" => picture.size[0] = n,
            "pich" => picture.size[1] = n,
            "picwgoal" => picture.goal[0] = n,
            "pichgoal" => picture.goal[1] = n,
            "picscalex" => picture.scale[0] = Some(n),
            "picscaley" => picture.scale[1] = Some(n),
            "piccropt" => picture.cut[0] = n,
            "piccropr" => picture.cut[1] = n,
            "piccropb" => picture.cut[2] = n,
            "piccropl" => picture.cut[3] = n,
            _ => {}
        }
    }

    fn word_of_run(&mut self, name: &str, on: bool, n: i32) -> bool {
        let plain = self.known.plain.clone();
        let run = &mut self.state().run;
        match name {
            "plain" => *run = plain,
            "b" => run.bold = on,
            "i" => run.italic = on,
            "strike" | "striked" => run.strike = on,
            "caps" => run.capitals = on,
            "scaps" => run.small = on,
            "v" => run.hidden = on,
            "deleted" => run.deleted = on,
            "ulnone" | "ulc" => run.underline = run.underline && name == "ulc",
            "ul" | "uld" | "uldash" | "uldashd" | "uldashdd" | "uldb" | "ulhwave" | "ulldash"
            | "ulth" | "ulthd" | "ulthdash" | "ululdbwave" | "ulw" | "ulwave" => run.underline = on,
            "super" => run.raised = i32::from(on),
            "sub" => run.raised = -i32::from(on),
            "nosupersub" => run.raised = 0,
            // A little up or down only sets letters right.
            "up" => run.raised = i32::from(n > 3),
            "dn" => run.raised = -i32::from(n > 3),
            "fs" => run.size = n,
            "f" => run.font = n,
            "cf" => run.colour = n,
            "highlight" => run.highlight = n,
            "chcbpat" | "cb" => run.behind = n,
            "lang" if n == 1024 || language(n).is_some() => run.language = n,
            "cs" => {
                run.style = Some(n);
                if let Some(style) = self.known.styles.get(&n) {
                    let added = style.run.clone();
                    self.state().run.add(&added, &plain);
                }
            }
            _ => return false,
        }
        true
    }

    fn word_of_paragraph(&mut self, name: &str, on: bool, n: i32) -> bool {
        self.word_of_line(name, n);
        let plain = self.known.plain.clone();
        let state = self.state();
        let para = &mut state.para;
        match name {
            "pard" => {
                *para = Para {
                    depth: 1,
                    ..Para::default()
                };
                state.numbered = None;
                if let Some(given) = state.given.take() {
                    state.run.take_off(&given, &plain);
                }
                self.line = At::Nowhere;
            }
            "s" => self.in_style(n),
            "ql" => para.side = Side::Left,
            "qc" => para.side = Side::Middle,
            "qr" => para.side = Side::Right,
            "qj" | "qd" => para.side = Side::Both,
            "li" | "lin" => para.left = n,
            "ri" | "rin" => para.right = n,
            "fi" => para.first = n,
            "sb" => para.before = n,
            "sa" => para.after = n,
            "sl" => para.line = n,
            "slmult" => para.in_lines = on && n == 1,
            "keep" => para.keeps = on,
            "keepn" => para.with_next = on,
            "pagebb" => para.new_page = on,
            "rtlpar" => para.from_right = true,
            "ltrpar" => para.from_right = false,
            "outlinelevel" => para.level = Some(n),
            "ls" => para.list = (n > 0).then_some((n, para.list.map_or(0, |l| l.1))),
            "ilvl" => para.list = Some((para.list.map_or(0, |l| l.0), n.clamp(0, 8))),
            "intbl" => para.in_table = true,
            "itap" => {
                para.depth = n;
                para.in_table = n > 0;
            }
            "cbpat" => para.behind = n,
            "tqc" => self.tab.kind = "center",
            "tqr" => self.tab.kind = "right",
            "tqdec" => self.tab.kind = "decimal",
            "tldot" => self.tab.leader = "dot",
            "tlmdot" => self.tab.leader = "middleDot",
            "tlhyph" => self.tab.leader = "hyphen",
            "tlul" | "tlth" => self.tab.leader = "underscore",
            "tx" => {
                let tab = Tab {
                    at: n,
                    ..std::mem::take(&mut self.tab)
                };
                self.state().para.tabs.push(Tab {
                    kind: if tab.kind.is_empty() {
                        "left"
                    } else {
                        tab.kind
                    },
                    leader: if tab.leader.is_empty() {
                        "none"
                    } else {
                        tab.leader
                    },
                    ..tab
                });
            }
            _ => return false,
        }
        true
    }

    /// Puts the paragraph in a style. Files say what that is again for each,
    /// but not all of them do.
    fn in_style(&mut self, n: i32) {
        let plain = self.known.plain.clone();
        let Some(style) = self.known.styles.get(&n).filter(|s| !s.of_words) else {
            return;
        };
        let (run, para) = (style.run.clone(), style.para.clone());
        let state = self.state();
        state.para.style = n;
        state.para.add(&para);
        if let Some(given) = state.given.replace(run.clone()) {
            state.run.take_off(&given, &plain);
        }
        let own = state.run.clone();
        state.run = run;
        state.run.add(&own, &plain);
    }

    fn word_of_line(&mut self, name: &str, n: i32) {
        let at = match name {
            "brdrt" => At::Paragraph(TOP),
            "brdrl" => At::Paragraph(LEFT),
            "brdrb" => At::Paragraph(BOTTOM),
            "brdrr" => At::Paragraph(RIGHT),
            "box" => At::Around,
            "brdrbtw" | "brdrbar" => At::Nowhere,
            "clbrdrt" => At::Cell(TOP),
            "clbrdrl" => At::Cell(LEFT),
            "clbrdrb" => At::Cell(BOTTOM),
            "clbrdrr" => At::Cell(RIGHT),
            "cldglu" | "cldgll" => At::Nowhere,
            "trbrdrt" => At::Table(TOP),
            "trbrdrl" => At::Table(LEFT),
            "trbrdrb" => At::Table(BOTTOM),
            "trbrdrr" => At::Table(RIGHT),
            "trbrdrh" => At::Table(4),
            "trbrdrv" => At::Table(5),
            _ if name.starts_with("brdr") => return self.line_word(name, n),
            _ => return,
        };
        self.line = at;
    }

    fn line_word(&mut self, name: &str, n: i32) {
        let inner = usize::from(self.in_inner_row);
        let lines: &mut [Line] = match self.line {
            At::Nowhere => return,
            At::Paragraph(at) => &mut self.state().para.lines[at..=at],
            At::Around => &mut self.state().para.lines,
            At::Cell(at) => &mut self.cell.lines[at..=at],
            At::Table(at) => &mut self.rows[inner].lines[at..=at],
        };
        for line in lines {
            line.said = true;
            match name {
                "brdrw" => line.wide = n,
                "brdrcf" => line.colour = n,
                "brsp" => {}
                "brdrnone" | "brdrnil" | "brdrtbl" => line.drawn = false,
                _ => line.drawn = true,
            }
        }
    }

    fn word_of_table(&mut self, name: &str, n: i32) -> bool {
        let row = &mut self.rows[usize::from(self.in_inner_row)];
        match name {
            "trowd" => {
                *row = RowLook::default();
                self.cell = CellLook::default();
                self.line = At::Nowhere;
            }
            "cellx" => {
                let cell = std::mem::take(&mut self.cell);
                // More than any page has room for are a mistake.
                if row.cells.len() < 1_000 {
                    row.cells.push(CellLook { end: n, ..cell });
                }
                self.line = At::Nowhere;
            }
            "trhdr" => row.header = true,
            // TextEdit has the first cell a little wider than it shows it.
            "trleft" if self.from_mac => {}
            "trleft" => row.left = n,
            "trgaph" => row.gap = n,
            "trrh" => row.high = n,
            "trqc" => row.side = "center",
            "trqr" => row.side = "right",
            "clcbpat" => self.cell.behind = n,
            "clmgf" => self.cell.across = Joined::First,
            "clmrg" => self.cell.across = Joined::Rest,
            "clvmgf" => self.cell.down = Joined::First,
            "clvmrg" => self.cell.down = Joined::Rest,
            "clvertalt" => self.cell.stands = "top",
            "clvertalc" => self.cell.stands = "center",
            "clvertalb" => self.cell.stands = "bottom",
            "cltxbtlr" => self.cell.turned = "btLr",
            "cltxtbrl" => self.cell.turned = "tbRl",
            _ => return false,
        }
        true
    }

    fn word_of_page(&mut self, name: &str, n: i32) {
        if of_all_pages(&mut self.whole, name, n) {
            of_all_pages(&mut self.pages, name, n);
            return;
        }
        let whole = self.whole.clone();
        let pages = &mut self.pages;
        match name {
            "sectd" => {
                let edges_here = std::mem::take(&mut pages.edges_here);
                *pages = Pages {
                    edges_here,
                    ..whole
                };
            }
            "pgwsxn" => pages.wide = Some(n),
            "pghsxn" => pages.high = Some(n),
            "margtsxn" => pages.margins[0] = Some(n),
            "margrsxn" => pages.margins[1] = Some(n),
            "margbsxn" => pages.margins[2] = Some(n),
            "marglsxn" => pages.margins[3] = Some(n),
            "headery" => pages.edges[0] = Some(n),
            "footery" => pages.edges[1] = Some(n),
            "lndscpsxn" => pages.across = true,
            "cols" => pages.columns = n,
            "colsx" => pages.apart = Some(n),
            "linebetcol" => pages.line_between = true,
            "sbknone" => pages.kind = "continuous",
            "sbkcol" => pages.kind = "nextColumn",
            "sbkpage" => pages.kind = "nextPage",
            "sbkeven" => pages.kind = "evenPage",
            "sbkodd" => pages.kind = "oddPage",
            "titlepg" => pages.first_differs = true,
            "pgnstarts" => pages.counts_from = Some(n),
            "pgndec" => pages.counts = "decimal",
            "pgnucrm" => pages.counts = "upperRoman",
            "pgnlcrm" => pages.counts = "lowerRoman",
            "pgnucltr" => pages.counts = "upperLetter",
            "pgnlcltr" => pages.counts = "lowerLetter",
            "facingp" => self.faces = true,
            "hyphauto" => self.hyphens = n != 0,
            // LibreOffice has it on for the file, and off for its styles.
            "hyphpar" => self.whole_words |= n == 0,
            "ansicpg" => self.page = n,
            "mac" => self.page = 10_000,
            "cocoartf" => self.from_mac = true,
            "uc" => self.state().instead = usize::try_from(n).unwrap_or(1).min(8),
            "deff" => {
                self.known.plain.font = n;
                self.state().run.font = n;
            }
            "deflang" => {
                self.known.plain.language = n;
                self.state().run.language = n;
            }
            _ => {}
        }
    }
}

/// What a file says of the pages of all its sections.
fn of_all_pages(pages: &mut Pages, name: &str, n: i32) -> bool {
    match name {
        "paperw" => pages.wide = Some(n),
        "paperh" => pages.high = Some(n),
        "margt" => pages.margins[0] = Some(n),
        "margr" => pages.margins[1] = Some(n),
        "margb" => pages.margins[2] = Some(n),
        "margl" => pages.margins[3] = Some(n),
        "landscape" => pages.across = true,
        "pgnstart" => pages.counts_from = Some(n),
        _ => return false,
    }
    true
}

impl Run {
    /// How words look in a file that says nothing of them.
    pub(super) fn usual() -> Self {
        Self {
            size: 24,
            ..Self::default()
        }
    }
}
