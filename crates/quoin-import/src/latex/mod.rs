// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads LaTeX (#26's reader for a third format): the document it
//! describes, not the page TeX would make of it.
//!
//! TeX has no grammar to parse, only commands that act on the text after
//! them. So this works the same way: it goes through the text once, macros
//! the document defines unfold in place, and each environment's inside is
//! read as a text of its own. References are settled at the end, when
//! everything they can point at is known.

mod boxed;
mod cite;
pub(crate) mod names;
mod parts;
mod source;
mod table;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use quoin_source::{
    BLANK, Behind, COLUMNS, DOTS, Language, NextPage, Restart, Running, Side, TO_RIGHT, TOGETHER,
};

use unicode_normalization::UnicodeNormalization;

use crate::edges::{Edge, HEADING, PAGE, PAGES, settle};
use crate::headings::Shown;
use crate::letters;
use crate::markdown::read_beside;
use crate::model::{
    Align, Apart, BOXES, Block, Captioned, Cell, Cited, Doc, Equations, Form, Inline, Mark,
    PageSize, Pattern, Picture, Reference, Space, Table, Width, all_runs, boxed_item, each_label,
    each_run, each_runs, index_mark, named, on_page, on_page_mut, own_name, plain, settle_gaps,
};
use crate::notes::{Kind, Notes};
use quoin_compile::crop::size;

use crate::pictures::{PictureShown, Pictures};
use crate::tex_math;
use crate::works::Works;

use names::{ACCENTS, BEFORE_REFERENCE, HEADINGS, LANGUAGES, SYMBOLS, UNITS, ignored, lookup};
use parts::Part;
use source::{END, Files, Input, label_form, settings, short_label, split};

/// Groups in groups, nested deeper than this, are left out, so a file made
/// to nest without end cannot exhaust the stack.
const MAX_DEPTH: usize = 14;

pub fn read(
    bytes: Vec<u8>,
    folder: &Path,
    pictures: &mut Pictures,
    notes: &mut Notes,
) -> Result<Doc, String> {
    let mut files = Files::new(folder);
    let text = source::decode(bytes);
    if text.contains('\0') {
        return Err("That file is not LaTeX text, whatever its name says.".into());
    }
    let text = files.assemble(&text, 0);
    let mut reader = Reader {
        input: Input::new(&text),
        files,
        folder,
        pictures,
        notes,
        doc: Doc {
            justified: true,
            text_size: Some(10.0),
            ..Default::default()
        },
        body: !text.contains("\\begin{document}"),
        macros: HashMap::new(),
        behind: None,
        stripes: None,
        environments: HashMap::new(),
        theorems: HashMap::new(),
        floats: HashMap::new(),
        counts: HashMap::new(),
        note_marks: Vec::new(),
        colours: HashMap::new(),
        boxes: boxed::Said::default(),
        picture_folders: vec![String::new()],
        out: Vec::new(),
        line: Vec::new(),
        words: Default::default(),
        scopes: vec![Scope::default()],
        depth: 0,
        flow: true,
        look: "1",
        count: None,
        outside: false,
        hang: None,
        passes: false,
        in_columns: false,
        before: 0,
        numbers: Vec::new(),
        targets: Vec::new(),
        labels: HashMap::new(),
        anchor: None,
        lists: Vec::new(),
        thanks: Vec::new(),
        made_title: false,
        centred_title: false,
        captions_above: None,
        numbers_headings: true,
        chapters: false,
        contents: None,
        works: Works::default(),
        at_is_letter: false,
        running: Edges::default(),
    };
    reader.run();
    Ok(reader.finish())
}

/// How text looks from here to the end of the group.
#[derive(Debug, Default, Clone, PartialEq)]
struct Scope {
    marks: Vec<Mark>,
    code: bool,
    colour: Option<String>,
    /// In hundredths of the text's (#475), and whether it stands in a line
    /// whose size is the template's, such as a heading.
    size: Option<u16>,
    fixed: bool,
    /// One that is not the document's.
    language: Option<Language>,
    align: Align,
    /// How much further in the lines after the first of a paragraph are.
    hang: Option<f64>,
    /// How far in all of its lines are.
    left: Option<f64>,
}

impl Scope {
    fn on(self, run: Inline) -> Inline {
        let run = self
            .marks
            .iter()
            .fold(run, |run, mark| Inline::Marked(*mark, vec![run]));
        let blank = plain(std::slice::from_ref(&run)).trim().is_empty();
        let run = match self.size.filter(|_| !blank) {
            Some(size) => Inline::Marked(Mark::Size(size), vec![run]),
            None => run,
        };
        let run = match self.colour {
            Some(colour) => Inline::Coloured(colour, vec![run]),
            None => run,
        };
        match self.language.filter(|_| !blank) {
            Some(language) => Inline::Marked(Mark::Language(language), vec![run]),
            None => run,
        }
    }
}

#[derive(Debug, Clone)]
struct Macro {
    takes: usize,
    /// What the first one is when it is left out.
    default: Option<String>,
    body: String,
}

#[derive(Debug, Clone)]
struct Theorem {
    name: String,
    /// The kind it counts along with.
    counter: Option<String>,
}

/// What a `\label` can be on.
#[derive(Debug, Clone, PartialEq)]
enum Target {
    /// Typst writes its number.
    Heading {
        numbered: bool,
        title: String,
    },
    /// With what its caption calls it, when Typst would not.
    Figure(Option<String>),
    /// A part of the figure that this one is, by its letter.
    Part(usize, String),
    Equation {
        numbered: bool,
    },
    /// An item of a numbered list, with its number as it was.
    Item(String),
    /// Numbered here, as Typst has nothing like it.
    Written(String),
}

struct Reader<'a> {
    input: Input,
    files: Files<'a>,
    folder: &'a Path,
    pictures: &'a mut Pictures,
    notes: &'a mut Notes,
    doc: Doc,
    /// Past `\begin{document}`.
    body: bool,
    macros: HashMap<String, Macro>,
    environments: HashMap<String, (Macro, String)>,
    theorems: HashMap<String, Theorem>,
    /// Kinds of float the document makes, with the names of their captions.
    floats: HashMap<String, String>,
    /// How the document has headings show their numbers, by level.
    counts: HashMap<usize, String>,
    /// The number of each footnote so far, where it is said, and its text
    /// when that came apart from the mark.
    note_marks: Vec<(Option<u64>, Option<Vec<Block>>)>,
    colours: HashMap<String, String>,
    /// The colour behind the cell being read.
    behind: Option<String>,
    /// From which row on `\\rowcolors` colours the rows of a table, and those
    /// behind the odd and the even ones.
    stripes: Option<(usize, [Option<String>; 2])>,
    boxes: boxed::Said,
    picture_folders: Vec<String>,
    out: Vec<Block>,
    /// The paragraph so far.
    line: Vec<Inline>,
    /// Its last words, still gathering, and how they look.
    words: (String, Scope),
    scopes: Vec<Scope>,
    depth: usize,
    /// Whether what is read stands on the page itself, and not in a list, a
    /// figure or a cell, and whether the next of `blocks` still does.
    flow: bool,
    passes: bool,
    /// Whether that is in columns while most of the page is not (#501).
    in_columns: bool,
    /// How much further in those of this paragraph alone are.
    hang: Option<f64>,
    /// How the pages are numbered here, as Typst has it.
    look: &'static str,
    /// How the pages count from the next one on, where it is not here yet.
    count: Option<Restart>,
    /// Whether this is before or after the main matter of a book, where
    /// chapters have no numbers.
    outside: bool,
    /// How many blocks came before those being read, in what they are in.
    before: usize,
    /// The number of the item being read in each numbered list, outermost first.
    numbers: Vec<String>,
    /// Blocks carry their place in this as their label until the end.
    targets: Vec<Target>,
    labels: HashMap<String, usize>,
    /// What the next `\label` is on.
    anchor: Option<usize>,
    /// The last number of each kind of theorem and each numbered list.
    lists: Vec<(String, u64)>,
    thanks: Vec<Vec<Inline>>,
    made_title: bool,
    /// Whether a heading with the title's words says it is in the middle.
    centred_title: bool,
    /// Whether the captions of tables are above them, where all are.
    captions_above: Option<bool>,
    /// `secnumdepth` leaves room for at least the first kind of section.
    numbers_headings: bool,
    chapters: bool,
    /// `tocdepth`: the last kind of section in the table of contents.
    contents: Option<i32>,
    works: Works,
    at_is_letter: bool,
    running: Edges,
}

/// What the packages for headers and footers are told.
#[derive(Default)]
struct Edges {
    /// They are asked for, and not only set.
    on: bool,
    /// The number is left out.
    bare: bool,
    /// How a page is numbered, by LaTeX's name for it.
    sign: Option<&'static str>,
    /// By whether it is at the top, and which side.
    places: Vec<(bool, Side, String)>,
    /// Those of left pages alone.
    left: Vec<String>,
    /// What is across the pages.
    mark: String,
    /// The first page has none of this.
    bare_first: bool,
    /// It is turned off, or is on the first page alone.
    mark_off: bool,
    mark_first: bool,
    /// The picture that fills the pages behind the words, and whether only
    /// the first has it.
    behind: Option<(String, bool)>,
}

impl Edges {
    fn set(&mut self, top: bool, side: Side, tex: &str) {
        // Pages with an even number have their own.
        let own = tex.trim().strip_prefix("\\ifodd\\value{page}");
        let own = own.or(tex.trim().strip_prefix("\\ifodd\\thepage"));
        let own = own.and_then(|t| t.strip_suffix("\\fi"));
        let (tex, even) = own.map_or((tex, ""), |t| t.split_once("\\else").unwrap_or((t, "")));
        if !even.trim().is_empty() {
            self.left.push(even.trim().to_string());
        }
        self.places.retain(|p| (p.0, p.1) != (top, side));
        self.places.push((top, side, tex.to_string()));
    }

    /// What is drawn before the words of each page, or of the `first`. A
    /// picture as large as the paper is a letterhead or the like.
    fn drawn_behind(&mut self, tex: &str, first: bool) {
        let picture = tex.split("\\includegraphics").nth(1);
        let parts = picture.and_then(|p| p.split_once(']')?.1.split_once('}'));
        let fills = |p: &str| p.contains("\\paperwidth") || p.contains("\\paperheight");
        let options = picture.and_then(|p| p.split(']').next());
        if let (Some((name, _)), true) = (parts, options.is_some_and(fills)) {
            let name = name.trim_start().trim_start_matches('{');
            self.behind = Some((name.to_string(), first));
        }
    }

    /// The options of the `draftwatermark` package.
    fn watermark(&mut self, options: Vec<(String, String)>) {
        for (key, value) in options {
            let on = !value.trim().eq_ignore_ascii_case("false");
            match key.as_str() {
                "text" => self.mark = value,
                "stamp" => self.mark_off = !on,
                "nostamp" | "final" => self.mark_off = on,
                "firstpage" | "firstpageonly" => self.mark_first = on,
                _ => {}
            }
        }
    }

    /// `\\fancyhead[LE,RO]{..}` and the like. `top` is none for both edges.
    fn fancy(&mut self, top: Option<bool>, places: &str, tex: &str) {
        for place in places.split(',').map(|p| p.trim().to_uppercase()) {
            let has = |c: char| place.contains(c);
            let edges = [true, false]
                .into_iter()
                .filter(|at| top.unwrap_or(*at) == *at && !has(if *at { 'F' } else { 'H' }));
            if has('E') && !has('O') {
                self.left.push(tex.to_string());
                continue;
            }
            let sides = [(Side::Left, 'L'), (Side::Center, 'C'), (Side::Right, 'R')];
            let any = sides.iter().any(|(_, c)| has(*c));
            for at in edges {
                for (side, _) in sides.iter().filter(|(_, c)| !any || has(*c)) {
                    // The same words three times over are meant once.
                    let once = any || tex.trim().is_empty() || *side == Side::Left;
                    self.set(at, *side, if once { tex } else { "" });
                }
            }
        }
    }
}

/// Until the end, a label is the number of its target after this.
const PENDING: char = '\u{1}';

impl Reader<'_> {
    fn run(&mut self) {
        while let Some(c) = self.input.next() {
            match c {
                '\\' => {
                    let name = self.input.name(self.at_is_letter);
                    self.command(&name);
                }
                '{' => {
                    let scope = self.scope().clone();
                    self.scopes.push(scope);
                }
                '}' => {
                    self.close_group();
                }
                '$' => self.dollar(),
                END => {}
                c if c.is_whitespace() => {
                    let mut lines = usize::from(c == '\n');
                    while let Some(c) = self.input.peek().filter(|c| c.is_whitespace()) {
                        lines += usize::from(c == '\n');
                        self.input.next();
                    }
                    if lines > 1 {
                        self.end_paragraph();
                    } else {
                        self.text(" ");
                    }
                }
                '~' => self.text("\u{a0}"),
                '`' if self.input.take('`') => self.text("“"),
                '`' => self.text("‘"),
                '\'' if self.input.take('\'') => self.text("”"),
                '\'' => self.text("’"),
                '-' if !self.scope().code && self.input.take('-') => {
                    let dash = if self.input.take('-') { "—" } else { "–" };
                    self.text(dash);
                }
                c => self.text(c.encode_utf8(&mut [0; 4])),
            }
        }
        self.end_paragraph();
    }

    fn close_group(&mut self) -> bool {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
        true
    }

    fn scope(&mut self) -> &mut Scope {
        if self.scopes.is_empty() {
            self.scopes.push(Scope::default());
        }
        self.scopes.last_mut().expect("one was just made")
    }

    fn text(&mut self, text: &str) {
        if !self.body {
            return;
        }
        let look = self.scope().clone();
        if self.words.1 != look {
            self.gather();
            self.words.1 = look;
        }
        self.words.0.push_str(text);
    }

    /// Puts the words so far into the line.
    fn gather(&mut self) {
        let text = std::mem::take(&mut self.words.0);
        if text.is_empty() {
            return;
        }
        let look = std::mem::take(&mut self.words.1);
        let run = if look.code {
            Inline::Code(text)
        } else {
            Inline::Text(text)
        };
        self.line.push(look.on(run));
    }

    /// Adds a run in the look of the group it is in.
    fn push(&mut self, run: Inline) {
        if self.body {
            self.gather();
            let run = self.scope().clone().on(run);
            self.line.push(run);
        }
    }

    /// `\index{key@Word!below|how}`, where `"` goes before a sign that says
    /// something there. One that sends the reader to another word has no
    /// page, and the end of a range is where its start is.
    fn index(&mut self, entry: &str) {
        let mut levels = vec![String::new()];
        let (mut how, mut letters) = (None::<String>, entry.chars());
        while let (None, Some(c)) = (&how, letters.next()) {
            let last = levels.len() - 1;
            match c {
                '"' => levels[last].extend(letters.next()),
                '@' => levels[last].clear(),
                '!' => levels.push(String::new()),
                '|' => how = Some(letters.by_ref().collect()),
                c => levels[last].push(c),
            }
        }
        if how.is_some_and(|h| h.starts_with(')') || h.starts_with("see")) {
            return;
        }
        let levels: Vec<String> = levels.iter().map(|l| self.words(l)).collect();
        if let Some(mark) = index_mark(&levels).filter(|_| self.body) {
            self.doc.index = true;
            self.push(mark);
        }
    }

    /// Puts what follows at the right of the line, with `gap` before it.
    fn at_right(&mut self, gap: &str) {
        self.push(Inline::Text(" ".into()));
        self.push(Inline::Call(gap.into()));
        self.push(Inline::Text(" ".into()));
    }

    fn block(&mut self, block: Block) {
        if self.body {
            self.end_paragraph();
            if let Some(count) = self.count.take() {
                let chapter = matches!(block, Block::Heading { level: ..=1, .. });
                match block {
                    Block::PageBreak => {
                        self.out.push(Block::NewPage(NextPage::Any, Some(count)));
                        return;
                    }
                    _ if chapter => self.out.push(Block::NewPage(NextPage::Any, Some(count))),
                    // LaTeX numbers the page it is on, which Typst cannot.
                    _ => self.running.sign = Some(self.look),
                }
            }
            self.out.push(block);
        }
    }

    /// Has the pages count from `from` again, and look like `look` where that
    /// is given.
    fn count_pages(&mut self, from: usize, look: Option<&'static str>) {
        self.end_paragraph();
        let new = look.filter(|l| *l != self.look);
        self.look = look.unwrap_or(self.look);
        if !self.body || self.before + self.out.len() == 0 {
            // The first pages do.
            self.running.sign = look.or(self.running.sign);
            return;
        }
        if !self.flow {
            return;
        }
        let look = new.map(|l| format!("\"{l}\""));
        // What was said just before still holds.
        let told = match self.out.last_mut() {
            Some(Block::NewPage(_, count @ Some(_))) => count.as_mut(),
            _ => self.count.as_mut(),
        };
        if let Some(told) = told {
            told.from = from;
            told.look = look.or(told.look.take());
            return;
        }
        let count = Some(Restart { from, look });
        match self.out.last_mut() {
            Some(last @ Block::PageBreak) => *last = Block::NewPage(NextPage::Any, count),
            Some(Block::NewPage(_, none)) => *none = count,
            _ => self.count = count,
        }
    }

    /// Empty space `high`, where it stands on the page itself. Less than a
    /// centimetre is most often there to nudge something, unless `sure`.
    fn space(&mut self, high: &str, sure: bool) {
        let high = high.trim();
        let share = high
            .strip_prefix("\\stretch")
            .map(|n| n.trim().trim_matches(['{', '}']).trim().parse());
        let space = match share {
            _ if high == "\\fill" => Space::Rest(1.0),
            Some(Ok(share)) if share > 0.0 => Space::Rest(share),
            _ => {
                let lines = high.strip_suffix("\\baselineskip").map(str::trim);
                let lines = lines.map(|n| if n.is_empty() { Ok(1.0) } else { n.parse() });
                let cm = match lines {
                    Some(Ok(lines)) => 0.5 * lines,
                    _ => centimetres(high).unwrap_or(0.0),
                };
                if cm < if sure { 0.2 } else { 0.95 } {
                    return;
                }
                Space::High(cm)
            }
        };
        if self.flow {
            self.block(Block::Space(space));
        }
    }

    fn end_paragraph(&mut self) {
        self.gather();
        let mut runs = std::mem::take(&mut self.line);
        settle_gaps(&mut runs);
        let blank = |r: &Inline| match r {
            Inline::Text(t) => t.trim().is_empty(),
            Inline::LineBreak => true,
            _ => false,
        };
        while runs.last().is_some_and(blank) {
            runs.pop();
        }
        let start = runs.iter().take_while(|r| blank(r)).count();
        runs.drain(..start);
        if runs.is_empty() {
            return;
        }
        let hang = self.hang.take().or(self.scope().hang);
        let hang = hang.filter(|cm| self.flow && (0.2..=10.0).contains(cm));
        let left = self.scope().left.filter(|cm| (0.3..=8.0).contains(cm));
        let block = match (runs.as_slice(), hang) {
            ([Inline::Picture(p)], _) => Block::Picture(p.clone()),
            (_, Some(cm)) => Block::Styled {
                style: self.doc.hanging_style(cm, left),
                body: runs,
            },
            _ => Block::Paragraph(runs),
        };
        let align = self.scope().align;
        self.out.push(match align {
            Align::Centre | Align::Right => Block::Aligned(align, vec![block]),
            _ => block,
        });
    }

    /// Reads `text` by itself, in the look of where it stands.
    fn blocks(&mut self, text: &str) -> Vec<Block> {
        if self.depth >= MAX_DEPTH {
            return Vec::new();
        }
        self.depth += 1;
        self.gather();
        let flow = self.flow;
        self.flow &= std::mem::take(&mut self.passes);
        let inner = self.input.within(text);
        let mut input = std::mem::replace(&mut self.input, inner);
        let out = std::mem::take(&mut self.out);
        self.before += out.len();
        let line = std::mem::take(&mut self.line);
        let scope = self.scope().clone();
        let scopes = std::mem::replace(&mut self.scopes, vec![scope]);
        self.run();
        self.scopes = scopes;
        self.line = line;
        input.count_from(&self.input);
        self.input = input;
        self.depth -= 1;
        self.flow = flow;
        self.before -= out.len();
        std::mem::replace(&mut self.out, out)
    }

    /// The runs in `text`, for places that hold no blocks.
    fn runs(&mut self, text: &str) -> Vec<Inline> {
        let line = Scope {
            fixed: true,
            ..Scope::default()
        };
        let scope = std::mem::replace(self.scope(), line);
        let blocks = self.blocks(text);
        *self.scope() = scope;
        flatten(blocks)
    }

    fn words(&mut self, text: &str) -> String {
        let runs = self.runs(text);
        plain(&runs)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Reads the next group in a look of its own.
    fn styled(&mut self, change: impl FnOnce(&mut Scope)) {
        let group = self.input.group();
        self.input.push("}");
        self.input.push(&group);
        let mut scope = self.scope().clone();
        change(&mut scope);
        self.scopes.push(scope);
    }

    /// Has the words from here to the end of the group be of another size.
    fn resize(&mut self, size: Option<u16>) {
        let scope = self.scope();
        if !scope.fixed {
            scope.size = size.filter(|s| *s != 100);
        }
    }

    fn marked(&mut self, mark: Mark) {
        self.styled(|s| add(&mut s.marks, mark));
    }

    /// The arguments of a macro put into what it stands for.
    fn unfold(&mut self, m: &Macro) -> String {
        let mut given = Vec::new();
        if m.default.is_some() {
            given.push(
                self.input
                    .option()
                    .or_else(|| m.default.clone())
                    .unwrap_or_default(),
            );
        }
        while given.len() < m.takes {
            given.push(self.input.group());
        }
        fill(&m.body, &given)
    }

    fn command(&mut self, name: &str) {
        if let Some(m) = self.macros.get(name).cloned() {
            let text = self.unfold(&m);
            self.input.push(&text);
            return;
        }
        if self.define(name) || self.define_box(name) || self.set_up(name) || self.reference(name) {
            return;
        }
        if let Some(symbol) = lookup(SYMBOLS, name) {
            // `\LaTeX{}`: the empty braces only end the name.
            if self.input.starts_with("{}") {
                self.input.up_to("{}");
            }
            self.text(symbol);
            return;
        }
        if let Some(accent) = lookup(ACCENTS, name) {
            let on = self.input.group();
            let on = self.words(&on);
            let mut letters = on.chars();
            let first = match letters.next() {
                Some('ı') => 'i',
                Some('ȷ') => 'j',
                Some(c) => c,
                None => return self.text(name),
            };
            let whole: String = format!("{first}{accent}").nfc().chain(letters).collect();
            return self.text(&whole);
        }
        match name {
            "begin" => {
                let name = self.input.group();
                self.environment(name.trim());
            }
            "end" => {
                self.input.group();
            }
            "(" => {
                let maths = self.input.up_to("\\)");
                self.maths(&maths);
            }
            "[" => {
                let maths = self.input.up_to("\\]");
                self.equation(&maths, false);
            }
            "\\" | "newline" | "tabularnewline" => {
                self.input.take('*');
                let apart = self.input.option();
                self.push(Inline::LineBreak);
                if let Some(high) = apart {
                    self.space(&high, false);
                }
            }
            // With a number under 4 it says where a line may end.
            "linebreak" => {
                if self.input.option().is_none_or(|sure| sure.trim() == "4") {
                    self.push(Inline::LineBreak);
                }
            }
            "par" | "endgraf" => self.end_paragraph(),
            "vfill" | "vfil" => self.space("\\fill", true),
            "leftskip" => {
                let left = centimetres(&self.input.dimension());
                self.scope().left = left;
            }
            // Quoin's own files have it between words.
            "tab" if self.flow => self.push(Inline::Tab),
            "hangindent" => self.hang = centimetres(&self.input.dimension()),
            // Any other number has the first lines hang.
            "hangafter" => {
                if self.input.dimension() != "1" {
                    self.hang = None;
                }
            }
            "hangpara" => {
                self.hang = centimetres(&self.input.group());
                self.input.group();
            }
            "vspace" => {
                let sure = self.input.take('*');
                let high = self.input.group();
                self.space(&high, sure);
            }
            "index" => {
                let entry = self.input.group();
                self.index(&entry);
            }
            "printindex" => {
                self.input.option();
                if self.doc.index {
                    self.block(Block::Index(2));
                }
            }
            "part" | "chapter" | "section" | "subsection" | "subsubsection" | "addsec"
            | "addchap" => self.heading(name),
            "paragraph" | "subparagraph" => {
                self.input.take('*');
                self.input.option();
                let title = self.input.group();
                self.end_paragraph();
                let title = self.runs(&title);
                self.push(Inline::Marked(Mark::Strong, title));
                self.text(" ");
            }
            "textbf" => self.marked(Mark::Strong),
            "emph" | "textit" | "textsl" => self.marked(Mark::Emphasis),
            "underline" | "uline" => self.marked(Mark::Underline),
            "sout" | "st" => self.marked(Mark::Strike),
            "hl" => self.marked(Mark::Highlight),
            "textsc" => self.marked(Mark::SmallCaps),
            "textsuperscript" => self.marked(Mark::Superscript),
            "textsubscript" => self.marked(Mark::Subscript),
            "texttt" | "path" => self.styled(|s| s.code = true),
            "sized" => {
                let share = self.input.group().trim().parse::<f64>();
                let size = share.ok().map(|s| (s * 100.0).round() as u16);
                let size = size.filter(|s| (20..=1000).contains(s) && *s != 100);
                self.styled(|s| s.size = size);
            }
            "fontsize" => {
                let size = self.input.group();
                self.input.group();
                let points = size.trim().trim_end_matches("pt").trim().parse::<f64>();
                let text = self.doc.text_size.unwrap_or(10.0);
                let share = points.ok().map(|p| (p / text * 20.0).round() as u16 * 5);
                self.resize(share.filter(|s| (20..=1000).contains(s)));
            }
            "normalsize" => self.resize(None),
            name if names::size(name).is_some() => self.resize(names::size(name)),
            "bfseries" | "bf" => add(&mut self.scope().marks, Mark::Strong),
            "itshape" | "slshape" | "it" | "em" | "sl" => {
                add(&mut self.scope().marks, Mark::Emphasis);
            }
            "scshape" | "sc" => add(&mut self.scope().marks, Mark::SmallCaps),
            "ttfamily" | "tt" => self.scope().code = true,
            "centering" => self.scope().align = Align::Centre,
            "raggedleft" => self.scope().align = Align::Right,
            "raggedright" => self.scope().align = Align::Auto,
            "framebox"
                if self.body
                    && let Some(high) = self.empty_frame() =>
            {
                self.push(Inline::Call(quoin_source::empty_box(high)));
            }
            "mbox" if self.body && self.input.starts_with(CROSSED) => {
                self.input.group();
                self.push(Inline::Text(BOXES[2].into()));
            }
            // Before the words of a paragraph that hangs it is their number.
            "makebox" if self.hang.is_some() && self.input.starts_with("[") => {
                self.input.option();
                let side = self.input.option();
                let words = self.input.group();
                if side.is_some_and(|s| s.trim() == "l") {
                    self.input.push("\\tab{}");
                }
                self.input.push(&format!("{{{words}}}"));
            }
            "textrm" | "textsf" | "textnormal" | "textup" | "textmd" | "mbox" | "hbox" | "text"
            | "makebox" | "framebox" | "fbox" | "parbox" | "vbox" | "resizebox" | "scalebox"
            | "rotatebox" | "raisebox" | "colorbox" | "fcolorbox" | "adjustbox"
            | "MakeUppercase" | "uppercase" | "ensuremath" | "centerline" | "leftline"
            | "subtitle" => {
                self.boxed(name);
            }
            "textcolor" => {
                let colour = self.colour();
                self.styled(|s| s.colour = colour);
            }
            "foreignlanguage" => {
                self.input.option();
                let name = self.input.group();
                let language = self.spoken(&name);
                self.styled(|s| s.language = language);
            }
            "color" => {
                let colour = self.colour();
                self.scope().colour = colour;
            }
            "cellcolor" => {
                self.behind = self.colour();
                while self.input.option().is_some() {}
            }
            "rowcolors" => {
                self.input.take('*');
                self.input.option();
                let first = self.input.group().trim().parse().unwrap_or(1);
                let odd = self.colour();
                self.stripes = Some((first, [odd, self.colour()]));
            }
            "verb" | "lstinline" | "mintinline" => self.verb(name),
            "url" | "nolinkurl" => {
                let url = clean_url(&self.input.group());
                self.link(url.clone(), vec![Inline::Text(url)]);
            }
            "href" => {
                self.input.option();
                let url = clean_url(&self.input.group());
                let words = self.input.group();
                let words = self.runs(&words);
                self.link(url, words);
            }
            "footnote" | "footnotetext" => {
                let number = self.input.option().and_then(|n| n.trim().parse().ok());
                let text = self.input.group();
                if self.body {
                    let scope = std::mem::take(self.scope());
                    let body = self.blocks(&text);
                    *self.scope() = scope;
                    self.note(name == "footnotetext", number, body);
                }
            }
            "footnotemark" => {
                let number = self.input.option().and_then(|n| n.trim().parse().ok());
                if self.body {
                    self.note_mark(number);
                }
            }
            "hfill" | "hfil" if self.body => self.at_right(TO_RIGHT),
            "dotfill" if self.body => self.at_right(DOTS),
            "hspace" => {
                self.input.take('*');
                if self.input.group().trim() == "\\fill" && self.body {
                    self.at_right(TO_RIGHT);
                }
            }
            "hrulefill" if self.body => self.push(Inline::Call(BLANK.into())),
            "enquote" | "textquote" => {
                self.input.take('*');
                let text = self.input.group();
                self.input.push(&format!("“{text}”"));
            }
            "includegraphics" | "includesvg" => self.picture(),
            "epsfbox" | "epsfig" | "plotone" => {
                let name = self.input.group();
                self.show_picture(&name, String::new(), None, &[]);
            }
            "caption" | "captionof" => {
                // Only in a figure, which reads its own.
                self.input.take('*');
                if name == "captionof" {
                    self.input.group();
                }
                self.input.option();
                let caption = self.input.group();
                let caption = self.runs(&caption);
                self.block(Block::Paragraph(vec![Inline::Marked(
                    Mark::Emphasis,
                    caption,
                )]));
            }
            "item" => {
                self.input.option();
                self.end_paragraph();
            }
            "maketitle" => {
                self.end_paragraph();
                self.made_title = true;
            }
            "tableofcontents" => self.block(Block::contents()),
            // The list alone, with nothing over it.
            "@starttoc" => match self.input.group().trim() {
                "toc" => self.block(Block::contents()),
                "lof" => self.list_captions("figure", None),
                "lot" => self.list_captions("table", None),
                _ => {}
            },
            "listoffigures" => {
                let title = self.title_of("listfigurename", "List of Figures");
                self.list_captions("figure", Some(title));
            }
            "listoftables" => {
                let title = self.title_of("listtablename", "List of Tables");
                self.list_captions("table", Some(title));
            }
            "listof" => {
                let kind = self.input.group().trim().to_string();
                let title = self.input.group();
                let title = self.words(&title);
                self.list_captions(&kind, Some(title));
            }
            name if name
                .strip_prefix("listof")
                .and_then(|kind| kind.strip_suffix('s'))
                .is_some_and(|kind| self.floats.contains_key(kind)) =>
            {
                let kind = name["listof".len()..name.len() - 1].to_string();
                let usual = format!("List of {}s", self.floats[&kind]);
                let title = self.title_of(&format!("list{kind}name"), &usual);
                self.list_captions(&kind, Some(title));
            }
            "appendix" => {
                let begun = |b: &Block| matches!(b, Block::Appendix);
                if self.body && !self.out.iter().any(begun) {
                    self.block(Block::Appendix);
                }
            }
            // A line across the page, and not a small mark in a sentence.
            "rule" => {
                self.input.option();
                let wide = self.input.group();
                self.input.group();
                let full = ["\\linewidth", "\\textwidth", "\\columnwidth", "\\hsize"];
                let share = full.iter().find_map(|w| wide.trim().strip_suffix(w));
                if share.is_some_and(|s| s.is_empty() || s.parse().is_ok_and(|n: f64| n > 0.5)) {
                    self.block(Block::Rule);
                }
            }
            "hrule" => {
                // `height 1pt`, which is TeX's own way to say how thick.
                self.input.skip_space();
                for word in ["height", "width", "depth"] {
                    if !self.input.starts_with(word) {
                        continue;
                    }
                    self.input.up_to(word);
                    self.input.skip_space();
                    let number = |c: char| c.is_ascii_digit() || c == '.';
                    while self.input.peek().is_some_and(number) {
                        self.input.next();
                    }
                    let unit = self.input.name(false);
                    let rest = unit.get(2..).unwrap_or_default();
                    self.input.push(rest);
                    self.input.skip_space();
                }
                self.block(Block::Rule);
            }
            // The first goes on to the next column where there are two.
            "newpage" | "columnbreak" if self.doc.page.columns > 1 => {
                self.input.option();
                self.block(Block::ColumnBreak);
            }
            "columnbreak" if self.in_columns => self.block(Block::ColumnBreak),
            "columnbreak" => {}
            "newpage" | "clearpage" | "cleardoublepage" | "pagebreak" | "eject" => {
                self.input.option();
                let right = name == "cleardoublepage" && self.doc.page.facing;
                self.block(match right {
                    true => Block::NewPage(NextPage::Odd, None),
                    false => Block::PageBreak,
                });
            }
            "setcounter" => {
                let counter = self.input.group();
                let to = self.input.group();
                // Chapters are 0 and sections 1.
                match (counter.trim(), to.trim().parse::<i32>()) {
                    ("secnumdepth", Ok(deepest)) => {
                        self.numbers_headings = deepest >= i32::from(!self.chapters);
                    }
                    ("tocdepth", Ok(deepest)) => self.contents = Some(deepest),
                    ("page", Ok(from)) if self.body => {
                        if let Ok(from) = usize::try_from(from) {
                            self.count_pages(from, None);
                        }
                    }
                    _ => {}
                }
            }
            "keywords" => {
                self.end_paragraph();
                self.push(Inline::Marked(
                    Mark::Strong,
                    vec![Inline::Text("Keywords:".into())],
                ));
                self.text(" ");
                self.styled(|_| {});
            }
            // The space after a macro's name is TeX's, so this puts one
            // back before a word.
            "xspace" => {
                while self.input.take(END) || self.input.take('}') && self.close_group() {}
                let next = self.input.peek().unwrap_or(' ');
                if next.is_alphanumeric() || "([$\\`{".contains(next) {
                    self.text(" ");
                }
            }
            "today" => {}
            "and" => self.text(", "),
            "SI" | "qty" | "SIrange" | "qtyrange" | "num" | "si" | "unit" | "ang" => {
                self.quantity(name);
            }
            "multicolumn" => {
                self.input.group();
                self.input.group();
            }
            // A place to link to, around a heading that has a label.
            "hypertarget" => {
                self.input.group();
                self.styled(|_| {});
            }
            "texorpdfstring" => {
                let text = self.input.group();
                self.input.group();
                self.input.push(&text);
            }
            "ifx" | "ifnum" | "ifdim" | "iffalse" | "ifdefined" | "ifpdf" | "ifcsname" => {
                self.skip_condition();
            }
            "ifodd" if self.input.starts_with("\\value{page}") => {
                let inside = self.input.up_to("\\fi");
                let inside = inside.trim_start_matches("\\value{page}");
                let (odd, even) = inside.split_once("\\else").unwrap_or((inside, ""));
                let ends = |t: &str| t.contains("\\clearpage") || t.contains("\\newpage");
                // An empty page where the next is on the wrong side.
                let next = match (ends(odd), ends(even)) {
                    (false, true) => NextPage::Odd,
                    (true, false) => NextPage::Even,
                    _ => return self.input.push(odd),
                };
                match self.out.last_mut() {
                    Some(last @ Block::PageBreak) => *last = Block::NewPage(next, None),
                    _ => self.block(Block::NewPage(next, None)),
                }
            }
            "iftrue" | "fi" => {}
            "else" => {
                // The branch before it was read.
                self.input.push("\\iffalse ");
            }
            name => self.other(name),
        }
    }

    /// A list of the figures of one kind, as LaTeX or Typst calls it.
    fn list_captions(&mut self, kind: &str, title: Option<String>) {
        let of = match (self.float_name(kind), kind) {
            (Some(name), _) => Captioned::Named(name),
            (_, "table") => Captioned::Tables,
            _ => Captioned::Pictures,
        };
        self.block(Block::Captions { of, title });
    }

    /// A footnote, or the text of one whose mark came before.
    fn note(&mut self, apart: bool, number: Option<u64>, body: Vec<Block>) {
        if apart {
            // One with no number goes with the first mark that waits.
            let waits = |(n, text): &(Option<u64>, _)| Option::is_none(text) && *n == number;
            let mut marks = self.note_marks.iter();
            let at = marks.clone().position(waits);
            let at = at.or_else(|| marks.position(|(_, text)| text.is_none()));
            match at {
                Some(at) => self.note_marks[at].1 = Some(body),
                None => self.push(Inline::Footnote {
                    name: String::new(),
                    body,
                }),
            }
            return;
        }
        self.push(Inline::Footnote {
            name: String::new(),
            body,
        });
    }

    /// The mark of a footnote whose text comes later. Until the end it is
    /// called by its place among them.
    fn note_mark(&mut self, number: Option<u64>) {
        let name = format!("{PENDING}{}", self.note_marks.len());
        self.note_marks.push((number, None));
        self.push(Inline::Footnote {
            name,
            body: Vec::new(),
        });
    }

    /// Puts the texts of footnotes where their marks are. Answers those of
    /// marks that are nowhere, as on an author, who is a name and no more.
    fn settle_notes(&mut self, doc: &mut Doc) -> Vec<Block> {
        let mut texts = std::mem::take(&mut self.note_marks);
        let mut settle = |runs: &mut Vec<Inline>| {
            all_runs(runs, &mut |runs| {
                runs.retain_mut(|run| {
                    let Inline::Footnote { name, body } = run else {
                        return true;
                    };
                    let Some(at) = name.strip_prefix(PENDING) else {
                        return true;
                    };
                    let text = at.parse::<usize>().ok().and_then(|at| texts.get_mut(at));
                    *body = text.and_then(|(_, text)| text.take()).unwrap_or_default();
                    name.clear();
                    !body.is_empty()
                });
            });
        };
        if let Some(title) = &mut doc.title {
            settle(title);
        }
        each_runs(&mut doc.blocks, &mut settle);
        texts
            .into_iter()
            .filter_map(|(_, text)| text)
            .flatten()
            .collect()
    }

    /// Definitions the document makes for itself.
    fn define(&mut self, name: &str) -> bool {
        match name {
            "newcommand"
            | "renewcommand"
            | "providecommand"
            | "DeclareRobustCommand"
            | "newcommandx"
            | "NewDocumentCommand"
            | "RenewDocumentCommand" => {
                self.input.take('*');
                let called = bare(&self.input.group());
                let m = if name.ends_with("DocumentCommand") {
                    // `O{x}` and `o` may be left out, `m` may not.
                    let takes = self.input.group();
                    let mut takes = takes.chars().filter(|c| c.is_ascii_alphabetic());
                    let first = takes.next();
                    Macro {
                        takes: takes.filter(|c| *c == 'm').count() + usize::from(first.is_some()),
                        default: matches!(first, Some('o' | 'O')).then(String::new),
                        body: self.input.group(),
                    }
                } else {
                    self.macro_body()
                };
                // What `\providecommand` offers is for when there is none, and
                // a marker for words is one however it is drawn, as are the
                // larger words of Quoin's own files.
                let known = called == "hl" && m.body.contains("markoverwith")
                    || called == "sized" && m.body.contains("f@size")
                    || name == "providecommand"
                        && (self.macros.contains_key(&called)
                            || lookup(SYMBOLS, &called).is_some());
                if called == "labelitemi" {
                    self.doc.bullet = bullet(&m.body);
                } else if let Some(level) = heading_level(&called) {
                    self.count_headings(level, &m.body);
                } else if !known && !called.is_empty() {
                    self.macros.insert(called, m);
                }
            }
            "def" | "gdef" | "edef" | "xdef" => {
                self.input.skip_space();
                if !self.input.take('\\') {
                    return true;
                }
                let called = self.input.name(self.at_is_letter);
                let mut pattern = String::new();
                while let Some(c) = self.input.peek().filter(|c| *c != '{') {
                    pattern.push(c);
                    self.input.next();
                }
                let takes = pattern.matches('#').count();
                let body = self.input.group();
                // Text TeX would look for between the arguments is beyond
                // this, so such a macro is left unknown.
                if pattern
                    .chars()
                    .all(|c| c == '#' || c.is_ascii_digit() || c.is_whitespace())
                {
                    self.macros.insert(
                        called,
                        Macro {
                            takes,
                            default: None,
                            body,
                        },
                    );
                }
            }
            "let" | "futurelet" => {
                self.input.skip_space();
                self.input.take('\\');
                let called = self.input.name(self.at_is_letter);
                self.input.take('=');
                let body = self.input.group();
                if bare(&body) != called {
                    self.macros.insert(
                        called,
                        Macro {
                            takes: 0,
                            default: None,
                            body,
                        },
                    );
                }
            }
            "newenvironment" | "renewenvironment" => {
                self.input.take('*');
                let called = self.input.group();
                let start = self.macro_body();
                let end = self.input.group();
                self.environments.insert(called.trim().into(), (start, end));
            }
            "newtheorem" => {
                self.input.take('*');
                let kind = self.input.group();
                let counter = self.input.option();
                let name = self.input.group();
                self.input.option();
                self.theorems
                    .insert(kind.trim().into(), Theorem { name, counter });
            }
            "declaretheorem" => {
                let how = self.input.option().unwrap_or_default();
                let kind = self.input.group();
                let how = settings(&how);
                let get = |k: &str| how.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
                let mut name = get("name").unwrap_or_else(|| kind.clone());
                if let Some(first) = name.get(..1) {
                    name = first.to_uppercase() + &name[1..];
                }
                let counter = get("sibling").or_else(|| get("numberlike"));
                self.theorems.insert(kind, Theorem { name, counter });
            }
            // Of the caption, newfloat and float packages.
            "DeclareCaptionType" | "DeclareFloatingEnvironment" => {
                let options = settings(&self.input.option().unwrap_or_default());
                let kind = self.input.group().trim().to_string();
                let name = self.input.option();
                self.input.option();
                let said = options.iter().find(|(k, _)| k == "name");
                let name = name.or_else(|| said.map(|(_, v)| v.clone()));
                self.make_float(kind, name);
            }
            "newfloat" => {
                let kind = self.input.group().trim().to_string();
                self.input.group();
                self.input.group();
                self.input.option();
                self.make_float(kind, None);
            }
            "floatname" => {
                let kind = self.input.group().trim().to_string();
                let name = self.input.group();
                self.make_float(kind, Some(name));
            }
            "DeclareMathOperator" => {
                self.input.take('*');
                let called = bare(&self.input.group());
                let name = self.input.group();
                self.macros.insert(
                    called,
                    Macro {
                        takes: 0,
                        default: None,
                        body: format!("\\operatorname{{{name}}}"),
                    },
                );
            }
            "definecolor" | "providecolor" => {
                let called = self.input.group();
                let model = self.input.group();
                let value = self.input.group();
                if let Some(c) = colour(&model, &value) {
                    self.colours.insert(called, c);
                }
            }
            "newif" => {
                self.input.skip_space();
                self.input.take('\\');
                let called = self.input.name(self.at_is_letter);
                let mut set = |name: &str, body: &str| {
                    self.macros.insert(
                        name.into(),
                        Macro {
                            takes: 0,
                            default: None,
                            body: body.into(),
                        },
                    );
                };
                // False until the document says otherwise.
                set(&called, "\\iffalse ");
                let kind = called.trim_start_matches("if").to_string();
                set(&format!("{kind}true"), &format!("\\let\\{called}\\iftrue "));
                set(
                    &format!("{kind}false"),
                    &format!("\\let\\{called}\\iffalse "),
                );
            }
            "makeatletter" => self.at_is_letter = true,
            "makeatother" => self.at_is_letter = false,
            _ => return false,
        }
        true
    }

    /// A kind of float called `name`, or like the kind itself.
    fn make_float(&mut self, kind: String, name: Option<String>) {
        // Words count in the document itself, and this is mostly before it.
        let body = std::mem::replace(&mut self.body, true);
        let name = name.map(|n| self.words(&n)).filter(|n| !n.is_empty());
        self.body = body;
        let capital = || kind[..1].to_uppercase() + &kind[1..];
        if kind.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let name = name.unwrap_or_else(capital);
            self.floats.insert(kind, name);
        }
    }

    /// What the captions of a kind of float call it, when that is not what
    /// Typst calls a figure or a table.
    fn float_name(&mut self, kind: &str) -> Option<String> {
        if let Some(name) = self.floats.get(kind) {
            return Some(name.clone());
        }
        let kind = ["table", "figure"].into_iter().find(|k| kind.contains(k))?;
        let language = self.doc.language.as_ref();
        if !language.is_none_or(|l| l.starts_with("en")) {
            return None;
        }
        own_name(&self.title_of(&format!("{kind}name"), kind))
    }

    /// The words the document gives a list it has LaTeX make.
    fn title_of(&mut self, command: &str, usual: &str) -> String {
        let said = self.macros.get(command).map(|m| m.body.clone());
        let said = said.map(|s| self.words(&s)).filter(|s| !s.is_empty());
        said.unwrap_or_else(|| usual.to_string())
    }

    fn macro_body(&mut self) -> Macro {
        let takes = self
            .input
            .option()
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or(0);
        let default = self.input.option();
        Macro {
            takes: std::cmp::min(takes, 9),
            default,
            body: self.input.group(),
        }
    }

    /// What the preamble says about the whole document.
    fn set_up(&mut self, name: &str) -> bool {
        match name {
            "documentclass" | "LoadClass" => {
                let options = self.input.option().unwrap_or_default();
                let class = self.input.group();
                self.input.option();
                self.chapters |= ["book", "rep", "thesis", "memoir"]
                    .iter()
                    .any(|c| class.contains(c));
                self.doc.chapters = self.chapters;
                // Those of a book start on the right unless they are told not to.
                self.doc.right_hand = ["book", "memoir"].iter().any(|c| class.contains(c));
                if class.starts_with("scr") || class.contains("memoir") {
                    self.doc.text_size = Some(11.0);
                }
                for (key, value) in settings(&options) {
                    self.class_option(&key, &value);
                }
            }
            "usepackage" => {
                let options = self.input.option().unwrap_or_default();
                let package = self.input.group();
                self.input.option();
                let options = settings(&options);
                match package.trim() {
                    "geometry" => self.margins(&options),
                    "indentfirst" => self.doc.all_indented = true,
                    // The last language is the one it starts in.
                    "babel" => {
                        for (key, _) in &options {
                            self.language(key);
                        }
                        for (_, value) in options.iter().filter(|(key, _)| key == "main") {
                            self.language(value);
                        }
                    }
                    "biblatex" => {
                        let said = ["style", "bibstyle", "citestyle"]
                            .iter()
                            .find_map(|name| options.iter().find(|(key, _)| key == name));
                        if let Some((_, style)) = said {
                            self.works.style = Some(style.trim().into());
                        }
                    }
                    "draftwatermark" => {
                        self.running.mark = "DRAFT".into();
                        self.running.watermark(options);
                    }
                    "hyphenat" if options.iter().any(|(key, _)| key == "none") => {
                        self.doc.hyphens = Some(false);
                    }
                    "biblatex-chicago" => self.works.style = Some("chicago".into()),
                    _ => {}
                }
            }
            "AddToHook" => {
                let (place, what) = (self.input.group(), self.input.group());
                if place == "cmd/section/before" && what.contains("\\cleardoublepage") {
                    self.doc.right_hand = true;
                }
                if place == "shipout/background" {
                    let first = what.contains("\\ifletterhead");
                    self.running.drawn_behind(&what, first);
                }
            }
            // Of the `eso-pic` package.
            "AddToShipoutPictureBG" | "AddToShipoutPicture" => {
                let first = self.input.take('*');
                let what = self.input.group();
                self.running.drawn_behind(&what, first);
            }
            "geometry" => {
                let options = settings(&self.input.group());
                self.margins(&options);
            }
            "babelprovide" => {
                let options = settings(&self.input.option().unwrap_or_default());
                let name = self.input.group();
                if options.iter().any(|(key, _)| key == "main") {
                    self.language(&name);
                }
            }
            "setdefaultlanguage" | "setmainlanguage" => {
                let variant = self.input.option().unwrap_or_default();
                let language = self.input.group();
                self.language(&language);
                for (_, value) in settings(&variant) {
                    self.language(&value);
                }
            }
            "graphicspath" => {
                let folders = self.input.group();
                for part in folders.split(['{', '}']) {
                    let part = part.trim();
                    if !part.is_empty() {
                        self.picture_folders.push(part.trim_end_matches('/').into());
                    }
                }
            }
            "title" => {
                self.input.option();
                let title = self.input.group();
                let runs = self.front(&title);
                self.doc.title = Some(runs).filter(|r| !r.is_empty());
                // Some journals' classes show it without being asked.
                self.made_title |= self.body;
            }
            "author" => {
                self.input.option();
                let authors = self.input.group();
                for one in authors.split("\\and").flat_map(|a| a.split("\\AND")) {
                    // Under the name come the place and the address.
                    let name = split(one.trim(), true).swap_remove(0);
                    let runs = self.front(&name);
                    let name = plain(&runs);
                    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
                    let name = name.trim_matches([',', ' ', '*']);
                    if !name.is_empty() {
                        self.doc.authors.push(name.into());
                    }
                }
            }
            "date" => {
                let date = self.input.group();
                let runs = self.front(&date);
                self.doc.date = Some(plain(&runs)).filter(|d| !d.trim().is_empty());
            }
            // On a page further on it is about that page alone.
            "thispagestyle" => {
                let empty = self.input.group().trim() == "empty";
                self.running.bare_first |= empty && self.before + self.out.len() < 6;
            }
            // One further down is for a part of the document.
            "setlength" if !self.body => {
                let what = self.input.group();
                let length = self.input.group();
                if what.trim() == "\\parindent" {
                    let points = self.doc.text_size.unwrap_or(10.0);
                    let ems = |cm: f64| cm / (points / 72.27 * 2.54);
                    let em = length.trim().strip_suffix("em");
                    self.doc.indent = match em {
                        Some(n) => n.trim().parse().ok(),
                        None => centimetres(&length).map(ems),
                    }
                    .filter(|n| *n > 0.0);
                }
            }
            // How far apart the lines are, in the whole document.
            "doublespacing" if !self.body => self.doc.apart = Apart::Double,
            "onehalfspacing" if !self.body => self.doc.apart = Apart::OneAndAHalf,
            "linespread" | "setstretch" if !self.body => {
                // What is called double is 1.6 or 1.7 of LaTeX's own lines.
                let times: Option<f64> = self.input.group().trim().parse().ok();
                self.doc.apart = Apart::nearest(times.unwrap_or(1.0) * 1.1);
            }
            "twocolumn" => {
                self.doc.page.columns = 2;
                self.doc.page.title_across = true;
                // What goes across both, such as the title and the abstract.
                if let Some(across) = self.input.option() {
                    self.input.push(&format!("{across}\\par "));
                }
            }
            // A line under the main headings (#507).
            "sectionfont" | "chapterfont" if !self.body => {
                self.doc.ruled |= self.input.group().contains("\\sectionrule");
            }
            "titleformat" if !self.body => {
                let short = self.input.take('*');
                let what = self.input.group();
                self.input.option();
                let mut look = String::new();
                for _ in 0..if short { 1 } else { 4 } {
                    look.push_str(&self.input.group());
                }
                look.push_str(&self.input.option().unwrap_or_default());
                let main = matches!(what.trim(), "\\section" | "\\chapter");
                let line = ["\\titlerule", "\\hrule", "\\rule{\\"];
                self.doc.ruled |= main && line.iter().any(|l| look.contains(l));
            }
            // The colour of the headings, where all of them have one.
            "allsectionsfont" if !self.body => {
                let look = self.input.group();
                let named = look
                    .split_once("\\color{")
                    .and_then(|(_, c)| c.split_once('}'));
                if let Some(c) = named.and_then(|(name, _)| self.colours.get(name)) {
                    self.doc.heading_colour = Some(c.clone());
                }
            }
            "pagecolor" => {
                let colour = self.colour();
                self.doc.page.fill = colour.filter(|c| !c.eq_ignore_ascii_case("ffffff"));
            }
            // As many as this is never.
            "hyphenpenalty" => {
                self.input.take('=');
                let mut much = String::new();
                while let Some(c) = self.input.peek().filter(char::is_ascii_digit) {
                    self.input.next();
                    much.push(c);
                }
                if !self.body && much.parse::<u32>().is_ok_and(|n| n >= 10_000) {
                    self.doc.hyphens = Some(false);
                }
            }
            "linenumbers" => {
                self.input.take('*');
                self.input.option();
                self.doc.page.lines = true;
            }
            "SetWatermarkText" => self.running.mark = self.input.group(),
            "DraftwatermarkOptions" => {
                let options = settings(&self.input.group());
                self.running.watermark(options);
            }
            "pagestyle" => match self.input.group().trim() {
                "empty" => self.running.bare = true,
                "plain" | "headings" | "myheadings" => self.running.bare = false,
                _ => self.running.on = true,
            },
            "pagenumbering" => {
                let sign = match self.input.group().trim() {
                    "gobble" => {
                        self.running.bare = true;
                        return true;
                    }
                    "roman" => "i",
                    "Roman" => "I",
                    "alph" => "a",
                    "Alph" => "A",
                    _ => "1",
                };
                // Those before it have none.
                let blocks = self.before + self.out.len();
                self.running.bare_first |= self.running.bare && (1..6).contains(&blocks);
                self.running.bare = false;
                self.count_pages(1, Some(sign));
            }
            "frontmatter" | "mainmatter" | "backmatter" => {
                self.outside = name != "mainmatter";
                if self.before + self.out.len() > 0 {
                    let next = if self.doc.right_hand {
                        NextPage::Odd
                    } else {
                        NextPage::Any
                    };
                    self.block(Block::NewPage(next, None));
                }
                match name {
                    "frontmatter" => self.count_pages(1, Some("i")),
                    "mainmatter" => self.count_pages(1, Some("1")),
                    _ => {}
                }
            }
            "fancyhead" | "fancyfoot" | "fancyhf" => {
                let places = self.input.option().unwrap_or_default();
                let tex = self.input.group();
                let top = match name {
                    "fancyhead" => Some(true),
                    "fancyfoot" => Some(false),
                    _ => None,
                };
                self.running.fancy(top, &places, &tex);
            }
            "lhead" | "chead" | "rhead" | "lfoot" | "cfoot" | "rfoot" | "ihead" | "ohead"
            | "ifoot" | "ofoot" => {
                self.input.option();
                let tex = self.input.group();
                let side = match &name[..1] {
                    "l" | "i" => Side::Left,
                    "c" => Side::Center,
                    _ => Side::Right,
                };
                self.running.on |= matches!(&name[..1], "i" | "o");
                self.running.set(name.ends_with("head"), side, &tex);
            }
            "thanks" => {
                let text = self.input.group();
                let runs = self.runs(&text);
                self.thanks.push(runs);
            }
            "affil" | "affiliation" | "email" | "institute" | "address" | "orcid" => {
                self.input.option();
                self.input.group();
            }
            "bibliographystyle" => {
                let style = self.input.group();
                self.works.style = Some(style.trim().into());
            }
            "addbibresource" => {
                self.input.option();
                let file = self.input.group();
                self.add_works(&file);
            }
            "bibliography" => {
                let files = self.input.group();
                for file in files.split(',') {
                    self.add_works(file);
                }
                self.print_works(None, true);
            }
            "printbibliography" => {
                let options = settings(&self.input.option().unwrap_or_default());
                let get = |key: &str| options.iter().find(|(k, _)| k == key);
                let title = get("title").map(|(_, title)| title.clone());
                let bare = get("heading").is_some_and(|(_, how)| how.trim() == "none");
                self.print_works(title, !bare);
            }
            "nocite" => {
                let keys = self.input.group();
                self.works.all |= keys.trim() == "*";
            }
            _ => return false,
        }
        true
    }

    /// Text of the title page, which may stand before the document begins.
    fn front(&mut self, text: &str) -> Vec<Inline> {
        let body = std::mem::replace(&mut self.body, true);
        let runs = self.runs(text);
        self.body = body;
        runs
    }

    fn class_option(&mut self, key: &str, value: &str) {
        // A margin or the height of a header is in points too.
        let size = match key {
            "fontsize" => value.strip_suffix("pt"),
            key => key.strip_suffix("pt"),
        };
        if let Some(size) = size.and_then(|s| s.parse::<f64>().ok())
            && (6.0..=40.0).contains(&size)
        {
            self.doc.text_size = Some(size);
        }
        let paper = |name: &str| match name {
            "a4paper" | "a4" => Some("a4"),
            "letterpaper" | "letter" => Some("us-letter"),
            "a5paper" | "a5" => Some("a5"),
            "b5paper" | "b5" => Some("iso-b5"),
            "legalpaper" | "legal" => Some("us-legal"),
            "a3paper" | "a3" => Some("a3"),
            _ => None,
        };
        if let Some(name) = paper(key).or_else(|| paper(value)) {
            self.doc.page.size = PageSize::Named(name, false);
        }
        if key == "landscape"
            && let PageSize::Named(_, flipped) = &mut self.doc.page.size
        {
            *flipped = true;
        }
        self.language(key);
        match (key, value) {
            ("twoside", v) => self.doc.page.facing = v != "false",
            ("openright", _) => self.doc.right_hand = true,
            ("openany", _) => self.doc.right_hand = false,
            _ => {}
        }
        if key == "twocolumn" {
            self.doc.page.columns = 2;
            self.doc.page.title_across = true;
        }
    }

    fn language(&mut self, name: &str) {
        if let Some(tag) = lookup(LANGUAGES, name.trim()) {
            self.doc.language = Some(tag.into());
        }
    }

    /// The language that Babel calls `name`, where it is not the document's.
    fn spoken(&self, name: &str) -> Option<Language> {
        let short = |tag: &str| tag.split('-').next().unwrap_or(tag).to_owned();
        let code = short(lookup(LANGUAGES, name.trim())?);
        let own = self.doc.language.as_deref().map_or("en".into(), short);
        Language::new(&code).filter(|_| code != own)
    }

    fn margins(&mut self, options: &[(String, String)]) {
        let mut sides = self.doc.page.margins.unwrap_or([2.5; 4]);
        let mut any = false;
        for (key, value) in options {
            self.class_option(key, value);
            let Some(length) = centimetres(value).filter(|l| (0.0..20.0).contains(l)) else {
                continue;
            };
            let [top, right, bottom, left] = &mut sides;
            match key.as_str() {
                "margin" => (*top, *right, *bottom, *left) = (length, length, length, length),
                "top" | "tmargin" => *top = length,
                "right" | "rmargin" | "outer" | "outermargin" => *right = length,
                "bottom" | "bmargin" => *bottom = length,
                "left" | "lmargin" | "inner" | "innermargin" => *left = length,
                "hmargin" => (*left, *right) = (length, length),
                "vmargin" => (*top, *bottom) = (length, length),
                _ => continue,
            }
            any = true;
        }
        let long = |name: &str| {
            let of = |(key, value): &(String, String)| (key == name).then(|| centimetres(value));
            options.iter().find_map(of).flatten()
        };
        if let (Some(w), Some(h)) = (long("paperwidth"), long("paperheight"))
            && w > 5.0
            && h > 5.0
        {
            self.doc.page.size = crate::docx::paper(w, h);
        }
        if any {
            self.doc.page.margins = Some(sides);
        }
    }

    fn heading(&mut self, name: &str) {
        let starred = self.input.take('*') || name.starts_with("add");
        self.input.option();
        let title = self.input.group();
        if !self.body {
            return;
        }
        let body = self.runs(&title);
        if let Some(of) = &self.doc.title {
            self.centred_title |=
                title.trim_start().starts_with("\\centering") && plain(of) == plain(&body);
        }
        let level = match name {
            "part" => 0,
            "chapter" | "addchap" => 1,
            "section" | "addsec" => 2,
            "subsection" => 3,
            _ => 4,
        };
        let starred = starred || self.outside && level <= 1;
        let label = self.target(Target::Heading {
            numbered: !starred,
            title: plain(&body),
        });
        self.block(Block::Heading {
            level,
            body,
            label: Some(label),
            unnumbered: starred,
        });
    }

    /// Something a `\label` can now be put on, by its label until the end.
    fn target(&mut self, target: Target) -> String {
        self.targets.push(target);
        self.anchor = Some(self.targets.len() - 1);
        format!("{PENDING}{}", self.targets.len() - 1)
    }

    /// Counts one more of a kind.
    fn count(&mut self, kind: &str) -> u64 {
        if let Some((_, n)) = self.lists.iter_mut().find(|(k, _)| k == kind) {
            *n += 1;
            return *n;
        }
        self.lists.push((kind.into(), 1));
        1
    }

    fn reference(&mut self, name: &str) -> bool {
        let how = match name {
            "label" => {
                let label = self.input.group();
                if let Some(at) = self.anchor.filter(|_| self.body) {
                    self.labels.entry(label.trim().into()).or_insert(at);
                }
                return true;
            }
            "ref" | "ref*" | "subref" | "eqref" => Reference::Number,
            "autoref" | "cref" | "Cref" | "vref" | "fullref" | "nameref" => Reference::Full,
            "pageref" => Reference::Page,
            "hyperref" | "hyperlink" => {
                let label = match name {
                    "hyperref" => self.input.option(),
                    _ => Some(self.input.group()),
                };
                let words = self.input.group();
                let body = self.runs(&words);
                match label {
                    Some(label) => self.push(Inline::Jump {
                        label,
                        body,
                        page: false,
                    }),
                    None => body.into_iter().for_each(|r| self.push(r)),
                }
                return true;
            }
            "cites" | "parencites" | "autocites" | "textcites" | "supercites" | "footcites" => {
                self.cite_several(name.trim_end_matches('s'));
                return true;
            }
            "cite" | "citep" | "citet" | "citealp" | "citealt" | "citeauthor" | "citeyear"
            | "citeyearpar" | "parencite" | "textcite" | "autocite" | "footcite" | "supercite"
            | "fullcite" | "Citet" | "Citep" | "Textcite" | "Parencite" | "Autocite"
            | "Citeauthor" => {
                self.cite(name);
                return true;
            }
            _ => return false,
        };
        self.input.take('*');
        let labels = self.input.group();
        let all: Vec<&str> = labels.split(',').map(str::trim).collect();
        for (i, label) in all.iter().enumerate() {
            if i > 0 {
                self.text(if i + 1 == all.len() { " and " } else { ", " });
            }
            if name == "eqref" {
                self.text("(");
            }
            self.push(Inline::Reference((*label).into(), how));
            if name == "eqref" {
                self.text(")");
            }
        }
        true
    }

    /// Inline maths, or an equation on its own line between `$$`.
    fn dollar(&mut self) {
        let double = self.input.take('$');
        let mut out = String::new();
        let mut depth = 0;
        while let Some(c) = self.input.next() {
            match c {
                '\\' => {
                    out.push(c);
                    out.extend(self.input.next());
                    continue;
                }
                '{' => depth += 1,
                '}' => depth -= 1,
                '$' if depth <= 0 => {
                    if double {
                        self.input.take('$');
                    }
                    break;
                }
                _ => {}
            }
            out.push(c);
        }
        if double {
            self.equation(&out, false);
        } else {
            self.maths(&out);
        }
    }

    fn maths(&mut self, tex: &str) {
        if !self.body {
            return;
        }
        // A box to tick has words after it, and one that ends a proof none.
        let more = (self.input.peek()).is_some_and(|c| c != '\n' && c != END);
        let sign = match tex.trim() {
            "\\square" | "\\Box" if more => Some(BOXES[0]),
            "\\boxtimes" if more => Some(BOXES[2]),
            _ => None,
        };
        if let Some(sign) = sign {
            self.push(Inline::Text(sign.into()));
            return;
        }
        let typst = self.convert(tex);
        if !typst.is_empty() {
            self.push(Inline::Math(typst));
        }
    }

    /// TeX maths as Typst, once the document's own macros are unfolded.
    fn convert(&mut self, tex: &str) -> String {
        let inner = self.input.within(tex);
        let mut outer = std::mem::replace(&mut self.input, inner);
        let mut out = String::new();
        while let Some(c) = self.input.next() {
            if c != '\\' {
                if c != END {
                    out.push(c);
                }
                continue;
            }
            let name = self.input.name(false);
            if let Some(m) = self.macros.get(&name).cloned() {
                let text = self.unfold(&m);
                // Braces, as an argument stays one thing: `x^\foo`.
                self.input.push(&format!("{{{text}}}"));
                continue;
            }
            match name.as_str() {
                "ensuremath" | "xspace" => {}
                "label" => {
                    let label = self.input.group();
                    if let Some(at) = self.anchor {
                        self.labels.entry(label.trim().into()).or_insert(at);
                    }
                }
                "SI" | "qty" | "num" | "si" | "unit" | "SIrange" | "qtyrange" | "ang" => {
                    let text = self.measure(&name);
                    out.push_str(&format!("\\text{{{text}}}"));
                }
                name => {
                    out.push('\\');
                    out.push_str(name);
                    if name.chars().all(|c| c.is_ascii_alphabetic()) {
                        out.push(' ');
                    }
                }
            }
        }
        outer.count_from(&self.input);
        self.input = outer;
        let done = tex_math::convert(&out);
        for command in done.unknown {
            self.notes.add(Kind::MathsUnknown, command);
        }
        done.typst
    }

    fn equation(&mut self, tex: &str, numbered: bool) {
        if !self.body {
            return;
        }
        // One without a number can still have a label, though nothing
        // could show for it.
        let label = self.target(Target::Equation { numbered });
        let typst = self.convert(tex);
        if !typst.is_empty() {
            self.block(Block::Math {
                typst,
                label: Some(label),
            });
        }
    }

    fn link(&mut self, url: String, body: Vec<Inline>) {
        self.push(if url.contains(':') || url.contains('.') {
            Inline::Link { url, body }
        } else {
            Inline::Text(plain(&body))
        });
    }

    /// Reads a frame as wide as the line with only a height in it, which is
    /// to draw or write in (issue #483). It has 3.4 points inside its line.
    fn empty_frame(&mut self) -> Option<f64> {
        let wide = self.input.option()?;
        let inside = self.input.group();
        let high = |inside: &str| {
            let full = ["\\linewidth", "\\textwidth", "\\columnwidth"];
            // In an item there is a space after the name of a command.
            let inside: String = inside.split_whitespace().collect();
            let rule = inside.strip_prefix("\\rule{0pt}{")?;
            let high = centimetres(rule.strip_suffix('}')?)? + 6.8 / 72.0 * 2.54;
            let is = full.contains(&wide.trim()) && quoin_source::BOX_HIGH.contains(&high);
            is.then_some(high)
        };
        let high = high(&inside);
        if high.is_none() {
            self.input.push(&format!("[{wide}]{{{inside}}}"));
        }
        high
    }

    /// Boxes, whose sizes and frames do not come across but whose words do.
    fn boxed(&mut self, name: &str) {
        self.input.take('*');
        while self.input.option().is_some() {}
        let first = match name {
            "parbox" | "scalebox" | "rotatebox" | "raisebox" | "colorbox" | "adjustbox" => 1,
            "resizebox" | "fcolorbox" => 2,
            _ => 0,
        };
        for _ in 0..first {
            self.input.group();
            while self.input.option().is_some() {}
        }
        match name {
            "ensuremath" => {
                let maths = self.input.group();
                self.maths(&maths);
            }
            "MakeUppercase" | "uppercase" => {
                let text = self.input.group();
                let text = self.words(&text).to_uppercase();
                self.text(&text);
            }
            _ => self.styled(|_| {}),
        }
    }

    fn colour(&mut self) -> Option<String> {
        let model = self.input.option();
        let name = self.input.group();
        if let Some(model) = model {
            return colour(&model, &name);
        }
        // Plain words need no colour.
        (name.trim() != "black").then(|| self.mixed(&name))?
    }

    fn verb(&mut self, name: &str) {
        self.input.take('*');
        self.input.option();
        if name == "mintinline" {
            self.input.group();
        }
        let text = match self.input.next() {
            Some('{') => {
                let mut out = String::new();
                let mut depth = 0;
                while let Some(c) = self.input.next() {
                    match c {
                        '{' => depth += 1,
                        '}' if depth == 0 => break,
                        '}' => depth -= 1,
                        _ => {}
                    }
                    out.push(c);
                }
                out
            }
            Some(mark) => self.input.up_to(mark.encode_utf8(&mut [0; 4])),
            None => return,
        };
        self.push(Inline::Code(text));
    }

    /// A quantity as siunitx writes one.
    fn quantity(&mut self, name: &str) {
        let text = self.measure(name);
        self.text(&text);
    }

    fn measure(&mut self, name: &str) -> String {
        self.input.option();
        let number = |n: String| {
            n.replace("+-", " ± ")
                .replace("\\pm", " ± ")
                .replace('-', "−")
                .replace("\\percent", "%")
                .replace(['{', '}'], "")
                .trim()
                .to_string()
        };
        let range = name.ends_with("range");
        let mut out = String::new();
        if !matches!(name, "si" | "unit") {
            out = number(self.input.group());
            if let Some((before, power)) = out.clone().split_once('e')
                && power.chars().all(|c| c.is_ascii_digit() || c == '−')
                && !power.is_empty()
            {
                let raised: String = power.chars().map(superscript).collect();
                out = format!("{before} × 10{raised}");
            }
        }
        if range {
            let to = number(self.input.group());
            out = format!("{out} to {to}");
        }
        match name {
            "num" => {}
            "ang" => out.push('°'),
            _ => {
                self.input.option();
                let unit = units(&self.input.group());
                if !out.is_empty() && !unit.starts_with(['%', '°', '′', '″']) || unit == "°C"
                {
                    out.push('\u{a0}');
                }
                out.push_str(&unit);
            }
        }
        out.trim_start_matches('\u{a0}').to_string()
    }

    /// What stands between a condition and its `\else` or `\fi`.
    fn skip_condition(&mut self) {
        let mut depth = 0;
        while let Some(c) = self.input.next() {
            if c != '\\' {
                continue;
            }
            let name = self.input.name(self.at_is_letter);
            match name.as_str() {
                "fi" if depth == 0 => return,
                "fi" => depth -= 1,
                "else" if depth == 0 => return,
                "iff" | "ifthenelse" => {}
                n if n.starts_with("if") => depth += 1,
                _ => {}
            }
        }
    }

    fn other(&mut self, name: &str) {
        if let Some(takes) = ignored(name) {
            self.input.take('*');
            for _ in 0..takes {
                self.input.option();
                self.input.group();
            }
            if takes > 0 {
                self.input.option();
            }
            return;
        }
        // Its groups are read as text, since that is what most hold.
        if self.body && !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic()) {
            self.notes.add(Kind::CommandsUnknown, format!("\\{name}"));
            // `\foo` in the middle of a sentence keeps its place.
            if !matches!(self.input.peek(), Some('{' | '[')) {
                return;
            }
            self.input.option();
        } else if !self.body {
            self.input.option();
            while self.input.peek() == Some('{') {
                self.input.group();
                self.input.option();
            }
        }
    }

    fn environment(&mut self, name: &str) {
        if name == "document" {
            self.body = true;
            self.at_is_letter = false;
            self.words.0.clear();
            self.line.clear();
            self.scopes = vec![Scope::default()];
            // Anything after the end is a note to the author.
            let text = self.input.environment(name);
            self.input.clear();
            self.input = self.input.within(&text);
            return;
        }
        // The first is what Quoin writes, and the second LaTeX's own.
        if matches!(name, "onepage" | "samepage") {
            let inside = self.input.environment(name);
            self.end_paragraph();
            self.passes = true;
            let blocks = self.blocks(&inside);
            if self.body {
                self.out.push(Block::Boxed(TOGETHER.into(), blocks));
            }
            return;
        }
        if matches!(name, "multicols" | "multicols*") && self.body && self.doc.page.columns < 2 {
            let count = self.input.group();
            let above = self.input.option();
            let inside = self.input.environment(name);
            self.end_paragraph();
            let around = std::mem::replace(&mut self.in_columns, true);
            // What goes across all of them stands above.
            let above = self.blocks(&above.unwrap_or_default());
            self.passes = true;
            let blocks = self.blocks(&inside);
            self.in_columns = around;
            self.out.extend(above);
            match count.trim() {
                "1" => self.out.extend(blocks),
                "2" => self.out.push(Block::Boxed(COLUMNS[0].into(), blocks)),
                _ => self.out.push(Block::Boxed(COLUMNS[1].into(), blocks)),
            }
            return;
        }
        if let Some((start, end)) = self.environments.get(name).cloned() {
            let start = self.unfold(&start);
            let inside = self.input.environment(name);
            self.input.push(&format!("{{{start}{inside}{end}}}"));
            return;
        }
        if self.theorems.contains_key(name) {
            self.theorem(name);
            return;
        }
        let whole = name.trim_end_matches('*');
        let starred = whole != name;
        match whole {
            _ if boxed::is_box(name) => self.boxed_blocks(name),
            "equation" | "align" | "gather" | "multline" | "eqnarray" | "flalign" | "alignat"
            | "displaymath" | "math" | "dmath" | "subequations" | "IEEEeqnarray" => {
                if matches!(whole, "alignat" | "IEEEeqnarray") {
                    self.input.group();
                }
                let inside = self.input.environment(name);
                if whole == "math" {
                    self.maths(&inside);
                } else if whole == "subequations" {
                    self.input.push(&inside);
                } else {
                    let numbered = !starred
                        && whole != "displaymath"
                        && !inside.contains("\\notag")
                        && !inside.contains("\\nonumber");
                    if inside.matches("\\label").count() > 1 {
                        self.notes.add(Kind::EquationNumbers, "");
                    }
                    self.equation(&inside, numbered);
                }
            }
            "itemize" | "enumerate" | "description" | "compactitem" | "compactenum"
            | "inparaenum" | "asparaenum" | "tightlist" => self.list(name, whole),
            "verbatim" | "Verbatim" | "lstlisting" | "minted" | "alltt" => {
                let options = self.input.option().unwrap_or_default();
                let mut language = settings(&options)
                    .into_iter()
                    .find(|(k, _)| k == "language")
                    .map(|(_, v)| v.to_lowercase());
                if whole == "minted" {
                    language = Some(self.input.group());
                }
                let text = self.input.environment(name);
                self.block(Block::Code {
                    language,
                    text: text.trim_matches('\n').trim_end().to_string(),
                });
            }
            // Code that Pandoc has coloured in.
            "Shaded" => {
                let inside = self.input.environment(name);
                self.input.push(&inside);
            }
            "Highlighting" => {
                self.input.option();
                let text = uncoloured(&self.input.environment(name));
                self.block(Block::Code {
                    language: None,
                    text: text.trim_matches('\n').trim_end().to_string(),
                });
            }
            "algorithm" | "algorithmic" | "algorithm2e" => {
                self.input.option();
                let text = self.input.environment(name);
                self.notes.add(Kind::CommandsUnknown, "algorithms");
                self.block(Block::Code {
                    language: None,
                    text: text.trim_matches('\n').trim_end().to_string(),
                });
            }
            "figure" | "table" | "wrapfigure" | "wraptable" | "sidewaysfigure"
            | "sidewaystable" | "SCfigure" | "marginfigure" | "deluxetable" => {
                self.float(name, whole);
            }
            _ if self.floats.contains_key(whole) => self.float(name, whole),
            "tabular" | "tabularx" | "tabulary" | "longtable" | "supertabular" | "tabu"
            | "longtabu" | "tblr" => {
                if let Some(table) = self.table(name, whole) {
                    self.block(Block::Table(table));
                }
            }
            "quote" | "quotation" | "verse" | "displayquote" => {
                let inside = self.input.environment(name);
                let blocks = self.blocks(&inside);
                if !blocks.is_empty() {
                    self.block(Block::Quote(blocks));
                }
            }
            "center" | "centering" | "flushright" | "flushleft" => {
                let inside = self.input.environment(name);
                if let Some(kind) = captioned_as(&inside) {
                    let inside = inside.replace(&format!("\\captionof{{{kind}}}"), "\\caption");
                    self.input
                        .push(&format!("\\begin{{{kind}}}{inside}\\end{{{kind}}}"));
                    return;
                }
                let mut align = match whole {
                    "flushright" => Align::Right,
                    "flushleft" => Align::Auto,
                    _ => Align::Centre,
                };
                let (around, parts) = parts::split(&inside);
                let row = whole == "center"
                    && parts::only_apart(&around)
                    && parts.iter().all(|p| p.inside.contains("\\includegraphics"));
                if row && parts.len() > 1 {
                    for block in self.side_by_side("figure", "", parts, false) {
                        self.block(block);
                    }
                    return;
                }
                let inside = match &parts[..] {
                    [one] if row => {
                        let one = one.as_wide_as_it_is();
                        // The last of several rows, with one in it, which is
                        // in the middle of its own place only.
                        if around.contains("\\fill") {
                            align = Align::Auto;
                            one.replace("\\centering", "")
                        } else {
                            one
                        }
                    }
                    _ => inside,
                };
                self.end_paragraph();
                let before = std::mem::replace(&mut self.scope().align, align);
                self.passes = true;
                let blocks = self.blocks(&inside);
                self.scope().align = before;
                self.out.extend(blocks);
            }
            // Of the package `hanging`.
            "hangparas" => {
                let hang = centimetres(&self.input.group());
                self.input.group();
                let inside = self.input.environment(name);
                self.end_paragraph();
                let before = std::mem::replace(&mut self.scope().hang, hang);
                self.passes = true;
                let blocks = self.blocks(&inside);
                self.scope().hang = before;
                self.out.extend(blocks);
            }
            // One in a document that is on its side anyway turns nothing.
            "landscape" => {
                let inside = self.input.environment(name);
                let turns = !matches!(self.doc.page.size, PageSize::Named(_, true));
                self.end_paragraph();
                let blocks = self.blocks(&inside);
                if turns {
                    self.block(Block::Turn(true));
                }
                self.out.extend(blocks);
                if turns {
                    self.block(Block::Turn(false));
                }
            }
            "abstract" => {
                let inside = self.input.environment(name);
                self.block(Block::Paragraph(vec![Inline::Marked(
                    Mark::Strong,
                    vec![Inline::Text("Abstract".into())],
                )]));
                let blocks = self.blocks(&inside);
                self.out.extend(blocks);
            }
            "proof" => {
                let title = self.input.option();
                let title = self.runs(title.as_deref().unwrap_or("Proof"));
                let inside = self.input.environment(name);
                self.input
                    .push(&format!("{}\u{a0}∎\\par ", inside.trim_end()));
                self.end_paragraph();
                self.push(Inline::Marked(Mark::Emphasis, title));
                self.text(". ");
            }
            "thebibliography" => {
                self.input.group();
                let inside = self.input.environment(name);
                self.written_works(&inside);
            }
            "tikzpicture" | "pspicture" | "picture" | "pgfpicture" | "tikzcd" | "axis"
            | "forest" | "circuitikz" => {
                self.input.environment(name);
                self.notes
                    .add(Kind::Drawings, format!("a drawing in {whole}"));
            }
            "frame" => {
                self.input.option();
                let title = if self.input.peek() == Some('{') {
                    self.input.group()
                } else {
                    String::new()
                };
                let inside = self.input.environment(name);
                self.input.push(&inside);
                if !title.trim().is_empty() {
                    self.input.push(&format!("\\subsection*{{{title}}}"));
                }
            }
            "filecontents" => {
                self.input.environment(name);
            }
            _ => {
                // The rest only change how what is in them looks.
                let known = [
                    "minipage",
                    "varwidth",
                    "sideways",
                    "multicols",
                    "small",
                    "footnotesize",
                    "scriptsize",
                    "large",
                    "titlepage",
                    "spacing",
                    "adjustbox",
                    "threeparttable",
                    "tablenotes",
                    "subfigure",
                    "subtable",
                    "sloppypar",
                    "appendix",
                    "appendices",
                    "acknowledgments",
                    "acknowledgements",
                    "acknowledgement",
                    "keywords",
                    "raggedright",
                    "singlespace",
                    "onehalfspace",
                    "doublespace",
                    "columns",
                    "column",
                    "block",
                    "group",
                    "changemargin",
                    "adjustwidth",
                    "letter",
                    "CJK",
                    "frontmatter",
                ];
                if !known.contains(&whole) {
                    self.notes.add(Kind::CommandsUnknown, whole);
                }
                let takes = match whole {
                    "adjustwidth" | "changemargin" => 2,
                    "minipage" | "varwidth" | "multicols" | "spacing" | "adjustbox"
                    | "subfigure" | "subtable" | "column" | "letter" => 1,
                    _ => 0,
                };
                while self.input.option().is_some() {}
                for _ in 0..takes {
                    self.input.group();
                }
                self.input.option();
                let inside = self.input.environment(name);
                self.end_paragraph();
                self.passes = matches!(whole, "titlepage" | "frontmatter" | "letter" | "CJK");
                let blocks = self.blocks(&inside);
                if self.body {
                    self.out.extend(blocks);
                }
            }
        }
    }

    fn theorem(&mut self, kind: &str) {
        let theorem = self.theorems.get(kind).cloned().expect("asked before");
        let title = self.input.option();
        let inside = self.input.environment(kind);
        let counter = theorem.counter.unwrap_or_else(|| kind.to_string());
        let number = self.count(&format!("theorem {counter}"));
        let name = self.runs(&theorem.name);
        self.target(Target::Written(number.to_string()));
        self.notes.add(Kind::TheoremNumbers, "");
        self.end_paragraph();
        let mut start = name;
        start.push(Inline::Text(format!(" {number}")));
        self.push(Inline::Marked(Mark::Strong, start));
        let title = title.map(|t| self.runs(&t)).filter(|t| !t.is_empty());
        if let Some(title) = title {
            self.text(" (");
            title.into_iter().for_each(|r| self.push(r));
            self.text(")");
        }
        self.text(". ");
        self.input.push("\\par ");
        self.input.push(inside.trim());
    }

    fn list(&mut self, name: &str, whole: &str) {
        let options = settings(&self.input.option().unwrap_or_default());
        let inside = self.input.environment(name);
        if self.depth >= MAX_DEPTH {
            return;
        }
        let items = items(&inside);
        let before = self.anchor;
        if whole == "description" {
            let mut terms = Vec::new();
            for (term, text) in items.into_iter().skip(1) {
                let term = self.runs(&term.unwrap_or_default());
                terms.push((term, self.blocks(&text)));
            }
            self.block(Block::Terms(terms));
            return;
        }
        let numbered = whole.ends_with("enumerate") || whole.ends_with("enum");
        let level = self.numbers.len();
        let own_form = options.iter().find_map(|(key, value)| match key.as_str() {
            "label" | "label*" => label_form(value),
            _ if value.is_empty() => short_label(key),
            _ => None,
        });
        // `\renewcommand{\labelenumi}{(\alph{enumi})}`, for this list or all.
        let own_form = own_form.or_else(|| {
            let counter = COUNTERS.get(level)?;
            let label = format!("label{counter}");
            let here = items.first().and_then(|(_, lead)| set_to(lead, &label));
            let set = here.or_else(|| self.macros.get(&label).map(|m| m.body.clone()))?;
            let counted = format!("{{{counter}}}");
            label_form(
                &set.replace(&format!(" {counted}"), "*")
                    .replace(&counted, "*"),
            )
        });
        // LaTeX's own go 1. (a) i. A.
        let form = own_form.clone().unwrap_or_else(|| match level {
            0 => Form::default(),
            1 => Form::new('a', "(", ")"),
            2 => Form::new('i', "", "."),
            _ => Form::new('A', "", "."),
        });
        let has = |key: &str| options.iter().find(|(k, _)| k == key);
        let mut next = 1;
        if let Some((_, start)) = has("start") {
            next = start.trim().parse().unwrap_or(1);
        } else if has("resume").is_some() {
            next = self.count("resumed");
        }
        // `\setcounter{enumi}{4}` before the first item.
        let mut items = items.into_iter();
        if let Some(n) = items.next().and_then(|(_, lead)| count_set(&lead, level)) {
            next = n.saturating_add(1);
        }
        let mut start = next;
        let mut out = Vec::new();
        let boxes = has("label").and_then(|(_, label)| box_label(label));
        for (own, text) in items {
            let mut name = None;
            if numbered {
                let bare = form.count(next);
                let called = match (&own_form, self.numbers.as_slice()) {
                    (Some(form), _) => form.show(next),
                    (None, [one, two, rest @ ..]) => {
                        format!("{one}({two}){}{bare}", rest.concat())
                    }
                    (None, above) => above.concat() + &bare,
                };
                name = Some(self.target(Target::Item(called)));
                self.numbers.push(bare);
            } else {
                self.target(Target::Written(next.to_string()));
            }
            next = next.saturating_add(1);
            let mut blocks = self.blocks(&text);
            self.numbers.truncate(level);
            if let (Some(name), Some(Block::Paragraph(runs))) = (name, blocks.first_mut()) {
                named(runs, name);
            }
            let own = own.filter(|o| !o.trim().is_empty());
            let boxed = own.as_deref().map_or(boxes, box_label);
            if let Some(sign) = boxed.filter(|_| !numbered) {
                boxed_item(sign, &mut blocks);
            } else if let Some(own) = own {
                let mut mark = self.runs(&own);
                mark.push(Inline::Text(" ".into()));
                match blocks.first_mut() {
                    Some(Block::Paragraph(runs)) => {
                        runs.splice(0..0, mark);
                    }
                    _ => blocks.insert(0, Block::Paragraph(mark)),
                }
            }
            out.push(blocks);
            // A number that is passed over begins the list again.
            if let Some(n) =
                count_set(&text, level).filter(|n| numbered && n.saturating_add(1) != next)
            {
                next = n.saturating_add(1);
                self.block(Block::List {
                    start: Some(start),
                    form: form.clone(),
                    loose: false,
                    items: std::mem::take(&mut out),
                });
                start = next;
            }
        }
        self.anchor = before;
        if numbered {
            self.lists.retain(|(k, _)| k != "resumed");
            self.lists.push(("resumed".into(), next.saturating_sub(1)));
        }
        if !out.is_empty() {
            self.block(Block::List {
                start: numbered.then_some(start),
                form,
                loose: false,
                items: out,
            });
        }
    }

    /// A figure or table with its caption, wherever TeX would float it to.
    fn float(&mut self, name: &str, whole: &str) {
        if whole.starts_with("wrap") {
            while self.input.option().is_some() {}
            self.input.group();
            self.input.option();
            self.input.group();
        } else {
            self.input.option();
        }
        if whole == "deluxetable" {
            // AAS journals' own tables, which name their parts.
            let spec = self.input.group();
            let inside = self.input.environment(name);
            self.input.push(&table::plain_table(&spec, &inside));
            return;
        }
        let inside = self.input.environment(name);
        let across = name.ends_with('*') && self.doc.page.columns > 1;
        let (around, parts) = parts::split(&inside);
        let mut blocks = if parts.len() > 1 && parts.iter().all(Part::shows) {
            self.side_by_side(whole, &around, parts, across)
        } else {
            self.captioned(whole, &inside, across)
        };
        if blocks.is_empty() {
            return;
        }
        let rest = blocks.split_off(1);
        for block in blocks {
            self.block(block);
        }
        if self.body {
            self.out.extend(rest);
        }
    }

    /// What is in part of a float, with its own setting left out: Typst
    /// centres figures.
    fn unset(&mut self, text: &str) -> Vec<Block> {
        let scope = std::mem::take(self.scope());
        let blocks = self.blocks(text);
        *self.scope() = scope;
        blocks.into_iter().flat_map(unaligned).collect()
    }

    /// Several of them next to each other, each with a caption of its own or
    /// all under one.
    fn side_by_side(
        &mut self,
        whole: &str,
        around: &str,
        mut parts: Vec<Part>,
        across: bool,
    ) -> Vec<Block> {
        let before = self.anchor;
        let (around, captions) = take_captions(around);
        let mut after = Vec::new();
        let mut shown = Vec::new();
        let mut caption = Vec::new();
        let kind = self.float_name(whole);
        let shared = !captions.is_empty();
        let label = shared.then(|| self.target(Target::Figure(kind.clone())));
        let all = self.anchor;
        for text in captions {
            caption.extend(self.runs(&text));
        }
        for (i, part) in parts.iter_mut().enumerate() {
            let (kind, inside) = part.kind();
            let kind = kind.unwrap_or_else(|| whole.to_string());
            let mut blocks = match all.filter(|_| shared) {
                None => self.captioned(&kind, &inside, false),
                Some(all) => {
                    let letter = letter(i);
                    let (rest, captions) = take_captions(&inside);
                    self.target(Target::Part(all, letter.clone()));
                    for (n, text) in captions.iter().enumerate() {
                        let ended = plain(&caption)
                            .trim_end()
                            .ends_with(['.', ':', ';', '?', '!']);
                        let before = match (n, i) {
                            (0, _) if ended => format!(" ({letter}) "),
                            (0, 0) => format!(": ({letter}) "),
                            (0, _) => format!(", ({letter}) "),
                            _ => " ".into(),
                        };
                        caption.push(Inline::Text(before));
                        caption.extend(self.runs(text));
                    }
                    self.unset(&rest)
                }
            };
            blocks.retain(|b| !is_blank(b));
            if blocks.is_empty() {
                continue;
            }
            // The figure or the picture, and any notes on it.
            let mut first = lone_picture(blocks.remove(0));
            after.extend(blocks);
            if let Some(share) = share_of(&mut first).filter(|_| part.width.is_none()) {
                part.width = Some(share);
            }
            shown.push(Cell::new(vec![first]));
        }
        // A label may stand after them all.
        self.anchor = all.or(self.anchor);
        let around = self.unset(&around);
        after.splice(0..0, around.into_iter().filter(|b| !is_blank(b)));
        self.anchor = before;
        if shown.is_empty() {
            return after;
        }
        let widths: Vec<f64> = parts.iter().filter_map(|p| p.width).collect();
        let columns = parts::in_a_row(shown.len(), &widths);
        let mut out = Vec::new();
        if columns == 1 && !shared {
            out.extend(shown.into_iter().flat_map(|c| c.blocks));
        } else {
            let row = Block::Table(row_of(shown, columns, widths));
            out.push(if shared || across {
                Block::Figure {
                    content: Box::new(row),
                    caption: shared.then_some(caption),
                    label,
                    kind: kind.filter(|_| shared),
                    across,
                }
            } else {
                row
            });
        }
        out.extend(after);
        out
    }

    /// `inside` as one figure, and what stands after it.
    fn captioned(&mut self, whole: &str, inside: &str, across: bool) -> Vec<Block> {
        let before = self.anchor;
        let kind = self.float_name(whole);
        let label = self.target(Target::Figure(kind.clone()));
        let target = self.anchor;
        let (rest, captions) = take_captions(inside);
        let mut caption = None;
        for text in captions {
            let runs = self.runs(&text);
            self.anchor = target;
            match &mut caption {
                None => caption = Some(runs),
                Some(all) => {
                    // Those of the parts follow that of the whole.
                    all.push(Inline::Text(" ".into()));
                    all.extend(runs);
                }
            }
        }
        let mut blocks = self.unset(&rest);
        self.anchor = before;
        let pictures = |b: &Block| match b {
            Block::Picture(_) => true,
            Block::Paragraph(runs) => runs.iter().all(|r| match r {
                Inline::Picture(_) | Inline::LineBreak => true,
                Inline::Text(t) => t.trim().is_empty(),
                _ => false,
            }),
            _ => false,
        };
        if blocks.is_empty() && caption.is_none() {
            return blocks;
        }
        // Several pictures share the caption, side by side.
        let count = |b: &Block| match b {
            Block::Picture(_) => 1,
            Block::Paragraph(runs) => {
                let held = runs.iter().filter(|r| matches!(r, Inline::Picture(_)));
                held.count()
            }
            _ => 0,
        };
        if blocks.iter().map(count).sum::<usize>() > 1 && blocks.iter().all(pictures) {
            let mut shown: Vec<Block> = blocks
                .drain(..)
                .flat_map(|b| match b {
                    Block::Paragraph(runs) => runs
                        .into_iter()
                        .filter_map(|r| match r {
                            Inline::Picture(p) => Some(Block::Picture(p)),
                            _ => None,
                        })
                        .collect(),
                    other => vec![other],
                })
                .collect();
            let widths: Vec<f64> = shown.iter_mut().filter_map(share_of).collect();
            let columns = parts::in_a_row(shown.len(), &widths);
            if widths.len() == shown.len() {
                for (block, share) in shown.iter_mut().zip(&widths) {
                    // As wide as it was, now as a share of its column.
                    if let Block::Picture(p) = block {
                        p.width = Some(Width::Percent((share * columns as f64 * 100.0).round()));
                    }
                }
            }
            let cells: Vec<Cell> = shown.into_iter().map(|b| Cell::new(vec![b])).collect();
            blocks = vec![Block::Table(row_of(cells, columns, widths))];
        }
        // What is not the picture or the table, such as notes on it,
        // stands after the figure.
        let at = blocks
            .iter()
            .position(|b| matches!(b, Block::Table(_) | Block::Picture(_)) || pictures(b))
            .unwrap_or(0);
        let content = if blocks.is_empty() {
            // The drawing it held is gone, and is noted.
            Block::Paragraph(vec![Inline::Text(" ".into())])
        } else {
            blocks.remove(at)
        };
        if let Block::Table(_) = content
            && caption.is_some()
        {
            // Where most house styles have it, and LaTeX leaves it.
            let above = inside.find("\\caption").zip(inside.find("\\begin{t"));
            let above = above.is_some_and(|(caption, table)| caption < table);
            let all = self.captions_above.get_or_insert(above);
            *all &= above;
        }
        let figure = Block::Figure {
            content: Box::new(content),
            caption,
            label: Some(label),
            kind,
            across,
        };
        blocks.insert(0, figure);
        blocks
    }

    fn picture(&mut self) {
        self.input.take('*');
        let options = self.input.option().unwrap_or_default();
        // The older way has the picture's corners in brackets.
        self.input.option();
        let name = self.input.group();
        let options = settings(&options);
        let alt = options.iter().find(|(k, _)| k == "alt");
        let alt = alt.map_or(String::new(), |(_, words)| self.words(words));
        let width = options
            .iter()
            .find(|(k, _)| k == "width")
            .and_then(|(_, v)| {
                let share = ["\\textwidth", "\\linewidth", "\\columnwidth", "\\hsize"]
                    .iter()
                    .find_map(|w| v.trim().strip_suffix(w));
                match share {
                    Some("") => Some(Width::Percent(100.0)),
                    Some(n) => n
                        .trim()
                        .parse()
                        .ok()
                        .map(|n: f64| Width::Percent(n * 100.0)),
                    None => centimetres(v).map(Width::Cm),
                }
            })
            .filter(|w| match w {
                Width::Cm(w) => (0.1..100.0).contains(w),
                Width::Percent(w) => (1.0..=200.0).contains(w),
            });
        self.show_picture(&name, alt, width, &options);
    }

    fn show_picture(
        &mut self,
        name: &str,
        alt: String,
        width: Option<Width>,
        options: &[(String, String)],
    ) {
        if !self.body {
            return;
        }
        let name = name.trim().trim_matches('"');
        if name.contains("://") {
            let url = clean_url(name);
            self.notes.add(Kind::PictureOnline, &url);
            self.link(url.clone(), vec![Inline::Text(url)]);
            return;
        }
        let shown = match self.find_picture(name, options) {
            Some((path, shape)) => Inline::Picture(Picture {
                path,
                alt,
                // One that was turned after its width was set.
                width: width.map(|w| match (w, shape) {
                    (Width::Cm(w), Some(shape)) => Width::Cm(w * shape),
                    (Width::Percent(w), Some(shape)) => Width::Percent(w * shape),
                    (w, None) => w,
                }),
                side: Align::Auto,
                chart: None,
            }),
            None => Inline::Text(format!("[{name}]")),
        };
        self.push(shown);
    }

    /// Where the picture `name` is in the document now. One that is not
    /// there, or is of no kind Quoin knows, is noted. `options` may crop it and
    /// turn it, and the answer has its shape where that changes its width.
    fn find_picture(
        &mut self,
        name: &str,
        options: &[(String, String)],
    ) -> Option<(String, Option<f64>)> {
        let mut found = false;
        for folder in &self.picture_folders {
            let slash = if folder.is_empty() { "" } else { "/" };
            for ending in ["", ".pdf", ".png", ".jpg", ".jpeg", ".svg", ".gif", ".eps"] {
                let path = format!("{folder}{slash}{name}{ending}");
                let Some(bytes) = read_beside(self.folder, &path) else {
                    continue;
                };
                found = true;
                let shown = shown_by(options, &bytes);
                if let Some((path, shape)) = self.pictures.add_shown(&path, bytes, shown) {
                    let at = |name| options.iter().position(|(k, _)| k == name);
                    let after = at("angle") > at("width");
                    return Some((path, shape.filter(|_| after)));
                }
            }
        }
        let kind = if found {
            Kind::PictureUnreadable
        } else {
            Kind::PictureMissing
        };
        self.notes.add(kind, name);
        None
    }

    /// The words of one place in a header or footer.
    fn edge(&mut self, tex: &str) -> String {
        let mut tex = tex.to_string();
        for (from, to) in [
            ("\\pageref{LastPage}", PAGES),
            ("\\pageref*{LastPage}", PAGES),
            ("\\lastpage", PAGES),
            ("\\thepage", PAGE),
            ("\\pagemark", PAGE),
        ] {
            tex = tex.replace(from, &to.to_string());
        }
        for name in ["\\leftmark", "\\rightmark", "\\headmark"] {
            tex = tex.replace(name, &HEADING.to_string());
        }
        plain(&self.front(&tex.replace("\\nouppercase", "")))
    }

    /// The header, footer and page number, once all is read.
    fn running(&mut self) -> Running {
        let bare_first = self.running.bare_first;
        let mark = std::mem::take(&mut self.running.mark);
        let mut mark = self.edge(&without_pictures(&mark).0).trim().to_string();
        if self.running.mark_off {
            mark.clear();
        }
        // Quoin's are on every page.
        if self.running.mark_first && !mark.is_empty() {
            self.notes.add(Kind::Watermark, format!("“{mark}”"));
            mark.clear();
        }
        let behind = self.running.behind.take();
        let behind = behind.and_then(|(name, first)| {
            let (path, _) = self.find_picture(&name, &[])?;
            Some(Behind { path, first })
        });
        Running {
            mark,
            bare_first,
            behind,
            ..self.edges()
        }
    }

    fn edges(&mut self) -> Running {
        let told = std::mem::take(&mut self.running);
        if !told.on {
            let mut out = crate::model::Page::default().running;
            if told.bare {
                out.numbers = None;
            } else if let Some(sign) = told.sign {
                out.numbers = Some(format!("\"{sign}\""));
            }
            return out;
        }
        let mut edges = [true, false].map(|top| {
            let mut edge = Edge::default();
            let mut parts = Vec::new();
            for side in [Side::Left, Side::Center, Side::Right] {
                let set = told.places.iter().find(|p| (p.0, p.1) == (top, side));
                let tex = match set {
                    Some((.., tex)) => tex.as_str(),
                    None if !top && side == Side::Center => "\\thepage",
                    None => "",
                };
                let (tex, pictures) = without_pictures(tex);
                edge.pictures |= pictures;
                parts.push((side, self.edge(&tex)));
            }
            Edge {
                pictures: edge.pictures,
                ..Edge::of(parts)
            }
        });
        let [header, footer] = edges.each_mut().map(std::mem::take);
        // Those of left pages are often those of right ones the other way
        // round.
        let there: Vec<&String> = told.places.iter().map(|(.., tex)| tex).collect();
        let others: Vec<Edge> = told
            .left
            .iter()
            .filter(|tex| !there.contains(tex))
            .map(|tex| {
                let (tex, pictures) = without_pictures(tex);
                Edge {
                    pictures,
                    ..Edge::of(vec![(Side::Left, self.edge(&tex))])
                }
            })
            .collect();
        settle(
            header,
            footer,
            &others,
            told.sign.unwrap_or("1"),
            self.notes,
        )
    }

    fn finish(mut self) -> Doc {
        self.doc.page.running = self.running();
        let mut doc = std::mem::take(&mut self.doc);
        doc.captions_above = self.captions_above == Some(true);
        doc.blocks = std::mem::take(&mut self.out);
        for file in std::mem::take(&mut self.files.missing) {
            self.notes.add(Kind::FileMissing, file);
        }
        let thanks = std::mem::take(&mut self.thanks).into_iter();
        let mut thanks: Vec<Block> = thanks.map(Block::Paragraph).collect();
        // A note on an author reads as thanks do.
        let notes = self.settle_notes(&mut doc);
        if self.made_title && doc.title.is_some() {
            doc.byline = true;
            thanks.extend(notes);
            doc.blocks.splice(0..0, thanks);
        } else if let Some(title) = doc.title.take() {
            doc.name = Some(plain(&title));
            doc.blocks.splice(0..0, notes);
        } else {
            doc.blocks.splice(0..0, notes);
        }
        let title = self.title_among(&mut doc);
        self.level_headings(&mut doc);
        if let Some((at, title)) = title {
            doc.blocks.insert(at, title);
        }
        self.works.settle(&mut doc, self.pictures, self.notes);
        self.settle(&mut doc);
        letters::settle(&mut doc);
        // `\\raggedleft` leaves the start of a line ragged, wherever it is.
        if letters::from_right(doc.language.as_deref()) {
            letters::turn_sides(&mut doc.blocks);
        }
        doc
    }

    /// Notes how the numbers of headings at `level` show, which is one way
    /// from the first of them to the last.
    fn count_headings(&mut self, level: usize, tex: &str) {
        let is_heading = |b: &Block| matches!(b, Block::Heading { .. } | Block::Appendix);
        if !self.out.iter().any(is_heading) {
            self.counts.insert(level, tex.to_string());
        }
    }

    /// How the numbers of headings show, from the first level that there is
    /// to the last.
    fn pattern(&self, least: usize, most: usize) -> Option<Pattern> {
        if self.counts.is_empty() {
            return None;
        }
        let all: Option<Vec<Shown>> = (least..=most.min(HEADINGS.len() - 1))
            .map(|level| self.shown(level, least, 0))
            .collect();
        Pattern::of(&all?)
    }

    /// The number of a heading at `level`, which LaTeX makes from commands
    /// such as `\thesection.\arabic{subsection}`.
    fn shown(&self, level: usize, least: usize, depth: usize) -> Option<Shown> {
        if level < least || depth > HEADINGS.len() {
            return None;
        }
        let first = level == 1 + usize::from(!self.chapters);
        let usual = match level.checked_sub(1).filter(|_| !first) {
            Some(above) => format!("\\the{}.\\arabic{{{}}}", HEADINGS[above], HEADINGS[level]),
            None => format!("\\arabic{{{}}}", HEADINGS[level]),
        };
        let mut input = Input::new(self.counts.get(&level).unwrap_or(&usual));
        let mut out = Shown::default();
        while let Some(c) = input.next() {
            match c {
                '\\' => {
                    let name = input.name(false);
                    if let Some(level) = heading_level(&name) {
                        let mut above = self.shown(level, least, depth + 1)?;
                        let text = std::mem::replace(&mut out.after, above.after);
                        above.parts.first_mut()?.0.insert_str(0, &text);
                        out.parts.append(&mut above.parts);
                        // More than any pattern has, and each could ask for
                        // as many again.
                        if out.parts.len() > HEADINGS.len() {
                            return None;
                        }
                        continue;
                    }
                    let kind = match name.as_str() {
                        "arabic" => '1',
                        "alph" => 'a',
                        "Alph" => 'A',
                        "roman" => 'i',
                        "Roman" => 'I',
                        _ => return None,
                    };
                    let counter = input.group();
                    let level = HEADINGS.iter().position(|h| *h == counter.trim())?;
                    let text = std::mem::take(&mut out.after);
                    out.parts.push((text, level.checked_sub(least)?, kind));
                }
                '{' | '}' => {}
                '~' => out.after.push(' '),
                c => out.after.push(c),
            }
        }
        Some(out)
    }

    /// Takes out the heading that is the title, where the document has no
    /// other: it says the same, and only empty space is before it, as
    /// `\maketitle` would start a page (issue #479).
    fn title_among(&self, doc: &mut Doc) -> Option<(usize, Block)> {
        let name = doc.name.as_ref().filter(|_| doc.title.is_none())?;
        let at = (doc.blocks.iter()).position(|b| !matches!(b, Block::Space(_)))?;
        let Block::Heading { level, body, .. } = doc.blocks.get_mut(at).filter(|_| at > 0)? else {
            return None;
        };
        if plain(body) != *name {
            return None;
        }
        *level = 0;
        doc.centred_title = self.centred_title;
        Some((at, doc.blocks.remove(at)))
    }

    /// The first level a document uses is Typst's first.
    fn level_headings(&self, doc: &mut Doc) {
        if !self.numbers_headings {
            for b in on_page_mut(&mut doc.blocks) {
                if let Block::Heading { unnumbered, .. } = b {
                    *unnumbered = true;
                }
            }
        }
        let (mut least, mut most) = (9, 0);
        let (mut numbered, mut starred) = (false, 0);
        for b in on_page(&doc.blocks) {
            if let Block::Heading {
                level, unnumbered, ..
            } = b
            {
                least = least.min(*level);
                most = most.max(*level);
                numbered |= !unnumbered;
                starred += usize::from(*unnumbered);
            }
        }
        for b in on_page_mut(&mut doc.blocks) {
            if let Block::Heading {
                level, unnumbered, ..
            } = b
            {
                *level = (*level - least + 1).min(6);
                *unnumbered &= numbered && starred > 0;
            }
        }
        doc.numbered = numbered;
        doc.pattern = self.pattern(usize::from(least), usize::from(most));
        // The letters are for headings that have numbers.
        doc.blocks.retain(|b| numbered || *b != Block::Appendix);
        let deepest = self.contents.unwrap_or(if self.chapters { 2 } else { 3 });
        // Chapters are 0 to LaTeX, and 1 in `heading`.
        let levels = deepest + 2 - i32::from(least);
        doc.list_contents_to(usize::try_from(levels).unwrap_or(0));
    }

    /// Gives labels their names and references what they point at.
    fn settle(&mut self, doc: &mut Doc) {
        let mut names: HashMap<usize, String> = HashMap::new();
        let mut taken: HashSet<String> = self.works.keys().map(str::to_string).collect();
        let mut labels: Vec<(&String, &usize)> = self.labels.iter().collect();
        labels.sort();
        let whole = |at: &usize| match self.targets[*at] {
            Target::Part(of, _) => of,
            _ => *at,
        };
        // A figure's own label before those of its parts.
        labels.sort_by_key(|(_, at)| whole(at) != **at);
        for (label, at) in labels {
            let at = &whole(at);
            if names.contains_key(at) || matches!(self.targets[*at], Target::Written(_)) {
                continue;
            }
            let base = label_name(label);
            let mut name = base.clone();
            let mut n = 2;
            while !taken.insert(name.clone()) {
                name = format!("{base}-{n}");
                n += 1;
            }
            names.insert(*at, name);
        }
        // Equations are numbered when any is, and then only those with a
        // label have one to show.
        let (mut some, mut all) = (false, true);
        for t in &self.targets {
            if let Target::Equation { numbered } = t {
                some |= numbered;
                all &= numbered;
            }
        }
        doc.equations = match (some, all) {
            (false, _) => Equations::Unnumbered,
            (true, true) => Equations::Numbered,
            (true, false) => Equations::Labelled,
        };
        let labelled_only = doc.equations == Equations::Labelled;
        let targets = &self.targets;
        let mut used = HashSet::new();
        let name_of = |label: &mut Option<String>| {
            let Some(at) = label
                .as_deref()
                .and_then(|l| l.strip_prefix(PENDING))
                .and_then(|n| n.parse::<usize>().ok())
            else {
                return;
            };
            *label = names.get(&at).cloned();
            let numbered = targets.get(at) == Some(&Target::Equation { numbered: true });
            let equation = matches!(targets.get(at), Some(Target::Equation { .. }));
            if equation && !numbered {
                *label = None;
            } else if label.is_none() && numbered && labelled_only {
                *label = Some(format!("equation-{at}"));
            }
            used.extend(label.clone());
        };
        let mut name_of = name_of;
        each_label(&mut doc.blocks, &mut name_of);
        each_runs(&mut doc.blocks, &mut |runs| {
            each_run(runs, &mut |run| {
                if let Inline::Footnote { body, .. } = run {
                    each_label(body, &mut name_of);
                }
            });
        });
        let labels = &self.labels;
        // Only the items that something points at keep their names.
        let mut wanted: HashSet<usize> = HashSet::new();
        each_runs(&mut doc.blocks, &mut |runs| {
            each_run(runs, &mut |run| {
                if let Inline::Reference(label, _) | Inline::Jump { label, .. } = run {
                    wanted.extend(labels.get(label.trim()));
                }
            });
        });
        let items = &mut doc.items;
        each_runs(&mut doc.blocks, &mut |runs| {
            runs.retain_mut(|run| {
                let Inline::Name(name) = run else { return true };
                let at = name.strip_prefix(PENDING).and_then(|n| n.parse().ok());
                let at = at.filter(|at| wanted.contains(at));
                let Some(known) = at.and_then(|at| names.get(&at)) else {
                    return false;
                };
                *items = true;
                used.insert(known.clone());
                known.clone_into(name);
                true
            });
        });
        let notes = &mut *self.notes;
        let mut settle = |runs: &mut Vec<Inline>| {
            let mut next = 0;
            while next < runs.len() {
                let i = next;
                next += 1;
                let (label, how) = match &runs[i] {
                    Inline::Reference(label, how) => (label.clone(), Some(*how)),
                    Inline::Jump { label, .. } => (label.clone(), None),
                    _ => continue,
                };
                let mut at = labels.get(label.trim());
                let mut part = None;
                if let Some(Target::Part(of, letter)) = at.and_then(|a| targets.get(*a)) {
                    at = Some(of);
                    let shows = matches!(how, Some(Reference::Full | Reference::Number));
                    part = shows.then_some(letter);
                }
                let name = at.and_then(|a| names.get(a)).filter(|n| used.contains(*n));
                let target = at.and_then(|a| targets.get(*a));
                let run = match (target, name, how) {
                    (_, Some(name), None) => {
                        if let Inline::Jump { label, .. } = &mut runs[i] {
                            *label = name.clone();
                        }
                        continue;
                    }
                    (Some(Target::Written(n)), _, Some(_))
                    | (Some(Target::Item(n)), None, Some(_)) => Inline::Text(n.clone()),
                    (_, Some(name), Some(Reference::Page)) => {
                        Inline::Reference(name.clone(), Reference::Page)
                    }
                    (Some(Target::Item(_)), Some(name), Some(_)) => {
                        Inline::Reference(name.clone(), Reference::Full)
                    }
                    (
                        Some(Target::Heading {
                            numbered: false,
                            title,
                        }),
                        Some(name),
                        _,
                    ) => Inline::Jump {
                        label: name.clone(),
                        body: vec![Inline::Text(title.clone())],
                        page: false,
                    },
                    (Some(_), Some(name), Some(how)) => Inline::Reference(name.clone(), how),
                    _ => match (how, &runs[i]) {
                        (None, Inline::Jump { body, .. }) => {
                            let words = plain(body);
                            notes.add(Kind::LinkBroken, format!("“{}”", words.trim()));
                            Inline::Text(words)
                        }
                        _ => {
                            notes.add(Kind::ReferenceMissing, label.trim());
                            Inline::Text("??".into())
                        }
                    },
                };
                runs[i] = run;
                // "Figure~\ref{x}": Typst writes the word itself.
                let (before, from) = runs.split_at_mut(i);
                if let (Some(Inline::Text(t)), Some(Inline::Reference(_, how))) =
                    (before.last_mut(), from.first_mut())
                    && *how != Reference::Full
                    && let Some(rest) = match target {
                        Some(Target::Figure(Some(name))) if *how == Reference::Number => {
                            without(t, &[name])
                        }
                        _ => without_word(t, *how == Reference::Page),
                    }
                {
                    *t = rest;
                    if *how == Reference::Number {
                        *how = Reference::Full;
                    }
                }
                if let (Some(letter), Inline::Reference(..)) = (part, &runs[i]) {
                    runs.insert(next, Inline::Text(letter.clone()));
                    next += 1;
                }
            }
        };
        if let Some(title) = &mut doc.title {
            settle(title);
        }
        each_runs(&mut doc.blocks, &mut |runs| all_runs(runs, &mut settle));
    }
}

/// `text` without the word for what the reference after it points at.
pub(crate) fn without_word(text: &str, page: bool) -> Option<String> {
    let mut words = BEFORE_REFERENCE.to_vec();
    words.retain(|w| page == w.starts_with('p'));
    without(text, &words)
}

/// `text` without the one of `words` that it ends with.
fn without(text: &str, words: &[&str]) -> Option<String> {
    let trimmed = text.trim_end_matches(['\u{a0}', ' ', '\u{2009}']);
    let word = words.iter().find(|w| {
        trimmed.strip_suffix(**w).is_some_and(|before| {
            !before.ends_with(char::is_alphanumeric) && (trimmed != text || **w == "§")
        })
    })?;
    Some(trimmed[..trimmed.len() - word.len()].to_string())
}

/// What the options of a picture leave of it, and how they turn it.
fn shown_by(options: &[(String, String)], bytes: &[u8]) -> PictureShown {
    let said = |name: &str| {
        options
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.trim())
    };
    // Without "clip", what is outside shows too.
    let clip = said("clip").is_some_and(|v| v != "false");
    let area = said("trim").filter(|_| clip).and_then(|cuts| {
        // Lengths without a unit are in points of 1/72 inch.
        let cuts: Vec<f64> = cuts
            .split_whitespace()
            .map(|c| {
                c.parse()
                    .ok()
                    .or_else(|| Some(centimetres(c)? / 2.54 * 72.0))
            })
            .collect::<Option<_>>()?;
        let [left, bottom, right, top] = cuts[..] else {
            return None;
        };
        let (wide, high) = size(bytes, 72.0)?;
        PictureShown::cut([left / wide, top / high, right / wide, bottom / high])
    });
    let angle = said("angle").and_then(|a| a.parse::<f64>().ok());
    PictureShown {
        area,
        // LaTeX turns to the left.
        quarters: angle.map_or(0, |a| (-a / 90.0).round().rem_euclid(4.0) as u8),
        round: false,
    }
}

/// `tex` with its pictures taken out, and whether there were any.
fn without_pictures(tex: &str) -> (String, bool) {
    const NAME: &str = "\\includegraphics";
    let mut out = String::new();
    let mut rest = tex;
    let mut any = false;
    while let Some((before, after)) = rest.split_once(NAME) {
        any = true;
        out.push_str(before);
        rest = after.strip_prefix('*').unwrap_or(after).trim_start();
        for (open, close) in [('[', ']'), ('[', ']'), ('{', '}')] {
            if !rest.starts_with(open) {
                continue;
            }
            let mut deep = 0usize;
            let end = rest.find(|c| {
                if c == open {
                    deep += 1;
                } else if c == close {
                    deep -= 1;
                }
                deep == 0
            });
            rest = end.map_or("", |end| &rest[end + 1..]).trim_start();
        }
    }
    out.push_str(rest);
    (out, any)
}

/// A label Typst can read, from one LaTeX can.
pub(crate) fn label_name(label: &str) -> String {
    let mut out = String::new();
    for c in label.trim().chars() {
        if typst_syntax::is_id_continue(c) || matches!(c, ':' | '.' | '-') {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches(['-', '.', ':']);
    if out.is_empty() {
        "label".into()
    } else {
        out.into()
    }
}

/// A list's items with their own marks. The first is what stands before
/// any of them.
fn items(text: &str) -> Vec<(Option<String>, String)> {
    let mut out: Vec<(Option<String>, String)> = vec![(None, String::new())];
    let mut input = Input::new(text);
    let mut depth = 0i32;
    while let Some(c) = input.next() {
        let Some((_, last)) = out.last_mut() else {
            break;
        };
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            '\\' => {
                let name = input.name(false);
                match name.as_str() {
                    "item" if depth == 0 => {
                        out.push((input.option(), String::new()));
                        continue;
                    }
                    "begin" => {
                        let kind = input.group();
                        let inside = input.environment(&kind);
                        last.push_str(&format!("\\begin{{{kind}}}{inside}\\end{{{kind}}}"));
                        continue;
                    }
                    "verb" => {
                        if let Some(mark) = input.next() {
                            let text = input.up_to(mark.encode_utf8(&mut [0; 4]));
                            last.push_str(&format!("\\verb{mark}{text}{mark}"));
                        }
                        continue;
                    }
                    _ => {}
                }
                last.push('\\');
                last.push_str(&name);
                if name.chars().all(|c| c.is_ascii_alphabetic()) {
                    last.push(' ');
                }
                continue;
            }
            _ => {}
        }
        last.push(c);
    }
    out
}

/// Whether the label of an item is a box to tick, and one that is ticked.
fn box_label(label: &str) -> Option<bool> {
    let has = |names: &[&str]| names.iter().any(|n| label.contains(n));
    let ticked = has(&["\\checkmark", "\\boxtimes", "\\CheckedBox", "\\XBox"]);
    let open = has(&["\\square", "\\Square", "\\Box"]);
    (open || ticked && !label.trim().starts_with("$\\checkmark")).then_some(ticked)
}

/// A float's captions, and what is in it besides them.
fn take_captions(text: &str) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut captions = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("\\caption") {
        let after = &rest[at + "\\caption".len()..];
        out.push_str(&rest[..at]);
        if after.starts_with(|c: char| c.is_ascii_alphabetic()) {
            out.push_str("\\caption");
            rest = after;
            continue;
        }
        let mut input = Input::new(after);
        input.take('*');
        input.option();
        captions.push(input.group());
        rest = &after[after.len() - input.left()..];
    }
    out.push_str(rest);
    // The caption of the whole comes last, after its parts' own.
    if text.contains("\\begin{subfig") || text.contains("\\begin{subtable") {
        captions.rotate_right(1);
    }
    (out, captions)
}

/// What counts the items of a list in none, one, two and three others.
const COUNTERS: [&str; 4] = ["enumi", "enumii", "enumiii", "enumiv"];

/// What `text` has the command `name` be from there on.
fn set_to(text: &str, name: &str) -> Option<String> {
    let (_, after) = text.rsplit_once(&format!("\\{name}"))?;
    let after = after.trim_start();
    let after = after.strip_prefix('}').unwrap_or(after).trim_start();
    after.starts_with('{').then(|| Input::new(after).group())
}

/// What `text` in a list at `level` sets the number of the last item to.
fn count_set(text: &str, level: usize) -> Option<u64> {
    let counter = COUNTERS.get(level)?;
    let (_, set) = text.rsplit_once("\\setcounter")?;
    let mut input = Input::new(set);
    (input.group().trim() == *counter).then(|| input.group().trim().parse().ok())?
}

/// The level of the headings whose number `command` shows.
fn heading_level(command: &str) -> Option<usize> {
    let name = command.strip_prefix("the")?;
    HEADINGS.iter().position(|h| *h == name)
}

/// The letter of a figure's part: a, b, c.
fn letter(i: usize) -> String {
    match u8::try_from(i).ok().filter(|i| *i < 26) {
        Some(i) => char::from(b'a' + i).to_string(),
        None => (i + 1).to_string(),
    }
}

/// A paragraph with nothing in it but space.
fn is_blank(block: &Block) -> bool {
    matches!(block, Block::Paragraph(runs) if runs.iter().all(|r| match r {
        Inline::LineBreak => true,
        Inline::Text(t) => t.trim().is_empty(),
        _ => false,
    }))
}

/// A picture alone in its paragraph or with no caption, as a picture.
fn lone_picture(block: Block) -> Block {
    match block {
        Block::Paragraph(runs) => {
            let mut shown = runs.iter().filter(|r| match r {
                Inline::Text(t) => !t.trim().is_empty(),
                Inline::LineBreak => false,
                _ => true,
            });
            match (shown.next(), shown.next()) {
                (Some(Inline::Picture(p)), None) => Block::Picture(p.clone()),
                _ => Block::Paragraph(runs),
            }
        }
        Block::Figure {
            content,
            caption: None,
            ..
        } => lone_picture(*content),
        other => other,
    }
}

/// Things side by side, `columns` in a row.
fn row_of(cells: Vec<Cell>, columns: usize, widths: Vec<f64>) -> Table {
    let one_row = columns == cells.len() && widths.len() == columns;
    Table {
        widths: if one_row { widths } else { Vec::new() },
        align: vec![Align::Auto; columns],
        rows: cells.chunks(columns).map(<[Cell]>::to_vec).collect(),
        beside: true,
        ..Table::default()
    }
}

/// The share of the text's width that a picture has, which its place in a
/// row then gives it.
fn share_of(block: &mut Block) -> Option<f64> {
    let picture = match block {
        Block::Picture(p) => p,
        Block::Figure { content, .. } => return share_of(content),
        _ => return None,
    };
    match picture.width {
        Some(Width::Percent(w)) => {
            picture.width = None;
            Some(w / 100.0)
        }
        _ => None,
    }
}

fn unaligned(block: Block) -> Vec<Block> {
    match block {
        Block::Aligned(_, inner) => inner,
        other => vec![other],
    }
}

/// Blocks as one line of runs.
fn flatten(blocks: Vec<Block>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for b in blocks.into_iter().flat_map(unaligned) {
        let runs = match b {
            Block::Paragraph(runs) => runs,
            Block::Picture(p) => vec![Inline::Picture(p)],
            Block::Math { typst, .. } => vec![Inline::Math(typst)],
            Block::Heading { body, .. } => body,
            Block::List { items, .. } => flatten(items.into_iter().flatten().collect()),
            Block::Quote(inner) | Block::Boxed(_, inner) => flatten(inner),
            _ => continue,
        };
        if !out.is_empty() {
            out.push(Inline::Text(" ".into()));
        }
        out.extend(runs);
    }
    out
}

fn add(marks: &mut Vec<Mark>, mark: Mark) {
    if !marks.contains(&mark) {
        marks.push(mark);
        // The order Word import has them in, so that neighbours join.
        marks.sort_by_key(|m| *m == Mark::Strong);
    }
}

/// Which kind of float `inside` would be, when it has one caption that says
/// so. In a box and the like nothing floats.
fn captioned_as(inside: &str) -> Option<&'static str> {
    let (_, after) = inside.split_once("\\captionof{")?;
    let kind = ["figure", "table"]
        .into_iter()
        .find(|k| after.starts_with(&format!("{k}}}")))?;
    (!after.contains("\\caption")).then_some(kind)
}

/// The name in `{\name}` or `\name`.
fn bare(name: &str) -> String {
    name.trim().trim_start_matches('\\').trim().to_string()
}

/// A macro's body with its arguments in place of `#1` and the like.
fn fill(body: &str, given: &[String]) -> String {
    let mut out = String::new();
    // A command at the end must not take in the letters that follow.
    let close = |out: &mut String| {
        let word = out.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        if word.len() < out.len() && word.ends_with('\\') {
            out.push(END);
        }
    };
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '#' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('#') => out.push('#'),
            Some(d) => {
                let at = d.to_digit(10).unwrap_or(0) as usize;
                if let Some(text) = at.checked_sub(1).and_then(|at| given.get(at)) {
                    out.push_str(text);
                    close(&mut out);
                }
            }
            None => {}
        }
    }
    close(&mut out);
    out
}

/// A colour in one of xcolor's models, as six hexadecimal digits.
fn colour(model: &str, value: &str) -> Option<String> {
    let parts: Vec<f64> = value
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let rgb = match (model.trim(), parts.as_slice()) {
        ("HTML", _) => {
            let v = value.trim().to_ascii_lowercase();
            return (v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit())).then_some(v);
        }
        ("rgb", [r, g, b]) => [byte(*r), byte(*g), byte(*b)],
        ("RGB", [r, g, b]) => [byte(r / 255.0), byte(g / 255.0), byte(b / 255.0)],
        ("gray", [v]) => [byte(*v); 3],
        ("cmyk", [c, m, y, k]) => [c, m, y].map(|v| byte((1.0 - v) * (1.0 - k))),
        _ => return None,
    };
    Some(rgb.iter().map(|b| format!("{b:02x}")).collect())
}

fn centimetres(length: &str) -> Option<f64> {
    let length = length.trim();
    let at = length.find(|c: char| c.is_ascii_alphabetic())?;
    let n: f64 = length[..at].trim().parse().ok()?;
    Some(match &length[at..] {
        "cm" => n,
        "mm" => n / 10.0,
        "in" | "truein" => n * 2.54,
        "pt" => n / 72.27 * 2.54,
        "bp" => n / 72.0 * 2.54,
        "em" => n * 0.35,
        _ => return None,
    })
}

/// Code without the commands that colour it.
fn uncoloured(text: &str) -> String {
    let mut out = String::new();
    let mut input = Input::new(text);
    while let Some(c) = input.next() {
        match c {
            '\\' => {
                let mut name = String::new();
                while let Some(c) = input.peek().filter(char::is_ascii_alphabetic) {
                    name.push(c);
                    input.next();
                }
                if name.is_empty() {
                    out.extend(input.next());
                } else if let Some(symbol) = lookup(SYMBOLS, &name) {
                    out.push_str(symbol);
                    if input.starts_with("{}") {
                        input.up_to("{}");
                    }
                }
            }
            '{' | '}' => {}
            c => out.push(c),
        }
    }
    out
}

fn clean_url(url: &str) -> String {
    let url = url.replace(['\n', '\r'], "");
    let mut out = String::new();
    let mut chars = url.trim().chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|n| "%#&_~{}".contains(*n)) {
            continue;
        }
        out.push(c);
    }
    out
}

fn units(text: &str) -> String {
    let mut out = String::new();
    let mut input = Input::new(text);
    let mut per = false;
    while let Some(c) = input.next() {
        match c {
            '\\' => {
                let name = input.name(false);
                match name.as_str() {
                    "per" => per = true,
                    "squared" | "square" => out.push('²'),
                    "cubed" | "cubic" => out.push('³'),
                    "," | " " | ";" => out.push(' '),
                    "tothe" => out.extend(input.group().chars().map(superscript)),
                    name => {
                        let unit = lookup(UNITS, name).unwrap_or_default();
                        let prefix = input_prefix(&out);
                        if per {
                            out.push('/');
                        } else if !out.is_empty() && !prefix {
                            out.push(' ');
                        }
                        per = false;
                        out.push_str(if unit.is_empty() { name } else { unit });
                        if PREFIXES.contains(&name) {
                            // Joined to the unit that comes next.
                            out.push(JOINT);
                        }
                    }
                }
            }
            '.' | '~' => out.push(' '),
            '^' => out.extend(input.group().chars().map(superscript)),
            '{' | '}' => {}
            c => out.push(c),
        }
    }
    out.replace(JOINT, "").replace(" /", "/").trim().to_string()
}

const PREFIXES: &[&str] = &[
    "pico", "nano", "micro", "milli", "centi", "deci", "hecto", "kilo", "mega", "giga", "tera",
    "peta", "kibi", "mebi", "gibi",
];
const JOINT: char = '\u{2}';

fn input_prefix(out: &str) -> bool {
    out.ends_with([JOINT, '²', '³']) && !out.ends_with(['²', '³'])
}

fn superscript(c: char) -> char {
    match c {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        '-' | '−' => '⁻',
        '+' => '⁺',
        c => c,
    }
}

/// A box with a tick in it among words, as Quoin writes one.
const CROSSED: &str = "{\\rlap{$\\checkmark$}$\\square$}";

/// The sign that `\\labelitemi` draws, where Quoin's settings have it.
fn bullet(drawn: &str) -> Option<char> {
    const SIGNS: [(&str, char); 7] = [
        ("\\textendash", '–'),
        ("--", '–'),
        ("\\blacksquare", '▪'),
        ("\\circ", '○'),
        ("\\checkmark", '✓'),
        ("\\rightarrow", '→'),
        ("\\to", '→'),
    ];
    let known = SIGNS.iter().find(|(name, _)| drawn.contains(name));
    known.map(|(_, sign)| *sign)
}
