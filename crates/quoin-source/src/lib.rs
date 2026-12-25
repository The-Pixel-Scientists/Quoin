//! Quoin's source mapper.
//!
//! Quoin edits Typst source directly. This crate reads a Typst file, splits
//! it into blocks, and decides which parts the visual editor owns (the house
//! subset, see `docs/HOUSE-SUBSET.md`) and which are locked. Edits become
//! small text patches. Nothing outside a patch's range ever changes, so a
//! file opened and saved without edits is byte-for-byte the same.

use std::ops::Range;

use typst_syntax::{Source, SyntaxKind, SyntaxNode, parse};

mod bibliography;
pub use bibliography::{Listing, PageSets, Reads, names_file, reads};
mod clip;
pub use clip::is_plain_equation;
mod counting;
pub use counting::{Counting, counting_at_start};
mod data;
pub use data::{
    ChartKind, DATA_FILE, DATA_FUNCTIONS, DataItem, DataUse, EACH_FUNCTION, NumberStyle, Row,
};
mod entries;
mod find;
pub use find::Counts;
mod frame_looks;
pub use frame_looks::{Border, Colour, FramePicture, Holds, Look};
mod frames;
mod stories;
pub use frames::{FRAMES_FILE, FRAMES_TYPST, FrameCall, Geometry, Layer};
mod highlight;
pub use highlight::{Token, highlight};
mod labels;
pub use labels::{Nameless, Target};
mod insert;
mod marks;
mod moves;
mod notes;
pub use notes::Note;
mod own_styles;
pub use own_styles::{
    OwnStyle, STYLES_FILE, StyleLook, StyleSide, own_styles, style_label, style_name, with_style,
};
mod pictures;
mod pieces;
pub use pieces::{DEEPEST, Listed, NextPage};
mod across;
mod pour;
mod quotes;
mod reading;
mod redline;
pub use redline::{Change, Did, Part, Redline, What, redline};
mod slots;
pub use slots::{Slot, SlotDecl, SlotKind};
mod reviewed;
pub use reviewed::{
    Act, Found, LineKind, NOT_HERE, Paragraph, Proposal, Reviewed, Spot, THING, Take, Why, Written,
    come_home,
};
mod running;
mod settings;
mod styles;
pub use across::Across;
pub use entries::{Entry, EntryUse, INDEX_FILE, INDEX_TYPST, MARKS};
pub use insert::{MOST_CELLS, described_picture_markup, picture_markup, table_markup};
pub use marks::Dressing;
pub use pictures::{PictureLook, PictureUse, Stands};
pub use reading::PhraseError;
pub use running::{Running, Side};
pub use settings::{DocSettings, quote};
pub use styles::{Style, Styles};
mod table;
mod view;
pub use view::{Arg, BlockKindView, BlockView, Inline, Mark};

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
    /// Those of them the document made for itself, and how each looks.
    pub own_styles: Vec<OwnStyle>,
    /// The template's slots, in its order (#30).
    pub slots: Vec<SlotDecl>,
    /// How numbered lists count where the file starts (#257).
    pub counting: Counting,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            template_functions: Vec::new(),
            infer_local: true,
            paragraph_styles: Vec::new(),
            character_styles: Vec::new(),
            own_styles: Vec::new(),
            slots: Vec::new(),
            counting: Counting::default(),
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
    /// (#17). A style is a function too, so it is also owned. `slots`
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
        for key in [
            "functions",
            "values",
            "paragraph-styles",
            "character-styles",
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
    config: Config,
}

/// The most figures a number that starts a list item has. More are a year or
/// an amount.
const MOST_FIGURES: usize = 3;

/// What a space typed after `typed` makes of the signs at its end, as in most
/// word processors: how many bytes of them go, and what comes instead. At the
/// start of a paragraph `-`, `+`, `*` or `1.` starts a list (#122) and `#`,
/// `##` and so on a heading (#269). Two hyphens with a space on each side
/// are a dash, and three dots an ellipsis, unless they are in code or maths,
/// which never come here.
fn signs(typed: &str, paragraph: bool) -> Option<(usize, String)> {
    let plain = typed.replace('\\', "");
    if paragraph && !plain.is_empty() {
        let number = plain.strip_suffix('.').unwrap_or_default();
        let sign = match plain.as_str() {
            "-" | "*" => Some("- ".to_string()),
            "+" => Some("+ ".to_string()),
            _ if (1..=MOST_FIGURES).contains(&number.len())
                && number.bytes().all(|c| c.is_ascii_digit()) =>
            {
                Some("+ ".to_string())
            }
            _ if plain.len() <= 6 && plain.bytes().all(|c| c == b'#') => {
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
    let (before, hyphens) = two_hyphens(typed)?;
    before
        .ends_with(' ')
        .then(|| (hyphens, "\u{2013} ".to_string()))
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
        let mut blocks = map_blocks(root, &effective);
        give_trailing_spaces(&mut blocks, src.text());
        Self {
            src,
            blocks,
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
        Ok(self.apart_from_code(self.insert_plain(at, text)?))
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

    /// [`Document::insert_text`] with nothing kept apart from code before it.
    fn insert_plain(&self, at: usize, text: &str) -> Result<Patch, EditError> {
        if text.contains(['\n', '\r']) {
            return Err(EditError::LineBreak);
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
        let before = self.src.text()[..at].chars().next_back();
        let after = self.src.text()[at..].chars().next();
        let mut text = escape_text(text, before, after);
        if text.starts_with('.') && self.after_a_year(at) {
            text.insert(0, '\\');
        }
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
        line.len() - before.len() > MOST_FIGURES
            && (nothing_but_a_marker(before)
                || before.strip_suffix('[').is_some_and(|b| !b.ends_with('\\')))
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
        if matches!(block.kind, BlockKind::Comment | BlockKind::TermItem) {
            return Err(EditError::WrongKind);
        }
        let s = self.src.text();
        if !s.is_char_boundary(at) {
            return Err(EditError::OutOfBounds);
        }
        // The text before `at` stays in its block and the text after it
        // follows the pasted blocks as a paragraph of its own.
        let tail = s[at..block.range.end].trim();
        let head_empty = s[block.range.start..at].trim().is_empty();
        let mut text = String::new();
        if !head_empty {
            text.push_str("\n\n");
        }
        text.push_str(&written);
        if !tail.is_empty() || block.range.end < s.len() {
            text.push_str("\n\n");
        }
        // Pasted at the very start, the blocks go in before this one.
        let start = if head_empty { block.range.start } else { at };
        Ok(Patch {
            range: start..at,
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
        if before < 2
            || !s[blank.clone()]
                .trim_matches([' ', '\t', '\r', '\n'])
                .is_empty()
        {
            return Err(EditError::WrongKind);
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

    /// Patch to paste plain text at `at`. Blank lines start new paragraphs
    /// (or new items, in a list). A single line break that only wrapped the
    /// words becomes a space; one that was meant, as in an address, stays
    /// (issue #244). Text with no blank lines keeps each line apart instead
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
        let separator = match block.kind {
            BlockKind::Paragraph | BlockKind::Heading(_) => "\n\n".to_string(),
            BlockKind::ListItem => format!("\n{}- ", self.indent_of(block.range.start)),
            BlockKind::EnumItem => format!("\n{}+ ", self.indent_of(block.range.start)),
            _ => return Err(EditError::WrongKind),
        };
        if !self.src.text().is_char_boundary(at) {
            return Err(EditError::OutOfBounds);
        }
        let before = self.src.text()[..at].chars().next_back();
        let after = self.src.text()[at..].chars().next();
        let last = paragraphs.len() - 1;
        let mut out = String::new();
        for (i, p) in paragraphs.iter().enumerate() {
            if i > 0 {
                out.push_str(&separator);
            }
            let b = if i == 0 {
                before
            } else {
                separator.chars().last()
            };
            let a = if i == last { after } else { Some('\n') };
            out.push_str(&escape_text(p, b, a));
        }
        Ok(Patch {
            range: at..at,
            text: out,
        })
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
            return Err(EditError::WrongKind);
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
        let text = write(&s[..at], &s[at..])?;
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
    /// put straight after a word gets the space the page would lack.
    pub fn insert_reference(
        &self,
        at: usize,
        label: &str,
        words: &str,
    ) -> Result<Patch, EditError> {
        if !notes::is_label(label) {
            return Err(EditError::WrongKind);
        }
        self.insert_in_line(at, |before, after| {
            let ends_words = |c: char| {
                c.is_alphanumeric()
                    || matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '”' | '’')
            };
            Ok(
                if before.ends_with(ends_words) && !after.starts_with(char::is_alphanumeric) {
                    format!(" {}", notes::reference(label, words, " ", after))
                } else {
                    notes::reference(label, words, before, after)
                },
            )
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
        // Return on an empty item ends the list: the item becomes the empty
        // line after it (#122).
        if is_item(&block.kind) {
            let s = self.src.text();
            let text = &s[block.range.clone()];
            let body = text.split_once(' ').map_or("", |(_, b)| b);
            if body.trim().is_empty() && !text.trim_end().contains('\n') {
                let line_start = s[..block.range.start].rfind('\n').map_or(0, |i| i + 1);
                let mut end = block.range.start + text.trim_end().len();
                while s[end..].starts_with([' ', '\t']) {
                    end += 1;
                }
                return Ok(Patch {
                    range: line_start..end,
                    text: "\n\n".into(),
                });
            }
        }
        let mut text = match block.kind {
            BlockKind::Paragraph => "\n\n".to_string(),
            BlockKind::ListItem => format!("\n{}- ", self.indent_of(block.range.start)),
            BlockKind::EnumItem => format!("\n{}+ ", self.indent_of(block.range.start)),
            // A paragraph comes after a heading.
            BlockKind::Heading(_) => "\n\n".to_string(),
            _ => return Err(EditError::WrongKind),
        };
        // Inside bold or italic text the split closes the markup on the old
        // line and opens it again on the new one; at either end of it the
        // split moves outside (#120).
        let (at, closes, opens) = self.split_markup(at, None);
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
        // "1. x" or "= x" from the middle of a line stays words at the
        // start of the new one.
        let rest = &self.src.text()[end..block.range.end.max(end)];
        let mark = mark_at_start(rest).filter(|_| opens.is_empty());
        let kept = mark.map_or(String::new(), |at| format!("{}\\", &rest[..at]));
        // A file may end without a line end. The new paragraph needs one
        // after it, or there is no empty line to write on.
        let last = text == "\n\n" && end == src.len() && opens.is_empty();
        let text = if last { "\n\n\n" } else { &text };
        Ok(Patch {
            range: start..end + mark.unwrap_or(0),
            text: format!("{closes}{text}{opens}{kept}"),
        })
    }

    /// Makes an empty paragraph after `block`, for a figure, which has no
    /// end to press Return at (#178). Answers where its text goes. One that
    /// is there already is used again.
    pub fn start_after(&self, block: usize) -> Result<(Patch, usize), EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if !b.kind.is_owned() && !self.is_chapter(block) {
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
    fn subtree(&self, block: usize) -> Result<Range<usize>, EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if !is_item(&b.kind) {
            return Err(EditError::WrongKind);
        }
        let mut end = block + 1;
        let mut i = block + 1;
        while i < self.blocks.len() {
            let n = &self.blocks[i];
            if n.kind == BlockKind::Break && !self.src.text()[n.range.clone()].contains("\n\n") {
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
        self.reindent(tree, "  ", 0)
    }

    /// Patch to move the item at `block` (and its own nested items) out one
    /// level, as Shift+Tab does in a list.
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
        self.reindent(tree, "", own - theirs)
    }

    /// Patch to join the block at `block` with the next owned paragraph, as
    /// pressing Delete at its end, or Backspace at the paragraph's start,
    /// does. A heading or list item takes the paragraph only when it is one
    /// line, since those blocks end at the line's end.
    pub fn join_with_next(&self, block: usize) -> Result<Patch, EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        let one_line = match b.kind {
            BlockKind::Paragraph => false,
            BlockKind::Heading(_) | BlockKind::ListItem | BlockKind::EnumItem => true,
            _ => return Err(EditError::WrongKind),
        };
        let mut i = block + 1;
        while i < self.blocks.len() && self.blocks[i].kind == BlockKind::Break {
            i += 1;
        }
        let next = self.blocks.get(i).ok_or(EditError::NoNeighbour)?;
        // A slot marker stays on a line of its own.
        if next.kind != BlockKind::Paragraph
            || self.slot_marker(i).is_some()
            || self.slot_marker(block).is_some()
        {
            return Err(EditError::NoNeighbour);
        }
        if one_line
            && self.src.text()[next.range.clone()]
                .trim_end()
                .contains('\n')
        {
            return Err(EditError::MultiLine);
        }
        Ok(Patch {
            range: b.range.end..next.range.start,
            text: " ".to_string(),
        })
    }

    /// Patch to turn a one-line block into another kind: a paragraph, a
    /// heading of some level, or a bullet or numbered list item.
    pub fn set_block_kind(&self, block: usize, kind: BlockKind) -> Result<Patch, EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        let text = &self.src.text()[b.range.clone()];
        let marker_len = match b.kind {
            BlockKind::Paragraph => 0,
            BlockKind::Heading(_) | BlockKind::ListItem | BlockKind::EnumItem => {
                let m = text.find(' ').map(|i| i + 1).unwrap_or(text.len());
                // Keep "1." style numbers out of it: only plain markers.
                m
            }
            _ => return Err(EditError::WrongKind),
        };
        if text.trim_end().contains('\n') {
            return Err(EditError::MultiLine);
        }
        let marker = match kind {
            BlockKind::Paragraph => String::new(),
            BlockKind::Heading(level) if (1..=6).contains(&level) => {
                format!("{} ", "=".repeat(level as usize))
            }
            BlockKind::Heading(_) => return Err(EditError::BadLevel),
            BlockKind::ListItem => "- ".to_string(),
            BlockKind::EnumItem => "+ ".to_string(),
            _ => return Err(EditError::WrongKind),
        };
        let mut patch = Patch {
            range: b.range.start..b.range.start + marker_len,
            text: marker,
        };
        // A paragraph that starts with a marker character would turn into
        // something else when the marker is removed; escape it.
        if kind == BlockKind::Paragraph {
            let rest = &text[marker_len..];
            if rest.starts_with(['=', '-', '+', '/'])
                || rest
                    .split_once('.')
                    .is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
            {
                patch.text.push('\\');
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
                patch.text.push_str(&text[marker_len..]);
                patch.text.push('\n');
                patch.range.end = b.range.end;
            }
        }
        Ok(patch)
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

    /// Patch to delete `range`.
    pub fn delete_range(&self, range: Range<usize>) -> Result<Patch, EditError> {
        let (range, closes, opens) = self.crossing_dress(range);
        if !closes.is_empty() || !opens.is_empty() {
            let inside = |b: &Block| b.range.start <= range.start && range.end <= b.range.end;
            if self.blocks.iter().any(inside) {
                self.owned_block_for(&range)?;
                let text = format!("{closes}{opens}");
                if self.src.text()[range.clone()] == text {
                    // Nothing but the markup itself.
                    return Err(EditError::BreaksSyntax);
                }
                return Ok(Patch { range, text });
            }
        }
        let touched = self
            .blocks
            .iter()
            .filter(|b| b.range.start < range.end && b.range.end > range.start)
            .count();
        if touched > 1 {
            return self.delete_across(range);
        }
        let range = self.with_empty_dress(range);
        let block = self.owned_block_for(&range)?;
        Ok(self.keeping_words(range, block.range.end))
    }

    /// Patch to delete `range`, in a block that ends at `end`. What follows
    /// may now start the line, where "1999. Then" would read as a list item.
    /// A backslash before the full stop keeps it words.
    fn keeping_words(&self, range: Range<usize>, end: usize) -> Patch {
        let s = self.src.text();
        let line = s[..range.start].rfind('\n').map_or(0, |i| i + 1);
        if !range.is_empty()
            && nothing_but_a_marker(&s[line..range.start])
            && let Some(at) = mark_at_start(&s[range.end..end.max(range.end)])
        {
            let kept = &s[range.end..range.end + at];
            return Patch {
                text: format!("{kept}\\"),
                range: range.start..range.end + at,
            };
        }
        Patch {
            range,
            text: String::new(),
        }
    }

    /// Whether a block the person writes in (not a break) ends at or
    /// before `at`.
    fn owned_text_before(&self, at: usize) -> bool {
        self.blocks.iter().any(|b| {
            b.range.end <= at
                && b.kind.is_owned()
                && !matches!(b.kind, BlockKind::Break | BlockKind::Comment)
        })
    }

    /// Deleting a selection that runs over several blocks (#114), as
    /// select all and Delete does. Text, headings, list items and the
    /// locked pieces inside them go; the blocks at either end join. Locked
    /// blocks inside the selection go too, except settings, style rules,
    /// imports and definitions, which shape the whole document and are
    /// kept in order. A selection that starts or ends partway into
    /// something locked is refused.
    fn delete_across(&self, range: Range<usize>) -> Result<Patch, EditError> {
        let s = self.src.text();
        if range.end > s.len() || !s.is_char_boundary(range.start) || !s.is_char_boundary(range.end)
        {
            return Err(EditError::OutOfBounds);
        }
        // The signs that make a heading, up to its words.
        let signs = |b: &Block| {
            let of = &s[b.range.clone()];
            let words = of.trim_start_matches('=').trim_start_matches([' ', '\t']);
            b.range.start..b.range.end - words.len()
        };
        let heading_at = |at: usize, inside: bool| {
            self.blocks.iter().find(|b| {
                matches!(b.kind, BlockKind::Heading(_))
                    && if inside {
                        signs(b).end <= at && at < b.range.end
                    } else {
                        signs(b).end == at
                    }
            })
        };
        // A heading whose words all go is a heading no more, or it would
        // print its number over nothing. What is left of the last block
        // keeps being what it was.
        let mut lead = "";
        let mut range = range;
        if let Some(first) = heading_at(range.start, false) {
            range.start = first.range.start;
            if let Some(last) = heading_at(range.end, true) {
                lead = &s[signs(last)];
            }
        }
        let mut kept: Vec<&str> = Vec::new();
        for b in self
            .blocks
            .iter()
            .filter(|b| b.range.start < range.end && b.range.end > range.start)
        {
            let whole = range.start <= b.range.start && b.range.end <= range.end;
            if !b.kind.is_owned() {
                if !whole {
                    return Err(EditError::Locked);
                }
                let code = s[b.range.clone()].trim();
                if is_setting(code) {
                    kept.push(code);
                }
                continue;
            }
            for chip in &b.locked {
                let touches = chip.start < range.end && range.start < chip.end;
                if touches && !(range.start <= chip.start && chip.end <= range.end) {
                    return Err(EditError::Locked);
                }
            }
        }
        let mut text = kept.join("\n\n");
        if !text.is_empty() {
            if range.start > 0 && !s[..range.start].ends_with('\n') {
                text.insert_str(0, "\n\n");
            }
            if range.end < s.len() && !s[range.end..].starts_with('\n') {
                text.push_str("\n\n");
            }
        }
        text.push_str(lead);
        // Deleting everything after the settings leaves a blank line to
        // type on, which the editor shows as an empty paragraph.
        let rest = &s[range.end..];
        let before = format!("{}{text}", &s[..range.start]);
        if rest.trim().is_empty()
            && !before.trim().is_empty()
            && !self.owned_text_before(range.start)
        {
            let have =
                before.len() - before.trim_end_matches('\n').len() + rest.matches('\n').count();
            for _ in have..3 {
                text.push('\n');
            }
        }
        // The rest of the last block now follows what is left of the first.
        if text.is_empty()
            && let Some(last) = self
                .blocks
                .iter()
                .find(|b| b.range.start < range.end && range.end < b.range.end)
        {
            return Ok(self.keeping_words(range, last.range.end));
        }
        Ok(Patch { range, text })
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
        if !is_subsequence(&kept, &after) {
            return Err(EditError::ChangesLocked);
        }
        let undo = Patch {
            range: patch.range.start..patch.range.start + patch.text.len(),
            text: self.src.text()[patch.range.clone()].to_string(),
        };
        *self = candidate;
        Ok(undo)
    }

    /// Patch to replace the locked piece at exactly `range` (a chip or a
    /// locked block, as the view gives it) with `text`. This is the
    /// locked-block drawer's edit: the person is changing the Typst on
    /// purpose. Apply it with [`Document::apply_locked`].
    pub fn replace_locked(&self, range: Range<usize>, text: &str) -> Result<Patch, EditError> {
        if !self.locked_ranges().contains(&range) {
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
        if !is_subsequence(&kept, &candidate.locked_texts()) {
            return Err(EditError::ChangesLocked);
        }
        let undo = Patch {
            range: patch.range.start..patch.range.start + patch.text.len(),
            text: self.src.text()[patch.range.clone()].to_string(),
        };
        *self = candidate;
        Ok(undo)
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

fn is_subsequence(needle: &[&str], hay: &[&str]) -> bool {
    let mut it = hay.iter();
    needle.iter().all(|n| it.any(|h| h == n))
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

/// The words of a line that starts with a bullet.
fn bulleted(line: &str) -> Option<String> {
    let t = line.trim_start();
    t.strip_prefix(['-', '*', '•', '–'])
        .filter(|r| r.starts_with([' ', '\t']))
        .map(|r| r.trim().replace('\t', " "))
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

/// The lines between two blank lines. A line that had room for the next
/// one's first word was ended on purpose; wrapping would have filled it.
fn pasted_group(lines: &[&str], widest: usize, out: &mut Vec<Pasted>) {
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
        long(lines[i - 1]) + 1 + word.chars().count() <= width
    };
    let clean = |l: &str| l.trim().replace('\t', " ");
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
        groups.for_each(|g| pasted_group(g, widest, &mut out));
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
        return (!prose).then_some(out);
    }
    Some(
        lines
            .iter()
            .map(|l| {
                if let Some(t) = bulleted(l) {
                    Pasted::Item(t)
                } else if let Some(item) = numbered(l) {
                    item
                } else {
                    Pasted::Paragraph(l.trim().replace('\t', " "))
                }
            })
            .collect(),
    )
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
        out.push(c);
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
    let digits = prefix
        .iter()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .count();
    digits == prefix.len() && before.is_none_or(|b| ['\n', '['].contains(&b))
}

fn map_blocks(root: &SyntaxNode, config: &Config) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let children: Vec<&SyntaxNode> = root.children().collect();
    let mut offset = 0;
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
            flush(&mut para, &mut blocks);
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
                push_item(&mut blocks, node, start, 0, locked);
            } else {
                push_merging(
                    &mut blocks,
                    Block {
                        kind: bk,
                        range: start..end,
                        locked,
                        depth: 0,
                    },
                );
            }
        } else if kind == SyntaxKind::Hash && unit_nodes >= 2 && is_block_code(children[i + 1]) {
            // `#set`, `#show`, `#let`, `#import` and similar stand alone.
            flush(&mut para, &mut blocks);
            push_merging(
                &mut blocks,
                Block {
                    kind: BlockKind::Locked,
                    range: start..end,
                    locked: vec![],
                    depth: 0,
                },
            );
        } else if kind == SyntaxKind::Space && para.is_none() {
            // Whitespace between blocks.
            push_merging(
                &mut blocks,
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
    flush(&mut para, &mut blocks);
    // A paragraph that is all chip is simply locked.
    for b in &mut blocks {
        if b.kind == BlockKind::Paragraph && b.locked.len() == 1 && b.locked[0] == b.range {
            b.kind = BlockKind::Locked;
            b.locked.clear();
        }
    }
    blocks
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

fn is_item(kind: &BlockKind) -> bool {
    matches!(
        kind,
        BlockKind::ListItem | BlockKind::EnumItem | BlockKind::TermItem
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
    let kind = item_kind(node).unwrap_or(BlockKind::Locked);
    let whole = Block {
        kind: kind.clone(),
        range: start..start + node.len(),
        locked: locked.clone(),
        depth,
    };
    let Some(body) = node
        .children()
        .last()
        .filter(|c| c.kind() == SyntaxKind::Markup)
    else {
        blocks.push(whole);
        return;
    };
    let body_start = start + node.len() - body.len();
    let kids: Vec<&SyntaxNode> = body.children().collect();
    let Some(first) = (0..kids.len().saturating_sub(1)).find(|&j| {
        kids[j].kind() == SyntaxKind::Space
            && kids[j].leaf_text().contains('\n')
            && item_kind(kids[j + 1]).is_some()
    }) else {
        blocks.push(whole);
        return;
    };
    if !kids[first..]
        .iter()
        .all(|k| k.kind() == SyntaxKind::Space || item_kind(k).is_some())
    {
        blocks.push(whole);
        return;
    }
    let own_end = body_start + kids[..first].iter().map(|k| k.len()).sum::<usize>();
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
        if k.kind() == SyntaxKind::Space {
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
        Equation => !contains_kind(node, Hash) && !contains_kind(node, Error),
        Ref | Strong | Emph | Heading | ListItem | EnumItem | TermItem | ContentBlock => {
            children_owned(node, offset, config, chips)
        }
        Markup => markup_owned(node, offset, config, chips),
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
    if !(HOUSE_FUNCTIONS.contains(&name.as_str()) || config.template_functions.contains(&name)) {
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
                if math.is_none()
                    && !contains_kind(a, SyntaxKind::Hash)
                    && !contains_kind(a, SyntaxKind::Error) =>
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
        _ => false,
    }
}
