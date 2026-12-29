// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads rich text files, `.rtf` (issue #575).
//!
//! Rich text says what a Word file does in the words of thirty years ago. So
//! it is made into the parts of one, in memory, and [`crate::docx`] reads
//! that, as [`crate::odt`] does with LibreOffice's files.

mod finish;
mod letters;
mod lists;
mod look;
mod maths;
mod pages;
mod pictures;
mod story;
mod tokens;
mod words;

use letters::{PICTURES, of_page, page_of};
use lists::{Lists, Numbered};
use look::{Known, Para, Run, Style};
use maths::Element;
use pages::Pages;
use pictures::{Picture, Shape};
use story::{Bit, Piece, RowLook, Story};
use tokens::{Token, Tokens};

use crate::odt::write::Parts;

const NOT_ONE: &str = "That file is not rich text (.rtf), or it is damaged. Open it in the program that made it, save it again, and import that.";

/// More groups inside each other than any file has.
const DEEPEST: usize = 1_000;

/// The rich text in `bytes`, as a Word file.
pub(crate) fn as_word(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if !bytes.trim_ascii_start().starts_with(b"{\\rtf") {
        return Err(NOT_ONE.into());
    }
    let mut reader = Reader::new();
    let mut tokens = Tokens::new(bytes);
    loop {
        if reader.to() == To::Picture
            && let Some(picture) = &mut reader.picture
        {
            tokens.picture(&mut picture.bytes, &mut picture.half);
        }
        let Some(token) = tokens.next() else { break };
        if !reader.read(token) {
            break;
        }
        if reader.frames.len() > DEEPEST {
            return Err(NOT_ONE.into());
        }
    }
    reader.done()
}

/// Where words go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum To {
    /// The text being read, which is that of the document or of a part.
    #[default]
    Text,
    Nothing,
    Fonts,
    Colours,
    Styles,
    /// The table of lists, and what the text calls each.
    Lists,
    /// What a field is for.
    Instruction,
    Picture,
    Shape,
    Maths,
    /// How an older file numbers a paragraph.
    Numbered,
    Say(Said),
}

/// A few words that say something about what they are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Title,
    Author,
    BookmarkStart,
    BookmarkEnd,
    IndexEntry,
    LevelShape,
    Before,
    After,
    /// The number or sign that the file shows for a list.
    Shown,
    Name,
    Value,
    Reviewer,
    CommentRef,
    CommentDate,
    CommentStart,
    CommentEnd,
}

/// What a group began, for its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Began {
    Styles,
    /// One of them.
    Style,
    Field,
    Instruction,
    Say(Said),
    Note,
    Edge(&'static str, &'static str),
    Comment,
    Picture,
    Shape,
    ShapeText,
    Numbered,
    List,
    ListName,
    Level,
    Element,
    Maths,
    Other,
}

#[derive(Debug, Clone, Default)]
struct State {
    run: Run,
    para: Para,
    /// How many letters stand for one from Unicode, for older programs.
    instead: usize,
    to: To,
    numbered: Option<Numbered>,
    /// What the style of the paragraph gave its words.
    given: Option<Run>,
}

#[derive(Debug, Default)]
struct Frame {
    state: State,
    began: Option<Began>,
    /// `\*` has just been read: what comes is left out if it isn't known.
    star: bool,
    started: bool,
}

#[derive(Debug, Default)]
struct Comment {
    id: i32,
    author: String,
    date: String,
    pieces: Vec<Piece>,
}

#[derive(Default)]
struct Reader {
    frames: Vec<Frame>,
    known: Known,
    /// The code page of the file.
    page: i32,
    from_mac: bool,
    lists: Lists,
    parts: Parts,
    stories: Vec<Story>,
    /// Bytes whose letters are not known until all of them are there.
    bytes: Vec<u8>,
    /// How many letters are still to be left out.
    skip: usize,
    /// The first half of a letter that Unicode has two numbers for.
    high: Option<u16>,
    said: String,
    font: i32,
    rgb: [Option<i32>; 3],
    style: (i32, Style),
    /// The instruction of each open field.
    fields: Vec<String>,
    picture: Option<Picture>,
    shapes: Vec<Shape>,
    maths: Vec<Element>,
    /// The signs that the file shows for the list that comes, and whether it
    /// shows any.
    shown: Option<String>,
    shows: bool,
    list: (i32, Vec<lists::Level>),
    named: lists::Named,
    /// Rows, those of tables in tables apart.
    rows: [RowLook; 2],
    cell: story::CellLook,
    line: words::At,
    /// What is said of the tab whose place comes next.
    tab: look::Tab,
    in_inner_row: bool,
    whole: Pages,
    pages: Pages,
    /// Headers and footers: the part that each is.
    edges: Vec<(&'static str, String, Vec<Piece>)>,
    /// Footnotes, and those for the end.
    notes: [Vec<Vec<Piece>>; 2],
    at_end: Vec<bool>,
    comments: Vec<Comment>,
    comment: Comment,
    title: String,
    author: String,
    faces: bool,
    hyphens: bool,
    whole_words: bool,
    tracked: bool,
}

impl Reader {
    fn new() -> Self {
        let mut reader = Self::default();
        reader.known.plain = Run::usual();
        reader.frames.push(Frame {
            state: State {
                run: Run::usual(),
                instead: 1,
                ..State::default()
            },
            ..Frame::default()
        });
        reader
    }

    fn frame(&mut self) -> &mut Frame {
        if self.frames.is_empty() {
            self.frames.push(Frame::default());
        }
        let last = self.frames.len() - 1;
        &mut self.frames[last]
    }

    fn state(&mut self) -> &mut State {
        &mut self.frame().state
    }

    fn to(&self) -> To {
        self.frames.last().map_or(To::Text, |f| f.state.to)
    }

    fn story(&mut self) -> &mut Story {
        if self.stories.is_empty() {
            self.stories.push(Story::default());
        }
        let last = self.stories.len() - 1;
        &mut self.stories[last]
    }

    /// Reads one more. Answers whether there may be more after it.
    fn read(&mut self, token: Token) -> bool {
        if !matches!(token, Token::Byte(_)) {
            self.flush();
        }
        // Those that stand for the letter just read.
        if self.skip > 0 {
            match token {
                Token::Open | Token::Close => self.skip = 0,
                _ => {
                    self.skip -= 1;
                    return true;
                }
            }
        }
        match token {
            Token::Open => self.open(),
            Token::Close => return self.close(),
            Token::Word(name, number) => self.word(name, number),
            Token::Sign(sign) => self.sign(sign),
            Token::Byte(byte) => self.bytes.push(byte),
            Token::Data(data) => {
                if self.to() == To::Picture
                    && let Some(picture) = &mut self.picture
                {
                    picture.bytes = data.to_vec();
                }
            }
        }
        true
    }

    fn open(&mut self) {
        let in_styles = self.frame().began == Some(Began::Styles);
        let mut state = self.state().clone();
        if in_styles {
            self.style = (0, Style::default());
            state.run = self.known.plain.clone();
            state.para = Para::default();
        }
        self.frames.push(Frame {
            state,
            began: in_styles.then_some(Began::Style),
            ..Frame::default()
        });
    }

    fn close(&mut self) -> bool {
        self.high = None;
        // The first is that of the file.
        if self.frames.len() > 1
            && let Some(Frame {
                state,
                began: Some(began),
                ..
            }) = self.frames.pop()
        {
            self.finish(began, state);
        }
        self.frames.len() > 1
    }

    /// Reads the bytes that have come as letters.
    fn flush(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.bytes);
        let to = self.to();
        if to == To::Nothing || to == To::Picture {
            return;
        }
        let font = match to {
            To::Fonts => self.font,
            _ => self.state().run.font,
        };
        let (page, pictures) = match self.known.fonts.get(&font) {
            Some((_, page, pictures)) => (page.unwrap_or(self.page), *pictures),
            None => (self.page, false),
        };
        if pictures && to == To::Text {
            for byte in bytes {
                self.picture_letter(u32::from(byte) | 0xf000);
            }
            return;
        }
        let (text, _) = of_page(page).decode_without_bom_handling(&bytes);
        self.letters(&text);
    }

    /// A letter of a font whose letters are pictures.
    fn picture_letter(&mut self, code: u32) {
        if code == 0xf020 {
            return self.letters(" ");
        }
        let font = self.state().run.font;
        let name = self.known.font(font).unwrap_or_default();
        let name = crate::odt::write::escaped(&name);
        self.inside(format!("<w:sym w:font=\"{name}\" w:char=\"{code:04X}\"/>"));
    }

    /// Puts what is no word in a run of its own.
    fn inside(&mut self, xml: String) {
        if self.to() == To::Text {
            let run = self.state().run.clone();
            self.story().bits.push(Bit::In(run, xml));
        }
    }

    fn beside(&mut self, xml: String) {
        if self.to() == To::Text {
            self.story().bits.push(Bit::Beside(xml));
        }
    }

    fn letters(&mut self, text: &str) {
        match self.to() {
            To::Text => {
                let run = self.state().run.clone();
                self.tracked |= run.deleted;
                self.story().words(&run, text);
            }
            To::Fonts => {
                let font = self.font;
                let (name, ..) = self.known.fonts.entry(font).or_default();
                // Its end, and some files end each with a new line.
                name.extend(text.chars().filter(|c| *c != ';' && !c.is_control()));
            }
            To::Colours => {
                for _ in text.matches(';') {
                    let rgb = std::mem::take(&mut self.rgb);
                    let said = rgb.iter().any(Option::is_some);
                    let [r, g, b] = rgb.map(|c| c.unwrap_or(0).clamp(0, 255));
                    let colour = said.then(|| format!("{r:02X}{g:02X}{b:02X}"));
                    self.known.colours.push(colour);
                }
            }
            To::Styles => self.style.1.name.push_str(text),
            To::Instruction => {
                if let Some(instruction) = self.fields.last_mut() {
                    instruction.push_str(text);
                }
            }
            To::Maths => {
                if let Some(element) = self.maths.last_mut() {
                    element.text.push_str(text);
                }
            }
            To::Say(_) => self.said.push_str(text),
            To::Nothing | To::Lists | To::Picture | To::Shape | To::Numbered => {}
        }
    }

    /// A letter by its number in Unicode.
    fn letter(&mut self, number: i32) {
        self.skip = self.state().instead;
        let code = if number < 0 { number + 65_536 } else { number };
        let Ok(code) = u32::try_from(code) else {
            return;
        };
        let unit = u16::try_from(code).ok();
        if let Some(high) = unit.filter(|u| (0xd800..0xdc00).contains(u)) {
            self.high = Some(high);
            return;
        }
        if let Some(pair) = self.high.take().zip(unit) {
            let whole = char::decode_utf16([pair.0, pair.1]).next();
            if let Some(Ok(c)) = whole {
                return self.letters(c.encode_utf8(&mut [0; 4]));
            }
        }
        if (0xf000..=0xf0ff).contains(&code) && self.to() == To::Text {
            return self.picture_letter(code);
        }
        if let Some(c) = char::from_u32(code) {
            self.letters(c.encode_utf8(&mut [0; 4]));
        }
    }

    fn sign(&mut self, sign: u8) {
        match sign {
            b'*' => {
                self.frame().star = true;
                return;
            }
            b'~' => self.letters("\u{a0}"),
            b'-' => self.letters("\u{ad}"),
            b'_' => self.letters("\u{2011}"),
            b'\r' | b'\n' => self.end_paragraph(),
            b'\t' => self.inside("<w:tab/>".into()),
            b'{' | b'}' | b'\\' => self.bytes.push(sign),
            b':' if self.to() == To::Say(Said::IndexEntry) => self.said.push(':'),
            _ => {}
        }
        self.frame().started = true;
    }

    /// The paragraph as it is now, with the list it is in.
    fn paragraph(&mut self) -> Para {
        let mut para = self.state().para.clone();
        let shown = self.shown.take();
        if let Some(numbered) = self.state().numbered.clone()
            && (shown.is_some() || !self.shows)
        {
            let set_in = (para.left, para.first);
            let list = self
                .lists
                .older(&numbered, shown.as_deref().unwrap_or(""), set_in);
            para.list = Some((list, 0));
        }
        if self.from_mac {
            // It writes those that it has anyway, and those of its lists.
            let usual = |t: &look::Tab| t.at % 560 == 0 || t.at % 720 == 0;
            if para.list.is_some() || para.tabs.iter().all(usual) {
                para.tabs.clear();
            }
        }
        para
    }

    fn end_paragraph(&mut self) {
        if self.to() == To::Text {
            let para = self.paragraph();
            self.story().end_paragraph(&para);
        }
    }

    fn set_font_letters(&mut self, charset: i32) {
        let font = self.font;
        let (_, page, pictures) = self.known.fonts.entry(font).or_default();
        *page = page_of(charset);
        *pictures = charset == PICTURES;
    }
}
