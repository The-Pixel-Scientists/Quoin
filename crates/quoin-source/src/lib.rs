//! Quoin's source mapper.
//!
//! Quoin edits Typst source directly. This crate reads a Typst file, splits
//! it into blocks, and decides which parts the visual editor owns (the house
//! subset, see `docs/HOUSE-SUBSET.md`) and which are locked. Edits become
//! small text patches. Nothing outside a patch's range ever changes, so a
//! file opened and saved without edits is byte-for-byte the same.

use std::collections::HashMap;
use std::ops::Range;

use typst_syntax::{LinkedNode, Source, SyntaxKind, SyntaxNode, parse};

mod beside;
mod blanks;
mod by_hand;
pub use by_hand::{ByHand, CONTENTS, Meant};
mod captions;
mod cases;
mod cell_lists;
pub use beside::{MOST_BESIDE, MOST_PICTURES, NewPicture, RowChange};
mod bibliography;
pub use bibliography::{Listing, PageSets, Reads, names_file, reads};
pub use blanks::{BLANK, BOX_HIGH, DOTS, MOST_BLANKS, TO_RIGHT, empty_box, is_dots};
mod clip;
mod code;
pub use clip::is_plain_equation;
mod counting;
mod cut;
pub use counting::{Counting, counting_at_start};
mod data;
pub use data::{
    ChartKind, DATA_FILE, DATA_FUNCTIONS, DataItem, DataUse, EACH_FUNCTION, LINES_FUNCTION,
    NumberStyle, Row,
};
mod entries;
mod find;
pub use find::{Apart, Counts};
mod frame_looks;
pub use frame_looks::{Border, Colour, FramePicture, Holds, Look};
mod frames;
mod steps;
mod stories;
pub use frames::{FRAMES_FILE, FRAMES_TYPST, FrameCall, Geometry, Layer};
mod groups;
pub use code::{code_lines, code_words};
pub use groups::{COLUMNS, EVEN_COLUMNS, TOGETHER, TOGETHER_FITS, round_blocks};
mod held;
pub use held::{Named, files_named, named_in, names_used};
mod highlight;
pub use highlight::{Token, highlight};
mod items;
mod kinds;
mod labels;
pub use items::{CLAUSES, ITEMS, ItemNumber};
pub use labels::{Counted, Nameless, Target};
mod insert;
mod many;
mod marks;
mod middle;
mod moves;
mod notes;
mod notes_again;
pub use notes::Note;
pub use notes_again::NoteAgain;
mod order;
pub use order::Ordered;
mod own_styles;
pub use own_styles::{
    LEVEL, OwnStyle, PLAIN, STYLES_FILE, StyleLook, StyleSide, own_styles, style_label, style_name,
    with_next, with_style,
};
mod papers;
mod pictures;
mod pieces;
pub use pieces::{APPENDIX, DEEPEST, Listed, NextPage};
mod across;
mod pour;
mod quotes;
mod reading;
mod redline;
pub use redline::{Change, Did, Part, Redline, What, redline};
mod retemplate;
pub use retemplate::{Stays, Switch, names_in, styles_joined};
mod sections;
pub use sections::{Place, Section};
mod slots;
pub use slots::{Slot, SlotDecl, SlotKind};
mod prompts;
mod restarts;
pub use restarts::Restart;
mod reviewed;
pub use reviewed::{
    Act, Found, LineKind, NOT_HERE, Paragraph, Proposal, Reviewed, Spot, THING, Take, Why, Written,
    come_home,
};
mod running;
mod settings;
mod sides;
mod spoken;
mod styles;
mod tabs;
mod ticks;
mod title;
mod turned;
pub use across::Across;
pub use cases::Case;
pub use entries::{Entry, EntryUse, INDEX_FILE, INDEX_TYPST, MARKS};
pub use insert::{
    MOST_CELLS, described_picture_markup, month_markup, picture_markup, signing_markup,
    table_markup,
};
pub use marks::{Dressing, Language};
pub use papers::{MOST_PAPERS, Papers, papers_markup};
pub use pictures::{PictureLook, PictureUse, Stands};
pub use reading::PhraseError;
pub use running::{Behind, Frame, Running, Side};
pub use settings::{
    CAPTIONS_ABOVE, CHAPTERS, CHAPTERS_RIGHT, DocSettings, HEADING_LINES, LONG_TABLES, quote,
};
pub use spoken::spoken;
pub use styles::{Style, Styles};
mod table;
pub use table::{
    CellBlock, CellWords, CellsChange, LIGHT_WORDS, Lines, Room, Shades, TableChange, is_dark, pale,
};
pub use turned::Way;
mod unnumbered;
mod view;
mod wide;
pub use tabs::{TAB, with_tabs};
pub use ticks::with_ticks;
pub use unnumbered::{UNNUMBERED, unnumbered_rule};
pub use view::{Arg, BlockKindView, BlockView, Inline, ItemSign, Mark};
pub use wide::{ROWS_ACROSS, TITLE_ACROSS};

/// Functions the editor understands when called from markup, beyond any a
/// template adds for its own slots and frames.
pub const HOUSE_FUNCTIONS: &[&str] = &[
    "footnote",
    "cite",
    "ref",
    "link",
    "figure",
    "table",
    "table.cell",
    "table.header",
    "table.footer",
    "table.hline",
    "table.vline",
    "image",
    "emph",
    "strong",
    "underline",
    "strike",
    "highlight",
    "smallcaps",
    "sub",
    "super",
    "quote",
    "linebreak",
    "pagebreak",
    "line",
    "colbreak",
    "h",
    "v",
    "lorem",
    "heading",
    "align",
    "outline",
    "bibliography",
    "rgb",
    "luma",
    "cmyk",
    // Simple layout and styling that wraps prose (#58).
    "block",
    "box",
    "grid",
    "grid.cell",
    "columns",
    "place",
    "stack",
    "pad",
    "text",
    // Of the words of a title only, and to turn those of a cell; see
    // `owned_expr`.
    "title",
    "rotate",
    // Live data from files in the document's folder (#27).
    "data-value",
    "data-table",
    "data-chart",
    "data-each",
    // Words marked for the index and the glossary, and the two lists (#307).
    "index-mark",
    "glossary-mark",
    "index-list",
    "glossary-list",
];

/// Bare names the editor accepts as argument values: figure kinds and
/// alignments.
pub const HOUSE_VALUES: &[&str] = &[
    "table", "image", "raw", "top", "bottom", "left", "right", "center", "horizon", "start", "end",
    "black", "gray", "silver", "white", "navy", "blue", "aqua", "teal", "eastern", "purple",
    "fuchsia", "maroon", "red", "orange", "yellow", "olive", "green", "lime", "ltr", "rtl", "ttb",
    "btt",
];

/// What makes a colour that may be part of a frame's line.
const COLOURS: &[&str] = &["rgb", "luma", "cmyk"];

/// Symbol and emoji modules whose fields are owned when written in markup,
/// such as `#sym.arrow`.
const SYMBOL_MODULES: &[&str] = &["sym", "emoji"];

/// Settings that change what the editor owns.
#[derive(Debug, Clone)]
pub struct Config {
    /// Extra names the editor may own, such as a template's `slot` and
    /// `frame` functions, or a value used as text like `#product-name`.
    pub template_functions: Vec<String>,
    /// Also own calls to names the document defines with `#let` or imports
    /// from a file in its own folder. On by default.
    pub infer_local: bool,
    /// The template's paragraph styles: functions that take one content
    /// block and style a whole paragraph, such as `#note[...]` (#17).
    pub paragraph_styles: Vec<String>,
    /// The template's character styles: functions that style a run of
    /// text inside a paragraph, such as `#term[...]`.
    pub character_styles: Vec<String>,
    /// The template's prompts: functions that take one content block that
    /// says what to write there, such as `#prompt[...]` (#363).
    pub prompts: Vec<String>,
    /// Which of the template's paragraph styles comes after which, or
    /// [`PLAIN`], where that is not the same one again (#520).
    pub next_styles: Vec<(String, String)>,
    /// Those of them the document made for itself, and how each looks.
    pub own_styles: Vec<OwnStyle>,
    /// The template's slots, in its order (#30).
    pub slots: Vec<SlotDecl>,
    /// How numbered lists count where the file starts (#257).
    pub counting: Counting,
    /// The template, or the main file of a chapter, has the pages in columns.
    pub columns: bool,
    /// How many times as wide as it is high each picture is, by its path as
    /// written, where that is known (#514).
    pub shapes: HashMap<String, f64>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            template_functions: Vec::new(),
            infer_local: true,
            paragraph_styles: Vec::new(),
            character_styles: Vec::new(),
            prompts: Vec::new(),
            next_styles: Vec::new(),
            own_styles: Vec::new(),
            slots: Vec::new(),
            counting: Counting::default(),
            columns: false,
            shapes: HashMap::new(),
        }
    }
}

/// A declaration file could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclarationError(pub String);

impl Config {
    /// Add the names a module defines with top-level `#let`. Call this with
    /// each file in the document's folder that the document imports with
    /// `*`, since those names are not visible from the document itself.
    pub fn add_module_names(&mut self, module_source: &str) {
        for name in local_names(&parse(module_source)) {
            if !self.template_functions.contains(&name) {
                self.template_functions.push(name);
            }
        }
    }

    /// Add the names declared in a TOML file: a document's `quoin.toml`
    /// (an `[editor]` table) or a Typst package's `typst.toml` (a
    /// `[tool.quoin]` table). Both take `functions` and `values`, each a
    /// list of names. A file with neither table adds nothing.
    ///
    /// `paragraph-styles` and `character-styles` name the template's styles
    /// (#17), `next-styles` which of them comes after which (#520), and
    /// `prompts` those that say what to write (#363). Each is
    /// a function too, so it is also owned. `slots`
    /// lists the template's slots (#30), which a document fills by calling
    /// `slot`, so that is owned with them.
    pub fn add_declarations(&mut self, toml_text: &str) -> Result<(), DeclarationError> {
        let doc: toml::Table = toml_text
            .parse()
            .map_err(|e: toml::de::Error| DeclarationError(e.to_string()))?;
        let table = doc
            .get("editor")
            .or_else(|| doc.get("tool").and_then(|t| t.get("quoin")))
            .and_then(|t| t.as_table());
        let Some(table) = table else { return Ok(()) };
        if let Some(list) = table.get("slots") {
            for slot in slots::declared(list)? {
                if !self.slots.iter().any(|s| s.name == slot.name) {
                    self.slots.push(slot);
                }
            }
            if !self.template_functions.iter().any(|f| f == "slot") {
                self.template_functions.push("slot".into());
            }
        }
        if let Some(list) = table.get("next-styles") {
            let list = list.as_table().ok_or_else(|| {
                DeclarationError("`next-styles` must say a style for each style".into())
            })?;
            for (name, next) in list {
                let next = next
                    .as_str()
                    .ok_or_else(|| DeclarationError("`next-styles` must hold only names".into()))?;
                self.next_styles.retain(|(s, _)| s != name);
                self.next_styles.push((name.clone(), next.to_string()));
            }
        }
        for key in [
            "functions",
            "values",
            "paragraph-styles",
            "character-styles",
            "prompts",
        ] {
            let Some(v) = table.get(key) else { continue };
            let list = v
                .as_array()
                .ok_or_else(|| DeclarationError(format!("`{key}` must be a list of names")))?;
            for item in list {
                let name = item
                    .as_str()
                    .ok_or_else(|| DeclarationError(format!("`{key}` must hold only names")))?;
                if !self.template_functions.iter().any(|f| f == name) {
                    self.template_functions.push(name.to_string());
                }
                let styles = match key {
                    "paragraph-styles" => &mut self.paragraph_styles,
                    "character-styles" => &mut self.character_styles,
                    "prompts" => &mut self.prompts,
                    _ => continue,
                };
                if !styles.iter().any(|f| f == name) {
                    styles.push(name.to_string());
                }
            }
        }
        Ok(())
    }
}

/// What a block is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// Prose: text with inline markup.
    Paragraph,
    /// A heading of the given level.
    Heading(u8),
    /// A bullet list item.
    ListItem,
    /// An item of a list to tick off, `- ☐ Words`, and whether it is ticked.
    TickItem(bool),
    /// A numbered list item.
    EnumItem,
    /// A term list item.
    TermItem,
    /// Paragraph breaks and other whitespace between blocks.
    Break,
    /// A comment, kept as written.
    Comment,
    /// Source the editor does not own. Shown as a chip, never rewritten.
    Locked,
}

impl BlockKind {
    /// Whether the editor owns this block.
    pub fn is_owned(&self) -> bool {
        !matches!(self, BlockKind::Locked)
    }
}

/// One block of the document, with its byte range in the source.
#[derive(Debug, Clone)]
pub struct Block {
    pub kind: BlockKind,
    pub range: Range<usize>,
    /// Locked pieces inside an owned block, such as an unknown function
    /// call in a paragraph. Shown as inline chips.
    pub locked: Vec<Range<usize>>,
    /// How deeply a list, numbered list or term item is nested: 0 at the
    /// top level. Always 0 for other blocks.
    pub depth: usize,
}

/// A text replacement: put `text` where `range` was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    pub range: Range<usize>,
    pub text: String,
}

/// Why an edit was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// The position or range is outside the document.
    OutOfBounds,
    /// The position or range touches locked source.
    Locked,
    /// The range crosses from one block into another.
    CrossesBlocks,
    /// The block is not the kind this edit needs.
    WrongKind,
    /// Text for `insert_text` may not hold a line break.
    LineBreak,
    /// The heading level must be 1 to 6.
    BadLevel,
    /// The patched source has new syntax errors.
    BreaksSyntax,
    /// The patch changed locked source.
    ChangesLocked,
    /// The block spans more than one line, so it can't become a heading or
    /// list item without changing its meaning.
    MultiLine,
    /// There is no owned block of the right kind next to this one.
    NoNeighbour,
    /// Merged cells of the table are in the way.
    Merged,
    /// Cells of a table's header cannot be one with those under it.
    AcrossHeader,
    /// More rows of cells than are left in a table's footer.
    PastFooter,
    /// A label name may hold letters, digits, `-`, `_`, `:` and `.`, and
    /// may not start with a digit or end with `.` or `:`.
    BadName,
    /// Another label has that name, or the block has a name already.
    NameTaken,
    /// The letters to change are partly formatted and partly not.
    PartlyFormatted,
    /// The template declares no style of that name and kind.
    UnknownStyle,
    /// Neither the template nor the document has a slot of that name.
    UnknownSlot,
    /// There is nothing in that place to put in a slot.
    NothingToMove,
    /// The range holds the start of a slot, so it is in more than one.
    SeveralSlots,
    /// What follows the citation is more than words, such as a symbol.
    WordsByHand,
    /// Another file has lists count in a way that cannot be set again here.
    CountingElsewhere,
    /// A page cannot start in that slot, which may be a box on the page.
    PageBreakInSlot,
    /// The headings are lettered already, here or further down.
    LetteredAlready,
    /// It can't go in what is at this place, such as a box.
    NotHere,
    /// The block has a name that references use, which a title cannot have.
    Referred,
    /// The table has more rows than fit on a page, and it has to.
    TooLong,
}

/// Byte counts for owned and locked source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Coverage {
    pub owned: usize,
    pub locked: usize,
}

impl Coverage {
    /// Share of bytes the editor owns, from 0 to 1.
    pub fn owned_share(&self) -> f64 {
        let total = self.owned + self.locked;
        if total == 0 {
            1.0
        } else {
            self.owned as f64 / total as f64
        }
    }
}

/// An open Typst document.
#[derive(Debug, Clone)]
pub struct Document {
    /// Text and syntax tree, kept together so edits can reparse only the
    /// part that changed.
    src: Source,
    blocks: Vec<Block>,
    /// The boxes round several blocks, in source order.
    groups: Vec<groups::Group>,
    config: Config,
}

/// The most figures a number that starts a list item has. More are a year or
/// an amount.
const MOST_FIGURES: usize = 3;

/// What a space typed after `typed` makes of the signs at its end, as in most
/// word processors: how many bytes of them go, and what comes instead. At the
/// start of a paragraph `-`, `+`, `*`, `1.` or `1)` starts a list (#122) and
/// `#`, `##` and so on a heading (#269). Two hyphens with a space on each side
/// are a dash, three dots an ellipsis and `1/2` a half, unless they are in
/// code or maths, which never come here.
fn signs(typed: &str, paragraph: bool) -> Option<(usize, String)> {
    let plain = typed.replace('\\', "");
    if paragraph && !plain.is_empty() {
        let number = plain.strip_suffix('.').unwrap_or_default();
        let all = |sign: u8| plain.bytes().all(|c| c == sign);
        let sign = match plain.as_str() {
            "-" | "*" => Some("- ".to_string()),
            "+" => Some("+ ".to_string()),
            // One that starts at another number says so.
            _ if is_number(number) => Some(match number.parse() {
                Ok(1_usize) | Err(_) => "+ ".to_string(),
                Ok(n) => format!("{n}. "),
            }),
            _ if counted(&plain).is_some() => Some("+ ".to_string()),
            // Markdown's sign, and Typst's own.
            _ if plain.len() <= 6 && (all(b'#') || all(b'=')) => {
                Some("=".repeat(plain.len()) + " ")
            }
            _ => None,
        };
        if let Some(sign) = sign {
            return Some((typed.len(), sign));
        }
    }
    let dots = typed.trim_end_matches(['.', '\\']);
    let tail = &typed[dots.len()..];
    if tail.replace('\\', "") == "..." && !tail.contains("\\\\") {
        return Some((tail.len(), "\u{2026} ".to_string()));
    }
    if let Some(fraction) = fraction(typed) {
        return Some(fraction);
    }
    let (before, hyphens) = two_hyphens(typed)?;
    before
        .ends_with(' ')
        .then(|| (hyphens, "\u{2013} ".to_string()))
}

/// The half, quarter or three quarters that `typed` ends with, as a word of
/// its own, in one letter. As in most word processors a date can look like
/// one, so there are only these (#500).
fn fraction(typed: &str) -> Option<(usize, String)> {
    let (top, bottom) = typed.rsplit_once('/')?;
    let top = top.strip_suffix('\\').unwrap_or(top);
    let before = top.strip_suffix(|c: char| c.is_ascii_digit())?;
    let sign = match (&top[before.len()..], bottom) {
        ("1", "2") => "\u{bd} ",
        ("1", "4") => "\u{bc} ",
        ("3", "4") => "\u{be} ",
        _ => return None,
    };
    let alone = before.is_empty() || before.ends_with([' ', '(', '\u{a0}']);
    alone.then(|| (typed.len() - before.len(), sign.to_string()))
}

fn is_number(typed: &str) -> bool {
    (1..=MOST_FIGURES).contains(&typed.len()) && typed.bytes().all(|c| c.is_ascii_digit())
}

/// How a list counts whose first item is typed as `typed`, in another way
/// than `1.`: its sign, and what is around it. `a.` could be somebody's name.
fn counted(typed: &str) -> Option<(char, &'static str, &'static str)> {
    let before = if typed.starts_with('(') { "(" } else { "" };
    let sign = typed.strip_prefix(before)?.strip_suffix(')')?;
    matches!(sign, "1" | "a" | "A" | "i" | "I").then_some((sign.chars().next()?, before, ")"))
}

/// Two hyphens as they are written when they are typed.
const TYPED: &str = "\\-\\-";

/// What is before the two hyphens that `typed` ends with, and how long they
/// are in the source.
fn two_hyphens(typed: &str) -> Option<(&str, usize)> {
    [TYPED, "-\\-", "\\--", "--"]
        .into_iter()
        .find_map(|h| Some((typed.strip_suffix(h)?, h.len())))
        .filter(|(before, _)| !before.ends_with('-'))
}

/// The dash that two hyphens between words are once the next word starts:
/// the long one, as in most word processors, or the short one between
/// figures, as in 1990--1995.
fn dash_between(typed: &str, next: char) -> Option<(usize, char)> {
    // Typst reads two without a backslash as a dash already, and it is not
    // one just typed.
    let before = typed.strip_suffix(TYPED)?;
    let word = before.rsplit(char::is_whitespace).next()?;
    // An address is words until the space after it.
    if word.contains([':', '/', '@']) || word.starts_with("www.") {
        return None;
    }
    let last = before.chars().next_back()?;
    let dash = match (last, next) {
        (l, n) if l.is_ascii_digit() && n.is_ascii_digit() => '\u{2013}',
        (l, n) if (l.is_alphanumeric() || l == ')') && n.is_alphanumeric() => '\u{2014}',
        _ => return None,
    };
    Some((TYPED.len(), dash))
}

impl Document {
    /// Parse `source` and map it into blocks.
    pub fn open(source: impl Into<String>, config: Config) -> Self {
        Self::from_source(Source::detached(source.into()), config)
    }

    /// Another document with the same settings and `source` in it.
    pub fn with_text(&self, source: impl Into<String>) -> Self {
        Self::open(source, self.config.clone())
    }

    fn from_source(src: Source, config: Config) -> Self {
        let root = src.root();
        let mut effective = config.clone();
        if config.infer_local {
            for name in local_names(root) {
                if !effective.template_functions.contains(&name) {
                    effective.template_functions.push(name);
                }
            }
        }
        let (mut blocks, groups) = map_blocks(root, &effective);
        restarts::join(&mut blocks, src.text());
        restarts::join_letters(&mut blocks, src.text());
        give_trailing_spaces(&mut blocks, src.text());
        give_leading_spaces(&mut blocks, src.text());
        if blocks.is_empty() {
            // A file with nothing in it is one empty line to write on.
            blocks.push(Block {
                kind: BlockKind::Break,
                range: 0..0,
                locked: Vec::new(),
                depth: 0,
            });
        }
        Self {
            src,
            blocks,
            groups,
            config,
        }
    }

    /// The current source text.
    pub fn source(&self) -> &str {
        self.src.text()
    }

    /// The blocks, in source order. Their ranges cover the whole source
    /// with no gaps or overlaps.
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The source written back out. Blocks are copied, never regenerated,
    /// so this equals the source until an edit is applied.
    pub fn to_source(&self) -> String {
        self.blocks
            .iter()
            .map(|b| &self.src.text()[b.range.clone()])
            .collect()
    }

    /// Number of syntax errors in the parsed source.
    pub fn error_count(&self) -> usize {
        count_errors(self.src.root())
    }

    /// Owned and locked byte counts. Inline chips count as locked.
    pub fn coverage(&self) -> Coverage {
        let mut c = Coverage::default();
        for b in &self.blocks {
            let len = b.range.len();
            if b.kind.is_owned() {
                let chips: usize = b.locked.iter().map(|r| r.len()).sum();
                c.owned += len - chips;
                c.locked += chips;
            } else {
                c.locked += len;
            }
        }
        c
    }

    /// The locked pieces of source, in order: whole locked blocks and
    /// inline chips.
    pub fn locked_texts(&self) -> Vec<&str> {
        let mut out = Vec::new();
        for b in &self.blocks {
            if b.kind.is_owned() {
                out.extend(b.locked.iter().map(|r| &self.src.text()[r.clone()]));
            } else {
                out.push(&self.src.text()[b.range.clone()]);
            }
        }
        out
    }

    fn block_at(&self, pos: usize) -> Option<(usize, &Block)> {
        self.blocks
            .iter()
            .enumerate()
            .find(|(_, b)| b.range.start <= pos && pos < b.range.end)
    }

    fn owned_block_for(&self, range: &Range<usize>) -> Result<&Block, EditError> {
        if range.start > range.end || range.end > self.src.text().len() {
            return Err(EditError::OutOfBounds);
        }
        if !self.src.text().is_char_boundary(range.start)
            || !self.src.text().is_char_boundary(range.end)
        {
            return Err(EditError::OutOfBounds);
        }
        if let [block] = self.blocks.as_slice()
            && block.kind == BlockKind::Break
        {
            return Ok(block);
        }
        // An insertion at the very end of a block belongs to that block.
        // An insertion at a block's start belongs to that block unless it
        // is whitespace or locked.
        let starts_here = self.blocks.iter().any(|b| {
            b.range.start == range.start
                && b.kind.is_owned()
                && !matches!(b.kind, BlockKind::Break | BlockKind::Comment)
        });
        let probe = if range.is_empty() && range.start > 0 && !starts_here {
            range.start - 1
        } else {
            range.start
        };
        let (_, block) = self.block_at(probe).ok_or(EditError::OutOfBounds)?;
        if !block.kind.is_owned() {
            return Err(EditError::Locked);
        }
        if range.end > block.range.end {
            return Err(EditError::CrossesBlocks);
        }
        for chip in &block.locked {
            let touches = if range.is_empty() {
                chip.start < range.start && range.start < chip.end
            } else {
                chip.start < range.end && range.start < chip.end
            };
            let whole = range.start <= chip.start && chip.end <= range.end;
            if touches && !(whole && !range.is_empty()) {
                return Err(EditError::Locked);
            }
        }
        Ok(block)
    }

    /// Patch to insert plain text at byte `at`, escaped so it reads as
    /// text and nothing else.
    pub fn insert_text(&self, at: usize, text: &str) -> Result<Patch, EditError> {
        let made = self.insert_plain(at, text)?;
        Ok(match self.under_figure(at, text) {
            Some(under) => under,
            None => self.apart_from_code(made),
        })
    }

    /// What `text`, typed at `at`, makes of the signs before it: a space
    /// makes a list of `-` at the start of a paragraph, and a letter a dash
    /// of two hyphens. The patch takes the signs up to `at`, and puts in what
    /// comes in place of them and of `text`.
    pub fn signs(&self, at: usize, text: &str) -> Option<Patch> {
        let block = self.owned_block_for(&(at..at)).ok()?;
        if matches!(block.kind, BlockKind::Break | BlockKind::Comment) || at < block.range.start {
            return None;
        }
        let typed = self.src.text().get(block.range.start..at)?;
        if text == " "
            && let Some(patch) = self.signs_in_cell(at)
        {
            return Some(patch);
        }
        if text != " " {
            // Plain words need no signs of their own to stay as they are.
            if !text.chars().all(|c| c.is_alphanumeric() || c == ' ') {
                return None;
            }
            let (sign, dash) = dash_between(typed, text.chars().next()?)?;
            return Some(Patch {
                range: at - sign..at,
                text: format!("{dash}{text}"),
            });
        }
        // A box to tick, at the start of a paragraph or an item.
        if let Some(patch) = self.tick_typed(block, at) {
            return Some(patch);
        }
        // Only its first line would go in the list or the heading.
        let line = block.kind == BlockKind::Paragraph
            && !self.src.text()[at..block.range.end.max(at)]
                .trim_end()
                .contains('\n');
        let (sign, text) = signs(typed, line)?;
        Some(Patch {
            range: at - sign..at,
            text,
        })
    }

    /// Whether `at` is right after the backslash that breaks a line, which
    /// needs a space after it.
    pub(crate) fn after_backslash(&self, at: usize) -> bool {
        LinkedNode::new(self.src.root())
            .leaf_at(at, typst_syntax::Side::Before)
            .is_some_and(|n| n.kind() == SyntaxKind::Linebreak && n.range().end == at)
    }

    /// [`Document::insert_text`] with nothing kept apart from code before it.
    fn insert_plain(&self, at: usize, text: &str) -> Result<Patch, EditError> {
        if text.contains(['\n', '\r']) {
            return Err(EditError::LineBreak);
        }
        if let Some(patch) = self.below_locked(at, text) {
            return Ok(patch);
        }
        let block = self.owned_block_for(&(at..at))?;
        if block.kind == BlockKind::Break {
            return self.insert_in_blank(block.range.clone(), at, text);
        }
        if block.kind == BlockKind::Comment {
            return Err(EditError::WrongKind);
        }
        if !self.src.text().is_char_boundary(at) {
            return Err(EditError::OutOfBounds);
        }
        let line = &self.src.text()[..at];
        let number = text.starts_with(|c: char| c.is_ascii_digit());
        let words = line
            .trim_end_matches(|c: char| number && c.is_ascii_digit())
            .trim_end_matches([' ', '\t']);
        // The spaces a line starts with do not count.
        let of_item = is_item(&block.kind)
            && line.get(block.range.start..).is_some_and(|l| {
                nothing_but_a_marker(l.trim_end_matches(|c: char| c.is_ascii_digit()))
            });
        let inner = self.starts_inner_item(at);
        let before = match words.ends_with(['\n', '[']) {
            true => words.chars().next_back(),
            false if of_item || inner.is_some() => Some('\n'),
            false => line.chars().next_back(),
        };
        let after = self.src.text()[at..].chars().next();
        let mut text = escape_text(text, before, after);
        if !text.starts_with(' ') && self.after_backslash(at) {
            text.insert(0, ' ');
        }
        if text.starts_with('.') && self.after_a_year(at) {
            text.insert(0, '\\');
        }
        // A heading or an item needs a space after its signs.
        if matches!(block.kind, BlockKind::Heading(_)) || is_item(&block.kind) {
            let signs = &self.src.text()[block.range.start..at.max(block.range.start)];
            let bare = !signs.is_empty() && signs.chars().all(|c| "=-+.0123456789".contains(c));
            let tick = matches!(block.kind, BlockKind::TickItem(_));
            let bare = bare || tick && signs.ends_with(ticks::BOXES);
            if bare && !text.starts_with(' ') {
                text.insert(0, ' ');
            }
        }
        if inner == Some(true) && !text.starts_with(' ') {
            text.insert(0, ' ');
        }
        // Words before a list in a cell are none of its first item.
        text.push_str(&self.own_line(at).unwrap_or_default());
        Ok(Patch {
            range: at..at,
            text,
        })
    }

    /// Whether all that is before `at` on its line, or in its brackets, is a number too long to
    /// start a list item: "1990." there is the start of a sentence.
    fn after_a_year(&self, at: usize) -> bool {
        let line = &self.src.text()[..at];
        let line = &line[line.rfind('\n').map_or(0, |i| i + 1)..];
        let before = line.trim_end_matches(|c: char| c.is_ascii_digit());
        // In brackets and in an item nothing makes a list as you type, so no
        // number may.
        let in_brackets = before
            .trim_end_matches([' ', '\t'])
            .strip_suffix('[')
            .is_some_and(|b| !b.ends_with('\\'));
        let figures = line.len() - before.len();
        let in_item = !before.trim().is_empty() && nothing_but_a_marker(before)
            || self.starts_inner_item(at).is_some();
        figures > 0 && (in_brackets || in_item)
            || figures > MOST_FIGURES && nothing_but_a_marker(before)
    }

    /// Typing into an empty paragraph: Enter at the end of a block leaves
    /// a blank line Typst reads as nothing, and the editor shows it as an
    /// empty paragraph after the second line break. Text typed there
    /// becomes a paragraph of its own, with a blank line after it too when
    /// something follows.
    fn insert_in_blank(
        &self,
        blank: Range<usize>,
        at: usize,
        text: &str,
    ) -> Result<Patch, EditError> {
        self.write_in_blank(blank, at, escape_text(text, Some('\n'), Some('\n')))
    }

    /// Pastes whole blocks at `at`: into the blank line Return leaves, or
    /// splitting the block there.
    fn paste_blocks(&self, at: usize, pieces: &[Pasted]) -> Result<Patch, EditError> {
        let block = self.owned_block_for(&(at..at))?;
        let mut written = String::new();
        // The number the next `+` would have.
        let mut next = 1;
        for (i, piece) in pieces.iter().enumerate() {
            if i > 0 {
                let same_list = matches!(
                    (&pieces[i - 1], piece),
                    (Pasted::Item(_), Pasted::Item(_))
                        | (Pasted::Numbered(..), Pasted::Numbered(..))
                );
                written.push_str(if same_list { "\n" } else { "\n\n" });
                if !same_list {
                    next = 1;
                }
            }
            let mut typst = piece.typst();
            if let Pasted::Numbered(mark, _) = piece {
                // One that skips ahead, or starts later, keeps its number.
                let number = mark[..mark.len() - 1].parse().unwrap_or(next);
                if number > next {
                    typst.replace_range(..1, &format!("{number}."));
                    next = number;
                }
                next += 1;
            }
            written.push_str(&typst);
        }
        if block.kind == BlockKind::Break {
            return self.write_in_blank(block.range.clone(), at, written);
        }
        if self.in_title(block) {
            return self.insert_block(at, &written);
        }
        if matches!(block.kind, BlockKind::Comment | BlockKind::TermItem) {
            return Err(EditError::WrongKind);
        }
        let s = self.src.text();
        if !s.is_char_boundary(at) {
            return Err(EditError::OutOfBounds);
        }
        // The text before `at` stays in its block and the text after it
        // follows the pasted blocks as a paragraph of its own, each still
        // bold or struck through where it was.
        let (at, closes, opens) = self.split_lines(self.past_label(at), true);
        let tail = s[at..block.range.end].trim();
        let head_empty = s[block.range.start..at].trim().is_empty();
        let mut text = closes;
        if !head_empty {
            text.push_str("\n\n");
        }
        text.push_str(&written);
        if !tail.is_empty() || block.range.end < s.len() {
            text.push_str("\n\n");
        }
        let spaces = s[at..].len() - s[at..].trim_start_matches(' ').len();
        let end = if tail.is_empty() { at } else { at + spaces };
        text.push_str(&opens);
        // Pasted at the very start, the blocks go in before this one.
        let start = if head_empty { block.range.start } else { at };
        Ok(Patch {
            range: start..end,
            text,
        })
    }

    /// Puts already escaped paragraphs into a blank line between blocks,
    /// padded so they stay apart from the block after.
    fn write_in_blank(
        &self,
        blank: Range<usize>,
        at: usize,
        mut written: String,
    ) -> Result<Patch, EditError> {
        let s = self.src.text();
        let before = s[blank.start..at].matches('\n').count();
        let after = s[at..blank.end].matches('\n').count();
        // Nothing comes before the first line of the file to keep apart from.
        // On a line of its own, one line end more makes the empty line.
        if (before < 1 && blank.start > 0)
            || !s[blank.clone()]
                .trim_matches([' ', '\t', '\r', '\n'])
                .is_empty()
        {
            return Err(EditError::WrongKind);
        }
        if before == 1 && blank.start > 0 {
            written.insert(0, '\n');
        }
        if blank.end < s.len() {
            for _ in after..2 {
                written.push('\n');
            }
        }
        Ok(Patch {
            range: at..at,
            text: written,
        })
    }

    /// A paragraph of `text` for one typed at the end of a block of Typst, as
    /// the cursor is there once what came after it is deleted.
    fn below_locked(&self, at: usize, text: &str) -> Option<Patch> {
        let s = self.src.text();
        let mut ends = self.blocks.iter().filter(|b| b.range.end == at);
        let block = ends.next().filter(|b| b.kind == BlockKind::Locked)?;
        let next = self.blocks.iter().any(|b| b.range.start == at);
        let own_line = block.range.start == 0 || s[..block.range.start].ends_with('\n');
        let gap = &s[at..s.len() - s[at..].trim_start().len()];
        let last = at + gap.len() == s.len();
        let after = gap.matches('\n').count();
        if next && gap.is_empty() || !own_line || !last && after == 0 {
            return None;
        }
        let words = escape_text(text, Some('\n'), Some('\n'));
        let apart = if last {
            0
        } else {
            2_usize.saturating_sub(after)
        };
        Some(Patch {
            range: at..at,
            text: format!("\n\n{words}{}", "\n".repeat(apart)),
        })
    }

    /// How the list counts that a space typed at `at` starts, where the signs
    /// before it say so: its sign, and what is around it (#376).
    pub fn signs_count(&self, at: usize) -> Option<(char, &'static str, &'static str)> {
        let block = self.owned_block_for(&(at..at)).ok()?;
        let typed = self.src.text().get(block.range.start..at)?;
        (block.kind == BlockKind::Paragraph)
            .then(|| counted(&typed.replace('\\', "")))
            .flatten()
    }

    /// Patch to replace the plain text in `range` with `text`, escaped like
    /// typed text, as one edit: a spelling correction (#22). The range must
    /// be text the person could type over, inside one owned block.
    pub fn replace_text(&self, range: Range<usize>, text: &str) -> Result<Patch, EditError> {
        if text.contains(['\n', '\r']) {
            return Err(EditError::LineBreak);
        }
        if range.is_empty() {
            return self.insert_text(range.start, text);
        }
        let block = self.owned_block_for(&range)?;
        if matches!(block.kind, BlockKind::Break | BlockKind::Comment) {
            return Err(EditError::WrongKind);
        }
        let s = self.src.text();
        if !s.is_char_boundary(range.start) || !s.is_char_boundary(range.end) {
            return Err(EditError::OutOfBounds);
        }
        // Only plain words: markup inside would be lost.
        if s[range.clone()]
            .chars()
            .any(|c| !(c.is_alphanumeric() || matches!(c, '\'' | '’' | '-')))
        {
            return self.replace_dressed(range, text);
        }
        let before = s[..range.start].chars().next_back();
        let after = s[range.end..].chars().next();
        Ok(Patch {
            text: escape_text(text, before, after),
            range,
        })
    }

    /// The markup that words after a split at `at` start with again.
    pub fn opens_again(&self, at: usize) -> String {
        self.split_lines(at, false).2
    }

    /// Patch to paste plain text at `at`. Blank lines start new paragraphs
    /// (or new items, in a list). A single line break that only wrapped the
    /// words becomes a space; one that was meant, as in an address or a verse,
    /// stays (issues #244 and #503). Text with no blank lines keeps each line apart instead
    /// (#115), as paragraphs. Lines that start with a list marker become
    /// list items, and rows of tab-separated cells a table.
    pub fn paste_text(&self, at: usize, text: &str) -> Result<Patch, EditError> {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if let Some(pieces) = pasted_lines(&text) {
            return self.paste_blocks(at, &pieces);
        }
        let all: Vec<String> = text
            .split("\n\n")
            .map(|p| p.split('\n').map(str::trim).collect::<Vec<_>>().join(" "))
            .collect();
        // Blank paragraphs in the middle are dropped; one at either end
        // means the paste starts or ends with a new paragraph.
        let n = all.len();
        let paragraphs: Vec<String> = all
            .into_iter()
            .enumerate()
            .filter(|(i, p)| *i == 0 || *i == n - 1 || !p.trim().is_empty())
            .map(|(_, p)| p)
            .collect();
        // Keep spaces at the very start and end, as a pasted " word" means.
        let lead = &text[..text.len() - text.trim_start_matches(' ').len()];
        let trail = &text[text.trim_end_matches(' ').len()..];
        let mut paragraphs: Vec<String> = paragraphs.iter().map(|p| p.trim().to_string()).collect();
        if let Some(first) = paragraphs.first_mut() {
            first.insert_str(0, lead);
        }
        if let Some(last) = paragraphs.last_mut() {
            last.push_str(trail);
        }
        if paragraphs.len() <= 1 {
            let one = paragraphs.first().map(String::as_str).unwrap_or("");
            return self.insert_text(at, one);
        }
        let block = self.owned_block_for(&(at..at))?;
        if block.kind == BlockKind::Break {
            // Pasted into the empty line Return left: new paragraphs there.
            let written: Vec<String> = paragraphs
                .iter()
                .map(|p| escape_text(p.trim(), Some('\n'), Some('\n')))
                .filter(|p| !p.is_empty())
                .collect();
            return self.write_in_blank(block.range.clone(), at, written.join("\n\n"));
        }
        // A title is one line: what follows the first goes under it.
        if self.in_title(block) {
            let end = block.range.start + self.src.text()[block.range.clone()].trim_end().len();
            let mut patch = self.insert_text(at, paragraphs[0].trim())?;
            let rest = self.src.text().get(patch.range.end..end);
            patch.text.push_str(rest.ok_or(EditError::OutOfBounds)?);
            patch.range.end = end;
            for p in paragraphs[1..].iter().filter(|p| !p.trim().is_empty()) {
                let p = escape_text(p.trim(), Some('\n'), Some('\n'));
                patch.text.push_str(&format!("\n\n{p}"));
            }
            return Ok(patch);
        }
        let separator = match block.kind {
            BlockKind::Paragraph | BlockKind::Heading(_) => "\n\n".to_string(),
            // A new item cannot start inside brackets.
            _ if self.in_brackets(at) > 0 => " ".to_string(),
            BlockKind::ListItem => format!("\n{}- ", self.indent_of(block.range.start)),
            BlockKind::TickItem(_) => {
                format!(
                    "\n{}{}",
                    self.indent_of(block.range.start),
                    ticks::sign(false)
                )
            }
            BlockKind::EnumItem => format!("\n{}+ ", self.indent_of(block.range.start)),
            _ => return Err(EditError::WrongKind),
        };
        if !self.src.text().is_char_boundary(at) {
            return Err(EditError::OutOfBounds);
        }
        // Bold does not go on over an empty line: each paragraph has its own.
        let (at, closes, opens) = match separator.contains('\n') {
            true => self.split_lines(at, false),
            false => (at, String::new(), String::new()),
        };
        let before = self.src.text()[..at].chars().next_back();
        let after = self.src.text()[at..].chars().next();
        let last = paragraphs.len() - 1;
        let mut out = String::new();
        for (i, p) in paragraphs.iter().enumerate() {
            if i > 0 {
                out.push_str(&closes);
                out.push_str(&separator);
                out.push_str(&opens);
            }
            let b = if i == 0 {
                before
            } else {
                separator.chars().last()
            };
            let a = if i == last { after } else { Some('\n') };
            out.push_str(&escape_text(p, b, a));
        }
        Ok(self.apart_from_code(Patch {
            range: at..at,
            text: out,
        }))
    }

    /// How many of the calls around `at` only dress words.
    fn calls_around(&self, at: usize) -> usize {
        let around = self.dress_around(at);
        around.iter().filter(|d| d.1.starts_with('#')).count()
    }

    /// How many brackets of calls `at` is in, such as a footnote's.
    fn in_brackets(&self, at: usize) -> usize {
        let mut depth = 0;
        let mut node = LinkedNode::new(self.src.root());
        loop {
            let next = node
                .children()
                .find(|c| c.range().start < at && at < c.range().end);
            match next {
                Some(c) => {
                    let boxed = |g: &groups::Group| g.open.end == c.range().start + 1;
                    let holds = c.kind() == SyntaxKind::ContentBlock;
                    depth += usize::from(holds && !self.groups.iter().any(boxed));
                    node = c;
                }
                None => return depth,
            }
        }
    }

    /// Patch to set the level of the heading at `block`.
    pub fn set_heading_level(&self, block: usize, level: u8) -> Result<Patch, EditError> {
        if !(1..=6).contains(&level) {
            return Err(EditError::BadLevel);
        }
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if !matches!(b.kind, BlockKind::Heading(_)) {
            return Err(EditError::WrongKind);
        }
        let marker_len = self.src.text()[b.range.clone()]
            .bytes()
            .take_while(|&c| c == b'=')
            .count();
        Ok(Patch {
            range: b.range.start..b.range.start + marker_len,
            text: "=".repeat(level as usize),
        })
    }

    /// Patch to make the text in `range` strong. Uses `*...*` where that
    /// parses cleanly, otherwise `#strong[...]`.
    /// Text that is strong already, and nothing more, is made plain again.
    pub fn make_strong(&self, range: Range<usize>) -> Result<Patch, EditError> {
        Ok(self.make_marked(range, Dressing::Strong)?.0)
    }

    /// Patch to emphasise the text in `range`, with `_..._` or `#emph[...]`.
    pub fn make_emph(&self, range: Range<usize>) -> Result<Patch, EditError> {
        Ok(self.make_marked(range, Dressing::Emph)?.0)
    }

    /// Patch to turn the text in `range` into a link to `url`. Only web and
    /// mail addresses are accepted. Text that is the address itself becomes
    /// a bare `#link("...")`.
    pub fn make_link(&self, range: Range<usize>, url: &str) -> Result<Patch, EditError> {
        if range.is_empty() {
            return Err(EditError::OutOfBounds);
        }
        if !notes::address_ok(url) {
            return Err(EditError::WrongKind);
        }
        let range = self.whole_dress(range);
        self.owned_block_for(&range)?;
        let inner = &self.src.text()[range.clone()];
        let quoted = url.replace('\\', "\\\\").replace('"', "\\\"");
        let text = if inner == url || inner == escape_markup(url) {
            format!("#link(\"{quoted}\")")
        } else {
            // At the start of the brackets, "1. Tides" would be a list.
            let (lead, rest) = inner.split_at(mark_at_start(inner).unwrap_or_default());
            let mark = if mark_at_start(inner).is_some() {
                "\\"
            } else {
                ""
            };
            format!("#link(\"{quoted}\")[{lead}{mark}{rest}]")
        };
        Ok(Patch { range, text })
    }

    /// Patch to add `words` at `at` as a link to `url` (issue #221). Without
    /// words, the address itself is what the page says.
    pub fn insert_link(&self, at: usize, words: &str, url: &str) -> Result<Patch, EditError> {
        if !notes::address_ok(url) {
            return Err(EditError::WrongKind);
        }
        if words.contains(['\n', '\r']) {
            return Err(EditError::LineBreak);
        }
        self.insert_in_line(at, |_, after| {
            let end = marks::call_end(after);
            let url = string_literal(url);
            Ok(if words.is_empty() {
                format!("#link({url}){}", end.trim_start_matches(']'))
            } else {
                let words = escape_text(words, Some('['), Some(']'));
                format!("#link({url})[{words}{end}")
            })
        })
    }

    /// Patch to add a footnote at `at` holding `text` (plain, one line).
    pub fn insert_footnote(&self, at: usize, text: &str) -> Result<Patch, EditError> {
        if text.contains(['\n', '\r']) {
            return Err(EditError::LineBreak);
        }
        self.insert_in_line(at, |_, after| {
            let words = escape_text(text, Some('['), Some(']'));
            Ok(format!("#footnote[{words}{}", marks::call_end(after)))
        })
    }

    /// Patch to start a new line at `at` in the same paragraph (issue #232).
    /// The cursor goes to its end. The break stays on the source's line, so
    /// nothing after it can be read as a heading or an item.
    pub fn break_line(&self, at: usize) -> Result<Patch, EditError> {
        let block = self.block_for_words(at)?;
        if block.kind == BlockKind::Break {
            return self.write_in_blank(block.range.clone(), at, String::new());
        }
        // The line before a list in a cell is a new one already.
        if self.own_line(at).is_some() {
            return Ok(Patch {
                range: at..at,
                text: String::new(),
            });
        }
        let s = self.src.text();
        let spaces = s[at..].len() - s[at..].trim_start_matches([' ', '\t']).len();
        let apart = at == block.range.start || s[..at].ends_with(char::is_whitespace);
        Ok(Patch {
            range: at..at + spaces,
            text: if apart { "\\ " } else { " \\ " }.to_string(),
        })
    }

    /// Patch to add the markup `write` makes at `at`, in a line of words or
    /// on the empty line of a new paragraph. It is told what is written
    /// before `at` and after it.
    fn insert_in_line(
        &self,
        at: usize,
        write: impl FnOnce(&str, &str) -> Result<String, EditError>,
    ) -> Result<Patch, EditError> {
        let block = self.owned_block_for(&(at..at))?;
        let s = self.src.text();
        if !s.is_char_boundary(at) {
            return Err(EditError::OutOfBounds);
        }
        let mut text = write(&s[..at], &s[at..])?;
        if !text.starts_with(' ') && self.after_backslash(at) {
            text.insert(0, ' ');
        }
        match block.kind {
            BlockKind::Comment => Err(EditError::WrongKind),
            BlockKind::Break => self.write_in_blank(block.range.clone(), at, text),
            _ => Ok(Patch {
                range: at..at,
                text,
            }),
        }
    }

    /// Patch to add a reference to `label` at `at`: `@label`, or
    /// `#ref(<label>)` where text runs straight on after it. `words` are
    /// what a citation says after the work, such as `p. 14`, or empty. One
    /// put straight after a word gets the space the page would lack, and so
    /// does one put between a space and a word, after it.
    pub fn insert_reference(
        &self,
        at: usize,
        label: &str,
        words: &str,
    ) -> Result<Patch, EditError> {
        self.insert_pointer(at, label, |before, after| {
            notes::reference(label, words, before, after)
        })
    }

    /// The same for one that says the page that `label` is on (issue #533).
    pub fn insert_page_reference(&self, at: usize, label: &str) -> Result<Patch, EditError> {
        self.insert_pointer(at, label, |_, after| notes::page_reference(label, after))
    }

    fn insert_pointer(
        &self,
        at: usize,
        label: &str,
        write: impl Fn(&str, &str) -> String,
    ) -> Result<Patch, EditError> {
        if !notes::is_label(label) {
            return Err(EditError::WrongKind);
        }
        self.insert_in_line(at, |before, after| {
            let ends_words = |c: char| {
                c.is_alphanumeric()
                    || matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '”' | '’')
            };
            let runs_on = after.starts_with(char::is_alphanumeric);
            Ok(if before.ends_with(ends_words) && !runs_on {
                format!(" {}", write(" ", after))
            } else if before.ends_with(' ')
                && (runs_on || after.starts_with(['*', '_', '@', '(', '“', '‘']))
            {
                format!("{} ", write(before, " "))
            } else {
                write(before, after)
            })
        })
    }

    /// Every label the document defines, such as `<fig:cat>`, in source
    /// order, for a reference picker.
    pub fn labels(&self) -> Vec<String> {
        self.targets().into_iter().map(|t| t.name).collect()
    }

    /// Patch to type `text` at `at` in bold or another mark, as after Ctrl+B with nothing selected (#123). The cursor goes after
    /// the text, inside the markup, so typing carries on in bold.
    pub fn insert_marked(
        &self,
        at: usize,
        text: &str,
        mark: Dressing,
    ) -> Result<(Patch, usize), EditError> {
        let plain = self.insert_plain(at, text)?;
        let inner = plain.text.trim_end_matches('\n');
        let s = self.src.text();
        let (open, close) = mark.around(inner, &s[..at], &s[at..]);
        let tail = &plain.text[inner.len()..];
        let caret = plain.range.start + open.len() + inner.len();
        Ok((
            Patch {
                range: plain.range,
                text: format!("{open}{inner}{close}{tail}"),
            },
            caret,
        ))
    }

    /// Patch to type `text` at `at` outside the bold or other marked
    /// text around it, as after turning Ctrl+B off with nothing selected
    /// (#123). In the middle of bold text, the bold is closed and opened
    /// again around the new text. Answers where the cursor goes.
    pub fn insert_unmarked(
        &self,
        at: usize,
        text: &str,
        mark: Dressing,
    ) -> Result<(Patch, usize), EditError> {
        if text.contains(['\n', '\r']) {
            return Err(EditError::LineBreak);
        }
        self.owned_block_for(&(at..at))?;
        let (to, closes, opens) = self.split_markup(at, Some(mark));
        let s = self.src.text();
        let before = if closes.is_empty() {
            s[..to].chars().next_back()
        } else {
            closes.chars().next_back()
        };
        let after = if opens.is_empty() {
            s[to..].chars().next()
        } else {
            opens.chars().next()
        };
        let mut typed = escape_text(text, before, after);
        // `#sub[2](s)` would give the call a second argument.
        let steps_out = |(whole, open, close): &(Range<usize>, String, String)| {
            whole.end == to && open.starts_with('#') && close == "]"
        };
        let after_call = closes.ends_with(']') || self.dress_around(at).iter().any(steps_out);
        if joins_call(&typed) && after_call {
            typed.insert(0, ';');
        }
        // Shorthand bold must not touch a letter: `*big*s` is not bold. Next
        // to a word, the bold it stepped out of is rewritten as a call.
        let wordy = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if closes.is_empty()
            && let Some(delim) = mark.delim()
        {
            let func = mark.func();
            if let Some(node) = self.shorthand_at(to, delim) {
                let inner = &s[node.start + 1..node.end - 1];
                let call = format!("#{func}[{inner}]");
                if node.end == to && wordy(typed.chars().next()) {
                    return Ok((
                        Patch {
                            range: node.clone(),
                            text: format!("{call}{typed}"),
                        },
                        node.start + call.len() + typed.len(),
                    ));
                }
                if node.start == to && wordy(typed.chars().next_back()) {
                    return Ok((
                        Patch {
                            range: node.clone(),
                            text: format!("{typed}{call}"),
                        },
                        node.start + typed.len(),
                    ));
                }
            }
        }
        let caret = to + closes.len() + typed.len();
        Ok((
            Patch {
                range: to..to,
                text: format!("{closes}{typed}{opens}"),
            },
            caret,
        ))
    }

    /// The `*...*` or `_..._` markup that starts or ends at `at`.
    fn shorthand_at(&self, at: usize, delim: char) -> Option<Range<usize>> {
        let kind = if delim == '*' {
            SyntaxKind::Strong
        } else {
            SyntaxKind::Emph
        };
        fn walk(
            node: &SyntaxNode,
            offset: usize,
            at: usize,
            kind: SyntaxKind,
        ) -> Option<Range<usize>> {
            let mut here = offset;
            for child in node.children() {
                let r = here..here + child.len();
                here = r.end;
                if r.start > at || r.end < at {
                    continue;
                }
                if child.kind() == kind && (r.start == at || r.end == at) {
                    return Some(r);
                }
                if let Some(found) = walk(child, r.start, at, kind) {
                    return Some(found);
                }
            }
            None
        }
        walk(self.src.root(), 0, at, kind)
    }

    /// Patch to split the block at `at`, as pressing Enter does: a paragraph
    /// becomes two, and a list item gets a new item after it.
    pub fn split_block(&self, at: usize) -> Result<Patch, EditError> {
        let block = self.owned_block_for(&(at..at))?;
        if block.kind == BlockKind::Break {
            // The empty line is there already.
            return self.write_in_blank(block.range.clone(), at, String::new());
        }
        // At the end of the words of a heading, or of what was one, its label
        // stays with them.
        let index = self.blocks.iter().position(|b| b.range == block.range);
        let label = index.and_then(|n| self.label_at_end(n));
        let at = match label {
            Some((_, label)) if label.contains(&at) => label.end,
            _ => at,
        };
        // Return on an empty item ends the list: the item becomes the empty
        // line after it (#122).
        if is_item(&block.kind) {
            let s = self.src.text();
            let text = &s[block.range.clone()];
            let body = &text[sign_len(text)..];
            if body.trim().is_empty() && !text.trim_end().contains('\n') {
                let line_start = s[..block.range.start].rfind('\n').map_or(0, |i| i + 1);
                let mut end = block.range.start + text.trim_end().len();
                while s[end..].starts_with([' ', '\t']) {
                    end += 1;
                }
                // An empty line under it, or the end, is there already. One
                // more would show as an empty paragraph after the words.
                let rest = &s[end..];
                let lines = match rest.starts_with("\n\n") || rest == "\n" {
                    true => "\n",
                    false => "\n\n",
                };
                return Ok(Patch {
                    range: line_start..end,
                    text: lines.into(),
                });
            }
        }
        if block.kind != BlockKind::Paragraph && self.in_brackets(at) > self.calls_around(at) {
            // A new item or heading cannot start inside brackets.
            return Err(EditError::WrongKind);
        }
        let mut text = match block.kind {
            BlockKind::Paragraph => "\n\n".to_string(),
            BlockKind::ListItem => format!("\n{}- ", self.indent_of(block.range.start)),
            BlockKind::TickItem(_) => {
                format!(
                    "\n{}{}",
                    self.indent_of(block.range.start),
                    ticks::sign(false)
                )
            }
            BlockKind::EnumItem => format!("\n{}+ ", self.indent_of(block.range.start)),
            // A paragraph comes after a heading.
            BlockKind::Heading(_) => "\n\n".to_string(),
            _ => return Err(EditError::WrongKind),
        };
        // Inside bold or italic text the split closes the markup on the old
        // line and opens it again on the new one; at either end of it the
        // split moves outside (#120).
        let s = self.src.text();
        let mut split = self.split_lines(at, false);
        let spaces = s[at..].len() - s[at..].trim_start_matches(' ').len();
        if spaces > 0 {
            // Nothing but a space left in bold is not worth opening it for.
            let after = self.split_lines(at + spaces, false);
            if after.2.len() < split.2.len() {
                split = after;
            }
        }
        let (at, mut closes, opens) = split;
        // Of two headings made of one without a number, neither has one.
        let label = index.and_then(|n| self.unnumbered_label(n));
        if let Some(label) = label.filter(|label| at < label.start) {
            closes.push_str(&s[label]);
        }
        if matches!(block.kind, BlockKind::Heading(_)) {
            let own = &self.src.text()[block.range.clone()];
            let signs = own.len() - own.trim_start_matches('=').trim_start_matches(' ').len();
            let words = block.range.start + signs;
            let rest = self.src.text()[at.max(words)..block.range.end.max(at)].trim();
            // The label a heading ends with is not of its words.
            if !rest.is_empty() && !rest.starts_with('<') {
                // At its start, the empty line goes above it.
                if at <= words {
                    return Ok(Patch {
                        range: block.range.start..block.range.start,
                        text,
                    });
                }
                // Within it, both parts are headings.
                text.push_str(&own[..signs]);
            }
        }
        // Spaces either side of the split would hang on the old line or
        // start the new one; take them out.
        let src = self.src.text().as_bytes();
        let mut start = at;
        while start > block.range.start && src[start - 1] == b' ' {
            start -= 1;
        }
        let mut end = at;
        while end < block.range.end && src[end] == b' ' {
            end += 1;
        }
        // The backslash of a line break would hide the bracket after it.
        if !closes.is_empty()
            && let Some(n) = LinkedNode::new(self.src.root())
                .leaf_at(start, typst_syntax::Side::Before)
                .filter(|n| n.kind() == SyntaxKind::Linebreak)
        {
            start = n.range().start;
        }
        // "1. x" or "= x" from the middle of a line stays words at the
        // start of the new one.
        let rest = &self.src.text()[end..block.range.end.max(end)];
        let mark = mark_at_start(rest).filter(|_| opens.is_empty());
        let kept = mark.map_or(String::new(), |at| format!("{}\\", &rest[..at]));
        // A file may end without a line end. The new paragraph needs one
        // after it, or there is no empty line to write on.
        let last = text == "\n\n" && end == src.len() && opens.is_empty();
        let text = if last { "\n\n\n" } else { &text };
        // "1." with nothing after it on its line would be an empty item.
        let head = &s[block.range.start..start];
        let number = block.kind == BlockKind::Paragraph && closes.is_empty();
        let head = match mark_at_start(head).filter(|_| number) {
            Some(at) => {
                start = block.range.start + at;
                format!("\\{}", &head[at..])
            }
            None => String::new(),
        };
        Ok(Patch {
            range: start..end + mark.unwrap_or(0),
            text: format!("{head}{closes}{text}{opens}{kept}"),
        })
    }

    /// Makes an empty paragraph after `block`, for a figure, which has no
    /// end to press Return at (#178). Answers where its text goes. One that
    /// is there already is used again.
    pub fn start_after(&self, block: usize) -> Result<(Patch, usize), EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        let boxed = || self.group_end(block).is_some_and(|(_, first)| !first);
        let turned = || self.turn(block).is_some();
        let known = || self.is_page_break(block) || turned() || self.has_papers(block) || boxed();
        if !b.kind.is_owned() && !self.is_chapter(block) && !known() {
            return Err(EditError::Locked);
        }
        if matches!(b.kind, BlockKind::Break | BlockKind::Comment) {
            return Err(EditError::WrongKind);
        }
        let s = self.src.text();
        let end = b.range.start + s[b.range.clone()].trim_end().len();
        let rest = &s[end..];
        let space = rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();
        // Two line breaks end the block, and a third makes the empty line.
        let mut breaks = rest[..space].match_indices('\n').map(|(i, _)| i + 1);
        let (second, third) = (breaks.nth(1), breaks.next());
        if let (Some(second), Some(_)) = (second, third) {
            let nothing = Patch {
                range: end..end,
                text: String::new(),
            };
            return Ok((nothing, end + second));
        }
        let text = if rest[..space].contains('\n') {
            "\n\n"
        } else {
            "\n\n\n"
        };
        let patch = Patch {
            range: end..end,
            text: text.into(),
        };
        Ok((patch, end + 2))
    }

    /// Where a split at `at` goes given the markup that dresses the words
    /// around it, with what to close before it and open again after it.
    fn split_markup(&self, at: usize, only: Option<Dressing>) -> (usize, String, String) {
        let mut around = self.dress_around(at);
        around.retain(|(_, open, _)| only.is_none_or(|m| m.opens(open)));
        marks::split(&around, at)
    }

    /// The parsed document.
    pub(crate) fn syntax(&self) -> &SyntaxNode {
        self.src.root()
    }

    /// The spaces between the start of the line and `at`.
    fn indent_of(&self, at: usize) -> &str {
        let s = self.src.text();
        let line_start = s[..at].rfind('\n').map_or(0, |i| i + 1);
        &s[line_start..at]
    }

    /// The item at `block` and the items nested under it, as a range of
    /// block indices.
    pub(crate) fn subtree(&self, block: usize) -> Result<Range<usize>, EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if !is_item(&b.kind) {
            return Err(EditError::WrongKind);
        }
        let mut end = block + 1;
        let mut i = block + 1;
        while i < self.blocks.len() {
            let n = &self.blocks[i];
            if n.kind == BlockKind::Break {
                i += 1;
                continue;
            }
            if is_item(&n.kind) && n.depth > b.depth {
                end = i + 1;
                i += 1;
                continue;
            }
            break;
        }
        Ok(block..end)
    }

    /// Patch to change the leading whitespace of every line of an item and
    /// its nested items: add `add`, or remove `remove` bytes.
    fn reindent(&self, blocks: Range<usize>, add: &str, remove: usize) -> Result<Patch, EditError> {
        let s = self.src.text();
        let first = &self.blocks[blocks.start];
        let start = first.range.start - self.indent_of(first.range.start).len();
        let end = self.blocks[blocks.end - 1].range.end;
        let mut out = String::new();
        for (n, line) in s[start..end].split('\n').enumerate() {
            if n > 0 {
                out.push('\n');
            }
            let lead = line.len() - line.trim_start_matches([' ', '\t']).len();
            // An empty line belongs to the item whatever its indent.
            if lead == line.len() {
                out.push_str(line.get(remove..).unwrap_or_default());
                continue;
            }
            if remove > 0 {
                if lead < remove {
                    return Err(EditError::WrongKind);
                }
                out.push_str(&line[remove..]);
            } else {
                out.push_str(add);
                out.push_str(line);
            }
        }
        Ok(Patch {
            range: start..end,
            text: out,
        })
    }

    /// Patch to nest the item at `block` (and its own nested items) one
    /// level deeper, as Tab does in a list. It needs an item before it at
    /// the same depth to nest under.
    pub fn indent_item(&self, block: usize) -> Result<Patch, EditError> {
        let tree = self.subtree(block)?;
        let b = &self.blocks[block];
        let prev = self.blocks[..block]
            .iter()
            .rev()
            .find(|p| {
                p.kind != BlockKind::Break || self.src.text()[p.range.clone()].contains("\n\n")
            })
            .ok_or(EditError::NoNeighbour)?;
        if !is_item(&prev.kind) || prev.depth < b.depth {
            return Err(EditError::NoNeighbour);
        }
        let patch = self.reindent(tree, "  ", 0)?;
        // Its neighbour from now on, if there is one that far in.
        let beside = self.blocks[..block].iter().rev();
        let beside = beside
            .take_while(|p| p.kind == BlockKind::Break || p.depth > b.depth)
            .find(|p| is_item(&p.kind) && p.depth == b.depth + 1);
        Ok(match beside {
            Some(beside) => self.counted_as(patch, b, &beside.kind),
            None => patch,
        })
    }

    /// `patch`, which moves the item `b` to another level of a list, with the
    /// signs of those it is among from now on, which are `kind`: a question
    /// after the answers to the last one has the next number.
    fn counted_as(&self, mut patch: Patch, b: &Block, kind: &BlockKind) -> Patch {
        let sign = match (kind, &b.kind) {
            (BlockKind::EnumItem, BlockKind::EnumItem)
            | (BlockKind::ListItem, BlockKind::ListItem)
            | (BlockKind::TickItem(_), BlockKind::TickItem(_)) => return patch,
            (BlockKind::EnumItem, _) => "+ ".to_owned(),
            (BlockKind::ListItem, _) => "- ".to_owned(),
            (BlockKind::TickItem(_), _) => ticks::sign(false),
            _ => return patch,
        };
        let text = &self.src.text()[b.range.clone()];
        let was = &text[..sign_len(text).min(text.len())];
        let lead = patch.text.len() - patch.text.trim_start_matches([' ', '\t']).len();
        if patch.text[lead..].starts_with(was) {
            patch.text.replace_range(lead..lead + was.len(), &sign);
        }
        patch
    }

    /// Patch to move the item at `block` (and its own nested items) out one
    /// level, as Shift+Tab does in a list. It is one of the items there then,
    /// with a number where those have one.
    pub fn outdent_item(&self, block: usize) -> Result<Patch, EditError> {
        let tree = self.subtree(block)?;
        let b = &self.blocks[block];
        if b.depth == 0 {
            return Err(EditError::WrongKind);
        }
        let parent = self.blocks[..block]
            .iter()
            .rev()
            .find(|p| is_item(&p.kind) && p.depth == b.depth - 1)
            .ok_or(EditError::NoNeighbour)?;
        let own = self.indent_of(b.range.start).len();
        let theirs = self.indent_of(parent.range.start).len();
        if own <= theirs {
            return Err(EditError::WrongKind);
        }
        let patch = self.reindent(tree, "", own - theirs)?;
        Ok(self.counted_as(patch, b, &parent.kind))
    }

    /// Patch to join the block at `block` with the next owned paragraph, as
    /// pressing Delete at its end, or Backspace at the paragraph's start,
    /// does. A heading or list item takes the paragraph only when it is one
    /// line, since those blocks end at the line's end.
    pub fn join_with_next(&self, block: usize) -> Result<Patch, EditError> {
        let (patch, next) = self.joined(block)?;
        Ok(self.with_its_label(patch, block, next))
    }

    /// Where the cursor goes when [`Document::join_with_next`] takes away a
    /// paragraph that has a style and nothing else.
    pub fn caret_joined(&self, block: usize) -> Option<usize> {
        let (_, next) = self.joined(block).ok()?;
        Some(self.joined_to_nothing(block, next)?.1)
    }

    /// The patch that takes away the one of two neighbours that has a style
    /// and nothing else, and where the cursor goes.
    fn joined_to_nothing(&self, block: usize, next: usize) -> Option<(Patch, usize)> {
        let s = self.src.text();
        let bare = |i: usize| self.styled_words(i).is_some_and(|w| w.is_empty());
        let end = |i: usize| {
            let r = self.blocks[i].range.clone();
            r.start + s[r].trim_end().len()
        };
        let (range, caret) = if bare(next) {
            let words = self.styled_words(block).map(|w| w.end);
            (end(block)..end(next), words.unwrap_or(end(block)))
        } else if bare(block) {
            let range = self.blocks[block].range.start..self.blocks[next].range.start;
            let words = self.styled_words(next).map(|w| w.start);
            let words = words.unwrap_or(self.words_from(&self.blocks[next]));
            let caret = words - range.len();
            (range, caret)
        } else {
            return None;
        };
        let text = String::new();
        Some((Patch { range, text }, caret))
    }

    /// See [`Document::join_with_next`]. Answers the other block too.
    fn joined(&self, block: usize) -> Result<(Patch, usize), EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        let one_line = match b.kind {
            BlockKind::Paragraph => false,
            BlockKind::Heading(_)
            | BlockKind::ListItem
            | BlockKind::TickItem(_)
            | BlockKind::EnumItem => true,
            _ => return Err(EditError::WrongKind),
        };
        let mut i = block + 1;
        while i < self.blocks.len() && self.blocks[i].kind == BlockKind::Break {
            i += 1;
        }
        let next = self.blocks.get(i).ok_or(EditError::NoNeighbour)?;
        // A slot marker stays on a line of its own, and so does a figure or a
        // page break.
        let alone =
            |i: usize| self.slot_marker(i).is_some() || self.is_figure(i) || self.is_page_break(i);
        // Neither do words after a quotation that is in the same paragraph.
        let more = self.after_quotation(i).is_some_and(|m| !m.is_empty());
        if alone(block) || alone(i) || more {
            return Err(EditError::NoNeighbour);
        }
        // What is left of a heading or an item is its words.
        let sign = match next.kind {
            BlockKind::Paragraph => 0,
            BlockKind::Heading(_)
            | BlockKind::ListItem
            | BlockKind::TickItem(_)
            | BlockKind::EnumItem => sign_len(self.src.text()[next.range.clone()].trim_end()),
            _ => return Err(EditError::NoNeighbour),
        };
        let s = self.src.text();
        let words = &s[next.range.start + sign..next.range.end];
        let sign = sign + words.len() - words.trim_start_matches([' ', '\t']).len();
        let line = |words: &str| !one_line || !words.trim_end().contains('\n');
        // The words go into a quotation or centred words before them, and come
        // out of one that they are in.
        let apart = |i: usize| match self.after_quotation(i) {
            Some(more) => more.is_empty() || (more.starts_with('<') && more.ends_with('>')),
            None => {
                self.is_aligned(i)
                    || self.title_words(i).is_some()
                    || self.styled_words(i).is_some()
            }
        };
        if let Some((patch, _)) = self.joined_to_nothing(block, i) {
            return Ok((patch, i));
        }
        if apart(block) || apart(i) {
            let ends = match apart(block) {
                true => self.words_held(block).ok_or(EditError::NoNeighbour)?.0.end,
                false => b.range.end,
            };
            let words = match apart(i) {
                true => match self.words_held(i) {
                    Some((words, true)) => words,
                    _ => return Err(EditError::NoNeighbour),
                },
                false => next.range.start + sign..next.range.end,
            };
            let words = match line(&s[words.clone()]) {
                true => s[words].to_string(),
                false => self.on_one_line(words)?,
            };
            let words = words.trim_end();
            let last = next.range.start + s[next.range.clone()].trim_end().len();
            let patch = Patch {
                range: ends..last,
                text: format!(" {words}{}", s[ends..b.range.end].trim_start()),
            };
            return Ok((patch, i));
        }
        let words = next.range.start + sign..next.range.end;
        if !line(&s[words.clone()]) {
            let patch = Patch {
                range: b.range.end..next.range.end,
                text: format!(" {}", self.on_one_line(words)?),
            };
            return Ok((patch, i));
        }
        let patch = Patch {
            range: b.range.end..words.start,
            text: " ".to_string(),
        };
        Ok((patch, i))
    }

    /// Whether a block is a figure, a table or a picture.
    fn is_figure(&self, block: usize) -> bool {
        let start = self.blocks[block].range.start + 1;
        self.tops()
            .find(|n| n.range().start == start && n.kind() == SyntaxKind::FuncCall)
            .and_then(|call| callee_name(call.children().next()?.get()))
            .is_some_and(|name| ["figure", "table", "image"].contains(&name.as_str()))
    }

    /// The one paragraph that a quotation or centred words hold, and whether
    /// they say nothing else, such as whose words they are.
    pub(crate) fn words_held(&self, block: usize) -> Option<(Range<usize>, bool)> {
        let s = self.src.text();
        let (words, only) = self
            .quoted_words(block)
            .or_else(|| self.aligned_words(block))
            .or_else(|| self.title_words(block))
            .or_else(|| Some((self.styled_words(block)?, true)))?;
        let one = typst_syntax::parse(&s[words.clone()]).children().all(|n| {
            let line = matches!(n.kind(), SyntaxKind::Parbreak | SyntaxKind::Heading);
            !line && item_kind(n).is_none()
        });
        one.then_some((words, only))
    }

    /// Patch to turn a one-line block into another kind: a paragraph, a
    /// heading of some level, or a bullet or numbered list item.
    pub fn set_block_kind(&self, block: usize, kind: BlockKind) -> Result<Patch, EditError> {
        if block >= self.blocks.len() {
            return Err(EditError::OutOfBounds);
        }
        if self.title_words(block).is_some() {
            return self.title_to_kind(block, kind);
        }
        // Only a heading has a number to go without.
        let gone = self.unnumbered_label(block);
        if let Some(label) = gone.filter(|_| !matches!(kind, BlockKind::Heading(_))) {
            let mut made = self.kind_of_block(block, kind)?;
            if made.range.end >= label.end {
                // All of it is written again.
                let end = made.text.rfind(&self.source()[label.clone()]);
                let end = end.ok_or(EditError::WrongKind)?;
                made.text.replace_range(end..end + label.len(), "");
                return Ok(made);
            }
            // With no words between them, the sign and the label share a space.
            let label = label.start.max(made.range.end)..label.end;
            return Ok(self.combine(vec![(made.range, made.text), (label, String::new())]));
        }
        self.kind_of_block(block, kind)
    }

    fn kind_of_block(&self, block: usize, kind: BlockKind) -> Result<Patch, EditError> {
        if kind != BlockKind::Paragraph && self.is_aligned(block) {
            return self.aligned_to_kind(block, &sign_of(&kind)?);
        }
        let b = &self.blocks[block];
        let text = &self.src.text()[b.range.clone()];
        let marker_len = match b.kind {
            BlockKind::Paragraph => 0,
            BlockKind::Heading(_)
            | BlockKind::ListItem
            | BlockKind::TickItem(_)
            | BlockKind::EnumItem => sign_len(text),
            _ => return Err(EditError::WrongKind),
        };
        if text.trim_end().contains('\n') {
            // One kind of item is written over as many lines as another.
            return match is_item(&b.kind) && is_item(&kind) {
                true => self.kind_by_marker(block, marker_len, kind),
                false => self.kind_on_one_line(block, marker_len, kind),
            };
        }
        self.kind_by_marker(block, marker_len, kind)
    }

    /// [`Document::set_block_kind`] for a block whose signs are `marker_len`
    /// long, which has no line breaks but those inside brackets.
    fn kind_by_marker(
        &self,
        block: usize,
        marker_len: usize,
        kind: BlockKind,
    ) -> Result<Patch, EditError> {
        let b = &self.blocks[block];
        let text = &self.src.text()[b.range.clone()];
        let marker = sign_of(&kind)?;
        let mut patch = Patch {
            range: b.range.start..b.range.start + marker_len,
            text: marker,
        };
        if !is_item(&kind) && is_item(&b.kind) {
            // Set in under an item, it would be a part of that item.
            patch.range.start -= self.indent_of(b.range.start).len();
        }
        if kind != BlockKind::Paragraph {
            let words = &text[marker_len..];
            patch.range.end += words.len() - words.trim_start_matches([' ', '\t']).len();
        }
        // A paragraph that starts with a marker character would turn into
        // something else when the marker is removed; escape it.
        if !matches!(kind, BlockKind::Heading(_)) {
            let rest = &text[patch.range.end - b.range.start..];
            if let Some(at) = mark_at_start(rest) {
                patch.text.push_str(&format!("{}\\", &rest[..at]));
                patch.range.end += at;
            }
        }
        if kind == BlockKind::Paragraph && b.kind != BlockKind::Paragraph {
            // Only an empty line ends a paragraph, so words directly above
            // or below would run into it.
            let source = self.src.text();
            let written = |b: &&Block| b.kind != BlockKind::Break;
            let one_line = |gap: &str| gap.matches('\n').count() == 1;
            // A comment is nothing on the page, and a call may be only words.
            let words = |b: &Block| {
                matches!(
                    b.kind,
                    BlockKind::Paragraph | BlockKind::Comment | BlockKind::Locked
                )
            };
            let above = self.blocks[..block].iter().rev().find(written);
            let below = self.blocks[block + 1..].iter().find(written);
            if above.is_some_and(|a| {
                let end = a.range.start + source[a.range.clone()].trim_end().len();
                words(a) && one_line(&source[end..b.range.start])
            }) {
                patch.text.insert(0, '\n');
            }
            if below.is_some_and(|n| words(n) && one_line(&source[b.range.end..n.range.start])) {
                patch.text.push_str(&source[patch.range.end..b.range.end]);
                patch.text.push('\n');
                patch.range.end = b.range.end;
            }
        }
        Ok(patch)
    }

    /// The words in `range`, which people may have written over several
    /// lines by hand, on one line.
    fn on_one_line(&self, range: Range<usize>) -> Result<String, EditError> {
        let s = self.src.text();
        let mut one = String::new();
        let mut at = range.start;
        let mut open = vec![LinkedNode::new(self.src.root())];
        while let Some(node) = open.pop() {
            let r = node.range();
            if r.end <= range.start || r.start >= range.end {
                continue;
            }
            // An item inside this one would leave its sign among the words.
            if r.start > range.start
                && matches!(
                    node.kind(),
                    SyntaxKind::ListItem | SyntaxKind::EnumItem | SyntaxKind::TermItem
                )
            {
                return Err(EditError::MultiLine);
            }
            if !s[r.clone()].trim_end().contains('\n') && node.kind() != SyntaxKind::Space {
                continue;
            }
            match node.kind() {
                SyntaxKind::Space if r.end < range.end && s[r.clone()].contains('\n') => {
                    one.push_str(&s[at..r.start]);
                    // After a line break there is a space already.
                    one.push(' ');
                    at = r.end;
                }
                SyntaxKind::Space => {}
                SyntaxKind::Markup | SyntaxKind::Strong | SyntaxKind::Emph => {
                    let kids: Vec<_> = node.children().collect();
                    // A comment to the end of its line would take the next in.
                    if kids.iter().any(|k| {
                        k.kind() == SyntaxKind::LineComment
                            && k.range().start >= range.start
                            && k.range().end < range.end
                    }) {
                        return Err(EditError::MultiLine);
                    }
                    open.extend(kids.into_iter().rev());
                }
                // What it is all in, such as the brackets of a call.
                _ if r.start < range.start && range.end < r.end => {
                    let kids: Vec<_> = node.children().collect();
                    open.extend(kids.into_iter().rev());
                }
                // The item itself, not one inside it.
                SyntaxKind::ListItem | SyntaxKind::EnumItem if r.start == range.start => {
                    let kids: Vec<_> = node.children().collect();
                    open.extend(kids.into_iter().rev());
                }
                // The brackets of a link or a footnote may go over many lines.
                SyntaxKind::Hash => {}
                SyntaxKind::FuncCall if self.call_dresses(&node) => {}
                _ => return Err(EditError::MultiLine),
            }
        }
        one.push_str(&s[at..range.end]);
        Ok(one)
    }

    /// [`Document::set_block_kind`] for words written over several lines, as
    /// people do by hand. A heading ends with its line, so the lines are
    /// joined first.
    fn kind_on_one_line(
        &self,
        block: usize,
        marker_len: usize,
        kind: BlockKind,
    ) -> Result<Patch, EditError> {
        let range = self.blocks[block].range.clone();
        let s = self.src.text();
        let one = self.on_one_line(range.clone())?;
        let joined = format!("{}{one}{}", &s[..range.start], &s[range.end..]);
        let next = Document::open(joined, self.config.clone());
        let block = next
            .blocks
            .iter()
            .position(|b| b.range.start == range.start)
            .ok_or(EditError::MultiLine)?;
        let patch = next.kind_by_marker(block, marker_len, kind)?;
        let t = next.source();
        let made = format!(
            "{}{}{}",
            &t[..patch.range.start],
            patch.text,
            &t[patch.range.end..]
        );
        Ok(marks::between(s, &made))
    }

    /// Patch to start a heading or list item on the empty line Return
    /// leaves (#122), with the cursor to go after its marker.
    pub fn start_block(&self, at: usize, kind: BlockKind) -> Result<Patch, EditError> {
        let block = self.owned_block_for(&(at..at))?;
        if block.kind != BlockKind::Break {
            return Err(EditError::WrongKind);
        }
        let marker = match kind {
            BlockKind::Heading(level) if (1..=6).contains(&level) => {
                format!("{} ", "=".repeat(level as usize))
            }
            BlockKind::Heading(_) => return Err(EditError::BadLevel),
            BlockKind::ListItem => "- ".to_string(),
            BlockKind::TickItem(done) => ticks::sign(done),
            BlockKind::EnumItem => "+ ".to_string(),
            _ => return Err(EditError::WrongKind),
        };
        self.write_in_blank(block.range.clone(), at, marker)
    }

    /// Patch to replace the maths at `range` (a whole `$...$`, or a call
    /// that gives it a description) with new maths source, as the maths
    /// editor produces it. `alt` is what a screen reader says for it; empty
    /// takes that away, and `None` leaves it as it is (#188).
    pub fn replace_math(
        &self,
        range: Range<usize>,
        math: &str,
        alt: Option<&str>,
    ) -> Result<Patch, EditError> {
        self.owned_block_for(&range)?;
        let s = self.src.text();
        let (was, place) = if s[range.clone()].starts_with('#') {
            let call = find_node_at(self.src.root(), 0, range.start + 1, SyntaxKind::FuncCall);
            let shown = call.and_then(|c| described_math(c, range.start + 1));
            let was = shown.ok_or(EditError::WrongKind)?.alt;
            (was, MathPlace::Words(&s[range.end..]))
        } else {
            let node = find_node(self.src.root(), 0, &range).ok_or(EditError::WrongKind)?;
            match node.kind() {
                SyntaxKind::Equation if in_code(self.src.root(), &range) => (None, MathPlace::Code),
                SyntaxKind::Equation => (None, MathPlace::Words(&s[range.end..])),
                _ => {
                    let shown = described_math(node, range.start).ok_or(EditError::WrongKind)?;
                    (shown.alt, MathPlace::Code)
                }
            }
        };
        let alt = alt.map(str::to_string).or(was).unwrap_or_default();
        Ok(Patch {
            text: math_markup(math, &alt, place)?,
            range,
        })
    }

    /// Patch to insert maths at `at`: `$...$` as the maths editor writes it
    /// (#20). Inline maths needs no spaces inside the dollars; maths on its
    /// own line has them, `$ x $`. `alt` is what a screen reader says for it,
    /// or empty.
    pub fn insert_math(&self, at: usize, math: &str, alt: &str) -> Result<Patch, EditError> {
        self.insert_in_line(at, |_, after| {
            math_markup(math, alt, MathPlace::Words(after))
        })
    }

    /// Patch to set a named argument of the owned call at `call` (the range
    /// of `#name(...)` as the view gives it), such as a figure's placement.
    /// Adds the argument if it is missing. The value must be in the house
    /// subset, so a settings panel cannot write code.
    pub fn set_named_arg(
        &self,
        call: Range<usize>,
        name: &str,
        value: &str,
    ) -> Result<Patch, EditError> {
        self.owned_block_for(&call)?;
        if !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
            || name.is_empty()
        {
            return Err(EditError::WrongKind);
        }
        let code = typst_syntax::parse_code(value);
        let exprs: Vec<&SyntaxNode> = code.children().filter(|c| !c.kind().is_trivia()).collect();
        let mut chips = Vec::new();
        if exprs.len() != 1
            || !owned_arg(exprs[0], 0, &self.config, &mut chips)
            || !chips.is_empty()
        {
            return Err(EditError::Locked);
        }
        // A call in markup starts with `#`; one inside another call does not.
        let (expr_start, node) = [call.start, call.start + 1]
            .into_iter()
            .find_map(|at| {
                find_node_at(self.src.root(), 0, at, SyntaxKind::FuncCall).map(|n| (at, n))
            })
            .ok_or(EditError::WrongKind)?;
        let mut o = expr_start;
        let mut kids = node.children();
        let callee = kids.next().ok_or(EditError::WrongKind)?;
        o += callee.len();
        let Some(args) = kids.next() else {
            return Err(EditError::WrongKind);
        };
        {
            let has_parens = args
                .children()
                .next()
                .is_some_and(|c| c.kind() == SyntaxKind::LeftParen);
            if !has_parens {
                // Only trailing content blocks: add parentheses.
                return Ok(Patch {
                    range: o..o,
                    text: format!("({name}: {value})"),
                });
            }
            let mut ao = o;
            let mut items = 0;
            for a in args.children() {
                match a.kind() {
                    SyntaxKind::Named => {
                        items += 1;
                        let key = a.children().next().map(|k| k.leaf_text().to_string());
                        if key.as_deref() == Some(name) {
                            let mut vo = ao;
                            let mut seen_colon = false;
                            for c in a.children() {
                                if seen_colon && c.kind() != SyntaxKind::Space {
                                    return Ok(Patch {
                                        range: vo..ao + a.len(),
                                        text: value.to_string(),
                                    });
                                }
                                seen_colon |= c.kind() == SyntaxKind::Colon;
                                vo += c.len();
                            }
                            return Err(EditError::WrongKind);
                        }
                    }
                    SyntaxKind::RightParen => {
                        let text = if items > 0 {
                            format!(", {name}: {value}")
                        } else {
                            format!("{name}: {value}")
                        };
                        // Put it before any trailing comma and space.
                        let before = &self.src.text()[o..ao];
                        let trimmed = before
                            .trim_end_matches([' ', '\n', '\t'])
                            .trim_end_matches(',');
                        let at = o + trimmed.len();
                        return Ok(Patch {
                            range: at..ao,
                            text,
                        });
                    }
                    SyntaxKind::LeftParen | SyntaxKind::Comma | SyntaxKind::Space => {}
                    _ => items += 1,
                }
                ao += a.len();
            }
        }
        Err(EditError::WrongKind)
    }

    /// Patch to set a named argument of the owned call at `call` to the
    /// text `text` as a Typst string, such as an image's alt text. The text
    /// is escaped, so any words are safe.
    pub fn set_text_arg(
        &self,
        call: Range<usize>,
        name: &str,
        text: &str,
    ) -> Result<Patch, EditError> {
        self.set_named_arg(call, name, &string_literal(text))
    }

    /// Apply a patch, reparse and check it. On error the document is
    /// unchanged.
    /// Returns the patch that undoes it.
    pub fn apply(&mut self, patch: &Patch) -> Result<Patch, EditError> {
        if patch.range.end > self.src.text().len()
            || !self.src.text().is_char_boundary(patch.range.start)
            || !self.src.text().is_char_boundary(patch.range.end)
        {
            return Err(EditError::OutOfBounds);
        }
        let mut next = self.src.clone();
        next.edit(patch.range.clone(), &patch.text);
        let candidate = Document::from_source(next, self.config.clone());
        if candidate.error_count() > self.error_count() {
            return Err(EditError::BreaksSyntax);
        }
        // Every locked piece outside the patch must survive unchanged.
        let kept: Vec<&str> = self
            .locked_ranges()
            .into_iter()
            .filter(|r| r.end <= patch.range.start || r.start >= patch.range.end)
            .map(|r| &self.src.text()[r])
            .collect();
        let after = candidate.locked_texts();
        if !is_subsequence(&kept, &after) || !self.keeps_boxes(patch, &candidate) {
            return Err(EditError::ChangesLocked);
        }
        let undo = Patch {
            range: patch.range.start..patch.range.start + patch.text.len(),
            text: self.src.text()[patch.range.clone()].to_string(),
        };
        *self = candidate;
        Ok(undo)
    }

    /// Puts back what an edit changed: `patch` is what the edit answered, and
    /// the file is as it was after it. The file was fine before, so nothing
    /// is asked of it but to fit. Returns the patch that does the edit again.
    pub fn put_back(&mut self, patch: &Patch) -> Result<Patch, EditError> {
        let s = self.src.text();
        let was = s.get(patch.range.clone()).ok_or(EditError::OutOfBounds)?;
        let again = Patch {
            range: patch.range.start..patch.range.start + patch.text.len(),
            text: was.to_string(),
        };
        let mut next = self.src.clone();
        next.edit(patch.range.clone(), &patch.text);
        *self = Document::from_source(next, self.config.clone());
        Ok(again)
    }

    /// Patch to replace the locked piece at exactly `range` (a chip or a
    /// locked block, as the view gives it) with `text`. This is the
    /// locked-block drawer's edit: the person is changing the Typst on
    /// purpose. Apply it with [`Document::apply_locked`].
    pub fn replace_locked(&self, range: Range<usize>, text: &str) -> Result<Patch, EditError> {
        if !self.locked_ranges().contains(&range) && !self.is_call(&range) {
            return Err(EditError::WrongKind);
        }
        Ok(Patch {
            range,
            text: text.to_string(),
        })
    }

    /// Apply a patch that may change locked source, such as one from
    /// [`Document::replace_locked`] or its undo. It must not cut into a
    /// locked piece it does not wholly cover, must not add syntax errors,
    /// and must leave every other locked piece as it was. Returns the patch
    /// that undoes it, which is applied the same way.
    pub fn apply_locked(&mut self, patch: &Patch) -> Result<Patch, EditError> {
        if patch.range.end > self.src.text().len()
            || !self.src.text().is_char_boundary(patch.range.start)
            || !self.src.text().is_char_boundary(patch.range.end)
        {
            return Err(EditError::OutOfBounds);
        }
        let cuts = |r: &Range<usize>| {
            r.start < patch.range.end
                && r.end > patch.range.start
                && !(patch.range.start <= r.start && r.end <= patch.range.end)
        };
        if self.locked_ranges().iter().any(cuts) {
            return Err(EditError::ChangesLocked);
        }
        let mut next = self.src.clone();
        next.edit(patch.range.clone(), &patch.text);
        let candidate = Document::from_source(next, self.config.clone());
        if candidate.error_count() > self.error_count() {
            return Err(EditError::BreaksSyntax);
        }
        let kept: Vec<&str> = self
            .locked_ranges()
            .into_iter()
            .filter(|r| r.end <= patch.range.start || r.start >= patch.range.end)
            .map(|r| &self.src.text()[r])
            .collect();
        if !is_subsequence(&kept, &candidate.locked_texts()) || !self.keeps_boxes(patch, &candidate)
        {
            return Err(EditError::ChangesLocked);
        }
        let undo = Patch {
            range: patch.range.start..patch.range.start + patch.text.len(),
            text: self.src.text()[patch.range.clone()].to_string(),
        };
        *self = candidate;
        Ok(undo)
    }

    /// Whether `range` is a call among the words, such as `#h(1em)`, with its
    /// `#`. The view shows its name, and it is changed whole.
    fn is_call(&self, range: &Range<usize>) -> bool {
        if !self.src.text().is_char_boundary(range.start)
            || !self.src.text()[range.start..].starts_with('#')
        {
            return false;
        }
        let call = range.start + 1..range.end;
        let root = LinkedNode::new(self.src.root());
        let mut at = root.leaf_at(call.start, typst_syntax::Side::After);
        while let Some(node) = at {
            if node.range() == call && node.kind() == SyntaxKind::FuncCall {
                return true;
            }
            at = node.parent().cloned();
        }
        false
    }

    fn locked_ranges(&self) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        for b in &self.blocks {
            if b.kind.is_owned() {
                out.extend(b.locked.iter().cloned());
            } else {
                out.push(b.range.clone());
            }
        }
        out
    }

    /// The text a reader would see in `range`, with escapes resolved.
    /// Used by tests to check that inserted text reads back unchanged.
    pub fn plain_text(&self, range: Range<usize>) -> String {
        let mut out = String::new();
        collect_plain(self.src.root(), 0, &range, true, &mut out);
        out
    }
}

/// Names the document defines with a top-level `#let`, or imports by name
/// from a file in its own folder (not from a package).
fn local_names(root: &SyntaxNode) -> Vec<String> {
    let mut out = Vec::new();
    for node in root.children() {
        match node.kind() {
            SyntaxKind::LetBinding => {
                // `let name = ...` or `let name(params) = ...`.
                for c in node.children() {
                    match c.kind() {
                        SyntaxKind::Ident => {
                            out.push(c.leaf_text().to_string());
                            break;
                        }
                        SyntaxKind::Closure => {
                            if let Some(id) = c.children().find(|k| k.kind() == SyntaxKind::Ident) {
                                out.push(id.leaf_text().to_string());
                            }
                            break;
                        }
                        _ => {}
                    }
                }
            }
            SyntaxKind::ModuleImport => {
                let from_file = node
                    .children()
                    .find(|c| c.kind() == SyntaxKind::Str)
                    .is_some_and(|s| !s.leaf_text().starts_with("\"@"));
                if !from_file {
                    continue;
                }
                if let Some(items) = node
                    .children()
                    .find(|c| c.kind() == SyntaxKind::ImportItems)
                {
                    collect_import_names(items, &mut out);
                }
            }
            _ => {}
        }
    }
    out
}

fn collect_import_names(node: &SyntaxNode, out: &mut Vec<String>) {
    for c in node.children() {
        match c.kind() {
            // `a as b` makes `b` the local name.
            SyntaxKind::RenamedImportItem => {
                if let Some(id) = c.children().rfind(|k| k.kind() == SyntaxKind::Ident) {
                    out.push(id.leaf_text().to_string());
                }
            }
            SyntaxKind::ImportItemPath => {
                if let Some(id) = c.children().rfind(|k| k.kind() == SyntaxKind::Ident) {
                    out.push(id.leaf_text().to_string());
                }
            }
            SyntaxKind::Ident => out.push(c.leaf_text().to_string()),
            _ => {}
        }
    }
}

/// Whether the pieces of `needle` are in `hay`, in that order. A semicolon
/// that ends a piece keeps it apart from the words typed after it.
fn is_subsequence(needle: &[&str], hay: &[&str]) -> bool {
    let bare = |s: &&str| s.trim_end_matches(';').len();
    let mut it = hay.iter();
    needle
        .iter()
        .all(|n| it.any(|h| h[..bare(h)] == n[..bare(n)]))
}

fn count_errors(node: &SyntaxNode) -> usize {
    let own = usize::from(node.kind() == SyntaxKind::Error);
    own + node.children().map(count_errors).sum::<usize>()
}

fn collect_plain(
    node: &SyntaxNode,
    offset: usize,
    range: &Range<usize>,
    words: bool,
    out: &mut String,
) {
    let end = offset + node.len();
    if end <= range.start || offset >= range.end {
        return;
    }
    match node.kind() {
        // Between the arguments of a call, not between words.
        SyntaxKind::Space if !words => {}
        SyntaxKind::Text | SyntaxKind::Space | SyntaxKind::SmartQuote | SyntaxKind::Shorthand => {
            out.push_str(node.leaf_text());
        }
        SyntaxKind::Escape => {
            let t = node.leaf_text();
            if let Some(hex) = t.strip_prefix("\\u{").and_then(|t| t.strip_suffix('}')) {
                if let Some(c) = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32) {
                    out.push(c);
                }
            } else {
                out.push_str(&t[1..]);
            }
        }
        kind => {
            let words = kind == SyntaxKind::Markup || (words && kind != SyntaxKind::Args);
            let mut o = offset;
            for child in node.children() {
                collect_plain(child, o, range, words, out);
                o += child.len();
            }
        }
    }
}

/// Characters that mean something in Typst markup and are always escaped
/// in inserted text.
/// One block of pasted text (#115).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Pasted {
    Paragraph(String),
    /// A paragraph whose lines stay apart, such as an address.
    Lines(Vec<String>),
    Item(String),
    /// The number as it was written, and the words.
    Numbered(String, String),
    Table(Vec<Vec<String>>),
}

impl Pasted {
    fn typst(&self) -> String {
        match self {
            Pasted::Paragraph(t) => escape_text(t, Some('\n'), Some('\n')),
            Pasted::Lines(lines) => lines
                .iter()
                .enumerate()
                .map(|(i, l)| escape_text(l, Some(if i == 0 { '\n' } else { ' ' }), Some(' ')))
                .collect::<Vec<_>>()
                .join(" \\ "),
            Pasted::Item(t) => format!("- {}", escape_text(t, Some(' '), Some('\n'))),
            Pasted::Numbered(_, t) => format!("+ {}", escape_text(t, Some(' '), Some('\n'))),
            Pasted::Table(rows) => {
                let columns = rows.first().map_or(1, Vec::len);
                let mut out = format!("#table(\n  columns: {columns},\n");
                for row in rows {
                    let cells: Vec<String> = row
                        .iter()
                        .map(|c| format!("[{}]", escape_text(c.trim(), Some('['), Some(']'))))
                        .collect();
                    out.push_str(&format!("  {},\n", cells.join(", ")));
                }
                out.push(')');
                out
            }
        }
    }
}

/// The words of a line that starts with a bullet, or with a box to tick.
fn bulleted(line: &str) -> Option<String> {
    let t = line.trim_start();
    let words = match ticks::boxed(t) {
        Some((_, len)) if t.len() > len => t,
        _ => t
            .strip_prefix(['-', '*', '•', '–'])
            .filter(|r| r.starts_with([' ', '\t']))?,
    };
    let words = words.trim().replace('\t', " ");
    Some(ticks::from_markdown(&words).unwrap_or(words))
}

/// The number and the words of a line that starts as in a numbered list.
/// More than three figures are a year or an amount.
fn numbered(line: &str) -> Option<Pasted> {
    let t = line.trim_start();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    t[digits..]
        .strip_prefix(['.', ')'])
        .filter(|r| (1..=MOST_FIGURES).contains(&digits) && r.starts_with([' ', '\t']))
        .map(|r| Pasted::Numbered(t[..=digits].to_string(), r.trim().replace('\t', " ")))
}

fn starts_item(line: &str) -> bool {
    bulleted(line).is_some() || numbered(line).is_some()
}

/// The rows of `lines` when every line has a tab and as many cells. A list
/// may have tabs too, before its marks and after them.
fn tabbed(lines: &[&str]) -> Option<Pasted> {
    if lines
        .iter()
        .all(|l| starts_item(l) && l.trim().matches('\t').count() < 2)
    {
        return None;
    }
    let widths: Vec<usize> = lines.iter().map(|l| l.split('\t').count()).collect();
    (widths[0] >= 2 && widths.iter().all(|w| *w == widths[0])).then(|| {
        Pasted::Table(
            lines
                .iter()
                .map(|l| l.split('\t').map(str::to_string).collect())
                .collect(),
        )
    })
}

/// Text narrower than this may not have been wrapped at its longest line.
const NARROW: usize = 40;

/// Whether the lines in `groups` are those of verse, or of what several
/// people say in turn, however alike their lengths (issue #503). Next to all
/// of them start with a capital, where wrapping leaves that to chance, and
/// half of those before them end in a stop of some sort.
fn is_verse<'a>(groups: impl Iterator<Item = &'a [&'a str]>) -> bool {
    let (mut breaks, mut capitals, mut stops) = (0, 0, 0);
    for pair in groups.flat_map(|g| g.windows(2)) {
        let starts = pair[1].trim_start_matches(|c: char| !c.is_alphanumeric());
        let ended = pair[0]
            .trim_end()
            .trim_end_matches(['"', '\'', '”', '’', ')']);
        breaks += 1;
        capitals += usize::from(starts.starts_with(char::is_uppercase));
        stops += usize::from(ended.ends_with([',', '.', ';', ':', '!', '?', '–', '—', '-']));
    }
    breaks >= 3 && capitals * 10 >= breaks * 9 && stops * 2 >= breaks
}

/// The most letters in a line of a verse that has no other beside it.
const LONGEST_VERSE: usize = 60;

/// Whether a line is wider than anything wraps words to. Each line is then a
/// paragraph, which is how Word copies plain text (issue #555).
fn is_wide(line: &str) -> bool {
    line.trim().contains(' ') && line.chars().count() > 130
}

/// A line on its own as an item or a paragraph.
fn pasted_line(line: &str) -> Pasted {
    if let Some(t) = bulleted(line) {
        return Pasted::Item(t);
    }
    numbered(line).unwrap_or_else(|| Pasted::Paragraph(line.trim().replace('\t', " ")))
}

/// The lines between two blank lines. A line that had room for the next
/// one's first word was ended on purpose; wrapping would have filled it. So
/// was each in `verse`, and every one in text that is not `wrapped`.
fn pasted_group(lines: &[&str], widest: usize, verse: bool, wrapped: bool, out: &mut Vec<Pasted>) {
    if lines.len() > 1
        && let Some(table) = tabbed(lines)
    {
        return out.push(table);
    }
    let long = |l: &str| l.trim_end().chars().count();
    // A long web address on a line of its own says nothing of the others.
    let several = lines.iter().filter(|l| l.trim().contains(' '));
    let width = several.map(|l| long(l)).max().unwrap_or(0);
    let width = width.max(widest.min(NARROW));
    let had_room = |i: usize| {
        let word = lines[i].split_whitespace().next().unwrap_or("");
        verse || long(lines[i - 1]) + 1 + word.chars().count() <= width
    };
    let clean = |l: &str| l.trim().replace('\t', " ");
    if !wrapped || lines.iter().any(|l| is_wide(l)) {
        out.extend(lines.iter().map(|l| pasted_line(l)));
        return;
    }
    // The number of a verse goes in its first line.
    let ended = (1..lines.len()).filter(|&i| had_room(i)).count();
    if numbered(lines[0]).is_some()
        && ended >= if verse { 1 } else { 2 }
        && ended * 2 >= lines.len() - 1
        && !lines[1..]
            .iter()
            .any(|l| starts_item(l) || l.starts_with([' ', '\t']))
    {
        return out.push(Pasted::Lines(lines.iter().map(|l| clean(l)).collect()));
    }
    // The lines of the paragraph being read, wrapped ones joined up.
    let mut prose: Vec<String> = Vec::new();
    let flush = |prose: &mut Vec<String>, out: &mut Vec<Pasted>| match prose.len() {
        0 => {}
        1 => out.extend(prose.pop().map(Pasted::Paragraph)),
        _ => out.push(Pasted::Lines(std::mem::take(prose))),
    };
    // Words before a list may fill their line.
    let starts_list = |i: usize| {
        lines[i - 1].trim_end().ends_with(':') || lines[i + 1..].iter().any(|l| starts_item(l))
    };
    let mut in_list = false;
    for (i, line) in lines.iter().enumerate() {
        let item = bulleted(line)
            .map(Pasted::Item)
            .or_else(|| numbered(line))
            .filter(|_| i == 0 || in_list || had_room(i) || starts_list(i));
        if let Some(item) = item {
            flush(&mut prose, out);
            out.push(item);
            in_list = true;
            continue;
        }
        if in_list && (line.starts_with([' ', '\t']) || !had_room(i)) {
            // An item's words, carried on to the next line.
            if let Some(Pasted::Item(t) | Pasted::Numbered(_, t)) = out.last_mut() {
                t.push(' ');
                t.push_str(&clean(line));
            }
            continue;
        }
        in_list = false;
        match prose.last_mut() {
            Some(last) if !had_room(i) => {
                last.push(' ');
                last.push_str(&clean(line));
            }
            _ => prose.push(clean(line)),
        }
    }
    flush(&mut prose, out);
}

/// Pasted text read line by line, or `None` when it is only prose: one
/// line, or paragraphs with blank lines between them.
fn pasted_lines(text: &str) -> Option<Vec<Pasted>> {
    let lines: Vec<&str> = text.split('\n').filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 2 {
        return None;
    }
    if let Some(table) = tabbed(&lines) {
        return Some(vec![table]);
    }
    let all: Vec<&str> = text.split('\n').collect();
    let groups = all.split(|l| l.trim().is_empty()).filter(|g| !g.is_empty());
    if groups.clone().count() > 1 || text.contains("\n\n") {
        let widest = lines.iter().map(|l| l.trim_end().chars().count()).max()?;
        let mut out = Vec::new();
        let verse = is_verse(groups.clone());
        let wrapped = lines.iter().filter(|l| is_wide(l)).count() * 5 < lines.len();
        for g in groups.clone() {
            pasted_group(g, widest, verse, wrapped, &mut out);
        }
        // One number on its own is no list: "1. Introduction" over words.
        let is_number = |p: Option<&Pasted>| matches!(p, Some(Pasted::Numbered(..)));
        let alone: Vec<usize> = (0..out.len())
            .filter(|&i| is_number(out.get(i)))
            .filter(|&i| !is_number(out.get(i + 1)) && (i == 0 || !is_number(out.get(i - 1))))
            .collect();
        for i in alone {
            if let Pasted::Numbered(mark, words) = &out[i] {
                out[i] = Pasted::Paragraph(format!("{mark} {words}"));
            }
        }
        let prose = out.iter().all(|p| matches!(p, Pasted::Paragraph(_)));
        let apart = out.len() > groups.count();
        return (!prose || apart).then_some(out);
    }
    // One verse on its own. Longer lines are more likely paragraphs.
    let short = |l: &&str| l.trim().chars().count() <= LONGEST_VERSE;
    if lines.iter().all(short) && !lines.iter().skip(1).any(|l| starts_item(l)) {
        let mut out = Vec::new();
        if is_verse(std::iter::once(&lines[..])) {
            pasted_group(&lines, 0, true, true, &mut out);
            return Some(out);
        }
    }
    Some(lines.iter().map(|l| pasted_line(l)).collect())
}

const ALWAYS_ESCAPE: &[char] = &[
    '\\', '*', '_', '`', '$', '#', '[', ']', '<', '>', '@', '~', '/', '=', '+',
];

/// Every string written out in `source`, in order: among them the files it
/// imports, includes and reads.
pub fn strings_in(source: &str) -> Vec<String> {
    let root = typst_syntax::parse(source);
    let mut out = Vec::new();
    let mut stack = vec![&root];
    while let Some(node) = stack.pop() {
        if let Some(s) = node.cast::<typst_syntax::ast::Str>() {
            out.push(s.get().to_string());
        }
        let kids: Vec<_> = node.children().collect();
        stack.extend(kids.into_iter().rev());
    }
    out
}

/// `text` as Typst markup that reads as exactly that text.
pub fn escape_markup(text: &str) -> String {
    escape_text(text, None, None)
}

fn escape_text(text: &str, before: Option<char>, after: Option<char>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    for (i, &c) in chars.iter().enumerate() {
        let prev = if i == 0 { before } else { Some(chars[i - 1]) };
        let next = chars.get(i + 1).copied().or(after);
        let escape = ALWAYS_ESCAPE.contains(&c)
            // "-", "--", "---" and "-?" are shorthands or list markers.
            || c == '-'
            // "..." is an ellipsis.
            || (c == '.' && (prev == Some('.') || next == Some('.')))
            // "1." at the start of a line, or of what is in brackets, is a
            // numbered list item.
            || (c == '.' && prev.is_some_and(|p| p.is_ascii_digit()) && i > 0 && at_line_start(&chars[..i], before))
            // "'" and '"' stay as they are: Typst shows them as smart quotes.
            ;
        if escape {
            out.push('\\');
        }
        match c {
            // On its own it is a space like any other.
            '\t' => out.push_str(TAB),
            c => out.push(c),
        }
    }
    out
}

/// Where `text` needs a backslash to read as words when it starts a line:
/// at the mark that would make its first line a heading or a list item.
/// Nothing when it has no such mark.
pub(crate) fn mark_at_start(text: &str) -> Option<usize> {
    let lead = text.len() - text.trim_start_matches([' ', '\t']).len();
    let line = text[lead..].split(['\n', '\r']).next()?;
    match typst_syntax::parse(line).children().next()?.kind() {
        SyntaxKind::Heading | SyntaxKind::ListItem | SyntaxKind::TermItem => Some(lead),
        SyntaxKind::EnumItem => {
            Some(lead + line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len())
        }
        _ => None,
    }
}

/// What a block of `kind` starts with.
fn sign_of(kind: &BlockKind) -> Result<String, EditError> {
    Ok(match kind {
        BlockKind::Paragraph => String::new(),
        BlockKind::Heading(level) if (1..=6).contains(level) => {
            format!("{} ", "=".repeat(usize::from(*level)))
        }
        BlockKind::Heading(_) => return Err(EditError::BadLevel),
        BlockKind::ListItem => "- ".to_string(),
        BlockKind::TickItem(done) => ticks::sign(*done),
        BlockKind::EnumItem => "+ ".to_string(),
        _ => return Err(EditError::WrongKind),
    })
}

/// Whether the locked `code` shapes the whole document and prints nothing.
pub(crate) fn is_setting(code: &str) -> bool {
    ["#set ", "#show", "#import ", "#let "]
        .iter()
        .any(|p| code.starts_with(p))
}

/// Whether `before`, the start of a line, holds no words yet: only spaces,
/// or a list item's marker.
fn nothing_but_a_marker(before: &str) -> bool {
    let before = before.trim_start_matches([' ', '\t']);
    let after = before.trim_start_matches(|c: char| c.is_ascii_digit());
    let after = if after.len() < before.len() {
        after.strip_prefix('.')
    } else {
        after.strip_prefix(['-', '+'])
    };
    before.is_empty()
        || after.is_some_and(|a| !a.is_empty() && a.trim_matches([' ', '\t']).is_empty())
}

fn at_line_start(prefix: &[char], before: Option<char>) -> bool {
    let spaces = prefix.iter().take_while(|c| **c == ' ').count();
    let prefix = &prefix[spaces..];
    let digits = prefix
        .iter()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .count();
    digits == prefix.len() && before.is_none_or(|b| ['\n', '['].contains(&b))
}

fn map_blocks(root: &SyntaxNode, config: &Config) -> (Vec<Block>, Vec<groups::Group>) {
    let mut blocks: Vec<Block> = Vec::new();
    let mut boxes = Vec::new();
    map_markup(root, 0, config, &mut blocks, &mut boxes);
    // A paragraph that is all chip is simply locked.
    for b in &mut blocks {
        if b.kind == BlockKind::Paragraph && b.locked.len() == 1 && b.locked[0] == b.range {
            b.kind = BlockKind::Locked;
            b.locked.clear();
        }
    }
    (blocks, boxes)
}

/// The blocks of `markup`, which starts at `offset`: the document, or what a
/// box holds.
fn map_markup(
    markup: &SyntaxNode,
    mut offset: usize,
    config: &Config,
    blocks: &mut Vec<Block>,
    boxes: &mut Vec<groups::Group>,
) {
    let children: Vec<&SyntaxNode> = markup.children().collect();
    let (in_box, last) = (offset > 0, offset + markup.len());
    let mut i = 0;
    // A paragraph being built from inline nodes.
    let mut para: Option<Block> = None;

    let flush = |para: &mut Option<Block>, blocks: &mut Vec<Block>| {
        if let Some(p) = para.take() {
            blocks.push(p);
        }
    };

    while i < children.len() {
        let node = children[i];
        let start = offset;
        let kind = node.kind();

        // A `#` and the expression after it form one unit.
        // A `;` that ends the expression belongs to it.
        let (unit_len, unit_nodes) = if kind == SyntaxKind::Hash && i + 1 < children.len() {
            match children.get(i + 2) {
                Some(semi) if semi.kind() == SyntaxKind::Semicolon => {
                    (node.len() + children[i + 1].len() + semi.len(), 3)
                }
                _ => (node.len() + children[i + 1].len(), 2),
            }
        } else if kind == SyntaxKind::Heading
            && let [space, label, ..] = &children[i + 1..]
            && space.kind() == SyntaxKind::Space
            && !space.leaf_text().contains('\n')
            && label.kind() == SyntaxKind::Label
        {
            // `= Intro <intro>`: the label names the heading, so it is part
            // of the heading's block.
            (node.len() + space.len() + label.len(), 3)
        } else if kind == SyntaxKind::Heading
            && let Some(label) = children.get(i + 1)
            && label.kind() == SyntaxKind::Label
        {
            // `= Intro<intro>` names it too.
            (node.len() + label.len(), 2)
        } else {
            (node.len(), 1)
        };
        let end = start + unit_len;

        let block_kind = match kind {
            SyntaxKind::Heading => Some(BlockKind::Heading(heading_level(node))),
            SyntaxKind::ListItem => Some(BlockKind::ListItem),
            SyntaxKind::EnumItem => Some(BlockKind::EnumItem),
            SyntaxKind::TermItem => Some(BlockKind::TermItem),
            SyntaxKind::Parbreak => Some(BlockKind::Break),
            SyntaxKind::LineComment | SyntaxKind::BlockComment => Some(BlockKind::Comment),
            _ => None,
        };

        if let Some(bk) = block_kind {
            flush(&mut para, blocks);
            let mut locked = Vec::new();
            let owned = bk == BlockKind::Break
                || bk == BlockKind::Comment
                || inline_owned(node, start, config, &mut locked);
            // A structural block whose own syntax is outside the house
            // subset is locked whole; one with locked calls inside keeps
            // them as chips.
            let bk = if owned { bk } else { BlockKind::Locked };
            if bk == BlockKind::Locked {
                locked.clear();
            }
            if is_item(&bk) {
                push_item(blocks, node, start, 0, locked);
            } else {
                push_merging(
                    blocks,
                    Block {
                        kind: bk,
                        range: start..end,
                        locked,
                        depth: 0,
                    },
                );
            }
        } else if kind == SyntaxKind::Hash
            && unit_nodes == 2
            && para.is_none()
            && children
                .get(i + 2)
                .is_none_or(|next| groups::is_line_end(next))
            && let Some((held, from)) = groups::held(children[i + 1], config)
        {
            // A box round several blocks: its two ends, and those blocks.
            let inside = start + 1 + from..start + 1 + from + held.len();
            let group = groups::Group::new(children[i + 1], start..inside.start, inside.end..end);
            blocks.push(groups::end(group.open.clone()));
            let close = group.close.clone();
            boxes.push(group);
            map_markup(held, inside.start, config, blocks, boxes);
            blocks.push(groups::end(close));
        } else if kind == SyntaxKind::Hash && unit_nodes >= 2 && is_block_code(children[i + 1]) {
            // `#set`, `#show`, `#let`, `#import` and similar stand alone.
            flush(&mut para, blocks);
            push_merging(
                blocks,
                Block {
                    kind: BlockKind::Locked,
                    range: start..end,
                    locked: vec![],
                    depth: 0,
                },
            );
        } else if kind == SyntaxKind::Space && (para.is_none() || in_box && end == last) {
            // Whitespace between blocks, and before the bracket of a box.
            flush(&mut para, blocks);
            push_merging(
                blocks,
                Block {
                    kind: BlockKind::Break,
                    range: start..end,
                    locked: vec![],
                    depth: 0,
                },
            );
        } else {
            // Inline content: part of a paragraph.
            let p = para.get_or_insert_with(|| Block {
                kind: BlockKind::Paragraph,
                range: start..start,
                locked: vec![],
                depth: 0,
            });
            p.range.end = end;
            let mut chips = Vec::new();
            let ok = if unit_nodes >= 2 {
                owned_expr(children[i + 1], start + node.len(), config, &mut chips)
            } else {
                inline_owned(node, start, config, &mut chips)
            };
            if ok {
                p.locked.extend(chips);
            } else {
                p.locked.push(start..end);
            }
            // A newline ends the paragraph's line run only at a Parbreak, so
            // keep going.
        }
        offset = end;
        i += unit_nodes;
    }
    flush(&mut para, blocks);
}

/// Typst counts the spaces at the end of a line as part of the break after
/// it, so a space typed at the end of a paragraph would vanish from the
/// paragraph and the next word would land before it. Give those spaces to
/// the block they follow, so the editor shows them and types after them.
fn give_trailing_spaces(blocks: &mut Vec<Block>, text: &str) {
    let mut i = 0;
    while i + 1 < blocks.len() {
        let takes = matches!(
            blocks[i].kind,
            BlockKind::Paragraph
                | BlockKind::Heading(_)
                | BlockKind::ListItem
                | BlockKind::TickItem(_)
                | BlockKind::EnumItem
                | BlockKind::TermItem
        );
        let next = &blocks[i + 1];
        if takes && next.kind == BlockKind::Break && blocks[i].range.end == next.range.start {
            let gap = &text[next.range.clone()];
            let n = gap.len() - gap.trim_start_matches([' ', '\t']).len();
            if n > 0 {
                blocks[i].range.end += n;
                if n == gap.len() {
                    blocks.remove(i + 1);
                    continue;
                } else {
                    blocks[i + 1].range.start += n;
                }
            }
        }
        i += 1;
    }
}

/// The same for the spaces a paragraph starts with. They are there once its
/// first word is deleted, and the word typed in its place goes before them,
/// not in a paragraph of its own. Code at the start of a line keeps its place.
fn give_leading_spaces(blocks: &mut Vec<Block>, text: &str) {
    for i in (1..blocks.len()).rev() {
        let gap = &text[blocks[i - 1].range.clone()];
        let start = blocks[i].range.start;
        let n = gap.len() - gap.trim_end_matches([' ', '\t']).len();
        if n == 0
            || blocks[i].kind != BlockKind::Paragraph
            || blocks[i - 1].kind != BlockKind::Break
            || text[start..].starts_with('#')
            || !(gap.len() == n && start == n || gap[..gap.len() - n].ends_with('\n'))
        {
            continue;
        }
        blocks[i].range.start -= n;
        blocks[i - 1].range.end -= n;
        if blocks[i - 1].range.is_empty() {
            blocks.remove(i - 1);
        }
    }
}

/// How long the sign that a heading or an item starts with is, with the
/// space or tab after it. The box to tick is part of an item's.
fn sign_len(text: &str) -> usize {
    let sign = text.find(char::is_whitespace).map_or(text.len(), |i| i + 1);
    match text.starts_with('-') {
        true => sign + ticks::boxed(&text[sign..]).map_or(0, |(_, len)| len),
        false => sign,
    }
}

fn is_item(kind: &BlockKind) -> bool {
    matches!(
        kind,
        BlockKind::ListItem | BlockKind::TickItem(_) | BlockKind::EnumItem | BlockKind::TermItem
    )
}

fn item_kind(node: &SyntaxNode) -> Option<BlockKind> {
    match node.kind() {
        SyntaxKind::ListItem => Some(BlockKind::ListItem),
        SyntaxKind::EnumItem => Some(BlockKind::EnumItem),
        SyntaxKind::TermItem => Some(BlockKind::TermItem),
        _ => None,
    }
}

/// Push an owned list, numbered list or term item, giving each nested item
/// a block of its own so the editor can show and edit it as a line.
///
/// The item keeps everything up to its first nested item; the newline and
/// indent before each nested item become a break. If the item has more of
/// its own text after its nested items (a continuation paragraph), it stays
/// one block, as before.
fn push_item(
    blocks: &mut Vec<Block>,
    node: &SyntaxNode,
    start: usize,
    depth: usize,
    locked: Vec<Range<usize>>,
) {
    let kind = match item_kind(node).unwrap_or(BlockKind::Locked) {
        BlockKind::ListItem => ticks::kind_of(node),
        kind => kind,
    };
    let whole = Block {
        kind: kind.clone(),
        range: start..start + node.len(),
        locked: locked.clone(),
        depth,
    };
    let mut parts = node.children().rev();
    let Some(body) = parts.next().filter(|c| c.kind() == SyntaxKind::Markup) else {
        blocks.push(whole);
        return;
    };
    let body_start = start + node.len() - body.len();
    let mut kids: Vec<&SyntaxNode> = body.children().collect();
    let mut kids_start = body_start;
    // An item with no words of its own has the line break before its body.
    if let Some(gap) = parts.next()
        && gap.leaf_text().contains('\n')
        && kids.first().is_some_and(|k| item_kind(k).is_some())
    {
        kids.insert(0, gap);
        kids_start -= gap.len();
    }
    let gap = |k: &SyntaxNode| matches!(k.kind(), SyntaxKind::Space | SyntaxKind::Parbreak);
    let Some(first) = (0..kids.len().saturating_sub(1)).find(|&j| {
        gap(kids[j]) && kids[j].leaf_text().contains('\n') && item_kind(kids[j + 1]).is_some()
    }) else {
        blocks.push(whole);
        return;
    };
    if !kids[first..]
        .iter()
        .all(|k| gap(k) || item_kind(k).is_some())
    {
        blocks.push(whole);
        return;
    }
    let own_end = kids_start + kids[..first].iter().map(|k| k.len()).sum::<usize>();
    blocks.push(Block {
        kind,
        range: start..own_end,
        locked: locked
            .iter()
            .filter(|r| r.end <= own_end)
            .cloned()
            .collect(),
        depth,
    });
    let mut o = own_end;
    for k in &kids[first..] {
        if gap(k) {
            push_merging(
                blocks,
                Block {
                    kind: BlockKind::Break,
                    range: o..o + k.len(),
                    locked: vec![],
                    depth: 0,
                },
            );
        } else {
            let inner = locked
                .iter()
                .filter(|r| r.start >= o && r.end <= o + k.len())
                .cloned()
                .collect();
            push_item(blocks, k, o, depth + 1, inner);
        }
        o += k.len();
    }
}

/// Push a block, joining adjacent locked or break blocks.
fn push_merging(blocks: &mut Vec<Block>, block: Block) {
    if let Some(last) = blocks.last_mut()
        && last.kind == block.kind
        && matches!(block.kind, BlockKind::Locked | BlockKind::Break)
        && last.range.end == block.range.start
    {
        last.range.end = block.range.end;
        return;
    }
    blocks.push(block);
}

fn heading_level(node: &SyntaxNode) -> u8 {
    node.children()
        .find(|c| c.kind() == SyntaxKind::HeadingMarker)
        .map(|m| m.len().min(6) as u8)
        .unwrap_or(1)
}

fn is_block_code(node: &SyntaxNode) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::SetRule
            | SyntaxKind::ShowRule
            | SyntaxKind::LetBinding
            | SyntaxKind::ModuleImport
            | SyntaxKind::ModuleInclude
            | SyntaxKind::Conditional
            | SyntaxKind::ForLoop
            | SyntaxKind::WhileLoop
            | SyntaxKind::CodeBlock
            | SyntaxKind::Contextual
    )
}

/// Whether an inline or structural markup node is in the house subset.
/// Locked calls nested in it are recorded as chips rather than locking the
/// whole node.
fn inline_owned(
    node: &SyntaxNode,
    offset: usize,
    config: &Config,
    chips: &mut Vec<Range<usize>>,
) -> bool {
    use SyntaxKind::*;
    match node.kind() {
        Text | Space | Linebreak | Escape | Shorthand | SmartQuote | Link | Label | RefMarker
        | Star | Underscore | HeadingMarker | ListMarker | EnumMarker | TermMarker | Colon
        | LineComment | BlockComment | LeftBracket | RightBracket => true,
        Raw => true,
        Equation => !holds_code(node) && !contains_kind(node, Error),
        Ref | Strong | Emph | Heading | ListItem | EnumItem | TermItem | ContentBlock => {
            children_owned(node, offset, config, chips)
        }
        Markup => markup_owned(node, offset, config, chips),
        // Nothing but nested items comes after it in an item with no words.
        Parbreak => true,
        _ => false,
    }
}

fn children_owned(
    node: &SyntaxNode,
    offset: usize,
    config: &Config,
    chips: &mut Vec<Range<usize>>,
) -> bool {
    let mut o = offset;
    for c in node.children() {
        if !inline_owned(c, o, config, chips) {
            return false;
        }
        o += c.len();
    }
    true
}

fn markup_owned(
    node: &SyntaxNode,
    offset: usize,
    config: &Config,
    chips: &mut Vec<Range<usize>>,
) -> bool {
    let kids: Vec<&SyntaxNode> = node.children().collect();
    let mut o = offset;
    let mut i = 0;
    while i < kids.len() {
        let k = kids[i];
        if k.kind() == SyntaxKind::Hash && i + 1 < kids.len() {
            let semi = kids
                .get(i + 2)
                .is_some_and(|n| n.kind() == SyntaxKind::Semicolon);
            let len = k.len() + kids[i + 1].len() + if semi { kids[i + 2].len() } else { 0 };
            let mut inner = Vec::new();
            if owned_expr(kids[i + 1], o + k.len(), config, &mut inner) {
                chips.extend(inner);
            } else {
                chips.push(o..o + len);
            }
            o += len;
            i += if semi { 3 } else { 2 };
            continue;
        }
        if k.kind() == SyntaxKind::Parbreak {
            // Paragraph breaks inside content blocks are fine.
        } else if !inline_owned(k, o, config, chips) {
            chips.push(o..o + k.len());
        }
        o += k.len();
        i += 1;
    }
    true
}

/// Whether maths holds code that works something out. `#none`, which is how
/// a matrix is given no brackets, does not.
pub(crate) fn holds_code(node: &SyntaxNode) -> bool {
    let mut kids = node.children().peekable();
    while let Some(kid) = kids.next() {
        let code = kid.kind() == SyntaxKind::Hash
            && kids.peek().is_none_or(|n| n.kind() != SyntaxKind::None);
        if code || holds_code(kid) {
            return true;
        }
    }
    false
}

fn contains_kind(node: &SyntaxNode, kind: SyntaxKind) -> bool {
    node.kind() == kind || node.children().any(|c| contains_kind(c, kind))
}

/// The node whose range is exactly `range`, searching inner nodes first.
fn find_node<'a>(
    node: &'a SyntaxNode,
    offset: usize,
    range: &Range<usize>,
) -> Option<&'a SyntaxNode> {
    let mut o = offset;
    for c in node.children() {
        let r = o..o + c.len();
        if r.start <= range.start && range.end <= r.end {
            if let Some(found) = find_node(c, o, range) {
                return Some(found);
            }
            if r == *range {
                return Some(c);
            }
        }
        o += c.len();
    }
    None
}

/// The first node of `kind` that starts at `at`.
/// `text` as a Typst string literal.
fn string_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn find_node_at(
    node: &SyntaxNode,
    offset: usize,
    at: usize,
    kind: SyntaxKind,
) -> Option<&SyntaxNode> {
    let mut o = offset;
    for c in node.children() {
        if o == at && c.kind() == kind {
            return Some(c);
        }
        if o <= at
            && at < o + c.len()
            && let Some(found) = find_node_at(c, o, at, kind)
        {
            return Some(found);
        }
        o += c.len();
    }
    None
}

fn callee_name(node: &SyntaxNode) -> Option<String> {
    match node.kind() {
        SyntaxKind::Ident => Some(node.leaf_text().to_string()),
        SyntaxKind::FieldAccess => {
            let parts: Vec<String> = node
                .children()
                .filter(|c| c.kind() == SyntaxKind::Ident)
                .map(|c| c.leaf_text().to_string())
                .collect();
            (parts.len() == 2).then(|| parts.join("."))
        }
        _ => None,
    }
}

/// Whether a code expression after `#` in markup is owned. For a call to a
/// known function, arguments outside the house subset become chips inside
/// it (recorded at their byte offsets) rather than locking the whole call,
/// so a figure's caption stays editable even when its body is a drawing.
fn owned_expr(
    node: &SyntaxNode,
    offset: usize,
    config: &Config,
    chips: &mut Vec<Range<usize>>,
) -> bool {
    match node.kind() {
        SyntaxKind::FieldAccess => {
            return callee_name(node)
                .and_then(|n| n.split_once('.').map(|(m, _)| m.to_string()))
                .is_some_and(|m| SYMBOL_MODULES.contains(&m.as_str()));
        }
        SyntaxKind::Ident => {
            return config
                .template_functions
                .iter()
                .any(|f| f.as_str() == node.leaf_text().as_str());
        }
        SyntaxKind::FuncCall => {}
        _ => return false,
    }
    let mut kids = node.children();
    let Some(callee) = kids.next() else {
        return false;
    };
    let Some(name) = callee_name(callee) else {
        return false;
    };
    if name == "math.equation" {
        return described_math(node, offset).is_some();
    }
    if name == "box" && is_dots(&node.full_text()) {
        return true;
    }
    let house = match name.as_str() {
        // On its own it reads the title from the settings.
        "rotate" => turned::Way::of(node).is_some(),
        title::TITLE => title::only_words(&node.children().skip(1).cloned().collect::<Vec<_>>()),
        name => HOUSE_FUNCTIONS.contains(&name),
    };
    if !house && !config.template_functions.contains(&name) {
        return false;
    }
    let mut o = offset + callee.len();
    for args in kids {
        if args.kind() != SyntaxKind::Args {
            return false;
        }
        let mut a_off = o;
        for a in args.children() {
            arg_or_chip(a, a_off, config, chips);
            a_off += a.len();
        }
        o += args.len();
    }
    true
}

/// An equation written as a call, so that it can say what it is in words.
pub(crate) struct DescribedMath {
    /// The `$...$` in it.
    pub math: Range<usize>,
    pub alt: Option<String>,
}

/// What the call `node` to `math.equation` holds, when it is only an
/// equation, its description and whether it has a line of its own. Anything
/// more, such as a numbering, is left to whoever wrote it.
pub(crate) fn described_math(node: &SyntaxNode, offset: usize) -> Option<DescribedMath> {
    let mut kids = node.children();
    let callee = kids.next()?;
    if callee_name(callee).as_deref() != Some("math.equation") {
        return None;
    }
    let args = kids.next().filter(|_| kids.next().is_none())?;
    let mut o = offset + callee.len();
    let (mut math, mut alt, mut on_its_own) = (None, None, false);
    for a in args.children() {
        match a.kind() {
            SyntaxKind::LeftParen
            | SyntaxKind::RightParen
            | SyntaxKind::Comma
            | SyntaxKind::Space => {}
            SyntaxKind::Named => {
                let name = a.children().next()?.leaf_text().to_string();
                let value = a.children().last()?;
                match (name.as_str(), value.kind()) {
                    ("alt", SyntaxKind::Str) => {
                        alt = Some(value.cast::<typst_syntax::ast::Str>()?.get().to_string())
                    }
                    ("block", SyntaxKind::Bool) => on_its_own = value.leaf_text() == "true",
                    _ => return None,
                }
            }
            SyntaxKind::Equation
                if math.is_none() && !holds_code(a) && !contains_kind(a, SyntaxKind::Error) =>
            {
                math = Some((o..o + a.len(), stands_alone(&a.full_text())));
            }
            _ => return None,
        }
        o += a.len();
    }
    let (math, alone) = math?;
    (alone == on_its_own).then_some(DescribedMath { math, alt })
}

/// Whether Typst gives the maths `$...$` a line of its own.
fn stands_alone(math: &str) -> bool {
    math.len() > 2
        && math[1..].starts_with(char::is_whitespace)
        && math[..math.len() - 1].ends_with(char::is_whitespace)
}

/// Where an equation is written, which decides how a call is.
enum MathPlace<'a> {
    /// Among words, with this after it.
    Words(&'a str),
    /// As an argument, such as a table cell `$x$` rather than `[$x$]`.
    Code,
}

/// Whether the node at `range` is written where Typst reads code.
fn in_code(root: &SyntaxNode, range: &Range<usize>) -> bool {
    fn walk(node: &SyntaxNode, offset: usize, range: &Range<usize>) -> Option<bool> {
        let mut o = offset;
        for c in node.children() {
            let here = o..o + c.len();
            if here.start <= range.start && range.end <= here.end {
                return walk(c, o, range)
                    .or_else(|| (here == *range).then(|| node.kind() != SyntaxKind::Markup));
            }
            o = here.end;
        }
        None
    }
    walk(root, 0, range).unwrap_or(false)
}

/// Whether Typst would read what follows a call as more of it: a bracket, a
/// semicolon, or a full stop and a letter. A semicolon ends the call there.
pub(crate) fn joins_call(next: &str) -> bool {
    let mut after = next.chars();
    match after.next() {
        Some('(' | '[' | ';') => true,
        Some('.') => after.next().is_some_and(|c| c.is_alphabetic() || c == '_'),
        _ => false,
    }
}

/// The maths `$...$` as source, described by `alt` unless that is empty.
fn math_markup(math: &str, alt: &str, place: MathPlace) -> Result<String, EditError> {
    if math.len() < 2 || !math.starts_with('$') || !math.ends_with('$') {
        return Err(EditError::WrongKind);
    }
    let alt = alt.split_whitespace().collect::<Vec<_>>().join(" ");
    if alt.is_empty() {
        return Ok(math.to_string());
    }
    let block = if stands_alone(math) {
        "block: true, "
    } else {
        ""
    };
    let alt = string_literal(&alt);
    let call = format!("math.equation({block}alt: {alt}, {math})");
    let MathPlace::Words(next) = place else {
        return Ok(call);
    };
    let end = if joins_call(next) { ";" } else { "" };
    Ok(format!("#{call}{end}"))
}

/// Own an argument, or record it as a chip. For a named argument only the
/// value becomes a chip, so the name stays visible.
fn arg_or_chip(node: &SyntaxNode, offset: usize, config: &Config, chips: &mut Vec<Range<usize>>) {
    if node.kind() == SyntaxKind::Named {
        let mut o = offset;
        for (i, c) in node.children().enumerate() {
            if i > 0 && !matches!(c.kind(), SyntaxKind::Colon | SyntaxKind::Space) {
                arg_or_chip(c, o, config, chips);
            }
            o += c.len();
        }
        return;
    }
    let mut inner = Vec::new();
    if owned_arg(node, offset, config, &mut inner) {
        chips.extend(inner);
    } else {
        chips.push(offset..offset + node.len());
    }
}

fn owned_arg(
    node: &SyntaxNode,
    offset: usize,
    config: &Config,
    chips: &mut Vec<Range<usize>>,
) -> bool {
    use SyntaxKind::*;
    match node.kind() {
        LeftParen | RightParen | Comma | Space | Colon | Str | Label | Int | Float | Numeric
        | Bool | Auto | None => true,
        ContentBlock => children_owned(node, offset, config, chips),
        // Maths and raw text written straight in as an argument, such as a
        // table cell `$x$` rather than `[$x$]`.
        Equation | Raw => inline_owned(node, offset, config, chips),
        FuncCall => owned_expr(node, offset, config, chips),
        // Alignments added together, such as `top + right`, and a line's
        // width and colour, such as `1pt + rgb("#12263a")`.
        Binary => node.children().all(|c| match c.kind() {
            Plus | Space | Numeric => true,
            FuncCall => {
                let colour = c.children().next().and_then(callee_name);
                colour.is_some_and(|c| COLOURS.contains(&c.as_str()))
                    && owned_arg(c, offset, config, &mut Vec::new())
            }
            Ident => HOUSE_VALUES.contains(&c.leaf_text().as_str()),
            _ => false,
        }),
        // `-1em` and the like.
        Unary => node
            .children()
            .all(|c| matches!(c.kind(), Minus | Plus | Int | Float | Numeric)),
        Array | Parenthesized => {
            let mut o = offset;
            let mut inner = Vec::new();
            for c in node.children() {
                if !owned_arg(c, o, config, &mut inner) || !inner.is_empty() {
                    return false;
                }
                o += c.len();
            }
            true
        }
        Ident => {
            HOUSE_VALUES.contains(&node.leaf_text().as_str())
                || config
                    .template_functions
                    .iter()
                    .any(|f| f.as_str() == node.leaf_text().as_str())
        }
        // The lines and shades that Quoin writes for a table.
        Closure | Dict => table::is_known(&node.full_text()),
        _ => false,
    }
}
