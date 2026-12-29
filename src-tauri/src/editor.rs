// SPDX-License-Identifier: AGPL-3.0-or-later

//! The visual editor's half in the shell (issue #12). The interface never
//! edits Typst text itself: it asks for an edit at a source offset, the
//! source mapper (`quoin_source`) turns that into a patch that keeps every
//! locked piece intact, and the shell applies it and answers with the new
//! text and view. So the visual editor can only ever write Typst the mapper
//! vouches for. Each edit can be undone and redone here too.

use std::ops::Range;
use std::time::{Duration, Instant};

use quoin_source::{
    Across, Behind, BlockKind, BlockView, Border, Case, CellBlock, CellWords, CellsChange, Colour,
    Config, Counted, Counting, Counts, DataItem, DataUse, Document, Dressing, EditError, Entry,
    EntryUse, Frame, FramePicture, Geometry, Language, Layer, Lines, Listed, Listing, Look, MARKS,
    NextPage, Note, NoteAgain, Papers, Patch, PhraseError, PictureLook, Place, Restart, Room,
    RowChange, Running, Section, Shades, Side, Slot, Stands, Styles, TableChange, Take, Target,
};
use serde::{Deserialize, Serialize};

use crate::assistant::Change as Asked;
use crate::held::Held;

/// One edit the person made, at byte offsets in the file's source.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Edit {
    InsertText {
        at: usize,
        text: String,
    },
    /// Typing with bold or italic turned on, or off, before the text (#123).
    InsertMarked {
        at: usize,
        text: String,
        mark: MarkKind,
        on: bool,
    },
    PasteText {
        at: usize,
        text: String,
        /// Only the words, with any signs of Markdown as they are (#529).
        #[serde(default)]
        plain: bool,
    },
    /// Something copied with its formatting; `text` is the plain words.
    PasteRich {
        at: usize,
        blocks: Vec<crate::clip::Rich>,
        text: String,
    },
    /// What was copied in Quoin itself, whole: pictures, live data, tables
    /// as they are and other Typst. Refused where it does not fit.
    PasteHeld {
        at: usize,
        held: Held,
    },
    /// Changes nothing. Refused when what is about to be cut could not be
    /// pasted whole.
    CanPaste {
        held: Held,
    },
    /// Replaces the plain word at `from..to` with `text`: a spelling
    /// correction, or what a few letters stand for.
    ReplaceText {
        from: usize,
        to: usize,
        text: String,
        /// Where the cursor is, past letters just typed (issue #510). It
        /// stays on its words, as with an address.
        #[serde(default)]
        typed: Option<usize>,
    },
    /// One of the document's settings in its form (#124): an argument of
    /// `#set document`, `#set page` or `#set text`, as Typst, or none.
    SetDocSetting {
        rule: String,
        name: String,
        value: Option<String>,
    },
    /// The header, footer and page numbers (#197), all of them as they are
    /// to be.
    SetRunning {
        /// As Typst, such as `"1"`.
        numbers: Option<String>,
        top: bool,
        side: Side,
        header: String,
        footer: String,
        /// Words across every page.
        #[serde(default)]
        mark: String,
        /// The line round every page (#428).
        #[serde(default)]
        frame: Option<Frame>,
        #[serde(default)]
        frame_colour: Option<String>,
        /// The picture behind their words (#471).
        #[serde(default)]
        behind: Option<Behind>,
        #[serde(default)]
        bare_first: bool,
        /// The header has the main heading that a page is under (#445).
        #[serde(default)]
        chapter: bool,
        /// The words are right before the number (#544).
        #[serde(default)]
        beside: bool,
    },
    /// Every match of `query` in the document's own text, as one edit (#125).
    ReplaceAll {
        query: String,
        text: String,
        match_case: bool,
    },
    DeleteRange {
        from: usize,
        to: usize,
        /// The next edit puts something in its place. Undo takes back both
        /// at once (issue #227).
        #[serde(default)]
        then: bool,
        /// Letters taken out one press at a time, though sent together. They
        /// carry a run on, where a selection is a step of its own.
        #[serde(default)]
        pressed: bool,
    },
    SplitBlock {
        at: usize,
    },
    /// A new line in the same paragraph (issue #232).
    BreakLine {
        at: usize,
    },
    /// Return in a cell: the next item of a list, the end of one on an empty
    /// item, or a new line (#441).
    ReturnInCell {
        at: usize,
    },
    /// Makes items of the lines of a cell from `from` to `to`, or lines of
    /// the items there (#441).
    ListInCell {
        from: usize,
        to: usize,
        kind: Kind,
    },
    /// Takes the item of a list in a cell out of it (#441).
    LeaveList {
        at: usize,
    },
    /// An empty paragraph after `block`, a figure or a frame, with the
    /// cursor in it (#178).
    StartAfter {
        block: usize,
    },
    /// The same after words in the middle or to one side, and the paragraph
    /// goes there too (#438).
    GoOnSide {
        block: usize,
    },
    JoinWithNext {
        block: usize,
    },
    SetHeadingLevel {
        block: usize,
        level: u8,
    },
    SetBlockKind {
        block: usize,
        kind: Kind,
        /// Where the cursor is, which stays where it is in the words.
        #[serde(default)]
        at: Option<usize>,
    },
    /// The same for all the blocks from `first` to `last`, which have
    /// `from..to` selected in them.
    SetBlockKinds {
        first: usize,
        last: usize,
        kind: Kind,
        from: usize,
        to: usize,
    },
    /// Writes the heading that is a call to `heading` at `at` with signs,
    /// so that it can be written in.
    SignHeading {
        at: usize,
    },
    /// Ticks an item of a list to tick off, or takes the tick off it (issue
    /// #404).
    SetTick {
        block: usize,
        done: bool,
    },
    /// Takes the number off a heading, or gives it back (issue #387).
    SetNumbered {
        block: usize,
        on: bool,
    },
    /// A heading or list item on the empty line Return leaves.
    StartBlock {
        at: usize,
        kind: Kind,
    },
    /// Capitals, small letters or the next of them (issue #385). `word` is
    /// for the one the cursor is in, which does not become selected.
    ChangeCase {
        from: usize,
        to: usize,
        case: Case,
        #[serde(default)]
        word: Option<usize>,
    },
    /// Takes every mark, colour and size off the text. `word` is as in `ChangeCase`.
    MakePlain {
        from: usize,
        to: usize,
        #[serde(default)]
        word: Option<usize>,
    },
    /// Has the text look as other text that was pointed out: these marks, this
    /// colour, this size and this character style, and nothing else (#458). `word` is as
    /// in `ChangeCase`.
    MakeAlike {
        from: usize,
        to: usize,
        marks: Vec<MarkKind>,
        colour: Option<[u8; 3]>,
        #[serde(default)]
        size: Option<u16>,
        style: Option<String>,
        #[serde(default)]
        word: Option<usize>,
    },
    /// Puts a mark on the text, or takes it off where all of it has it.
    MakeMarked {
        from: usize,
        to: usize,
        mark: MarkKind,
    },
    /// Sets the text in a colour, or back in the document's (#281).
    Colour {
        from: usize,
        to: usize,
        colour: Option<[u8; 3]>,
    },
    /// Makes the text larger or smaller than what is round it, in hundredths,
    /// or the same again (#475).
    Resize {
        from: usize,
        to: usize,
        size: Option<u16>,
    },
    /// Says which language the text is in, by its code, or that it is in the
    /// document's (#497).
    SayLanguage {
        from: usize,
        to: usize,
        language: Option<String>,
    },
    /// Sets the paragraphs from block `first` to `last` apart as a
    /// quotation, or takes that away (#198). `at` is the cursor.
    SetQuotation {
        first: usize,
        last: usize,
        on: bool,
        at: usize,
        /// What is selected, which stays so.
        #[serde(default)]
        selected: Option<[usize; 2]>,
    },
    /// How the numbered list block `block` is in counts, such as `(a)`
    /// (#257). `at` is the cursor.
    SetCounting {
        block: usize,
        sign: char,
        before: String,
        after: String,
        at: usize,
    },
    /// The numbered list block `block` is in counts under the number of its
    /// heading, 2.1 and then (a) (#414). `at` is the cursor.
    SetClauses {
        block: usize,
        at: usize,
    },
    /// Has numbered item `block` count as `number`, and those after it on
    /// from there (#348). `at` is the cursor.
    SetNumber {
        block: usize,
        number: usize,
        at: usize,
    },
    /// Starts a quotation on an empty line.
    StartQuotation {
        at: usize,
    },
    /// Sets the paragraphs from block `first` to `last` in the middle or to
    /// the right, or back (#226). `at` is the cursor.
    SetSide {
        first: usize,
        last: usize,
        side: Option<SideName>,
        at: usize,
        /// What is selected, which stays so.
        #[serde(default)]
        selected: Option<[usize; 2]>,
    },
    /// Starts one of those on an empty line.
    StartSide {
        at: usize,
        side: SideName,
    },
    /// Who or what a quotation is from; no words take it away.
    SetQuotationSource {
        block: usize,
        words: String,
    },
    MakeStrong {
        from: usize,
        to: usize,
    },
    MakeEmph {
        from: usize,
        to: usize,
    },
    IndentItem {
        block: usize,
    },
    OutdentItem {
        block: usize,
    },
    /// The same for the items from block `first` to `last`, with `from..to`
    /// selected in them.
    ShiftItems {
        first: usize,
        last: usize,
        inwards: bool,
        from: usize,
        to: usize,
    },
    /// Sets a named argument of the call at `from..to` to `text` as a
    /// string, such as a picture's alt text.
    SetText {
        from: usize,
        to: usize,
        name: String,
        text: String,
    },
    /// Changes how the picture whose `image(...)` is at `from..to` looks.
    /// What is left out stays as it is (issue #276).
    SetPicture {
        from: usize,
        to: usize,
        /// Another file for it, from the document's folder, as after a crop.
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        alt: Option<String>,
        /// Such as `50%` or `6cm`. Empty for the picture's own size.
        #[serde(default)]
        width: Option<String>,
        #[serde(default)]
        stands: Option<StandsName>,
        /// Whether it runs across all the columns (issue #354).
        #[serde(default)]
        across: Option<bool>,
    },
    /// Puts the picture in `block` beside the one right above it (issue #370).
    PutBeside {
        block: usize,
    },
    /// Moves the picture whose call is at `from..to` in the row it is in, or
    /// takes it out of there.
    ChangeRow {
        from: usize,
        to: usize,
        change: RowChange,
    },
    /// Gives the picture, table or chart whose call is at `from..to` a caption
    /// to write (issue #372).
    AddCaption {
        from: usize,
        to: usize,
    },
    /// Takes that caption off again.
    TakeCaption {
        from: usize,
        to: usize,
    },
    /// Gives the picture whose call is at `from..to` the caption `text`, or
    /// none when that is empty (issue #420).
    SetCaption {
        from: usize,
        to: usize,
        text: String,
    },
    /// Has the pictures side by side in `block` share one caption, or gives
    /// each its own again (issue #373).
    OneCaption {
        block: usize,
        on: bool,
    },
    /// Has the table at `from..to` run across all the columns, or stay in
    /// its own.
    SetAcross {
        from: usize,
        to: usize,
        across: bool,
    },
    /// Makes the changes someone made to a Word copy, those the person chose
    /// (issue #278). Each has its place in the text as it is now.
    TakeChanges {
        takes: Vec<Take>,
    },
    /// Sets a named argument of the call at `from..to` to a value in the
    /// house subset, such as a table's column widths.
    SetArg {
        from: usize,
        to: usize,
        name: String,
        value: String,
    },
    /// Changes the table at `from..to` from the cell at `row` and `column`,
    /// which are counted from the top of its header.
    ChangeTable {
        from: usize,
        to: usize,
        row: usize,
        column: usize,
        change: TableChange,
    },
    /// Does `change` to the cells in `block` of the table at `from..to`.
    ChangeCells {
        from: usize,
        to: usize,
        block: CellBlock,
        change: CellsChange,
    },
    /// Puts a mark on the words in `block`, or takes it off where all of
    /// them have it.
    MarkCells {
        from: usize,
        to: usize,
        block: CellBlock,
        look: CellsLook,
    },
    /// Gives the table at `from..to` other lines or shades (#416), or other
    /// room for its words (#487).
    SetTableLook {
        from: usize,
        to: usize,
        #[serde(default)]
        lines: Option<Lines>,
        #[serde(default)]
        shades: Option<Shades>,
        /// Goes with `shades`, which are greys without it (#564).
        #[serde(default)]
        colour: Option<[u8; 3]>,
        #[serde(default)]
        room: Option<Room>,
    },
    /// Puts a colour behind the cells in `block`, or takes it off.
    FillCells {
        from: usize,
        to: usize,
        block: CellBlock,
        colour: Option<[u8; 3]>,
    },
    /// Has cells of the table at `from..to` say something else, such as what
    /// was worked out for each row (issue #466).
    WriteCells {
        from: usize,
        to: usize,
        cells: Vec<CellWords>,
    },
    /// Replaces the locked piece at exactly `from..to` with `text`: the
    /// locked-block drawer's edit.
    ReplaceLocked {
        from: usize,
        to: usize,
        text: String,
    },
    /// Replaces the maths at exactly `from..to` (a whole `$...$`).
    /// `alt` is what a screen reader says for it (#188): empty for nothing,
    /// left out to keep what is there.
    ReplaceMath {
        from: usize,
        to: usize,
        math: String,
        #[serde(default)]
        alt: Option<String>,
    },
    /// Adds code at `at`, on `lines` of its own or among the words (#506).
    InsertCode {
        at: usize,
        text: String,
        #[serde(default)]
        language: Option<String>,
        lines: bool,
    },
    /// Changes the code at exactly `from..to`.
    ChangeCode {
        from: usize,
        to: usize,
        text: String,
        #[serde(default)]
        language: Option<String>,
        lines: bool,
    },
    /// Adds maths, a whole `$...$`, at `at`.
    InsertMath {
        at: usize,
        math: String,
        #[serde(default)]
        alt: String,
    },
    /// Adds `text` at `at` as a link to `url` (issue #221).
    InsertLink {
        at: usize,
        text: String,
        url: String,
    },
    /// Adds a footnote holding `text` at `at`.
    InsertFootnote {
        at: usize,
        text: String,
    },
    /// Changes the words of the footnote at exactly `from..to` (#186).
    SetNote {
        from: usize,
        to: usize,
        text: String,
    },
    /// Points the cross-reference or citation at `from..to` at `label`.
    PointReference {
        from: usize,
        to: usize,
        label: String,
        /// The page or other words after it; empty for none. Missing, they
        /// stay as they are.
        #[serde(default)]
        words: Option<String>,
        /// As for `InsertReference`.
        #[serde(default)]
        file: Option<String>,
        /// As for `InsertReference`.
        #[serde(default)]
        ready: Option<String>,
        /// As for `InsertReference`.
        #[serde(default)]
        names: Option<usize>,
        /// As for `AddLabel`'s `at`.
        #[serde(default)]
        names_at: Option<usize>,
        /// Whether it says the page that is on, or what it is. Missing, it
        /// stays as it is (issue #533).
        #[serde(default)]
        page: Option<bool>,
    },
    /// Sends the link at `from..to` to `url`.
    SetLink {
        from: usize,
        to: usize,
        url: String,
    },
    /// Takes the link at `from..to` away and keeps its words.
    RemoveLink {
        from: usize,
        to: usize,
    },
    /// Adds a cross-reference to `label` at `at`.
    InsertReference {
        at: usize,
        label: String,
        /// What a citation says after the work, such as `p. 14`.
        #[serde(default)]
        words: String,
        /// A bibliography file the document has to read for `label` to be
        /// found; it is added to the document's bibliography.
        #[serde(default)]
        file: Option<String>,
        /// What kind of thing it points at, where this file must have what a
        /// reference to one needs ([`Document::ready_references`]).
        #[serde(default)]
        ready: Option<String>,
        /// The block of this file it points at, which has no name yet and
        /// becomes `label`.
        #[serde(default)]
        names: Option<usize>,
        /// As for `AddLabel`'s `at`.
        #[serde(default)]
        names_at: Option<usize>,
        /// Whether it says the page that is on (issue #533).
        #[serde(default)]
        page: bool,
    },
    /// Has the document ready for references to a `kind` of thing in its
    /// other files (#215).
    ReadyReferences {
        kind: String,
    },
    /// Lets long tables in figures go on over the pages (issue #359).
    LongTables,
    /// Makes real headings, lists and so on of those made by hand that are
    /// chosen, by their places among the `of` that there are (issue #528).
    MakeReal {
        chosen: Vec<usize>,
        of: usize,
    },
    /// Puts in words each equation that nobody has (issue #570).
    SayEquations,
    /// Has the document's bibliography read `file`, adding one at the end
    /// when there is none (#212).
    ListBibliography {
        file: String,
    },
    /// Turns the text at `from..to` into a link to `url`.
    MakeLink {
        from: usize,
        to: usize,
        url: String,
        /// Where the cursor is, past an address just typed. It stays on
        /// its words, after Undo too (issue #242).
        typed: Option<usize>,
    },
    /// Names block `block`, so that cross-references can point at it.
    AddLabel {
        block: usize,
        name: String,
        /// Where the figure starts, for one that is beside others.
        #[serde(default)]
        at: Option<usize>,
    },
    /// Gives paragraph `block`, and those after it as far as `last`, a
    /// paragraph style, or takes it away when `style` is missing (#17, #435).
    SetParagraphStyle {
        block: usize,
        #[serde(default)]
        last: Option<usize>,
        /// What is selected, which stays so.
        #[serde(default)]
        selected: Option<[usize; 2]>,
        style: Option<String>,
        /// Once round all of them, or off again all that it is round, and not
        /// each paragraph on its own (#454).
        #[serde(default)]
        around: bool,
    },
    /// Gives the text at `from..to` a character style.
    SetCharacterStyle {
        from: usize,
        to: usize,
        style: String,
    },
    /// Takes away the character style around `at`.
    ClearCharacterStyle {
        at: usize,
    },
    /// Puts the picture at `path`, already in the document's folder, at
    /// `at` as a figure (#121). `alt` is words for people who cannot see it,
    /// or `alt_from` says where the page reads them (#286).
    InsertPicture {
        at: usize,
        path: String,
        #[serde(default)]
        alt: String,
        #[serde(default)]
        alt_from: Option<DataItem>,
        #[serde(default)]
        caption: String,
    },
    /// Adds several pictures in rows of `across` (issue #514).
    InsertPictures {
        at: usize,
        pictures: Vec<quoin_source::NewPicture>,
        across: usize,
    },
    /// Puts an empty table of `rows` by `columns` at `at` as a figure,
    /// its first row headings when `header` is set (#121).
    InsertTable {
        at: usize,
        rows: usize,
        columns: usize,
        #[serde(default)]
        header: bool,
        #[serde(default)]
        caption: String,
    },
    /// Adds a month as a table (issue #513): `count` days, the first of them
    /// after `before` of the seven `days` of its week.
    InsertMonth {
        at: usize,
        title: String,
        days: Vec<String>,
        before: usize,
        count: usize,
    },
    /// Puts pages of a PDF in at `at` (#531).
    InsertPapers {
        at: usize,
        #[serde(flatten)]
        papers: Papers,
    },
    /// Has others in place of those in `block`, or the same in another way.
    SetPapers {
        block: usize,
        #[serde(flatten)]
        papers: Papers,
    },
    /// Puts places for `people` to sign at `at`, with a line after each of
    /// `words` (#417).
    InsertSigning {
        at: usize,
        people: Vec<String>,
        words: Vec<String>,
    },
    /// Puts `lines` to write an answer on at `at`: one after the words there,
    /// and more under them (#423).
    InsertBlanks {
        at: usize,
        lines: usize,
    },
    /// Puts an empty box `high` centimetres high under the words at `at`, to
    /// draw or write in (#483).
    InsertEmptyBox {
        at: usize,
        high: f64,
    },
    /// Puts what is after `at` in its line at the right (#424).
    InsertToRight {
        at: usize,
    },
    /// Puts dots in the lines from `from` to `to` that have something at the
    /// right, or takes them away where all have some. With nothing there yet,
    /// puts what is after `from` there, with dots up to it (#485).
    Dots {
        from: usize,
        to: usize,
    },
    /// Has what is after `at` start at the next stop (#437).
    InsertTab {
        at: usize,
    },
    /// Puts what is on the page that `at` is on in the middle of it, from top
    /// to bottom, or back at the top (#478).
    PageMiddle {
        at: usize,
    },
    /// Puts a contents list at `at` (#199). No title is Typst's own, and an
    /// empty one is none.
    InsertContents {
        at: usize,
        /// Headings when missing, or what it lists already.
        #[serde(default)]
        of: Option<Listed>,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        depth: Option<u8>,
    },
    SetContents {
        block: usize,
        #[serde(default)]
        of: Option<Listed>,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        depth: Option<u8>,
    },
    /// Marks the words that end at `at` for the index or the glossary
    /// (#307).
    InsertEntry {
        at: usize,
        entry: Entry,
    },
    /// Changes what the mark at exactly `from..to` says.
    SetEntry {
        from: usize,
        to: usize,
        entry: Entry,
    },
    InsertPageBreak {
        at: usize,
        #[serde(default)]
        next: NextPage,
        /// The pages count from the start again after it (#447).
        #[serde(default)]
        restart: Option<Restart>,
    },
    /// Has what comes next start the next column (#458).
    InsertColumnBreak {
        at: usize,
    },
    /// Puts a line across the page (#374).
    InsertLine {
        at: usize,
        /// Three stars, as between two scenes (#445).
        #[serde(default)]
        stars: bool,
    },
    /// Puts empty space there, such as `3em`, or `1fr` for what the page has
    /// left (#427).
    InsertSpace {
        at: usize,
        high: String,
    },
    SetSpace {
        block: usize,
        high: String,
    },
    SetPageBreak {
        block: usize,
        next: NextPage,
        /// Whether the pages after it lie on their side, where it says (#277).
        #[serde(default)]
        side: Option<bool>,
        #[serde(default)]
        restart: Option<Restart>,
    },
    /// Letters the headings from the one at `at` on, or from a new one that
    /// says `title` (#491).
    StartAppendices {
        at: usize,
        title: String,
    },
    /// Takes those letters off again.
    StopAppendices,
    /// Puts a chapter in at `at` (#207): a new file with `chapter` as its
    /// heading, or the document's file of that path.
    AddChapter {
        at: usize,
        chapter: String,
        new: bool,
        /// Lettered, as are those after it.
        #[serde(default)]
        appendix: bool,
    },
    /// The same once there is a file, named as the one written in names it.
    #[serde(skip)]
    IncludeFile {
        at: usize,
        path: String,
        appendix: bool,
    },
    /// Puts the items of a list, or the paragraphs from `first` to `last`,
    /// in order, from A to Z or back when `down` (issue #440). The cursor
    /// stays with the words at `at`.
    PutInOrder {
        first: usize,
        last: usize,
        down: bool,
        at: usize,
    },
    /// Makes a table of the paragraphs from `first` to `last`, which have
    /// tabs between their words (issue #440).
    LinesToTable {
        first: usize,
        last: usize,
    },
    /// Makes a paragraph of each row of the table whose call is at `from`.
    TableToLines {
        from: usize,
        to: usize,
    },
    /// Makes the rows of the table whose call is at `from` its columns
    /// (issue #468). The cursor stays in the cell it is in.
    TurnTable {
        from: usize,
        to: usize,
        row: usize,
        column: usize,
    },
    /// Moves the blocks `first` to `last` past the one above or below them
    /// (issue #224). What was selected in them, `from..to`, still is.
    MoveBlocks {
        first: usize,
        last: usize,
        up: bool,
        from: usize,
        to: usize,
    },
    /// Moves the heading in `block` with all that is under it (issue #351).
    MoveSection {
        block: usize,
        place: Place,
    },
    /// Takes out a contents list, page break or chapter.
    RemovePiece {
        block: usize,
    },
    /// The change a connected assistant asked for, by the number the window
    /// was given (#50). The shell holds what it is.
    Assistant {
        id: u64,
    },
    /// Puts plain text at the end of the slot `name`.
    TextToSlot {
        name: String,
        text: String,
    },
    /// Puts the picture `file`, a path in the document's folder, in the
    /// slot `name`.
    PictureToSlot {
        name: String,
        file: String,
    },
    /// Moves the writing at `from..to` to the end of the slot `name`.
    MoveToSlot {
        from: usize,
        to: usize,
        name: String,
    },
    /// Puts a number, table or chart from a data file at `at` (#27). A
    /// table or chart becomes a figure with `caption`; a chart may have
    /// `alt`, words for people who cannot see it.
    InsertData {
        at: usize,
        item: DataItem,
        #[serde(default)]
        caption: String,
        #[serde(default)]
        alt: String,
    },
    /// Changes what the live data call at exactly `from..to` asks for.
    ReplaceData {
        from: usize,
        to: usize,
        item: DataItem,
    },
    /// Makes room to write in the slot `name` and puts the cursor there
    /// (#31).
    OpenSlot {
        name: String,
    },
    /// Moves, sizes or turns the frame at `from..to` (#34): points from
    /// the page's top left corner, and degrees clockwise. What is left out
    /// stays as it is.
    SetFrame {
        from: usize,
        to: usize,
        x: Option<f64>,
        y: Option<f64>,
        width: Option<f64>,
        height: Option<f64>,
        rotate: Option<f64>,
    },
    /// Changes how the frame at `from..to` is drawn (#189). What is left
    /// out stays as it is.
    SetFrameLook {
        from: usize,
        to: usize,
        /// A colour as `#rrggbb`, or `none`.
        fill: Option<String>,
        /// The line round it, or a width of 0 for none. What it leaves out
        /// stays as it is.
        border: Option<FrameBorder>,
        /// Points, as the inset is.
        radius: Option<f64>,
        inset: Option<f64>,
        ellipse: Option<bool>,
    },
    /// Puts the picture at `path`, already in the document's folder, in the
    /// frame at `from..to`, which holds nothing or another picture (#189).
    FillFrame {
        from: usize,
        to: usize,
        path: String,
        #[serde(default)]
        alt: String,
        #[serde(default)]
        crop: bool,
    },
    /// Draws the frame at `from..to` over or under others on its page,
    /// whose calls `page` lists.
    LayerFrame {
        from: usize,
        to: usize,
        page: Vec<(usize, usize)>,
        layer: LayerStep,
    },
    /// Takes away the frame at `from..to` and what it holds. A linked
    /// frame's words stay in its chain.
    DeleteFrame {
        from: usize,
        to: usize,
    },
    /// Runs the text of the frame at `from..to` on into the one at `into`.
    /// `page` lists the calls of the frames on its page.
    LinkFrame {
        from: usize,
        to: usize,
        into: (usize, usize),
        page: Vec<(usize, usize)>,
    },
    /// Takes the frame at `from..to` out of its chain, or with `rest` every
    /// frame after it. The words stay in the chain.
    UnlinkFrame {
        from: usize,
        to: usize,
        rest: bool,
    },
    Undo,
    Redo,
}

impl Edit {
    /// Where typing, pasting, deleting and Enter change the words.
    fn places(&mut self) -> Vec<&mut usize> {
        match self {
            Self::InsertText { at, .. }
            | Self::InsertMarked { at, .. }
            | Self::PasteText { at, .. }
            | Self::PasteRich { at, .. }
            | Self::PasteHeld { at, .. }
            | Self::SplitBlock { at }
            | Self::BreakLine { at }
            | Self::ReturnInCell { at }
            | Self::LeaveList { at } => vec![at],
            Self::DeleteRange { from, to, .. } | Self::ReplaceText { from, to, .. } => {
                vec![from, to]
            }
            _ => Vec::new(),
        }
    }

    /// Whether the document's frames file has to be this version's.
    pub fn uses_frames(&self) -> bool {
        matches!(
            self,
            Self::LinkFrame { .. } | Self::SetFrameLook { .. } | Self::FillFrame { .. }
        )
    }

    /// What is pasted, if it refers to anything by its label or key.
    pub fn pasted_references(&mut self) -> Option<&mut [crate::clip::Rich]> {
        match self {
            Self::PasteRich { blocks, .. } if crate::clip::refers(blocks) => Some(blocks),
            _ => None,
        }
    }

    /// What was copied in Quoin, when that is pasted or about to be cut.
    pub fn held_mut(&mut self) -> Option<&mut Held> {
        match self {
            Self::PasteHeld { held, .. } | Self::CanPaste { held } => Some(held),
            _ => None,
        }
    }

    /// Which of the functions Quoin brings the document needs after this.
    pub fn needs(&self) -> Vec<Needs> {
        let needs = match self {
            Self::InsertData { item, .. } | Self::ReplaceData { item, .. } => match item {
                DataItem::Each { .. } => Needs::Each,
                _ => Needs::Data,
            },
            Self::InsertPicture {
                alt_from: Some(_), ..
            } => Needs::Data,
            Self::InsertContents {
                of: Some(of @ (Listed::Index | Listed::Glossary)),
                ..
            } => match of {
                Listed::Index => Needs::Index(&["index-list"]),
                _ => Needs::Index(&["glossary-list"]),
            },
            Self::InsertEntry { entry, .. } | Self::SetEntry { entry, .. } => {
                Needs::Index(match entry {
                    Entry::Index { .. } => &MARKS[..1],
                    Entry::Glossary { .. } => &MARKS[1..],
                })
            }
            Self::PasteRich { blocks, .. } if crate::clip::marks(blocks) => Needs::Index(&MARKS),
            Self::PasteHeld { held, .. } => return held.needs(),
            _ => return Vec::new(),
        };
        vec![needs]
    }
}

const NOT_CUT: &str = "Nothing was cut. Quoin could not paste all of it again from the middle of a title or a piece of Typst. Select the whole of that, and try again.";

/// Said once its words are in instead.
const ONLY_WORDS: &str = "Only the words went in. Pictures, live data and pieces of Typst go between paragraphs, not in a heading, a list or a table.";
const NEEDS_CAPTION: &str = "Something in the text points at this by its number, so it needs its caption. Take that reference out first.";
const OF_ANOTHER: &str = "Only the words went in. The rest needs something that is in the file it came from and not in this one.";

/// The functions of Quoin's own Typst files that an edit uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    /// The live data functions.
    Data,
    /// Those, and the one for a copy of each row.
    Each,
    /// These for the index or the glossary.
    Index(&'static [&'static str]),
}

/// A line round a frame.
#[derive(Debug, Clone, Deserialize)]
pub struct FrameBorder {
    colour: Option<String>,
    /// In points.
    width: Option<f64>,
}

#[cfg(test)]
impl FrameBorder {
    pub fn new(colour: &str, width: f64) -> Self {
        Self {
            colour: Some(colour.into()),
            width: Some(width),
        }
    }
}

/// Which way a frame moves among those on its page.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerStep {
    Forward,
    Backward,
    Front,
    Back,
}

impl From<LayerStep> for Layer {
    fn from(l: LayerStep) -> Self {
        match l {
            LayerStep::Forward => Layer::Forward,
            LayerStep::Backward => Layer::Backward,
            LayerStep::Front => Layer::Front,
            LayerStep::Back => Layer::Back,
        }
    }
}

/// Block kinds the interface may ask for.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Kind {
    Title,
    Paragraph,
    Heading { level: u8 },
    ListItem,
    TickItem,
    EnumItem,
}

impl Kind {
    /// The kind of block it is, but for the title, which is a call.
    fn of_block(self) -> Option<BlockKind> {
        Some(match self {
            Kind::Title => return None,
            Kind::Paragraph => BlockKind::Paragraph,
            Kind::Heading { level } => BlockKind::Heading(level),
            Kind::ListItem => BlockKind::ListItem,
            Kind::TickItem => BlockKind::TickItem(false),
            Kind::EnumItem => BlockKind::EnumItem,
        })
    }
}

/// What the interface draws: the file's text and its blocks.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub source: String,
    pub blocks: Vec<BlockView>,
    /// Every label and what it names, for the cross-reference picker.
    pub targets: Vec<Target>,
    /// The headings and figures, for the numbers the pages give them.
    pub counted: Counted,
    /// The headings again, for the outline.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<Section>,
    /// The paragraph and character styles the document's settings declare.
    pub styles: Styles,
    /// Every number, table and chart that comes from a data file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<DataUse>,
    /// Every mark for the index or the glossary (#307).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<EntryUse>,
    /// Every footnote with its words, for changing them (#186).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// How numbered lists count where the file starts, in Typst's pattern,
    /// where other files say (#257).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counting: Option<String>,
    /// The template's slots and what the file puts in them (#30).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<Slot>,
    /// Where the cursor goes after an edit, as a byte offset, when the
    /// edit decides it (typing, pasting, splitting, deleting, undo).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caret: Option<usize>,
    /// True when undo or redo has just taken an assistant's change back or
    /// made it again, so the interface can say so.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub assistant: bool,
    /// Whether the pages have more than one column, by the document's
    /// settings or its template's.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub columns: bool,
    /// The document's settings for its form (#124).
    pub settings: quoin_source::DocSettings,
    /// The header, footer and page numbers, for the same form (#197).
    pub running: Running,
    /// Words and characters in the text a reader sees, for the status line.
    pub counts: Counts,
    /// What stays selected after an edit that keeps a selection, such as
    /// bold or italic, as byte offsets `[from, to]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<[usize; 2]>,
    /// The call of the frame just added, moved or layered, as byte offsets,
    /// so that it stays selected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<(usize, usize)>,
}

/// Bold, italic and the other marks, for [`Edit::InsertMarked`].
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MarkKind {
    Strong,
    Emph,
    Underline,
    Sub,
    Super,
    Highlight,
    Strike,
}

impl From<MarkKind> for Dressing {
    fn from(kind: MarkKind) -> Self {
        match kind {
            MarkKind::Strong => Dressing::Strong,
            MarkKind::Emph => Dressing::Emph,
            MarkKind::Underline => Dressing::Underline,
            MarkKind::Sub => Dressing::Sub,
            MarkKind::Super => Dressing::Super,
            MarkKind::Highlight => Dressing::Highlight,
            MarkKind::Strike => Dressing::Strike,
        }
    }
}

/// The language that `code` stands for, to give to words.
fn spoken(code: Option<&str>) -> Result<Dressing, String> {
    let known = |c| Language::new(c).ok_or_else(|| format!("Quoin knows no language called {c}."));
    Ok(Dressing::Language(code.map(known).transpose()?))
}

/// What the words in a block of cells are to look like.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CellsLook {
    Mark { mark: MarkKind },
    Colour { colour: Option<[u8; 3]> },
    Size { size: Option<u16> },
    Language { language: Option<String> },
    Plain,
}

/// A [`Across`], as the interface names it.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SideName {
    Left,
    Center,
    Right,
}

/// Where a picture narrower than the text goes.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StandsName {
    Left,
    Middle,
    Right,
}

impl From<StandsName> for Stands {
    fn from(name: StandsName) -> Self {
        match name {
            StandsName::Left => Stands::Left,
            StandsName::Middle => Stands::Middle,
            StandsName::Right => Stands::Right,
        }
    }
}

impl From<SideName> for Across {
    fn from(side: SideName) -> Self {
        match side {
            SideName::Left => Across::Left,
            SideName::Center => Across::Centre,
            SideName::Right => Across::Right,
        }
    }
}

/// One file open in the visual editor.
pub struct EditorDoc {
    doc: Document,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The run of typing or deleting that the last undo step holds, while
    /// the next letter may still join it.
    run: Option<Run>,
    /// The next edit is one step with the last.
    joining: bool,
}

/// Letters typed or deleted one after another, which undo as one (#170).
struct Run {
    typing: bool,
    /// Where the next letter has to be to carry the run on.
    at: usize,
    /// Whether its letters start, and end, inside a word.
    starts_in_word: bool,
    ends_in_word: bool,
    last: Instant,
}

/// A pause this long between words ends a run.
const PAUSE: Duration = Duration::from_secs(1);
/// Someone who types slowly is still in the same word for this long.
const PAUSE_IN_WORD: Duration = Duration::from_secs(5);

impl Run {
    /// The run that `edit` on `source` would start.
    fn of(edit: &Edit, source: &str, caret: Option<usize>, now: Instant) -> Option<Self> {
        let pressed = matches!(edit, Edit::DeleteRange { pressed: true, .. });
        let (typing, at, text) = match edit {
            Edit::InsertText { text, .. } | Edit::InsertMarked { text, .. } => {
                (true, caret?, text.as_str())
            }
            Edit::DeleteRange { from, to, .. } => (false, *from, source.get(*from..*to)?),
            _ => return None,
        };
        // Deleting a selection is a step of its own.
        if !typing && !pressed && text.chars().count() != 1 {
            return None;
        }
        Some(Self {
            typing,
            at,
            starts_in_word: text.starts_with(char::is_alphanumeric),
            ends_in_word: text.ends_with(char::is_alphanumeric),
            last: now,
        })
    }

    /// Whether `next`, made by `edit`, carries this run on.
    fn goes_on(&self, next: &Self, edit: &Edit) -> bool {
        let here = match edit {
            Edit::InsertText { at, .. } => *at == self.at,
            // Backspace takes what is before the last one, Delete what is after.
            Edit::DeleteRange { from, to, .. } => *to == self.at || *from == self.at,
            _ => false,
        };
        // The letters that meet: Backspace goes on in front of the last ones.
        let back = matches!(edit, Edit::DeleteRange { to, .. } if *to == self.at);
        let in_word = if back {
            self.starts_in_word && next.ends_in_word
        } else {
            self.ends_in_word && next.starts_in_word
        };
        let pause = if in_word { PAUSE_IN_WORD } else { PAUSE };
        here && self.typing == next.typing && next.last.saturating_duration_since(self.last) < pause
    }
}

/// One step of undo or redo: its patches, in the order to apply them. A
/// patch that changed locked Typst goes back the same way.
struct Step {
    changes: Vec<Change>,
    /// Made by a connected assistant, not the person.
    assistant: bool,
    /// Where the cursor goes with this step, and with the one that takes it
    /// back, when a block moved.
    moved: Option<(usize, usize)>,
}

#[derive(Clone)]
struct Change {
    patch: Patch,
    locked: bool,
    /// Made elsewhere in the file for the change the person made to work,
    /// such as an import. The cursor does not go to it.
    along: bool,
}

/// The most edits kept for undo.
const MOST_UNDO: usize = 500;

impl EditorDoc {
    /// The changes at the top of the file that go with `edit`: `first`, the
    /// functions it uses, and the title in the settings, which a PDF and a
    /// screen reader give. That is the one on the page for as long as they
    /// read the same. Each is for the file as those before it leave it.
    fn needed_after(
        &self,
        edit: &Edit,
        first: Option<Patch>,
        titled: Option<String>,
        tabs: bool,
        kept: usize,
        notes: &[NoteAgain],
    ) -> Vec<Patch> {
        let title = |d: &Document| d.title_again(titled.as_deref()?);
        let needs = edit.needs();
        let held = match edit {
            Edit::PasteHeld { held, .. } => &held.imports[..],
            _ => &[],
        };
        let stray = self.doc.stray_labels();
        let kept = self.doc.together() > kept;
        let speaks = match edit {
            Edit::SayLanguage { .. }
            | Edit::MarkCells { .. }
            | Edit::PasteRich { .. }
            | Edit::PasteHeld { .. } => self.doc.says_language().is_some(),
            _ => false,
        };
        let behind = match edit {
            Edit::FillCells { colour, .. } => *colour,
            Edit::SetTableLook { shades, colour, .. } => colour.filter(|_| shades.is_some()),
            _ => None,
        };
        let dark = behind.is_some_and(quoin_source::is_dark);
        let lost = !self.doc.keep_notes(notes).is_empty();
        let others = tabs || kept || speaks || dark || lost;
        if needs.is_empty() && held.is_empty() && stray.is_empty() && !others {
            return first.or_else(|| title(&self.doc)).into_iter().collect();
        }
        let mut doc = self.doc.clone();
        let mut out = Vec::new();
        let mut add = |doc: &mut Document, patch: Option<Patch>| {
            if let Some(patch) = patch.filter(|p| doc.apply_locked(p).is_ok()) {
                out.push(patch);
            }
        };
        for patch in stray {
            add(&mut doc, Some(patch));
        }
        for patch in doc.keep_notes(notes) {
            add(&mut doc, Some(patch));
        }
        add(&mut doc, first);
        if tabs {
            let patch = doc.ready_tabs();
            add(&mut doc, patch);
        }
        if kept {
            // A rule for each page, and one for columns.
            for _ in 0..2 {
                let patch = doc.together_fits();
                add(&mut doc, patch);
            }
        }
        if speaks {
            let patch = doc.says_language();
            add(&mut doc, patch);
        }
        if dark {
            let patch = doc.lightens_cells();
            add(&mut doc, patch);
        }
        for need in needs {
            let patch = match need {
                Needs::Index(functions) => doc.import_index(functions),
                need => doc.import_data(need == Needs::Each),
            };
            add(&mut doc, patch);
            if need == Needs::Each {
                let patch = doc.close_empty_lines();
                add(&mut doc, patch);
            }
        }
        for (file, names) in held {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let patch = doc.import_names(file, &names);
            add(&mut doc, patch);
        }
        let patch = title(&doc);
        add(&mut doc, patch);
        out
    }

    /// Opens `source` with the names `declarations` hold: the document's
    /// `quoin.toml` and its template's `typst.toml`, those it has.
    #[cfg(test)]
    pub fn open<'a>(source: &str, declarations: impl IntoIterator<Item = &'a str>) -> Self {
        let mut config = Config::default();
        for toml in declarations {
            let _ = config.add_declarations(toml);
        }
        Self::with(source, config)
    }

    /// Opens `source` with what `config` says the editor may own.
    pub fn with(source: &str, config: Config) -> Self {
        Self {
            doc: Document::open(source, config),
            undo: Vec::new(),
            redo: Vec::new(),
            run: None,
            joining: false,
        }
    }

    pub fn source(&self) -> &str {
        self.doc.source()
    }

    /// The document with `source` in it, and nothing to undo.
    pub(crate) fn start_over(&mut self, source: &str) {
        *self = Self {
            doc: self.doc.with_text(source),
            undo: Vec::new(),
            redo: Vec::new(),
            run: None,
            joining: false,
        };
    }

    /// Says how lists count where the file starts.
    pub(crate) fn starts_counting(&mut self, counting: Counting) {
        self.doc.starts_counting(counting);
    }

    /// Says what shapes the pictures have, where `edit` goes by them.
    /// `shape` tells that of the one at a path as written.
    pub(crate) fn measures_for(&mut self, edit: &Edit, shape: &dyn Fn(&str) -> Option<f64>) {
        let mut paths: Vec<String> = match edit {
            Edit::InsertPictures { pictures, .. } => {
                pictures.iter().map(|p| format!("/{}", p.path)).collect()
            }
            Edit::SetPicture { path: Some(p), .. } => vec![format!("/{p}")],
            Edit::PutBeside { .. } => Vec::new(),
            _ => return,
        };
        paths.extend(self.doc.picture_uses().into_iter().map(|p| p.path));
        paths.sort();
        paths.dedup();
        let known = paths.into_iter().filter_map(|p| Some((shape(&p)?, p)));
        self.doc.knows_shapes(known.map(|(s, p)| (p, s)).collect());
    }

    /// Takes in the document's own styles again, once their file has changed.
    pub(crate) fn use_own_styles(&mut self, file: &str) {
        self.doc.use_own_styles(file);
    }

    /// The same for a change that something else made to the file.
    pub(crate) fn follow_styles(&mut self, config: &Config) {
        if self.doc.own_styles() != config.own_styles {
            self.doc = Document::open(self.doc.source(), config.clone());
        }
        self.doc.follow_columns(config.columns);
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn view(&self, caret: Option<usize>) -> View {
        let blocks = self.doc.view();
        let counted = self.doc.counted();
        let settings = self.doc.doc_settings();
        View {
            columns: self.doc.in_columns(&settings),
            source: self.doc.source().to_string(),
            targets: self.doc.targets_by(&counted),
            sections: self.doc.sections(&counted),
            counted,
            styles: self.doc.styles(),
            data: self.doc.data_uses(),
            notes: Note::all(&blocks),
            entries: self.doc.entries(),
            counting: Some(self.doc.counting_start())
                .filter(|c| **c != Counting::default())
                .map(|c| match c {
                    Counting::Clauses => "clauses".to_owned(),
                    other => other.pattern().to_owned(),
                }),
            slots: self.doc.slots(),
            caret,
            assistant: false,
            counts: Counts::of(&blocks),
            settings,
            running: self.doc.running(),
            selection: None,
            frame: None,
            blocks,
        }
    }

    pub fn into_document(self) -> Document {
        self.doc
    }

    /// Makes a change a connected assistant asked for, as one step of undo.
    pub(crate) fn assistant(&mut self, change: &Asked) -> Result<View, PhraseError> {
        let d = &self.doc;
        let patch = match change {
            Asked::Replace { block, find, with } => d.replace_phrase(*block, find, with),
            Asked::Insert { after, kind, text } => d.insert_words(*after, kind.clone(), text),
            Asked::Remove { block } => d.remove_block(*block),
        }?;
        let change = Change {
            patch,
            locked: false,
            along: false,
        };
        let back = apply_all(&mut self.doc, &[change])?;
        self.keep(Step {
            assistant: true,
            ..back
        });
        Ok(self.view(None))
    }

    /// Keeps the step that undoes a new edit.
    fn keep(&mut self, step: Step) {
        self.run = None;
        self.undo.push(step);
        if self.undo.len() > MOST_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Keeps the step that undoes `edit`, in the step before it when both
    /// are part of one run, or `joining` says so.
    fn keep_run(&mut self, mut step: Step, edit: &Edit, next: Option<Run>, joining: bool) {
        let joins =
            joining || matches!((&self.run, &next), (Some(run), Some(n)) if run.goes_on(n, edit));
        match self.undo.last_mut() {
            Some(before) if joins => {
                // One change for the whole run, however long it gets: each is
                // work over the whole document when it is undone.
                let joined = match (step.changes.as_slice(), before.changes.as_slice()) {
                    ([last], [first]) if !last.locked && !first.locked => {
                        in_one(&last.patch, &first.patch)
                    }
                    _ => None,
                };
                before.changes = match joined {
                    Some(patch) => vec![Change {
                        patch,
                        locked: false,
                        along: false,
                    }],
                    None => {
                        step.changes.append(&mut before.changes);
                        step.changes
                    }
                };
                self.redo.clear();
            }
            _ => self.keep(step),
        }
        self.run = next;
        self.joining = matches!(edit, Edit::DeleteRange { then: true, .. });
    }

    /// Applies an edit. On error nothing changes.
    pub fn edit(&mut self, edit: &Edit) -> Result<View, String> {
        self.edit_at(edit, Instant::now())
    }

    fn edit_at(&mut self, edit: &Edit, now: Instant) -> Result<View, String> {
        let Some(ready) = crate::prompts::ready(&self.doc, edit) else {
            return self.edit_words(edit, now, Vec::new());
        };
        let changes: Vec<Change> = (ready.patches.into_iter())
            .map(|patch| Change {
                patch,
                locked: false,
                along: false,
            })
            .collect();
        let back = apply_all(&mut self.doc, &changes).map_err(describe)?;
        let Some(next) = ready.edit else {
            let joining = std::mem::take(&mut self.joining);
            self.keep_run(back, edit, None, joining);
            return Ok(self.view(Some(ready.caret)));
        };
        self.edit_words(&next, now, back.changes.clone())
            .inspect_err(|_| {
                let _ = put_back(&mut self.doc, &back.changes);
            })
    }

    /// The document as it was before an edit that has nothing to change.
    /// `before` undoes what was changed for it already.
    fn unchanged(&mut self, before: &[Change]) -> Result<View, String> {
        put_back(&mut self.doc, before).map_err(describe)?;
        Ok(self.view(None))
    }

    /// An edit, once no prompt is in its way. `before` undoes what was
    /// changed for it already.
    fn edit_words(
        &mut self,
        edit: &Edit,
        now: Instant,
        before: Vec<Change>,
    ) -> Result<View, String> {
        let joining = self.joining;
        let made = self.edit_after(edit, now, before.clone());
        let Err(why) = made else { return made };
        if why != describe(EditError::BreaksSyntax) {
            return Err(why);
        }
        // Signs do not work inside a word: `x*bold*` is an open star. With
        // the bold and italic beside it written as calls, and brackets that
        // lose their other half as words, the edit may do.
        let mut edit = edit.clone();
        let places = edit.places();
        let (Some(from), Some(to)) = (places.iter().min(), places.iter().max()) else {
            return Err(why);
        };
        let at = **from..**to;
        let Some((patch, signs)) = self.doc.signs_apart(at) else {
            return Err(why);
        };
        let calls = Change {
            patch,
            locked: false,
            along: false,
        };
        let Ok(back) = apply_all(&mut self.doc, &[calls]) else {
            return Err(why);
        };
        self.joining = joining;
        for at in edit.places() {
            *at = signs
                .iter()
                .fold(*at, |at, patch| match patch.range.end <= at {
                    true => at + patch.text.len() - patch.range.len(),
                    false => at,
                });
        }
        let first = [back.changes.clone(), before].concat();
        self.edit_after(&edit, now, first).map_err(|_| {
            let _ = put_back(&mut self.doc, &back.changes);
            why
        })
    }

    /// The edit itself. `before` undoes what was changed for it already.
    fn edit_after(
        &mut self,
        edit: &Edit,
        now: Instant,
        before: Vec<Change>,
    ) -> Result<View, String> {
        let joining = std::mem::take(&mut self.joining);
        let d = &self.doc;
        let mut set_caret = None;
        let mut moved = None;
        let mut marked = None;
        let mut frame = None;
        let patch = match edit {
            Edit::InsertMarked { at, text, mark, on } => {
                let mark = (*mark).into();
                let made = if *on {
                    d.insert_marked(*at, text, mark)
                } else {
                    d.insert_unmarked(*at, text, mark)
                };
                made.map(|(patch, caret)| {
                    set_caret = Some(caret);
                    patch
                })
            }
            Edit::Undo | Edit::Redo => {
                let (from, to) = if matches!(edit, Edit::Undo) {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                self.run = None;
                let Some(step) = from.pop() else {
                    return Ok(self.view(None));
                };
                let back = match put_back(&mut self.doc, &step.changes) {
                    Ok(back) => back,
                    Err(e) => {
                        from.push(step);
                        return Err(describe(e));
                    }
                };
                to.push(Step {
                    assistant: step.assistant,
                    moved: step.moved.map(|(now, back)| (back, now)),
                    ..back
                });
                // The cursor goes to the change the person made; an import
                // that came with it is the shorter way from the top.
                let caret = match step.moved {
                    Some((now, _)) => Some(now),
                    None => caret_after(&step.changes),
                };
                let caret = caret.map(|at| self.doc.into_box(at));
                let mut view = self.view(caret);
                view.assistant = step.assistant;
                return Ok(view);
            }
            // Made through [`EditorDoc::assistant`], which knows what it is.
            Edit::Assistant { .. } => return Err("That change is no longer asked for.".into()),
            Edit::InsertText { at, text } => match under_blanks(d, *at, text) {
                Some(under) => with_caret(Ok(under), &mut set_caret),
                None => d.insert_text(*at, text),
            },
            Edit::PasteText { at, text, plain } => {
                let blocks = if *plain { None } else { quoin_import::pasted_markdown(text) };
                let made = match blocks {
                    Some(blocks) => crate::clip::paste_blocks(d, *at, &blocks, text),
                    None => crate::clip::paste(d, *at, &[], text),
                };
                made.map(|made| {
                    set_caret = made.1;
                    made.0
                })
            }
            Edit::PasteRich { at, blocks, text } => {
                crate::clip::paste(d, *at, blocks, text).map(|(patch, caret)| {
                    set_caret = caret;
                    patch
                })
            }
            Edit::PasteHeld { at, held } => {
                if held.stays {
                    return Err(OF_ANOTHER.into());
                }
                match d.paste_held(*at, &held.source, held.from..held.to, &held.known, &held.reached) {
                    Ok((patch, caret)) => {
                        set_caret = Some(caret);
                        Ok(patch)
                    }
                    Err(_) => return Err(ONLY_WORDS.into()),
                }
            }
            Edit::ReplaceText {
                from,
                to,
                text,
                typed,
            } => {
                let made = d.replace_text(range(*from, *to), text);
                if let (Ok(patch), Some(at)) = (&made, typed) {
                    let after = (at + patch.text.len()).saturating_sub(patch.range.len());
                    moved = Some((*at, after));
                    set_caret = Some(after);
                }
                made
            }
            Edit::SetDocSetting { rule, name, value } => {
                d.set_doc_setting(rule, name, value.as_deref())
            }
            Edit::CanPaste { held } => {
                return match d.can_paste_held(&held.source, held.from..held.to, &held.known, &held.reached) {
                    true => Ok(self.view(None)),
                    false => Err(NOT_CUT.into()),
                };
            }
            Edit::ReadyReferences { kind } => match d.ready_references(kind) {
                Some(patch) => Ok(patch),
                None => return Ok(self.view(None)),
            },
            Edit::LongTables => match d.long_tables() {
                Some(patch) => Ok(patch),
                None => return Ok(self.view(None)),
            },
            Edit::SayEquations => match d.equations_in_words() {
                Some(patch) => Ok(patch),
                None => {
                    return Err("Quoin cannot put these in words. Describe them one by one.".into());
                }
            },
            Edit::MakeReal { of, .. } if d.by_hand().len() != *of => {
                return Err("The document has changed since. Open this again.".into());
            }
            Edit::MakeReal { chosen, .. } => d.make_real(chosen),
            Edit::ListBibliography { file } => match d.list_bibliography(file) {
                Listing::Add(patch) => Ok(patch),
                Listing::Listed => return Err("The list of references reads that file already.".into()),
                Listing::ByHand => {
                    return Err("The bibliography gets its list of files from other Typst.".into());
                }
            },
            Edit::SetRunning {
                numbers,
                top,
                side,
                header,
                footer,
                mark,
                frame,
                frame_colour,
                behind,
                bare_first,
                chapter,
                beside,
            } => d.set_running(&Running {
                numbers: numbers.clone(),
                top: *top,
                side: *side,
                header: header.clone(),
                footer: footer.clone(),
                mark: mark.clone(),
                frame: *frame,
                frame_colour: frame_colour.clone(),
                behind: behind.clone(),
                bare_first: *bare_first,
                chapter: *chapter,
                beside: *beside,
                ..Running::default()
            }),
            Edit::ReplaceAll {
                query,
                text,
                match_case,
            } => d.replace_all(query, text, *match_case),
            Edit::DeleteRange { from, to, .. } => d.delete_range(*from..*to),
            Edit::SplitBlock { at } => match d.split_title(*at) {
                Some(made) => with_caret(made, &mut set_caret),
                None => match d.split_styled(*at) {
                    Some(made) => with_caret(made, &mut set_caret),
                    None => d.split_block(*at),
                },
            },
            Edit::BreakLine { at } => d.break_line(*at),
            Edit::ReturnInCell { at } => with_caret(d.return_in_cell(*at), &mut set_caret),
            Edit::LeaveList { at } => with_caret(d.leave_list(*at), &mut set_caret),
            Edit::ListInCell { from, to, kind } => {
                let kind = kind.of_block().ok_or(EditError::WrongKind).map_err(describe)?;
                let kind = Some(&kind).filter(|k| **k != BlockKind::Paragraph);
                let made = d.list_in_cell(*from..*to, kind);
                if to > from {
                    selecting(made, &mut marked)
                } else {
                    with_caret(made.map(|(patch, now)| (patch, now.start)), &mut set_caret)
                }
            }
            Edit::StartAfter { block } => with_caret(d.start_after(*block), &mut set_caret),
            Edit::GoOnSide { block } => with_caret(d.go_on_side(*block), &mut set_caret),
            Edit::JoinWithNext { block } => match d.join_with_next(*block) {
                Err(EditError::NoNeighbour) => return Err("Those two cannot be joined.".into()),
                made => {
                    set_caret = d.caret_joined(*block);
                    made
                }
            },
            Edit::SetHeadingLevel { block, level } => d.set_heading_level(*block, *level),
            Edit::SetBlockKind { block, kind, at } => {
                let kind = kind.of_block();
                match &kind {
                    Some(kind) => d.set_block_kind(*block, kind.clone()),
                    None => d.set_title(*block),
                }
                .inspect(|patch| {
                    let Some(at) = *at else { return };
                    set_caret = d.caret_in_kind(*block, kind.as_ref(), patch, at);
                    // Undo goes back to where it was.
                    moved = set_caret.map(|now| (at, now));
                })
            }
            Edit::SetBlockKinds {
                first,
                last,
                kind,
                from,
                to,
            } => {
                let kind = kind.of_block().ok_or(EditError::WrongKind).map_err(describe)?;
                selecting(d.set_block_kinds(*first, *last, &kind, *from..*to), &mut marked)
            }
            Edit::SignHeading { at } => d.sign_heading(*at).map(|(patch, end)| {
                set_caret = Some(end);
                moved = Some((*at, end));
                patch
            }),
            Edit::SetTick { block, done } => d.set_tick(*block, *done),
            Edit::SetNumbered { block, on } => d.set_numbered(*block, *on).inspect(|patch| {
                // Undo goes back to the heading, not to the rule at the top.
                moved = heading_after(d, patch, *block);
            }),
            Edit::StartBlock { at, kind } => match kind.of_block() {
                Some(kind) => d.start_block(*at, kind),
                None => with_caret(d.start_title(*at), &mut set_caret),
            },
            Edit::Colour { from, to, colour } => selecting(d.make_marked(range(*from, *to), Dressing::Colour(*colour)), &mut marked),
            Edit::Resize { from, to, size } => selecting(d.make_marked(range(*from, *to), Dressing::Size(*size)), &mut marked),
            Edit::SayLanguage { from, to, language } => selecting(d.make_marked(range(*from, *to), spoken(language.as_deref())?), &mut marked),
            Edit::ChangeCase { from, to, case, word } => {
                match d.change_case(range(*from, *to), *case).map_err(describe)? {
                    Some((patch, now)) => {
                        set_caret = word.map(|at| same_letter(d.source(), &patch, at));
                        marked = word.is_none().then_some([now.start, now.end]);
                        Ok(patch)
                    }
                    None => return self.unchanged(&before),
                }
            }
            Edit::MakePlain { from, to, word } => {
                match d.make_plain(range(*from, *to)).map_err(describe)? {
                    Some((patch, now)) => {
                        set_caret = word.map(|at| now.start + d.text_len(*from..at.max(*from)));
                        marked = word.is_none().then_some([now.start, now.end]);
                        Ok(patch)
                    }
                    None => return self.unchanged(&before),
                }
            }
            Edit::MakeAlike { from, to, marks, colour, size, style, word } => {
                let mut like: Vec<Dressing> = marks.iter().map(|m| (*m).into()).collect();
                like.extend(colour.map(|c| Dressing::Colour(Some(c))));
                like.extend(size.map(|s| Dressing::Size(Some(s))));
                match d.make_alike(range(*from, *to), &like, style.as_deref()).map_err(describe)? {
                    Some((patch, now)) => {
                        set_caret = word.map(|at| now.start + d.text_len(*from..at.max(*from)));
                        marked = word.is_none().then_some([now.start, now.end]);
                        Ok(patch)
                    }
                    None => return self.unchanged(&before),
                }
            }
            Edit::MakeMarked { from, to, mark } => selecting(d.make_marked(range(*from, *to), (*mark).into()), &mut marked),
            Edit::SetQuotation {
                first,
                last,
                on,
                at,
                selected,
            } => match d.set_quotation(*first, *last, *on) {
                Err(EditError::WrongKind) if *on => {
                    return Err("Only paragraphs can become a quotation.".into());
                }
                made => made.map(|(patch, moved)| {
                    let words = patch.range.start..patch.range.start + patch.text.len();
                    let to = at.saturating_add_signed(moved);
                    marked = still_selected(d, &patch, *selected);
                    set_caret = marked.is_none().then_some(to.clamp(words.start, words.end));
                    patch
                }),
            },
            Edit::SetCounting {
                block,
                sign,
                before,
                after,
                at,
            } => d.set_counting(*block, *sign, before, after).map(|(patch, moved)| {
                set_caret = Some(at.saturating_add_signed(moved));
                patch
            }),
            Edit::SetClauses { block, at } => d.set_clauses(*block).map(|(patch, moved)| {
                set_caret = Some(at.saturating_add_signed(moved));
                patch
            }),
            Edit::SetNumber { block, number, at } => match d.set_number(*block, *number) {
                Err(EditError::WrongKind) => {
                    return Err("A list can count from any whole number from 0 to 9999.".into());
                }
                made => made.map(|(patch, by)| {
                    set_caret = Some(at.saturating_add_signed(by));
                    patch
                }),
            },
            Edit::MoveBlocks {
                first,
                last,
                up,
                from,
                to,
            } => match d.move_blocks(*first, *last, *up) {
                Err(EditError::NoNeighbour) => {
                    let way = if *up { "above" } else { "below" };
                    return Err(format!("There is nothing {way} it here to move it past."));
                }
                Err(EditError::Locked) => {
                    return Err("The document’s settings stay where they are.".into());
                }
                Err(EditError::WrongKind) => {
                    return Err("There is nothing on this line to move.".into());
                }
                made => made.map(|(patch, by)| {
                    moved = Some((*from, from.saturating_add_signed(by)));
                    let [from, to] = [from, to].map(|at| at.saturating_add_signed(by));
                    if from < to {
                        marked = Some([from, to]);
                    } else {
                        set_caret = Some(from);
                    }
                    patch
                }),
            },
            Edit::PutInOrder {
                first,
                last,
                down,
                at,
            } => match d.put_in_order(*first, *last, *down) {
                Err(EditError::NoNeighbour) => {
                    return Err("There is only one, so it is in order already.".into());
                }
                Err(EditError::WrongKind) => {
                    return Err("Only the items of one list, or paragraphs of words with nothing between them, can be put in order.".into());
                }
                made => made.map(|made| {
                    set_caret = Some(made.now(*at));
                    made.patch
                }),
            },
            Edit::LinesToTable { first, last } => match d.lines_to_table(*first, *last) {
                Err(EditError::NoNeighbour) => {
                    return Err("Press Tab between the words that go in different columns first.".into());
                }
                Err(EditError::WrongKind) => {
                    return Err("Only paragraphs of words can become a table.".into());
                }
                made => with_caret(made, &mut set_caret),
            },
            Edit::TableToLines { from, to } => match d.table_to_lines(&range(*from, *to)) {
                Err(EditError::NameTaken) => {
                    return Err("The table has a caption. Take that off first.".into());
                }
                Err(EditError::MultiLine) => {
                    return Err("A cell has more in it than fits on a line, such as a list or a picture.".into());
                }
                made => with_caret(made, &mut set_caret),
            },
            Edit::TurnTable {
                from,
                to,
                row,
                column,
            } => match d.turn_table(range(*from, *to), *row, *column) {
                Err(EditError::TooLong) => {
                    return Err("The table has more than 40 rows, which is more columns than fit on a page.".into());
                }
                made => with_caret(made, &mut set_caret),
            },
            Edit::MoveSection { block, place } => match d.move_section(*block, *place) {
                Err(EditError::NoNeighbour) => {
                    return Err(match place {
                        Place::Up => "There is no section above it here to move it past.".into(),
                        Place::Down => "There is no section below it here to move it past.".into(),
                        _ => "It is there already.".into(),
                    });
                }
                Err(EditError::BadLevel) => {
                    return Err(match place {
                        Place::In => "Only a section with another above it can go inside that one, and no further than six levels in.".into(),
                        _ => "It is one of the main headings already.".into(),
                    });
                }
                Err(EditError::Locked) => {
                    return Err("Settings that belong in one place are in the way, so the section stays where it is.".into());
                }
                made => made.map(|(patch, by)| {
                    let start = d.blocks()[*block].range.start;
                    set_caret = Some(start.saturating_add_signed(by));
                    patch
                }),
            },
            Edit::StartQuotation { at } => with_caret(d.start_quotation(*at), &mut set_caret),
            Edit::SetSide {
                first,
                last,
                side,
                at,
                selected,
            } => {
                let side = side.map(Across::from);
                let made = if first < last {
                    d.set_sides(*first, *last, side, *at)
                } else {
                    d.set_side(*first, *last, side, *at)
                };
                match made {
                Err(EditError::WrongKind) => {
                    return Err(
                        "Only paragraphs and headings can go in the middle or to the right. The document’s design sets the rest."
                            .into(),
                    );
                }
                made => made.map(|(patch, caret)| {
                    marked = still_selected(d, &patch, *selected);
                    set_caret = marked.is_none().then_some(caret);
                    patch
                }),
                }
            }
            Edit::StartSide { at, side } => {
                with_caret(d.start_side(*at, Across::from(*side)), &mut set_caret)
            }
            Edit::SetQuotationSource { block, words } => d.set_quotation_source(*block, words),
            Edit::MakeStrong { from, to } => selecting(d.make_marked(range(*from, *to), Dressing::Strong), &mut marked),
            Edit::MakeEmph { from, to } => selecting(d.make_marked(range(*from, *to), Dressing::Emph), &mut marked),
            Edit::IndentItem { block } => match d.indent_item(*block) {
                Err(EditError::NoNeighbour) => {
                    return Err("There is no item above this one for it to go under.".into());
                }
                made => made,
            },
            Edit::OutdentItem { block } => match d.outdent_item(*block) {
                Err(EditError::WrongKind | EditError::NoNeighbour) => {
                    return Err("This item cannot come out any further.".into());
                }
                made => made,
            },
            Edit::ShiftItems {
                first,
                last,
                inwards,
                from,
                to,
            } => match d.shift_items(*first, *last, *inwards, range(*from, *to)) {
                Err(EditError::NoNeighbour) if *inwards => {
                    return Err("There is no item above these for them to go under.".into());
                }
                Err(EditError::WrongKind | EditError::NoNeighbour) => {
                    return Err("These items cannot come out any further.".into());
                }
                made => selecting(made, &mut marked),
            },
            Edit::InsertLink { at, text, url } => d.insert_link(*at, text, url),
            Edit::InsertFootnote { at, text } => d.insert_footnote(*at, text),
            Edit::ReplaceMath {
                from,
                to,
                math,
                alt,
            } => d.replace_math(range(*from, *to), math, alt.as_deref()),
            Edit::InsertMath { at, math, alt } => d.insert_math(*at, math, alt),
            Edit::InsertCode {
                at,
                text,
                language,
                lines,
            } => {
                let made = d.write_code(*at, text, language.as_deref(), *lines);
                with_caret(made, &mut set_caret)
            }
            Edit::ChangeCode {
                from,
                to,
                text,
                language,
                lines,
            } => d.change_code(range(*from, *to), text, language.as_deref(), *lines),
            Edit::InsertReference {
                at,
                label,
                page: true,
                ..
            } => d.insert_page_reference(*at, label),
            Edit::InsertReference { at, label, words, .. } => d.insert_reference(*at, label, words),
            Edit::MakeLink {
                from,
                to,
                url,
                typed,
            } => {
                let made = d.make_link(range(*from, *to), url);
                if let (Ok(patch), Some(at)) = (&made, typed) {
                    let after = (at + patch.text.len()).saturating_sub(patch.range.len());
                    moved = Some((*at, after));
                    set_caret = Some(after);
                }
                made
            }
            Edit::SetNote { from, to, text } => match d.set_note(range(*from, *to), text) {
                Err(PhraseError::Same) => return Ok(self.view(Some(*to))),
                Err(PhraseError::Edit(e)) => Err(e),
                Err(PhraseError::Empties) => {
                    return Err("A footnote needs some words. Choose Remove to take it out.".into());
                }
                Err(_) => {
                    return Err("That changes words that are partly formatted, or an equation or a reference in the note. Change the plain words on each side of it, or change the note in the Typst view.".into());
                }
                Ok(patch) => Ok(patch),
            },
            Edit::PointReference {
                from,
                to,
                label,
                page: Some(page),
                ..
            } => d.turn_reference(range(*from, *to), label, *page),
            Edit::PointReference {
                from,
                to,
                label,
                words,
                ..
            } => d.point_reference(range(*from, *to), label, words.as_deref()),
            Edit::SetLink { from, to, url } => d.set_link(range(*from, *to), url),
            Edit::RemoveLink { from, to } => d.remove_link(range(*from, *to)),
            Edit::AddLabel { block, name, at } => d.add_label(*block, *at, name),
            Edit::SetParagraphStyle {
                block,
                last,
                selected,
                style,
                around: true,
            } => {
                match d.set_box(*block, last.unwrap_or(*block), style.as_deref()) {
                    Err(EditError::Locked) => {
                        return Err("A page break or a setting cannot go in a box or be kept on a page. Choose what comes before or after it.".into());
                    }
                    made => made.inspect(|patch| marked = still_selected(d, patch, *selected)),
                }
            }
            Edit::SetParagraphStyle {
                block,
                last,
                selected,
                style,
                ..
            } => d
                .set_paragraph_styles(*block, last.unwrap_or(*block), style.as_deref())
                .inspect(|patch| marked = still_selected(d, patch, *selected)),
            Edit::SetCharacterStyle { from, to, style } => {
                d.set_character_style(range(*from, *to), style)
            }
            Edit::ClearCharacterStyle { at } => d.clear_character_style(*at),
            Edit::OpenSlot { name } => with_caret(d.open_slot(name), &mut set_caret),
            Edit::TextToSlot { name, text } => {
                with_caret(d.text_to_slot(name, text), &mut set_caret)
            }
            Edit::PictureToSlot { name, file } => {
                with_caret(d.picture_to_slot(name, file), &mut set_caret)
            }
            Edit::MoveToSlot { from, to, name } => {
                with_caret(d.move_to_slot(range(*from, *to), name), &mut set_caret)
            }
            Edit::SetText {
                from,
                to,
                name,
                text,
            } => d.set_text_arg(range(*from, *to), name, text),
            Edit::TakeChanges { takes } => match d.take(takes) {
                Err(EditError::OutOfBounds) => {
                    return Err("The document has changed since those were read. Bring the file back again.".into());
                }
                made => made,
            },
            Edit::SetPicture {
                from,
                to,
                path,
                alt,
                width,
                stands,
                across,
            } => {
                if let Some(path) = path {
                    in_folder(path)?;
                }
                let look = PictureLook {
                    path: path.as_ref().map(|p| format!("/{p}")),
                    alt: alt.clone(),
                    width: width.clone(),
                    stands: stands.map(Into::into),
                    across: *across,
                };
                d.set_picture(range(*from, *to), &look)
            }
            Edit::PutBeside { block } => match d.put_beside(*block) {
                Err(EditError::NoNeighbour) => {
                    return Err("There is no picture right above it to put it beside.".into());
                }
                Err(EditError::OutOfBounds) => {
                    return Err(format!(
                        "A row holds up to {} pictures.",
                        quoin_source::MOST_BESIDE
                    ));
                }
                made => made.map(|(patch, caret)| {
                    set_caret = caret;
                    patch
                }),
            },
            Edit::ChangeRow { from, to, change } => {
                d.change_row(range(*from, *to), *change)
                    .map(|(patch, caret)| {
                        set_caret = caret;
                        patch
                    })
            }
            Edit::AddCaption { from, to } => {
                with_caret(d.add_caption(range(*from, *to)), &mut set_caret)
            }
            Edit::TakeCaption { from, to } => match d.take_caption(range(*from, *to)) {
                Err(EditError::Referred) => return Err(NEEDS_CAPTION.into()),
                made => made,
            },
            Edit::SetCaption { from, to, text } => match d.set_caption(range(*from, *to), text) {
                Err(EditError::Referred) => return Err(NEEDS_CAPTION.into()),
                made => made,
            },
            Edit::OneCaption { block, on } => match d.one_caption(*block, *on) {
                Err(EditError::Referred) => {
                    return Err("The text points at more than one of these by number, so each keeps its own. Take one of those references out first.".into());
                }
                made => made.map(|(patch, caret)| {
                    set_caret = caret;
                    patch
                }),
            },
            Edit::SetAcross { from, to, across } => d.set_across(range(*from, *to), *across),
            Edit::SetArg {
                from,
                to,
                name,
                value,
            } => d.set_named_arg(range(*from, *to), name, value),
            Edit::ChangeTable {
                from,
                to,
                row,
                column,
                change,
            } => with_caret(
                d.change_table(range(*from, *to), *row, *column, *change),
                &mut set_caret,
            ),
            Edit::ChangeCells {
                from,
                to,
                block,
                change,
            } => match d.change_cells(range(*from, *to), *block, *change) {
                // Only turning the words asks for these.
                Err(EditError::MultiLine) => {
                    return Err("Only a line or two of words can go on their side, not a list, a picture or several paragraphs.".into());
                }
                Err(EditError::NothingToMove) => {
                    return Err("There are no words to turn yet. Type them first.".into());
                }
                made => made.map(|(patch, caret)| {
                    set_caret = caret;
                    patch
                }),
            },
            Edit::MarkCells {
                from,
                to,
                block,
                look,
            } => {
                let mark = match look {
                    CellsLook::Mark { mark } => Some((*mark).into()),
                    CellsLook::Colour { colour } => Some(Dressing::Colour(*colour)),
                    CellsLook::Size { size } => Some(Dressing::Size(*size)),
                    CellsLook::Language { language } => Some(spoken(language.as_deref())?),
                    CellsLook::Plain => None,
                };
                d.mark_cells(range(*from, *to), *block, mark)
            }
            Edit::SetTableLook {
                from,
                to,
                lines,
                shades,
                colour,
                room,
            } => {
                let shades = shades.map(|s| (s, *colour));
                d.set_table_look(range(*from, *to), *lines, shades, *room)
            }
            Edit::FillCells {
                from,
                to,
                block,
                colour,
            } => d.fill_behind(range(*from, *to), *block, *colour),
            Edit::WriteCells { from, to, cells } => d.write_cells(range(*from, *to), cells),
            Edit::ReplaceLocked { from, to, text } => d.replace_locked(*from..*to, text),
            Edit::InsertPicture {
                at,
                path,
                alt,
                alt_from,
                caption,
            } => {
                in_folder(path)?;
                let markup = match alt_from {
                    Some(from) => quoin_source::described_picture_markup(path, from, caption),
                    None => quoin_source::picture_markup(path, alt, caption),
                };
                let among = d.insert_in_item(*at, &markup);
                let made = match among.or_else(|| d.insert_in_cell(*at, &markup)) {
                    Some(made) => Ok(made),
                    None => d.insert_block(*at, &markup).and_then(|p| {
                        match d.past_picture_slot(*at, &p) {
                            Some(caret) => Ok((p, caret)),
                            None => d.insert_and_go_on(*at, p),
                        }
                    }),
                };
                with_caret(made, &mut set_caret)
            }
            Edit::InsertPictures {
                at,
                pictures,
                across,
            } => {
                for p in pictures {
                    in_folder(&p.path)?;
                }
                let most = quoin_source::MOST_PICTURES;
                if !(1..=most).contains(&pictures.len()) {
                    return Err(format!("Add 1 to {most} pictures at a time."));
                }
                with_caret(d.insert_pictures(*at, pictures, *across), &mut set_caret)
            }
            Edit::InsertTable {
                at,
                rows,
                columns,
                header,
                caption,
            } => match quoin_source::table_markup(*rows, *columns, *header, caption) {
                // The writing goes on under it, past the last of its cells.
                Some(markup) => d
                    .insert_block(*at, &markup)
                    .and_then(|p| d.insert_with_room(*at, p)),
                None => {
                    return Err(format!(
                        "A new table has 1 to {} rows and columns.",
                        quoin_source::MOST_CELLS
                    ));
                }
            },
            Edit::InsertSigning { at, people, words } => {
                match quoin_source::signing_markup(people, words) {
                    Some(markup) => {
                        let made = d.insert_block(*at, &markup);
                        with_caret(
                            made.and_then(|p| d.insert_and_go_on(*at, p)),
                            &mut set_caret,
                        )
                    }
                    None => return Err("Name what each of them fills in, for no more than 12 people.".into()),
                }
            }
            Edit::InsertMonth {
                at,
                title,
                days,
                before,
                count,
            } => match quoin_source::month_markup(title, days, *before, *count) {
                Some(markup) => {
                    let made = d.insert_block(*at, &markup);
                    with_caret(
                        made.and_then(|p| d.insert_and_go_on(*at, p)),
                        &mut set_caret,
                    )
                }
                None => return Err("That is not a month of a year.".into()),
            },
            Edit::InsertPapers { at, papers } => {
                with_caret(d.insert_papers(*at, papers), &mut set_caret)
            }
            Edit::SetPapers { block, papers } => d.set_papers(*block, papers),
            Edit::InsertContents {
                at,
                of,
                title,
                depth,
            } => with_caret(
                d.insert_contents(*at, *of, title.as_deref(), *depth),
                &mut set_caret,
            ),
            Edit::SetContents {
                block,
                of,
                title,
                depth,
            } => d.set_contents(*block, *of, title.as_deref(), *depth),
            Edit::InsertEntry { at, entry } => d.insert_entry(*at, entry),
            Edit::SetEntry { from, to, entry } => d.set_entry(*from..*to, entry),
            Edit::InsertPageBreak { at, next, restart } => with_caret(
                d.insert_page_break(*at, *next, restart.as_ref()),
                &mut set_caret,
            ),
            Edit::InsertBlanks { at, lines } => {
                if !(1..=quoin_source::MOST_BLANKS).contains(lines) {
                    let most = quoin_source::MOST_BLANKS;
                    return Err(format!("Add 1 to {most} lines at a time."));
                }
                with_caret(d.insert_blanks(*at, *lines), &mut set_caret)
            }
            Edit::InsertEmptyBox { at, high } => {
                let most = quoin_source::BOX_HIGH;
                if !most.contains(high) {
                    let (least, most) = (most.start(), most.end());
                    return Err(format!("A box is between {least} and {most} cm high."));
                }
                with_caret(d.insert_empty_box(*at, *high), &mut set_caret)
            }
            Edit::InsertToRight { at } => with_caret(d.insert_to_right(*at), &mut set_caret),
            Edit::StartAppendices { at, title } => {
                d.start_appendices(*at, title).map(|(patch, words)| {
                    match words.is_empty() {
                        true => set_caret = Some(words.start),
                        false => marked = Some([words.start, words.end]),
                    }
                    patch
                })
            }
            Edit::StopAppendices => d.stop_appendices(),
            Edit::Dots { from, to } => match d.turn_dots(range(*from, *to)) {
                Some((patch, now)) => {
                    marked = Some([now.start, now.end]);
                    Ok(patch)
                }
                None if (d.source().get(*from..*to)).is_some_and(|words| words.contains('\n')) => {
                    return Err("None of these lines has something at the right. Put the cursor before what goes there, a line at a time.".into());
                }
                None => with_caret(d.insert_dots(*from), &mut set_caret),
            },
            Edit::InsertTab { at } => with_caret(d.insert_tab(*at), &mut set_caret),
            Edit::PageMiddle { at } => {
                match d.middle(*at).map(|(patch, caret, _)| (patch, caret)) {
                    Err(EditError::SeveralSlots) => {
                        return Err("The template has a place of its own for what is on this page.".into());
                    }
                    made => with_caret(made, &mut set_caret),
                }
            }
            Edit::InsertColumnBreak { at } => with_caret(d.insert_column_break(*at), &mut set_caret),
            Edit::InsertLine { at, stars } => with_caret(d.insert_line(*at, *stars), &mut set_caret),
            Edit::InsertSpace { at, high } => {
                with_caret(d.insert_space(*at, high), &mut set_caret)
            }
            Edit::SetSpace { block, high } => d.set_space(*block, high),
            Edit::SetPageBreak {
                block,
                next,
                side,
                restart,
            } => d.set_page_break(*block, *next, *side, restart.as_ref()),
            // The window's command turns it into the next (chapters.rs).
            Edit::AddChapter { .. } => return Err("A chapter is added in the app.".into()),
            Edit::IncludeFile { at, path, appendix } => {
                with_caret(d.insert_chapter(*at, path, *appendix), &mut set_caret)
            }
            Edit::RemovePiece { block } => with_caret(d.remove_piece(*block), &mut set_caret),
            Edit::InsertData {
                at,
                item,
                caption,
                alt,
            } => {
                let made = d.insert_data(*at, item, caption, alt);
                if item.is_block() {
                    with_caret(made.and_then(|p| d.insert_and_go_on(*at, p)), &mut set_caret)
                } else {
                    made
                }
            }
            Edit::ReplaceData { from, to, item } => d.replace_data(*from..*to, item),
            Edit::SetFrame {
                from,
                to,
                x,
                y,
                width,
                height,
                rotate,
            } => {
                let place = Geometry {
                    x: *x,
                    y: *y,
                    width: *width,
                    height: *height,
                    rotate: *rotate,
                };
                d.set_frame(range(*from, *to), place).inspect(|patch| {
                    frame = Some((*from, *to - patch.range.len() + patch.text.len()));
                })
            }
            Edit::SetFrameLook {
                from,
                to,
                fill,
                border,
                radius,
                inset,
                ellipse,
            } => {
                let colour = |hex: &str| {
                    Colour::new(hex).ok_or("A colour is six digits or letters, such as #12263a.")
                };
                let look = Look {
                    fill: match fill.as_deref() {
                        Some("none") => Some(None),
                        Some(hex) => Some(Some(colour(hex)?)),
                        None => None,
                    },
                    border: match border {
                        Some(b) if b.width == Some(0.0) => Some(None),
                        Some(b) => Some(Some(Border {
                            colour: b.colour.as_deref().map(colour).transpose()?,
                            width: b.width,
                        })),
                        None => None,
                    },
                    radius: *radius,
                    inset: *inset,
                    ellipse: *ellipse,
                };
                d.set_look(range(*from, *to), &look).inspect(|patch| {
                    frame = Some((*from, *to - patch.range.len() + patch.text.len()));
                })
            }
            Edit::FillFrame {
                from,
                to,
                path,
                alt,
                crop,
            } => {
                in_folder(path)?;
                let picture = FramePicture {
                    path: path.clone(),
                    alt: alt.clone(),
                    crop: *crop,
                };
                d.fill_frame(range(*from, *to), &picture).inspect(|patch| {
                    frame = Some((*from, *to - patch.range.len() + patch.text.len()));
                })
            }
            Edit::LayerFrame {
                from,
                to,
                page,
                layer,
            } => {
                let page: Vec<Range<usize>> = page.iter().map(|&(a, b)| range(a, b)).collect();
                d.layer_frame(range(*from, *to), &page, (*layer).into())
                    .map(|(patch, at)| {
                        frame = Some((at.start, at.end));
                        patch
                    })
            }
            Edit::DeleteFrame { from, to } => d.delete_frame(range(*from, *to)),
            Edit::LinkFrame {
                from,
                to,
                into,
                page,
            } => {
                let page: Vec<Range<usize>> = page.iter().map(|&(a, b)| range(a, b)).collect();
                d.link_frame(range(*from, *to), range(into.0, into.1), &page)
                    .map(|(patch, at)| {
                        frame = Some((at.start, at.end));
                        patch
                    })
            }
            Edit::UnlinkFrame { from, to, rest } => d.unlink_frame(range(*from, *to), *rest),
        }
        .map_err(describe)?;
        let patch = self.doc.keep_semicolon(patch);
        let patch = match edit {
            // What is typed over the words comes next.
            Edit::DeleteRange { then: true, .. } => patch,
            Edit::DeleteRange { .. } | Edit::InsertText { .. } => self.doc.apart_from_item(patch),
            _ => patch,
        };
        if patch.range.is_empty() && patch.text.is_empty() {
            // Room already, or in its place already: only the cursor moves.
            if !before.is_empty() {
                let back = Step {
                    changes: before,
                    assistant: false,
                    moved: None,
                };
                self.keep_run(back, edit, None, joining);
            }
            return Ok(self.view(set_caret));
        }
        let caret = set_caret.or(match edit {
            // What follows a list pasted into bold words starts bold again.
            Edit::PasteText { at, .. } => {
                let opens = self.doc.opens_again(*at);
                let pasted = patch.text.strip_suffix(&opens).unwrap_or(&patch.text);
                Some(patch.range.start + pasted.trim_end_matches('\n').len())
            }
            // Before a list in a cell, words get a line of their own.
            Edit::InsertText { at, .. } if self.doc.own_line(*at).is_some() => {
                let line = self.doc.own_line(*at).unwrap_or_default();
                let words = patch.text.strip_suffix(&line).unwrap_or(&patch.text);
                Some(patch.range.start + words.len())
            }
            // Typing into an empty paragraph may add a line break after the
            // text to keep it apart from what follows; the cursor stays on
            // the text.
            Edit::InsertText { .. }
            | Edit::PasteRich { .. }
            | Edit::PasteHeld { .. }
            | Edit::StartBlock { .. } => {
                Some(patch.range.start + patch.text.trim_end_matches('\n').len())
            }
            // Joined: the cursor goes to where the second block's text starts.
            Edit::JoinWithNext { .. } => Some(patch.range.start + 1),
            Edit::BreakLine { .. } => Some(patch.range.start + patch.text.len()),
            // An empty item that ended its list leaves the cursor on the
            // empty line, after the second line break.
            Edit::SplitBlock { .. }
                if !self.doc.source()[patch.range.clone()].trim().is_empty()
                    && !patch.text.ends_with('\\') =>
            {
                Some(patch.range.start + 1)
            }
            // On an empty line, what keeps the next paragraph off comes after.
            Edit::InsertFootnote { .. }
            | Edit::InsertEntry { .. }
            | Edit::InsertLink { .. }
            | Edit::InsertMath { .. } => {
                Some(patch.range.start + patch.text.trim_end_matches('\n').len())
            }
            // Nor is the space before the next word typed after.
            Edit::InsertReference { .. } => {
                Some(patch.range.start + patch.text.trim_end_matches(['\n', ' ']).len())
            }
            // At the end of the file, on the empty line before its line end.
            Edit::SplitBlock { .. } if patch.text.ends_with("\n\n\n") => {
                Some(patch.range.start + patch.text.len() - 1)
            }
            Edit::ReplaceText { .. } | Edit::SplitBlock { .. } | Edit::MakeLink { .. } => {
                Some(patch.range.start + before_rest(&patch.text).len())
            }
            Edit::SetNote { to, .. }
            | Edit::SetEntry { to, .. }
            | Edit::PointReference { to, .. }
            | Edit::SetLink { to, .. }
            | Edit::RemoveLink { to, .. } => Some(*to - patch.range.len() + patch.text.len()),
            // What is left of a heading starts after its signs.
            Edit::DeleteRange { .. }
                if patch.text.contains('=')
                    && patch.text.trim().trim_start_matches('=').is_empty() =>
            {
                Some(patch.range.start + patch.text.len())
            }
            // What came before a quotation is gone: the cursor goes in it.
            Edit::DeleteRange { .. }
                if patch.text.starts_with('#')
                    && patch.text.trim_end_matches(['*', '_']).ends_with('[')
                    && matches!(
                        self.doc.source()[..patch.range.start].chars().next_back(),
                        None | Some('\n')
                    ) =>
            {
                Some(patch.range.start + patch.text.len())
            }
            // A link goes with the last of its words.
            Edit::DeleteRange { from, .. } => {
                Some(patch.range.start.min(self.doc.words_after(*from)))
            }
            Edit::InsertData { .. } | Edit::InsertTable { .. } => {
                Some(patch.range.start + before_rest(&patch.text).trim_end_matches('\n').len())
            }
            // One that is all there is on its line has no words of its own.
            Edit::SetContents { .. }
            | Edit::SetPageBreak { .. }
            | Edit::SetSpace { .. }
            | Edit::SetPapers { .. } => Some(patch.range.start + patch.text.len()),
            Edit::OpenSlot { .. } | Edit::ChangeTable { .. } | Edit::ChangeCells { .. } => {
                set_caret
            }
            _ => None,
        });
        // Bold, italic and the like keep the same words selected, wherever
        // the markup moved them (#119).
        let mut selection = match edit {
            // The first cell, with its "Heading 1" selected to type over.
            Edit::InsertTable { .. } => patch.text.split_once('[').map(|(before, cells)| {
                let start = patch.range.start + before.len() + 1;
                [start, start + cells.find(']').unwrap_or(0)]
            }),
            _ => marked,
        };
        let locked = matches!(
            edit,
            Edit::ReplaceLocked { .. }
                | Edit::SetDocSetting { .. }
                | Edit::SetRunning { .. }
                | Edit::SetPageBreak { .. }
                | Edit::InsertPapers { .. }
                | Edit::SetPapers { .. }
                | Edit::StartAppendices { .. }
                | Edit::StopAppendices
                | Edit::SetParagraphStyle { around: true, .. }
                | Edit::InsertPageBreak {
                    restart: Some(_),
                    ..
                }
                | Edit::ListBibliography { .. }
                | Edit::ReadyReferences { .. }
                | Edit::LongTables
                | Edit::MakeReal { .. }
                | Edit::SayEquations
                | Edit::MoveToSlot { .. }
                | Edit::MoveBlocks { .. }
                | Edit::PutInOrder { .. }
                | Edit::LinesToTable { .. }
                | Edit::TableToLines { .. }
                | Edit::TurnTable { .. }
                | Edit::MoveSection { .. }
                | Edit::ChangeTable { .. }
                | Edit::SetTableLook { .. }
                | Edit::FillCells { .. }
                | Edit::WriteCells { .. }
                | Edit::PutBeside { .. }
                | Edit::ChangeRow { .. }
                | Edit::AddCaption { .. }
                | Edit::TakeCaption { .. }
                | Edit::SetCaption { .. }
                | Edit::OneCaption { .. }
                | Edit::SetNumbered { .. }
                | Edit::SignHeading { .. }
        ) || matches!(edit, Edit::SetSide { first, last, .. } if first < last);
        let mut run = Run::of(edit, self.doc.source(), caret, now);
        // A list, a heading or a dash comes of the signs before a space, and
        // a dash of those before a letter.
        let signs = match edit {
            Edit::InsertText { at, text } => self.doc.signs(*at, text),
            _ => None,
        };
        let counting = match edit {
            Edit::InsertText { at, text } if text == " " => self.doc.signs_count(*at),
            _ => None,
        };
        let naming = match edit {
            Edit::InsertReference {
                label,
                names: Some(block),
                names_at,
                ..
            }
            | Edit::PointReference {
                label,
                names: Some(block),
                names_at,
                ..
            } => Some(
                self.doc
                    .add_label(*block, *names_at, label)
                    .map_err(describe)?,
            ),
            _ => None,
        };
        let titled = self.doc.title_in_both();
        let (ticks, tabs) = (self.doc.ticks(), self.doc.tabs());
        let notes = self.doc.notes_again();
        let mut changes = vec![Change {
            patch,
            locked,
            along: false,
        }];
        let (misplaced, kept) = (self.doc.misplaced(), self.doc.together());
        let mut back = apply_all(&mut self.doc, &changes).map_err(describe)?;
        if self.doc.misplaced() > misplaced {
            let _ = put_back(&mut self.doc, &back.changes);
            return Err("A new page cannot start in a box, or in what is kept on one page. Click above or below it first, or take that off.".into());
        }
        back.moved = moved;
        let mut caret = caret;
        // What the edit needs elsewhere in the file to work.
        let needed = match edit {
            Edit::InsertReference {
                file: Some(file), ..
            }
            | Edit::PointReference {
                file: Some(file), ..
            } => match self.doc.list_bibliography(file) {
                Listing::Listed => None,
                Listing::Add(patch) => Some(patch),
                // A citation of an entry that nothing reads stops the pages.
                Listing::ByHand => {
                    let _ = put_back(&mut self.doc, &back.changes);
                    return Err(format!(
                        "The bibliography in this file gets its list of files from other Typst, which Quoin does not change. Add \"/{file}\" to that list in the Typst view, then add the citation again."
                    ));
                }
            },
            Edit::InsertReference {
                ready: Some(kind), ..
            }
            | Edit::PointReference {
                ready: Some(kind), ..
            } => self.doc.ready_references(kind),
            Edit::SetParagraphStyle {
                style: Some(name), ..
            }
            | Edit::SetCharacterStyle { style: name, .. }
            | Edit::MakeAlike {
                style: Some(name), ..
            } if quoin_source::round_blocks(name) == name => self.doc.import_style(name),
            Edit::SplitBlock { .. } => set_caret.and_then(|at| self.doc.import_style_at(at)),
            // The first box to tick, or one the pages show beside a bullet.
            _ if self.doc.ticks() > ticks || matches!(edit, Edit::SetTick { .. }) => {
                self.doc.ready_ticks()
            }
            _ => None,
        };
        let mut needed: Vec<Change> = self
            .needed_after(edit, needed, titled, self.doc.tabs() > tabs, kept, &notes)
            .into_iter()
            .map(|patch| Change {
                patch,
                locked: true,
                along: true,
            })
            .collect();
        // Read before the change, so it moves with what came before it.
        if let Some(mut patch) = naming {
            let at = moved_by(moved_by(patch.range.start, &changes), &needed);
            patch.range = at..at;
            needed.push(Change {
                patch,
                locked: false,
                along: false,
            });
        }
        if !needed.is_empty() {
            match apply_all(&mut self.doc, &needed) {
                Ok(first) => back.changes.splice(0..0, first.changes),
                Err(e) => {
                    // All or nothing: the edit alone would be an error.
                    let _ = put_back(&mut self.doc, &back.changes);
                    return Err(describe(e));
                }
            };
            changes.extend(needed);
            caret = caret.map(|at| moved_by(at, &changes[1..]));
            selection = selection.map(|ends| ends.map(|at| moved_by(at, &changes[1..])));
            if let Some(run) = &mut run {
                run.at = moved_by(run.at, &changes[1..]);
            }
        }
        back.changes.extend(before);
        self.keep_run(back, edit, run, joining);
        // A step of its own, so one Undo gives back what was typed (#269).
        if let (Some(mut patch), Some(typed)) = (signs, caret) {
            patch.range = moved_by(patch.range.start, &changes[1..])..typed;
            let after = patch.range.start + patch.text.len();
            let change = Change {
                patch,
                locked: false,
                along: false,
            };
            let titled = self.doc.title_in_both();
            let ticks = self.doc.ticks();
            if let Ok(mut back) = apply_all(&mut self.doc, &[change]) {
                caret = Some(after);
                // Where the template counts in a way of its own, so does it.
                let counted = counting.and_then(|(sign, before, end)| {
                    let block = (self.doc.blocks().iter()).rposition(|b| b.range.start < after)?;
                    self.doc.set_counting(block, sign, before, end).ok()
                });
                if let Some((patch, moved)) = counted {
                    let set = [Change {
                        patch,
                        locked: true,
                        along: true,
                    }];
                    if let Ok(first) = apply_all(&mut self.doc, &set) {
                        back.changes.splice(0..0, first.changes);
                        caret = after.checked_add_signed(moved);
                    }
                }
                let title = titled.and_then(|t| self.doc.title_again(&t));
                let first_box = || (self.doc.ticks() > ticks).then(|| self.doc.ready_ticks());
                if let Some(patch) = title.or_else(|| first_box().flatten()) {
                    let again = [Change {
                        patch,
                        locked: true,
                        along: true,
                    }];
                    if let Ok(first) = apply_all(&mut self.doc, &again) {
                        back.changes.splice(0..0, first.changes);
                        caret = Some(moved_by(after, &again));
                    }
                }
                self.keep(back);
            }
        }
        let mut view = self.view(caret);
        view.frame = frame;
        view.selection = selection;
        Ok(view)
    }

    /// Adds a frame with a patch from [`Document::insert_frame`], whose call
    /// is at `call` afterwards.
    pub fn add_frame(&mut self, patch: &Patch, call: Range<usize>) -> Result<View, String> {
        let change = Change {
            patch: patch.clone(),
            locked: false,
            along: false,
        };
        let back = apply_all(&mut self.doc, &[change]).map_err(describe)?;
        self.keep(back);
        let mut view = self.view(None);
        view.frame = Some((call.start, call.end));
        Ok(view)
    }
}

/// A patch that splits a paragraph may end with the mark the rest of it
/// starts with, such as `1\`, so that the rest stays words. The cursor goes
/// before that.
fn before_rest(text: &str) -> &str {
    match text.strip_suffix('\\') {
        Some(t) => t.trim_end_matches(|c: char| c.is_ascii_digit()),
        None => text,
    }
}

/// Typing after lines to write on, an empty box or the list of sources goes on
/// under them, as if Enter were pressed first (issues #484 and #524), with
/// where the writing goes on.
fn under_blanks(d: &Document, at: usize, text: &str) -> Option<(Patch, usize)> {
    let is_word = text.chars().next().is_some_and(|c| !c.is_whitespace());
    let rest = d.source().get(at..)?;
    if !is_word || !(rest.is_empty() || rest.starts_with('\n')) {
        return None;
    }
    if !d.ends_in_blanks(at) && !d.ends_in_sources(at) {
        return None;
    }
    let (split, start) = match d.split_styled(at) {
        Some(made) => made.ok()?,
        None => {
            let split = d.split_block(at).ok()?;
            let start = split.range.start + split.text.len();
            (split, start)
        }
    };
    let mut under = d.clone();
    under.apply(&split).ok()?;
    let words = under.insert_text(start, text).ok()?;
    let caret = words.range.start + words.text.len();
    under.apply(&words).ok()?;
    let range = split.range.start.min(words.range.start)..split.range.end;
    let tail = d.source().len() - range.end;
    let now = under.source();
    let text = now.get(range.start..now.len() - tail)?.to_string();
    Some((Patch { range, text }, caret))
}

/// Keeps where an edit says the cursor goes, and answers its patch.
fn with_caret(
    made: Result<(Patch, usize), EditError>,
    caret: &mut Option<usize>,
) -> Result<Patch, EditError> {
    made.map(|(patch, at)| {
        *caret = Some(at);
        patch
    })
}

/// Where the text in `selected` is once `patch`, which keeps the words, is in.
fn still_selected(
    doc: &Document,
    patch: &Patch,
    selected: Option<[usize; 2]>,
) -> Option<[usize; 2]> {
    let [from, to] = selected?;
    let mut now = doc.clone();
    now.apply_locked(patch).ok()?;
    let at = doc.still_selected(&now, from..to)?;
    Some([at.start, at.end])
}

fn selecting(
    made: Result<(Patch, Range<usize>), EditError>,
    marked: &mut Option<[usize; 2]>,
) -> Result<Patch, EditError> {
    made.map(|(patch, text)| {
        *marked = Some([text.start, text.end]);
        patch
    })
}

/// Undoes changes that [`apply_all`] made, or does undone ones again. Answers
/// what takes that back.
fn put_back(doc: &mut Document, changes: &[Change]) -> Result<Step, EditError> {
    let mut back: Vec<Change> = Vec::new();
    for Change {
        patch,
        locked,
        along,
    } in changes
    {
        let patch = match doc.put_back(patch) {
            Ok(patch) => patch,
            Err(e) => {
                let _ = put_back(doc, &back);
                return Err(e);
            }
        };
        let (locked, along) = (*locked, *along);
        back.insert(
            0,
            Change {
                patch,
                locked,
                along,
            },
        );
    }
    Ok(Step {
        changes: back,
        assistant: false,
        moved: None,
    })
}

/// Where heading `block` ends, and where it does once `patch` is made.
fn heading_after(doc: &Document, patch: &Patch, block: usize) -> Option<(usize, usize)> {
    fn heading(b: &&quoin_source::Block) -> bool {
        matches!(b.kind, BlockKind::Heading(_))
    }
    let ends = |doc: &Document, nth| {
        let at = doc.blocks().iter().filter(heading).nth(nth)?.range.clone();
        let words = doc.plain_text(at.clone());
        let last = words.split_whitespace().last()?;
        Some(at.start + doc.source()[at].rfind(last)? + last.len())
    };
    let nth = doc.blocks()[..block].iter().filter(heading).count();
    let mut after = doc.clone();
    after.apply_locked(patch).ok()?;
    Some((ends(doc, nth)?, ends(&after, nth)?))
}

/// Applies `changes` in order and answers the step that takes them back.
/// On error nothing changes.
fn apply_all(doc: &mut Document, changes: &[Change]) -> Result<Step, EditError> {
    let mut back: Vec<Change> = Vec::new();
    for Change {
        patch,
        locked,
        along,
    } in changes
    {
        let applied = if *locked {
            doc.apply_locked(patch)
        } else {
            doc.apply(patch)
        };
        match applied {
            Ok(patch) => back.insert(
                0,
                Change {
                    patch,
                    locked: *locked,
                    along: *along,
                },
            ),
            Err(e) => {
                let _ = put_back(doc, &back);
                return Err(e);
            }
        }
    }
    Ok(Step {
        changes: back,
        assistant: false,
        moved: None,
    })
}

/// The one patch that does what `a` and then `b` do, when `b` is where `a`
/// was or right beside it.
fn in_one(a: &Patch, b: &Patch) -> Option<Patch> {
    let new = a.range.start..a.range.start + a.text.len();
    if b.range.start > new.end || b.range.end < new.start {
        return None;
    }
    let before = a.text.get(..b.range.start.saturating_sub(new.start))?;
    let after = a
        .text
        .get(b.range.end.clamp(new.start, new.end) - new.start..)?;
    Some(Patch {
        range: a.range.start.min(b.range.start)..a.range.end + b.range.end.saturating_sub(new.end),
        text: [before, &b.text, after].concat(),
    })
}

/// Where the cursor goes after undo or redo: the end of the person's own
/// change, not of an import that went with it.
fn caret_after(changes: &[Change]) -> Option<usize> {
    let own = changes.iter().position(|c| !c.along).unwrap_or(0);
    let patch = &changes.get(own)?.patch;
    let end = patch.range.start + patch.text.len();
    Some(moved_by(end, &changes[own + 1..]))
}

/// Where offset `at` is once `changes` are made before it.
fn moved_by(at: usize, changes: &[Change]) -> usize {
    changes.iter().fold(at, |at, Change { patch, .. }| {
        if patch.range.end <= at {
            at + patch.text.len() - patch.range.len()
        } else if patch.range.start <= at {
            patch.range.start + patch.text.len()
        } else {
            at
        }
    })
}

/// The coloured stretches of a piece of Typst, for the locked-block drawer.
#[tauri::command]
pub fn highlight_typst(text: String) -> Vec<quoin_source::Token> {
    quoin_source::highlight(&text)
}

fn range(from: usize, to: usize) -> Range<usize> {
    from.min(to)..from.max(to)
}

/// Refuses a picture's path that is not inside the document's folder, as
/// `add_file` answers it.
fn in_folder(path: &str) -> Result<(), String> {
    let inside = !path.is_empty()
        && !path.starts_with(['/', '\\'])
        && !path.contains(':')
        && !path.split(['/', '\\']).any(|part| part == "..");
    if inside {
        return Ok(());
    }
    Err("The picture must be in the document's folder.".into())
}

/// Where `at` is after a patch that puts one letter for each it takes,
/// though their bytes may be more or fewer.
fn same_letter(source: &str, patch: &Patch, at: usize) -> usize {
    let Range { start, end } = patch.range;
    if at <= start {
        return at;
    }
    let letters = source
        .get(start..at.min(end))
        .map_or(0, |s| s.chars().count());
    let new = patch.text.char_indices().nth(letters);
    start + new.map_or(patch.text.len(), |(n, _)| n) + at.saturating_sub(end)
}

/// Why an edit was refused, as the interface shows it.
pub(crate) fn describe(e: EditError) -> String {
    match e {
        EditError::Locked | EditError::ChangesLocked => {
            "That part is Typst the visual editor leaves alone. Click it to edit its Typst.".into()
        }
        EditError::CrossesBlocks => {
            "That goes across more than one paragraph, heading or list item. Change one at a time."
                .into()
        }
        EditError::BreaksSyntax => {
            "That would not fit with what is around it, so nothing changed.".into()
        }
        EditError::MultiLine => {
            "Only a paragraph, heading or list item on one line can become another kind.".into()
        }
        EditError::Merged => {
            "Merged cells are in the way of that. Split them first, then merge them again.".into()
        }
        EditError::AcrossHeader => {
            "A cell of the header row cannot be merged with those under it. Take the header row off first, then merge them.".into()
        }
        EditError::PastFooter => {
            "Those rows do not fit in the last one, which is a footer. Paste them in a row above it.".into()
        }
        EditError::NoNeighbour => "There is nothing next to it to do that with.".into(),
        EditError::BadLevel => "Headings go from level 1 to 6.".into(),
        EditError::LineBreak => "Line breaks start a new paragraph instead.".into(),
        EditError::PartlyFormatted => {
            "That word is partly formatted. Correct it by hand, letter by letter.".into()
        }
        EditError::WrongKind => "That cannot be done to this part of the document.".into(),
        EditError::CountingElsewhere => {
            "Another file, such as the template, sets how the lists here count, in Typst of its own. Change it there.".into()
        }
        EditError::OutOfBounds => "That place is outside the file.".into(),
        EditError::BadName => {
            "A name may use letters, digits and - _ : . but not start with a digit.".into()
        }
        EditError::NameTaken => "That name is taken, or this already has one.".into(),
        EditError::NothingToMove => "There is nothing there to put in a slot.".into(),
        EditError::SeveralSlots => {
            "That is in more than one slot. Move the writing of one slot at a time.".into()
        }
        EditError::WordsByHand => {
            "What follows this citation is more than plain words, so change it in its Typst.".into()
        }
        EditError::LetteredAlready => "The appendices have a start already. Every Heading 1 after it is the next one.".into(),
        EditError::NotHere => "It cannot go here. Put the cursor in words that are in no box, list or table.".into(),
        EditError::PageBreakInSlot => {
            "This part of the template may be a box on the page, where a new page cannot start. Put the page break in the main part.".into()
        }
        EditError::Referred => {
            "This has a name that cross-references use, and a title cannot have one. It stays as it is.".into()
        }
        EditError::TooLong => format!(
            "A table across all the columns has to fit on one page, and this one has more than {} rows. It stays in its column, where it can go on over the pages.",
            quoin_source::ROWS_ACROSS
        ),
        EditError::UnknownSlot => "The template has no slot of that name.".into(),
        EditError::UnknownStyle => {
            "The document's settings do not offer that style. Check quoin.toml.".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(doc: &mut EditorDoc, e: Edit) -> View {
        doc.edit(&e).unwrap()
    }

    #[test]
    fn typing_splitting_and_marks_write_typst() {
        let mut doc = EditorDoc::open("= Title\n\nHello world\n", None);
        let at = doc.source().find("world").unwrap();
        let v = edit(
            &mut doc,
            Edit::InsertText {
                at,
                text: "wide *".into(),
            },
        );
        // The star is escaped: typing never makes markup by accident.
        assert_eq!(v.source, "= Title\n\nHello wide \\*world\n");
        assert_eq!(v.caret, Some(at + "wide \\*".len()));

        let from = v.source.find("world").unwrap();
        let v = edit(&mut doc, Edit::MakeStrong { from, to: from + 5 });
        assert_eq!(v.source, "= Title\n\nHello wide \\**world*\n");

        let at = v.source.find("wide").unwrap();
        let v = edit(&mut doc, Edit::SplitBlock { at });
        assert!(v.source.contains("Hello\n\nwide"), "{:?}", v.source);
    }

    #[test]
    fn typing_after_lines_to_write_on_goes_under_them() {
        // #484.
        let blank = format!("#{}", quoin_source::BLANK);
        let source = "+ Why?\n+ How?\n\nDraw it:\n";
        let mut doc = EditorDoc::open(source, None);
        let at = source.find("\n+ How").unwrap();
        let v = edit(&mut doc, Edit::InsertBlanks { at, lines: 2 });
        let type_all = |doc: &mut EditorDoc, mut at: usize, words: &str| {
            for c in words.chars() {
                let text = c.to_string();
                at = edit(doc, Edit::InsertText { at, text }).caret.unwrap();
            }
            doc.source().replace(&blank, "_")
        };
        let now = type_all(&mut doc, v.caret.unwrap(), "When?");
        assert_eq!(now, "+ Why? \\ _ \\ _\n+ When?\n+ How?\n\nDraw it:\n");
        let at = doc.source().trim_end().len();
        let v = edit(&mut doc, Edit::InsertEmptyBox { at, high: 4.0 });
        let now = type_all(&mut doc, v.caret.unwrap(), "Then this.");
        assert!(
            now.ends_with(
                "Draw it: \\ #box(width: 1fr, height: 4cm, stroke: 0.5pt)\n\nThen this.\n"
            ),
            "{now}"
        );
        // And after the list of sources.
        let source = "As @a says.\n\n#bibliography(\"/a.bib\")\n";
        let mut doc = EditorDoc::open(source, None);
        let now = type_all(&mut doc, source.len() - 1, "Thanks.");
        assert_eq!(now, format!("{source}\nThanks.\n"));
        // A line for one word is a gap in the sentence.
        let mut doc = EditorDoc::open("The \n", None);
        let v = edit(&mut doc, Edit::InsertBlanks { at: 4, lines: 1 });
        let now = type_all(&mut doc, v.caret.unwrap(), " is high.");
        assert_eq!(now, "The _ is high.\n");
    }

    #[test]
    fn the_settings_keep_the_title_on_the_page() {
        let source = "#set document(title: \"Tides\")\n\n#title[Tides]\n\nWords.\n";
        let mut doc = EditorDoc::open(source, []);
        let type_at = |doc: &mut EditorDoc, at: usize, text: &str| {
            let text = text.to_string();
            edit(doc, Edit::InsertText { at, text })
        };
        let mut at = source.find("]").unwrap();
        for letter in [" ", "“", "a", "\""] {
            at = type_at(&mut doc, at, letter).caret.unwrap();
        }
        let now = doc.doc.source().to_string();
        assert!(
            now.contains("#set document(title: \"Tides “a\\\"\")"),
            "{now}"
        );
        assert!(now[..at].ends_with("#title[Tides “a\""), "{now}");
        // Words elsewhere leave it, and the whole word goes in one undo.
        assert_eq!(edit(&mut doc, Edit::Undo).source, source);
        let v = edit(&mut doc, Edit::Redo);
        assert_eq!(v.source, now);

        // So do the dashes and dots that come of signs, each a step to undo.
        for (typed, shown) in [
            (" -- 20", "Tides – 20"),
            ("--a", "Tides—a"),
            ("... b", "Tides… b"),
        ] {
            let mut doc = EditorDoc::open(source, []);
            let mut at = source.find("]").unwrap();
            for letter in typed.chars() {
                at = type_at(&mut doc, at, &letter.to_string()).caret.unwrap();
            }
            let now = doc.doc.source().to_string();
            let title = doc.doc.title_in_both();
            assert_eq!(title.as_deref(), Some(shown), "{now}");
            assert_eq!(now.find(']'), Some(at), "{now}");
            while doc.doc.source() != source {
                edit(&mut doc, Edit::Undo);
                assert!(doc.doc.title_in_both().is_some(), "{}", doc.doc.source());
            }
        }
        // In the middle, what is on both sides stays.
        let mut doc = EditorDoc::open(source, []);
        let mut at = source.find("des]").unwrap();
        for letter in "--x".chars() {
            at = type_at(&mut doc, at, &letter.to_string()).caret.unwrap();
        }
        assert_eq!(doc.doc.title_in_both().as_deref(), Some("Ti—xdes"));

        // Taken out and written again, they still match.
        let mut doc = EditorDoc::open(source, []);
        let from = source.find("[Tides]").unwrap() + 1;
        let to = from + "Tides".len();
        let v = edit(
            &mut doc,
            Edit::DeleteRange {
                from,
                to,
                pressed: false,
                then: false,
            },
        );
        assert!(
            v.source
                .starts_with("#set document(title: \"\")\n\n#title[]"),
            "{}",
            v.source
        );
        let v = type_at(&mut doc, v.caret.unwrap(), "Moon");
        assert!(
            v.source
                .starts_with("#set document(title: \"Moon\")\n\n#title[Moon]"),
            "{}",
            v.source
        );

        // One that says something else is someone's own choice.
        let own = source.replace("\"Tides\"", "\"Tide tables 2026\"");
        let mut doc = EditorDoc::open(&own, []);
        let v = type_at(&mut doc, own.find("]").unwrap(), "x");
        assert!(
            v.source.contains("title: \"Tide tables 2026\""),
            "{}",
            v.source
        );
    }

    #[test]
    fn an_edit_beside_bold_words_writes_them_as_a_call() {
        let at = "One ".len();
        for (source, asked, made, caret) in [
            (
                "One *two* x\n",
                Edit::InsertText {
                    at,
                    text: "a".into(),
                },
                "One a#strong[two] x\n",
                "One a",
            ),
            (
                "One *two* x\n",
                Edit::DeleteRange {
                    from: at - 1,
                    to: at,
                    pressed: false,
                    then: false,
                },
                "One#strong[two] x\n",
                "One",
            ),
            (
                "See [1] x\n",
                Edit::DeleteRange {
                    from: at,
                    to: at + 1,
                    pressed: true,
                    then: false,
                },
                "See 1\\] x\n",
                "See ",
            ),
        ] {
            let mut doc = EditorDoc::open(source, []);
            let v = edit(&mut doc, asked);
            assert_eq!(v.source, made);
            assert_eq!(v.caret, Some(caret.len()));
            // One step to take back, and to do again.
            assert_eq!(edit(&mut doc, Edit::Undo).source, source);
            assert_eq!(edit(&mut doc, Edit::Redo).source, made);
        }
    }

    #[test]
    fn undo_goes_back_to_the_heading_whose_number_went() {
        let source = "#set heading(numbering: \"1.\")\n\n= One\n\nWords.\n\n= Many *thanks*\n";
        let mut doc = EditorDoc::open(source, []);
        let block = doc.view(None).sections[1].block;
        let now = edit(&mut doc, Edit::SetNumbered { block, on: false }).source;
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!(v.source, source);
        assert_eq!(v.caret, source.find("*\n"));
        let v = edit(&mut doc, Edit::Redo);
        assert_eq!(v.source, now);
        assert_eq!(v.caret, now.find("* <"));
    }

    #[test]
    fn a_heading_written_with_signs_has_the_cursor_at_its_end() {
        let one = "#heading(numbering: none)[Questions]\n\nWords.\n\n";
        let source = format!("#set heading(numbering: \"1.\")\n\n{one}{one}");
        let mut doc = EditorDoc::open(&source, []);
        let at = source.rfind("#heading").unwrap();
        let v = edit(&mut doc, Edit::SignHeading { at });
        assert_eq!(v.caret, v.source.find(" <unnumbered>\n"));
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!((v.source, v.caret), (source, Some(at)));
        let v = edit(&mut doc, Edit::Redo);
        assert_eq!(v.caret, v.source.find(" <unnumbered>\n"));
    }

    #[test]
    fn deleting_up_to_a_quotation_leaves_the_cursor_in_it() {
        let source = "One\n\n#quote(block: true)[Said by.]\n";
        let mut doc = EditorDoc::open(source, []);
        let v = edit(
            &mut doc,
            Edit::DeleteRange {
                from: 0,
                to: source.find("by").unwrap(),
                pressed: false,
                then: true,
            },
        );
        assert_eq!(v.source, "#quote(block: true)[by.]\n");
        assert_eq!(v.caret, v.source.find("by"));
    }

    #[test]
    fn what_is_typed_after_a_change_of_kind_goes_where_the_cursor_was() {
        // #499.
        let mut doc = EditorDoc::open("#title[Lemon cake]\n", []);
        let at = "#title[Lemon cake".len();
        let v = edit(
            &mut doc,
            Edit::SetBlockKind {
                block: 0,
                kind: Kind::Heading { level: 1 },
                at: Some(at),
            },
        );
        assert_eq!(v.source, "= Lemon cake\n");
        assert_eq!(v.caret, Some("= Lemon cake".len()));
        assert_eq!(edit(&mut doc, Edit::Undo).caret, Some(at));
    }

    #[test]
    fn words_on_a_dark_cell_are_white() {
        let text = "#table(\n  columns: 2,\n  [One], [Two],\n)\n";
        let fill = |doc: &EditorDoc, colour| {
            let from = doc.source().find("table(").unwrap();
            Edit::FillCells {
                from,
                to: doc.source().trim_end().len(),
                block: CellBlock {
                    rows: [0, 0],
                    columns: [0, 0],
                },
                colour: Some(colour),
            }
        };
        let mut doc = EditorDoc::open(text, []);
        let pale = fill(&doc, [0xdb, 0xe9, 0xfb]);
        let v = edit(&mut doc, pale);
        assert!(!v.source.contains("#show"), "{}", v.source);
        for _ in 0..2 {
            let dark = fill(&doc, [0x1f, 0x38, 0x64]);
            let v = edit(&mut doc, dark);
            let rule = quoin_source::LIGHT_WORDS;
            assert_eq!(v.source.matches(rule).count(), 1, "{}", v.source);
            assert!(v.settings.light);
            assert!(v.source.contains("table.cell(fill: rgb(\"#1f3864\"))[One]"));
        }
        edit(&mut doc, Edit::Undo);
        edit(&mut doc, Edit::Undo);
        assert!(!doc.source().contains("#show"), "{}", doc.source());
    }

    /// Issue #564.
    #[test]
    fn a_table_with_a_dark_first_row_has_white_words_there() {
        let text = "#table(\n  columns: 2,\n  table.header[One][Two],\n  [Three], [Four],\n)\n";
        let look = |doc: &EditorDoc, shades, colour| {
            let from = doc.source().rfind("table(\n").unwrap();
            Edit::SetTableLook {
                from,
                to: doc.source().trim_end().len(),
                lines: None,
                shades: Some(shades),
                colour,
                room: None,
            }
        };
        let mut doc = EditorDoc::open(text, []);
        let gold = look(&doc, Shades::Both, Some([0xf2, 0xc1, 0x4e]));
        let v = edit(&mut doc, gold);
        assert!(!v.source.contains("#show"), "{}", v.source);
        let dark = look(&doc, Shades::Top, Some([0x1f, 0x3a, 0x5f]));
        let v = edit(&mut doc, dark);
        assert!(v.settings.light, "{}", v.source);
        assert!(
            v.source
                .contains("fill: (_, y) => if y == 0 { rgb(\"#1f3a5f\") },"),
            "{}",
            v.source
        );
        let grey = look(&doc, Shades::Document, None);
        let v = edit(&mut doc, grey);
        assert!(v.source.ends_with(text), "{}", v.source);
    }

    #[test]
    fn words_in_another_language_leave_the_document_in_its_own() {
        let say = |from, to, language: &str| Edit::SayLanguage {
            from,
            to,
            language: Some(language.into()),
        };
        // Typst would take the first one said for the whole document's.
        let mut doc = EditorDoc::open("One tref two.\n", []);
        let v = edit(&mut doc, say(4, 8, "cy"));
        let made = "#set text(lang: \"en\")\n\nOne #text(lang: \"cy\")[tref] two.\n";
        assert_eq!(v.source, made);
        let at = made.find("two").unwrap();
        let v = edit(&mut doc, say(at, at + 3, "fr"));
        assert_eq!(v.source.matches("#set text").count(), 1);
        for _ in 0..2 {
            edit(&mut doc, Edit::Undo);
        }
        assert_eq!(doc.source(), "One tref two.\n");
        let said = "#set text(lang: \"de\")\nOne tref two.\n";
        let mut doc = EditorDoc::open(said, []);
        let at = said.find("tref").unwrap();
        let v = edit(&mut doc, say(at, at + 4, "cy"));
        assert!(v.source.starts_with("#set text(lang: \"de\")\nOne #text"));
    }

    #[test]
    fn enter_at_the_end_of_a_file_without_a_line_end_starts_a_paragraph() {
        for (source, written) in [
            ("One.", "One.\n\nTwo\n"),
            ("*One*", "*One*\n\nTwo\n"),
            ("One \\ x", "One \\ x\n\nTwo\n"),
            ("One.\n", "One.\n\nTwo\n"),
        ] {
            let mut doc = EditorDoc::open(source, []);
            let at = source.trim_end().len();
            let caret = edit(&mut doc, Edit::SplitBlock { at }).caret.unwrap();
            let v = edit(
                &mut doc,
                Edit::InsertText {
                    at: caret,
                    text: "Two".into(),
                },
            );
            assert_eq!(v.source.trim_end(), written.trim_end(), "{source:?}");
        }
    }

    #[test]
    fn writing_goes_on_after_a_figure_at_the_end() {
        let figure = "#figure(\n  image(\"a.png\"),\n  caption: [A dog],\n) <dog>";
        // With and without a line end after it, and with more text or an
        // empty line already there.
        for (after, blank, written) in [
            ("", "\n\n\n", "\n\nNew\n"),
            ("\n", "\n\n\n", "\n\nNew\n"),
            ("\r\n", "\n\n\r\n", "\n\nNew\r\n"),
            ("\n\nMore.\n", "\n\n\n\nMore.\n", "\n\nNew\n\nMore.\n"),
            ("\n\n\n", "\n\n\n", "\n\nNew\n"),
            ("\n// note\n", "\n\n\n// note\n", "\n\nNew\n\n// note\n"),
        ] {
            let mut doc = EditorDoc::open(&format!("Words.\n\n{figure}{after}"), []);
            let v = edit(&mut doc, Edit::StartAfter { block: 2 });
            assert_eq!(v.source, format!("Words.\n\n{figure}{blank}"), "{after:?}");
            let caret = v.caret.unwrap();
            let v = edit(
                &mut doc,
                Edit::InsertText {
                    at: caret,
                    text: "New".into(),
                },
            );
            assert_eq!(
                v.source,
                format!("Words.\n\n{figure}{written}"),
                "{after:?}"
            );
        }
    }

    #[test]
    fn a_new_document_takes_return_backspace_and_undo() {
        let text = "#set document(title: \"Untitled\")\n#set page(paper: \"a4\")\n#set text(lang: \"en\", region: \"gb\")\n\n= Untitled\n";
        let mut doc = EditorDoc::open(text, None);
        let at = text.find("Untitled\n").unwrap() + "Untitled".len();
        let at = text[at..]
            .find("Untitled")
            .map_or(at, |i| at + i + "Untitled".len());
        let v = edit(&mut doc, Edit::SplitBlock { at });
        // Enter at the end leaves a blank line, and the cursor after it,
        // where the editor shows an empty paragraph.
        assert_eq!(v.source, format!("{text}\n\n"));
        assert_eq!(v.caret, Some(at + 2));
        let v = edit(
            &mut doc,
            Edit::InsertText {
                at: at + 2,
                text: "Hello".into(),
            },
        );
        assert_eq!(
            v.source,
            text.replace("= Untitled\n", "= Untitled\n\nHello\n")
        );
        assert_eq!(v.caret, Some(at + 7));
        edit(&mut doc, Edit::Undo);
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!(v.source, text);
    }

    #[test]
    fn spaces_typed_at_the_end_of_a_paragraph_stay_between_the_words() {
        // Found testing through WSL: Typst gives a line's last spaces to the
        // break after it, so "words. more" came out as "words.more ".
        for text in [
            "One.\n\nNext\n",
            "= Title\n\nNext\n",
            "- Item\n- Two\n",
            "Last.",
        ] {
            let mut doc = EditorDoc::open(text, None);
            let mut at = text.find(['\n']).unwrap_or(text.len());
            for word in [" ", "m", "o", "r", "e", " ", " ", "x"] {
                let v = edit(
                    &mut doc,
                    Edit::InsertText {
                        at,
                        text: word.into(),
                    },
                );
                at = v.caret.unwrap();
                // The cursor is always inside the block the editor shows.
                let shown = v
                    .blocks
                    .iter()
                    .find(|b| b.range.start <= at && at <= b.range.end);
                assert!(
                    shown.is_some_and(|b| !b.inlines.is_empty()),
                    "{text:?} {at}"
                );
            }
            let first = text.find(['\n']).unwrap_or(text.len());
            assert_eq!(&doc.doc.source()[first..first + 8], " more  x", "{text:?}");
        }
    }

    #[test]
    fn backspace_after_a_heading_joins_with_the_cursor_before_the_joined_text() {
        let text = "= Untitled\n\nStart here.\n";
        let mut doc = EditorDoc::open(text, None);
        let v = edit(&mut doc, Edit::JoinWithNext { block: 0 });
        assert_eq!(v.source, "= Untitled Start here.\n");
        assert_eq!(v.caret, Some("= Untitled ".len()));
    }

    #[test]
    fn pasting_paragraphs_after_enter_makes_new_paragraphs() {
        // Found testing the Windows build: a paste into the empty line that
        // Return leaves was refused as the wrong kind of block.
        for (text, at_end) in [
            ("= Untitled\n\nStart writing here.\n", true),
            ("Para.\n\nNext\n", false),
        ] {
            let mut doc = EditorDoc::open(text, None);
            let at = if at_end {
                text.len() - 1
            } else {
                text.find('\n').unwrap()
            };
            let v = edit(&mut doc, Edit::SplitBlock { at });
            let caret = v.caret.unwrap();
            let v = edit(
                &mut doc,
                Edit::PasteText {
                    at: caret,
                    text: "One *a* #b.\r\n\r\nTwo.".into(),
                    plain: false,
                },
            );
            assert!(
                v.source.contains("\n\nOne \\*a\\* \\#b.\n\nTwo."),
                "{:?}",
                v.source
            );
            let caret = v.caret.unwrap();
            assert!(v.source[..caret].ends_with("Two."), "{caret}");
            if !at_end {
                assert!(v.source.ends_with("Two.\n\nNext\n"), "{:?}", v.source);
            }
            edit(&mut doc, Edit::Undo);
            let v = edit(&mut doc, Edit::Undo);
            assert_eq!(v.source, text);
        }
    }

    #[test]
    fn typing_after_enter_keeps_the_next_paragraph_apart() {
        for text in ["= Title\nNext\n", "= Title\n\nNext\n", "Para.\n\nNext\n"] {
            let mut doc = EditorDoc::open(text, None);
            let at = text.find('\n').unwrap();
            let v = edit(&mut doc, Edit::SplitBlock { at });
            let caret = v.caret.unwrap();
            let v = edit(
                &mut doc,
                Edit::InsertText {
                    at: caret,
                    text: "New".into(),
                },
            );
            assert!(v.source.contains("\n\nNew\n\nNext"), "{:?}", v.source);
            let paragraphs = v
                .blocks
                .iter()
                .filter(|b| !matches!(b.kind, quoin_source::BlockKindView::Break))
                .count();
            assert_eq!(paragraphs, 3, "{:?}", v.source);
        }
    }

    #[test]
    fn a_mark_brings_its_import_and_undoes_in_one_step() {
        let start = "Hello world.\n";
        let mut doc = EditorDoc::open(start, None);
        let read = |json: &str| -> Edit { serde_json::from_str(json).unwrap() };
        let v = edit(
            &mut doc,
            read(r#"{"op":"insertEntry","at":11,"entry":{"type":"index","word":"world"}}"#),
        );
        let import = "#import \"/quoin-index.typ\": index-mark\n\n";
        let made = format!("{import}Hello world#index-mark(\"world\").\n");
        assert_eq!(v.source, made);
        assert_eq!(v.caret, Some(made.len() - 2));
        assert_eq!(
            &v.source[v.entries[0].range.clone()],
            "#index-mark(\"world\")"
        );
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!((v.source.as_str(), v.entries.len()), (start, 0));
        let v = edit(&mut doc, Edit::Redo);
        assert_eq!(v.source, made);

        // Pasted ones too, and the list, which adds to the same import.
        let at = v.source.len() - 1;
        let v = edit(
            &mut doc,
            read(&format!(
                r#"{{"op":"pasteRich","at":{at},"text":" WRP","blocks":[{{"type":"paragraph","runs":[{{"text":" WRP"}},{{"entry":{{"type":"glossary","word":"WRP","meaning":"A *poll*"}}}}]}}]}}"#
            )),
        );
        assert!(
            v.source
                .starts_with("#import \"/quoin-index.typ\": index-mark, glossary-mark\n")
                && v.source
                    .ends_with(" WRP#glossary-mark(\"WRP\", [A \\*poll\\*])\n"),
            "{}",
            v.source
        );
        let at = v.source.len();
        let v = edit(
            &mut doc,
            read(&format!(
                r#"{{"op":"insertContents","at":{at},"of":"index","title":"Index"}}"#
            )),
        );
        assert_eq!(v.source.matches("#import").count(), 1);
        assert!(
            v.source.contains("glossary-mark, index-list\n"),
            "{}",
            v.source
        );
        assert!(
            v.source.contains("#index-list(title: [Index]"),
            "{}",
            v.source
        );
    }

    #[test]
    fn live_data_brings_its_import_and_undoes_in_one_step() {
        let start = "Hello world.\n";
        let mut doc = EditorDoc::open(start, None);
        let insert = |at: usize| -> Edit {
            serde_json::from_str(&format!(
                r#"{{"op":"insertData","at":{at},"item":{{"type":"cell","file":"data/a.csv","column":"n","row":1,"percent":true}}}}"#
            ))
            .unwrap()
        };
        let v = edit(&mut doc, insert(6));
        let call = r#"#data-value("/data/a.csv", row: 1, column: "n", percent: true)"#;
        let import = "#import \"/quoin-data.typ\": data-value, data-table, data-chart\n\n";
        assert_eq!(v.source, format!("{import}Hello {call}world.\n"));
        // The cursor is after the number, wherever the import moved it.
        assert_eq!(v.caret, Some(v.source.find("world").unwrap()));
        assert_eq!(v.data.len(), 1);

        let v = edit(&mut doc, Edit::Undo);
        assert_eq!((v.source.as_str(), v.caret), (start, Some(6)));
        let v = edit(&mut doc, Edit::Redo);
        assert_eq!(v.source, format!("{import}Hello {call}world.\n"));
        assert_eq!(v.caret, Some(v.source.find("world").unwrap()));

        // A second one needs no second import.
        let at = v.source.find(".\n").unwrap();
        let v = edit(&mut doc, insert(at));
        assert_eq!(v.source.matches("#import").count(), 1);

        let first = v.data[0].range.clone();
        let change = serde_json::from_str(&format!(
            r#"{{"op":"replaceData","from":{},"to":{},"item":{{"type":"value","file":"b.json","at":["x","y"]}}}}"#,
            first.start, first.end
        ))
        .unwrap();
        let v = edit(&mut doc, change);
        assert!(
            v.source
                .contains(r#"Hello #data-value("/b.json", "x.y")world"#)
        );
        for _ in 0..3 {
            edit(&mut doc, Edit::Undo);
        }
        assert_eq!(doc.source(), start);
    }

    #[test]
    fn slots_fill_from_the_panel_and_undo_in_one_step() {
        let settings = "[tool.quoin]\nfunctions = [\"slot\"]\n[[tool.quoin.slots]]\nname = \"title\"\nkind = \"line\"\n[[tool.quoin.slots]]\nname = \"body\"\nmain = true\n";
        let start = "#slot(\"title\")\n\n#slot(\"body\")\n\nOne\n\n#mystery(1)\n";
        let mut doc = EditorDoc::open(start, [settings]);
        let send = |doc: &mut EditorDoc, json: &str| {
            let e = serde_json::from_str(json).unwrap();
            edit(doc, e)
        };
        let v = send(
            &mut doc,
            r#"{"op":"textToSlot","name":"title","text":"Hi"}"#,
        );
        assert!(v.source.starts_with("#slot(\"title\")\n\nHi\n\n"));
        assert_eq!(v.caret, Some(v.source.find("Hi").unwrap() + 2));
        let v = send(
            &mut doc,
            r#"{"op":"pictureToSlot","name":"body","file":"assets/a.png"}"#,
        );
        assert!(v.source.ends_with("#image(\"/assets/a.png\")\n"));
        // Typst the editor leaves alone moves, and comes back.
        let from = v.source.find("#mystery").unwrap();
        let v = send(
            &mut doc,
            &format!(
                r#"{{"op":"moveToSlot","from":{from},"to":{},"name":"title"}}"#,
                from + 5
            ),
        );
        assert!(v.source.contains("Hi\n\n#mystery(1)\n\n#slot"));
        for _ in 0..3 {
            edit(&mut doc, Edit::Undo);
        }
        assert_eq!(doc.source(), start);
        // A slot with room already takes no step to undo.
        send(&mut doc, r#"{"op":"openSlot","name":"body"}"#);
        assert!(doc.undo.is_empty());
    }

    #[test]
    fn undo_and_redo_walk_back_and_forth() {
        let mut doc = EditorDoc::open("Hello\n", None);
        edit(
            &mut doc,
            Edit::InsertText {
                at: 5,
                text: "!".into(),
            },
        );
        edit(
            &mut doc,
            Edit::InsertText {
                at: 6,
                text: "?".into(),
            },
        );
        // Typed one after the other, so they go as one.
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!((v.source.as_str(), v.caret), ("Hello\n", Some(5)));
        assert_eq!(edit(&mut doc, Edit::Undo).source, "Hello\n");
        let v = edit(&mut doc, Edit::Redo);
        assert_eq!((v.source.as_str(), v.caret), ("Hello!?\n", Some(7)));
        // A new edit clears what could be redone.
        edit(
            &mut doc,
            Edit::InsertText {
                at: 0,
                text: "Oh ".into(),
            },
        );
        assert_eq!(edit(&mut doc, Edit::Redo).source, "Oh Hello!?\n");
    }

    #[test]
    fn a_sign_and_a_space_start_a_list_or_a_heading_and_undo_gives_them_back() {
        // Issue #269.
        let quick = Duration::from_millis(150);
        for (typed, made, signs) in [
            ("- Tea", "One.\n\n- Tea\n", "One.\n\n\\- \n"),
            (
                "1) Tea",
                "One.\n\n#set enum(numbering: \"1)\")\n\n+ Tea\n",
                "One.\n\n1) \n",
            ),
            (
                "(a) Tea",
                "One.\n\n#set enum(numbering: \"(a)\")\n\n+ Tea\n",
                "One.\n\n(a) \n",
            ),
            ("## Tea", "One.\n\n== Tea\n", "One.\n\n\\#\\# \n"),
            ("= Tea", "One.\n\n= Tea\n", "One.\n\n\\= \n"),
            ("A -- b", "One.\n\nA \u{2013} b\n", "One.\n\nA \\-\\- \n"),
            ("A... b", "One.\n\nA\u{2026} b\n", "One.\n\nA.\\.\\. \n"),
        ] {
            let mut doc = EditorDoc::open("One.\n\n\n", None);
            type_out(&mut doc, 6, typed, &mut Instant::now(), quick);
            assert_eq!(doc.source(), made);
            edit(&mut doc, Edit::Undo);
            let v = edit(&mut doc, Edit::Undo);
            assert_eq!(v.source, signs);
            assert_eq!(v.caret, Some(signs.len() - 1), "{typed}");
            // They stay when the typing goes on.
            type_out(&mut doc, signs.len() - 1, "b", &mut Instant::now(), quick);
            assert_eq!(doc.source(), signs.replace(" \n", " b\n"));
        }
    }

    #[test]
    fn brackets_and_a_space_start_a_list_to_tick_off() {
        // Issue #404.
        let quick = Duration::from_millis(150);
        let mut doc = EditorDoc::open("One.\n\n\n", None);
        type_out(&mut doc, 6, "[] Tea", &mut Instant::now(), quick);
        let rule = quoin_source::Document::open("", Config::default());
        let rule = rule.ready_ticks().unwrap().text;
        assert_eq!(doc.source(), format!("{rule}One.\n\n- ☐ Tea\n"));
        let block = doc.view(None).blocks.len() - 2;
        let v = edit(&mut doc, Edit::SetTick { block, done: true });
        assert!(v.source.ends_with("- ☑ Tea\n"), "{}", v.source);
        assert_eq!(v.source.matches("#show list").count(), 1);
        edit(&mut doc, Edit::Undo);
        edit(&mut doc, Edit::Undo);
        // The rule goes with the box.
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!(v.source, "One.\n\n\\[\\] \n");
        assert_eq!(v.caret, Some(11));
        // Plain items in a document that has such a list already do not ask for it.
        let mut doc = EditorDoc::open("- ☐ Tea\n", None);
        let at = doc.source().trim_end().len();
        let v = edit(
            &mut doc,
            Edit::InsertText {
                at,
                text: "s".into(),
            },
        );
        assert_eq!(v.source, "- ☐ Teas\n");
    }

    /// Types `text` a letter at a time from `at`, `gap` apart.
    fn type_out(doc: &mut EditorDoc, at: usize, text: &str, now: &mut Instant, gap: Duration) {
        let mut at = at;
        for c in text.chars() {
            *now += gap;
            let text = c.to_string();
            at = doc
                .edit_at(&Edit::InsertText { at, text }, *now)
                .unwrap()
                .caret
                .unwrap();
        }
    }

    #[test]
    fn undo_takes_back_a_run_of_typing_and_a_pause_ends_it() {
        // Issue #170: a sentence took one press for each letter.
        let quick = Duration::from_millis(150);
        let mut now = Instant::now();
        for text in ["One.\n\nNext\n", "= One\n", "- One\n- Two\n", "One"] {
            let mut doc = EditorDoc::open(text, None);
            let at = text.find('\n').unwrap_or(text.len());
            type_out(&mut doc, at, " and *more*, café.", &mut now, quick);
            let typed = doc.source().to_string();
            now += Duration::from_secs(2);
            type_out(&mut doc, at, "X, y", &mut now, quick);
            assert_eq!(edit(&mut doc, Edit::Undo).source, typed, "{text:?}");
            assert_eq!(doc.undo[0].changes.len(), 1, "one change for the run");
            let v = edit(&mut doc, Edit::Undo);
            assert_eq!((v.source.as_str(), v.caret), (text, Some(at)));
            assert_eq!(edit(&mut doc, Edit::Redo).source, typed, "{text:?}");
        }
        // Someone who finds each key first still gets their word back whole.
        let mut doc = EditorDoc::open("One\n", None);
        type_out(&mut doc, 3, "ly", &mut now, Duration::from_secs(3));
        assert_eq!(edit(&mut doc, Edit::Undo).source, "One\n");
        // So do letters sent together after a word before them (issue #238).
        let mut doc = EditorDoc::open("A \n", None);
        for (at, text, pause) in [(2, "one tw", 0), (8, "o", 2)] {
            now += Duration::from_secs(pause);
            let text = text.into();
            doc.edit_at(&Edit::InsertText { at, text }, now).unwrap();
        }
        assert_eq!(edit(&mut doc, Edit::Undo).source, "A \n");
    }

    #[test]
    fn a_run_ends_with_another_edit_another_place_or_an_undo() {
        let quick = Duration::from_millis(150);
        let mut now = Instant::now();
        let mut doc = EditorDoc::open("One two\n", None);
        type_out(&mut doc, 7, "ab", &mut now, quick);
        type_out(&mut doc, 3, "cd", &mut now, quick);
        assert_eq!(edit(&mut doc, Edit::Undo).source, "One twoab\n");
        // Typed where the undone words were: the ones before stay a step.
        type_out(&mut doc, 9, "e", &mut now, quick);
        assert_eq!(edit(&mut doc, Edit::Undo).source, "One twoab\n");
        assert_eq!(edit(&mut doc, Edit::Undo).source, "One two\n");

        // Backspace three times, two of them sent together (issue #238), then
        // a letter in their place.
        for (from, to) in [(6, 7), (4, 6)] {
            now += quick;
            let e = Edit::DeleteRange {
                from,
                to,
                then: false,
                pressed: to - from > 1,
            };
            doc.edit_at(&e, now).unwrap();
        }
        type_out(&mut doc, 4, "x", &mut now, quick);
        assert_eq!(doc.source(), "One x\n");
        edit(&mut doc, Edit::Undo);
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!((v.source.as_str(), v.caret), ("One two\n", Some(7)));
    }

    #[test]
    fn words_typed_over_a_heading_and_part_of_the_next_go_into_the_next() {
        let source = "= Tides\n\nHigh.\n\n== Neap tides\n";
        let gone = |to: &str| Edit::DeleteRange {
            from: 2,
            to: source.find(to).unwrap(),
            then: true,
            pressed: false,
        };
        let mut doc = EditorDoc::open(source, None);
        let v = edit(&mut doc, gone("tides"));
        assert_eq!((v.source.as_str(), v.caret), ("== tides\n", Some(3)));
        let mut doc = EditorDoc::open(source, None);
        let v = edit(&mut doc, gone("High"));
        assert_eq!(v.source, "High.\n\n== Neap tides\n");
        assert_eq!(v.caret, Some(0));
    }

    #[test]
    fn a_list_item_that_cannot_move_says_why_in_the_persons_terms() {
        // Issue #174.
        let mut doc = EditorDoc::open("- One\n- Two\n", None);
        let why = doc.edit(&Edit::IndentItem { block: 0 }).err().unwrap();
        assert!(why.contains("no item above"), "{why}");
        let why = doc.edit(&Edit::OutdentItem { block: 0 }).err().unwrap();
        assert!(why.contains("any further"), "{why}");
    }

    #[test]
    fn locked_source_is_refused_and_left_alone() {
        let src = "Before #unknown-thing(1) after\n";
        let mut doc = EditorDoc::open(src, None);
        let inside = src.find("thing").unwrap();
        let err = doc
            .edit(&Edit::InsertText {
                at: inside,
                text: "x".into(),
            })
            .unwrap_err();
        assert!(err.contains("leaves alone"), "{err}");
        assert_eq!(doc.source(), src);
    }

    #[test]
    fn edits_arrive_as_json_from_the_interface() {
        let e: Edit = serde_json::from_str(
            r#"{"op":"setBlockKind","block":0,"kind":{"type":"heading","level":2}}"#,
        )
        .unwrap();
        let mut doc = EditorDoc::open("Title\n", None);
        assert_eq!(doc.edit(&e).unwrap().source, "== Title\n");
        let e: Edit = serde_json::from_str(r#"{"op":"deleteRange","from":3,"to":6}"#).unwrap();
        assert_eq!(doc.edit(&e).unwrap().source, "== le\n");
    }

    #[test]
    fn settings_declare_what_the_editor_may_own() {
        let src = "Text #note[aside] more\n";
        let plain = EditorDoc::open(src, None);
        let declared = EditorDoc::open(src, Some("[editor]\nfunctions = [\"note\"]\n"));
        let chips = |d: &EditorDoc| {
            serde_json::to_string(&d.view(None).blocks)
                .unwrap()
                .matches("\"chip\"")
                .count()
        };
        assert!(chips(&declared) < chips(&plain));
    }

    #[test]
    fn a_table_runs_across_the_columns_in_one_step() {
        let src = "#set page(columns: 2)\n\n#table(columns: 2, [a], [b])\n";
        let mut doc = EditorDoc::open(src, None);
        assert!(doc.view(None).columns);
        let table = src.find("table(").unwrap();
        let e: Edit = serde_json::from_value(serde_json::json!({
            "op": "setAcross", "from": table, "to": src.trim_end().len(), "across": true
        }))
        .unwrap();
        let v = doc.edit(&e).unwrap();
        assert!(
            v.source.contains(
                "#figure(table(columns: 2, [a], [b]), numbering: none, placement: auto, scope: \"parent\")"
            ),
            "{}",
            v.source
        );
        assert_eq!(doc.edit(&Edit::Undo).unwrap().source, src);
        assert!(!EditorDoc::open("Words.\n", None).view(None).columns);
    }

    #[test]
    fn a_caption_is_put_on_and_written_and_taken_off() {
        let src = "#table(columns: 2, [a], [b])\n";
        let mut doc = EditorDoc::open(src, None);
        let edit = |op: &str| -> Edit {
            serde_json::from_value(serde_json::json!({"op": op, "from": 1, "to": 28})).unwrap()
        };
        let v = doc.edit(&edit("addCaption")).unwrap();
        let at = v.caret.unwrap();
        assert!(v.source[..at].ends_with("caption: ["), "{}", v.source);
        let text = "Two".to_string();
        let v = doc.edit(&Edit::InsertText { at, text }).unwrap();
        assert!(v.source.contains("caption: [Two]"), "{}", v.source);
        let from = v.source.find("table(").unwrap();
        let to = from + "table(columns: 2, [a], [b])".len();
        let v = doc.edit(&Edit::TakeCaption { from, to }).unwrap();
        assert!(v.source.contains("numbering: none"), "{}", v.source);
        for _ in 0..3 {
            doc.edit(&Edit::Undo).unwrap();
        }
        assert_eq!(doc.source(), src);
    }

    /// The pages of a PDF (#531).
    #[test]
    fn papers_go_in_change_and_come_out_again() {
        let source = "Before.\n\n#block(breakable: false)[\nKept.\n]\n";
        let mut doc = EditorDoc::open(source, None);
        let papers = |own: bool, more: serde_json::Value| {
            let mut edit = serde_json::json!({
                "path": "assets/a.pdf", "pages": [1, 2], "wide": [], "said": "A, page ", "own": own
            });
            let more = more.as_object().unwrap().clone();
            edit.as_object_mut().unwrap().extend(more);
            serde_json::from_value::<Edit>(edit).unwrap()
        };
        let kept = source.find("Kept").unwrap();
        let there = serde_json::json!({ "op": "insertPapers", "at": kept + 5 });
        assert!(doc.edit(&papers(true, there)).is_err());
        assert_eq!(doc.source(), source);
        let there = serde_json::json!({ "op": "insertPapers", "at": 7 });
        let view = doc.edit(&papers(true, there)).unwrap();
        let block = (view.blocks.iter())
            .position(|b| view.source[b.range.clone()].starts_with("#for n in (1, 2) {\n  page("))
            .unwrap();
        let there = serde_json::json!({ "op": "setPapers", "block": block });
        let view = doc.edit(&papers(false, there)).unwrap();
        assert!(view.source.contains("#for n in (1, 2) {\n  image("));
        // With a name, in the table of contents, and pointed at (#533).
        let there = serde_json::json!({ "op": "setPapers", "block": block, "name": "a" });
        let view = doc.edit(&papers(true, there)).unwrap();
        assert_eq!(
            (view.targets[0].kind, &view.targets[0].text[..]),
            ("heading", "A")
        );
        let see = serde_json::json!({ "op": "insertReference", "at": 6, "label": "a", "page": true, "ready": "page" });
        let view = doc.edit(&serde_json::from_value(see).unwrap()).unwrap();
        assert!(
            view.source.contains("Before #ref(<a>, form: \"page\")."),
            "{}",
            view.source
        );
        assert!(view.running.numbers.is_some());
        doc.edit(&Edit::Undo).unwrap();
        doc.edit(&Edit::RemovePiece { block }).unwrap();
        assert!(!doc.source().contains("#for"), "{}", doc.source());
        for _ in 0..4 {
            doc.edit(&Edit::Undo).unwrap();
        }
        assert_eq!(doc.source(), source);
    }

    #[test]
    fn pictures_and_tables_change_through_the_mapper() {
        let src = "#figure(image(\"a.png\"), caption: [Dot])\n\n#table(columns: 2, [a], [b])\n";
        let mut doc = EditorDoc::open(src, None);
        let from = src.find("image").unwrap();
        let to = src.find(", caption").unwrap();
        let e: Edit = serde_json::from_value(serde_json::json!({
            "op": "setText", "from": from, "to": to, "name": "alt", "text": "A \"round\" dot"
        }))
        .unwrap();
        let v = doc.edit(&e).unwrap();
        assert!(
            v.source
                .contains(r#"image("a.png", alt: "A \"round\" dot")"#),
            "{}",
            v.source
        );

        let table = v.source.find("#table").unwrap();
        let end = v.source.trim_end().len();
        let e: Edit = serde_json::from_value(serde_json::json!({
            "op": "changeTable", "from": table, "to": end, "row": 0, "column": 0, "change": "rowBelow"
        }))
        .unwrap();
        let v = doc.edit(&e).unwrap();
        assert!(v.source.ends_with("[a], [b], [], [])\n"), "{}", v.source);
        let e: Edit = serde_json::from_value(serde_json::json!({
            "op": "setArg", "from": table, "to": v.source.trim_end().len(), "name": "columns", "value": "(1fr, 2fr)"
        }))
        .unwrap();
        let v = doc.edit(&e).unwrap();
        assert!(
            v.source.contains("#table(columns: (1fr, 2fr), [a]"),
            "{}",
            v.source
        );
        // Each change is one step back.
        for _ in 0..3 {
            doc.edit(&Edit::Undo).unwrap();
        }
        assert_eq!(doc.source(), src);
    }

    #[test]
    fn header_rows_and_merged_cells_arrive_as_json() {
        let src = "#table(columns: 2, [a], [b], [c], [d])\n";
        let mut doc = EditorDoc::open(src, None);
        let to = src.trim_end().len();
        let run = |doc: &mut EditorDoc, v: serde_json::Value| {
            doc.edit(&serde_json::from_value(v).unwrap())
                .unwrap()
                .source
        };
        let s = run(
            &mut doc,
            serde_json::json!({"op": "changeTable", "from": 0, "to": to, "row": 0, "column": 0, "change": "header"}),
        );
        assert!(s.contains("table.header([a], [b]), [c], [d]"), "{s}");
        let to = s.trim_end().len();
        let s = run(
            &mut doc,
            serde_json::json!({"op": "changeTable", "from": 0, "to": to, "row": 1, "column": 0, "change": "mergeRight"}),
        );
        assert!(s.contains("table.cell(colspan: 2)[c d])"), "{s}");
        let to = s.trim_end().len();
        let s = run(
            &mut doc,
            serde_json::json!({"op": "changeTable", "from": 0, "to": to, "row": 1, "column": 0, "change": "split"}),
        );
        assert!(s.contains("[c d], [])"), "{s}");
    }

    /// The interface's tests draw from what the mapper answers for short
    /// documents (app/src/editor/visual/*-view.json), each opened with the
    /// `settings` it stores, if any. This fails when an answer changes; run it with QUOIN_WRITE_SAMPLE=1 to write them again.
    #[test]
    fn the_interface_sample_views_are_current() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src/editor/visual");
        let mut seen = 0;
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with("-view.json") {
                continue;
            }
            seen += 1;
            let stored: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let source = stored["source"].as_str().unwrap();
            // A sample may carry the quoin.toml it was opened with.
            let settings = stored["settings"].as_str();
            let mut now =
                serde_json::to_value(EditorDoc::open(source, settings).view(None)).unwrap();
            if let Some(s) = settings {
                now["settings"] = s.into();
            }
            if std::env::var_os("QUOIN_WRITE_SAMPLE").is_some() {
                // In order, so that writing them again changes only what changed.
                now.sort_all_objects();
                let text = serde_json::to_string_pretty(&now).unwrap() + "\n";
                std::fs::write(&path, text).unwrap();
            } else {
                assert!(
                    stored == now,
                    "{name} is out of date: run QUOIN_WRITE_SAMPLE=1 cargo test -p quoin sample_views"
                );
            }
        }
        assert!(seen >= 2, "found only {seen} sample views");
    }

    #[test]
    fn a_mark_keeps_its_words_selected_and_a_quotation_its_cursor() {
        let mut doc = EditorDoc::open("One two three.\n", None);
        let mark = MarkKind::Underline;
        let v = edit(
            &mut doc,
            Edit::MakeMarked {
                from: 4,
                to: 7,
                mark,
            },
        );
        assert_eq!(v.source, "One #underline[two] three.\n");
        assert_eq!(v.selection, Some([15, 18]));
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!(v.source, "One two three.\n");
        let colour = r#"{"op": "colour", "from": 4, "to": 7, "colour": [176, 0, 32]}"#;
        let v = edit(&mut doc, serde_json::from_str(colour).unwrap());
        assert_eq!(v.source, "One #text(fill: rgb(\"#b00020\"))[two] three.\n");
        assert_eq!(v.selection, Some([32, 35]));
        edit(&mut doc, Edit::Undo);
        // So do paragraphs in the middle, which are written round.
        let mut two = EditorDoc::open("One.\n\nTwo.\n\nThree.\n", None);
        let centre = r#"{"op": "setSide", "first": 0, "last": 2, "side": "center", "at": 10, "selected": [0, 10]}"#;
        let v = edit(&mut two, serde_json::from_str(centre).unwrap());
        assert_eq!(v.source, "#align(center)[One.\n\nTwo.]\n\nThree.\n");
        assert_eq!((v.caret, v.selection), (None, Some([15, 25])));
        // A block of cells is marked in one go, and coming back is one Undo.
        let mut table = EditorDoc::open("#table(columns: 2, [a], [b], [c], [d])\n", None);
        let cells = r#"{"op": "markCells", "from": 1, "to": 37, "block": {"rows": [0, 1], "columns": [1, 1]}, "look": LOOK}"#;
        for (look, made) in [
            (
                r#"{"type": "mark", "mark": "strong"}"#,
                "[a], [*b*], [c], [*d*]",
            ),
            (r#"{"type": "plain"}"#, "[a], [b], [c], [d]"),
        ] {
            let look = cells.replace("LOOK", look);
            let v = edit(&mut table, serde_json::from_str(&look).unwrap());
            assert!(v.source.contains(made), "{}", v.source);
            assert_eq!((v.caret, v.selection), (None, None));
        }
        edit(&mut table, Edit::Undo);
        let merge = r#"{"op": "changeCells", "from": 1, "to": 37, "block": {"rows": [0, 1], "columns": [1, 1]}, "change": "merge"}"#;
        let v = edit(&mut table, serde_json::from_str(merge).unwrap());
        assert!(
            v.source.contains("table.cell(rowspan: 2)[*b* *d*]"),
            "{}",
            v.source
        );
        assert!(v.caret.is_some());
        // The word the cursor is in is made plain round it.
        for (source, now) in [
            ("One t#strong[w#underline[o]] three.\n", "One two three.\n"),
            ("One *two* three.\n", "One two three.\n"),
            (
                "One *a two b* three.\n",
                "One #strong[a ]two#strong[ b] three.\n",
            ),
        ] {
            let mut doc = EditorDoc::open(source, None);
            let from = source.find("t#").or(source.find("two")).unwrap();
            let at = source.find("w#").or(source.find("wo")).unwrap() + 1;
            let to = source
                .find("o]")
                .or(source.find("o*"))
                .or(source.find("o "))
                .unwrap()
                + 1;
            let v = edit(
                &mut doc,
                Edit::MakePlain {
                    from,
                    to,
                    word: Some(at),
                },
            );
            assert_eq!(v.source, now);
            assert_eq!(v.caret, now.find("o three").or(now.find("o#strong")));
            assert_eq!(edit(&mut doc, Edit::Undo).source, source);
        }
        // In Turkish a small ı has one byte more than its capital.
        let mut turkish = EditorDoc::open("#set text(lang: \"tr\")\n\nbir ılık su\n", None);
        let word = turkish.view(None).source.find("ılık").unwrap();
        let at = |word| {
            r#"{"op": "changeCase", "case": "upper", "from": 27, "to": 33, "word": W}"#
                .replace('W', word)
        };
        assert_eq!(word, 27);
        let v = edit(&mut turkish, serde_json::from_str(&at("33")).unwrap());
        assert!(v.source.ends_with("bir ILIK su\n"));
        assert_eq!((v.caret, v.selection), (Some(31), None));
        // The second of two words that are the same.
        let mut twice = EditorDoc::open("*two and two*\n", None);
        let v = edit(&mut twice, Edit::MakeStrong { from: 9, to: 12 });
        assert_eq!(v.source, "#strong[two and ]two\n");
        assert_eq!(v.selection, Some([17, 20]));
        let v = edit(
            &mut doc,
            Edit::SetQuotation {
                first: 0,
                last: 0,
                on: true,
                at: 4,
                selected: None,
            },
        );
        assert_eq!(v.source, "#quote(block: true)[One two three.]\n");
        assert_eq!(v.caret, Some(24));
        let v = edit(
            &mut doc,
            Edit::SetQuotation {
                first: 0,
                last: 0,
                on: false,
                at: 24,
                selected: None,
            },
        );
        assert_eq!((&*v.source, v.caret), ("One two three.\n", Some(4)));
    }

    #[test]
    fn a_list_counts_in_letters_with_the_cursor_where_it_was() {
        let text = "+ one\n+ two\n\nWords.\n\n+ three\n";
        let mut doc = EditorDoc::open(text, None);
        let letters = serde_json::json!({"op": "setCounting", "block": 2, "sign": "a", "before": "(", "after": ")", "at": 10});
        let v = edit(&mut doc, serde_json::from_value(letters).unwrap());
        assert_eq!(
            v.source,
            "#set enum(numbering: \"(a)\")\n\n+ one\n+ two\n\n#set enum(numbering: \"1.\")\n\nWords.\n\n+ three\n"
        );
        assert!(
            v.source[v.caret.unwrap()..].starts_with("o\n\n#set"),
            "{:?}",
            v.caret
        );
        assert_eq!(edit(&mut doc, Edit::Undo).source, text);
    }

    #[test]
    fn what_takes_the_place_of_a_selection_undoes_with_it() {
        let text = "One two three.\n\nFour.\n";
        let nexts = [
            serde_json::json!({"op": "insertText", "at": 4, "text": "x"}),
            serde_json::json!({"op": "splitBlock", "at": 4}),
            serde_json::json!({"op": "insertPageBreak", "at": 4}),
        ];
        for next in nexts {
            let mut doc = EditorDoc::open(text, None);
            let gone = serde_json::json!({"op": "deleteRange", "from": 4, "to": 13, "then": true});
            edit(&mut doc, serde_json::from_value(gone).unwrap());
            let v = edit(&mut doc, serde_json::from_value(next).unwrap());
            let made = v.source;
            assert_eq!(edit(&mut doc, Edit::Undo).source, text);
            assert_eq!(edit(&mut doc, Edit::Redo).source, made);
            assert_eq!(edit(&mut doc, Edit::Undo).source, text);
        }
        // One that is refused leaves the next edit a step of its own.
        let mut doc = EditorDoc::open(text, None);
        let gone = Edit::DeleteRange {
            from: 4,
            to: 13,
            then: true,
            pressed: false,
        };
        edit(&mut doc, gone);
        let no = serde_json::json!({"op": "moveBlocks", "first": 0, "last": 0, "up": true, "from": 4, "to": 4});
        doc.edit(&serde_json::from_value(no).unwrap()).unwrap_err();
        let add = |at, text: &str| Edit::InsertText {
            at,
            text: text.into(),
        };
        edit(&mut doc, add(0, "A"));
        assert_eq!(edit(&mut doc, Edit::Undo).source, "One .\n\nFour.\n");
    }

    #[test]
    fn a_block_that_moves_takes_the_cursor_or_what_is_selected() {
        let mut doc = EditorDoc::open("#set text(red)\n\n= One\n\nTwo three.\n", None);
        let run = |doc: &mut EditorDoc, first: usize, up: bool, from: usize, to: usize| {
            let v = serde_json::json!({
                "op": "moveBlocks", "first": first, "last": first, "up": up, "from": from, "to": to,
            });
            doc.edit(&serde_json::from_value(v).unwrap())
        };
        let words = |doc: &EditorDoc, at: &str| doc.doc.source().find(at).unwrap();
        let block = |doc: &EditorDoc, at: &str| {
            let at = words(doc, at);
            let mut all = doc.doc.blocks().iter();
            all.position(|b| b.range.contains(&at)).unwrap()
        };
        let (two, three) = (block(&doc, "Two"), words(&doc, "three"));
        let v = run(&mut doc, two, true, three, three).unwrap();
        assert_eq!(v.source, "#set text(red)\n\nTwo three.\n\n= One\n");
        assert_eq!(v.caret, Some(words(&doc, "three")));
        let (two, three) = (block(&doc, "Two"), words(&doc, "three"));
        let no = run(&mut doc, two, true, three, three).unwrap_err();
        assert_eq!(no, "There is nothing above it here to move it past.");
        let v = run(&mut doc, two, false, three, three + 5).unwrap();
        let three = words(&doc, "three");
        assert_eq!(v.selection, Some([three, three + 5]));
        // One Undo for each move, and the cursor goes along.
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!(v.source, "#set text(red)\n\nTwo three.\n\n= One\n");
        assert_eq!(v.caret, Some(words(&doc, "three")));
        let v = edit(&mut doc, Edit::Redo);
        assert_eq!(v.caret, Some(words(&doc, "three")));
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!(v.caret, Some(words(&doc, "three")));
        let set = run(&mut doc, 0, false, 0, 0).unwrap_err();
        assert_eq!(set, "The document’s settings stay where they are.");
    }

    #[test]
    fn a_page_break_and_a_contents_list_say_where_the_cursor_goes() {
        let mut doc = EditorDoc::open("One two.\n", None);
        let run = |doc: &mut EditorDoc, v: serde_json::Value| {
            let v = doc.edit(&serde_json::from_value(v).unwrap()).unwrap();
            (v.source, v.caret)
        };
        let insert = serde_json::json!({"op": "insertPageBreak", "at": 4});
        let broken = "One\n\n#pagebreak()\n\ntwo.\n";
        assert_eq!(run(&mut doc, insert), (broken.into(), Some(19)));
        // The same to the next column (#458).
        let column = serde_json::json!({"op": "insertColumnBreak", "at": 4});
        let mut other = EditorDoc::open("One two.\n", None);
        let (made, at) = run(&mut other, column);
        assert_eq!(made, broken.replace("page", "col"));
        assert_eq!(at, made.find("two"));
        let out = serde_json::json!({"op": "removePiece", "block": 2});
        assert_eq!(run(&mut other, out).0, "One\n\ntwo.\n");
        // At its end, which the page draws as the start of the words after it.
        let set = serde_json::json!({"op": "setPageBreak", "block": 2, "next": "odd"});
        let odd = "One\n\n#pagebreak(to: \"odd\")\n\ntwo.\n";
        let turn =
            serde_json::json!({"op": "setPageBreak", "block": 2, "next": "any", "side": true});
        let turned = "One\n\n#set page(flipped: true)\n\ntwo.\n";
        assert_eq!(run(&mut doc, set), (odd.into(), Some(26)));
        assert_eq!(run(&mut doc, turn), (turned.into(), Some(29)));
        let remove = serde_json::json!({"op": "removePiece", "block": 2});
        assert_eq!(run(&mut doc, remove), ("One\n\ntwo.\n".into(), Some(5)));

        // One after which the pages count again (#447), put in and changed.
        let insert = serde_json::json!({"op": "insertPageBreak", "at": 5, "next": "odd", "restart": {"from": 1, "look": "\"1\""}});
        let again = |to: &str, count: &str| {
            format!("One\n\n#pagebreak({to}){count}\n#pagebreak(weak: true)\n\ntwo.\n")
        };
        let count = "\n#set page(numbering: \"1\")\n#counter(page).update(1)";
        assert_eq!(run(&mut doc, insert).0, again("to: \"odd\"", count));
        let set = serde_json::json!({"op": "setPageBreak", "block": 2, "next": "any", "restart": {"from": 20}});
        let count = "\n#counter(page).update(20)";
        assert_eq!(run(&mut doc, set).0, again("", count));
        let set = serde_json::json!({"op": "setPageBreak", "block": 2, "next": "any"});
        assert_eq!(run(&mut doc, set).0, "One\n\n#pagebreak()\n\ntwo.\n");
        let remove = serde_json::json!({"op": "removePiece", "block": 2});
        assert_eq!(run(&mut doc, remove).0, "One\n\ntwo.\n");
        let insert = serde_json::json!({"op": "insertContents", "at": 0, "title": "", "depth": 2});
        let listed = "#outline(title: none, depth: 2)\n\nOne\n\ntwo.\n";
        assert_eq!(run(&mut doc, insert), (listed.into(), Some(33)));
        assert_eq!(edit(&mut doc, Edit::Undo).source, "One\n\ntwo.\n");
    }

    #[test]
    fn a_citation_brings_its_bibliography_file_and_undo_takes_both_back() {
        let source = "As shown.\n\n#bibliography(\"refs.bib\")\n";
        let mut doc = EditorDoc::open(source, None);
        let v = edit(
            &mut doc,
            Edit::InsertReference {
                at: 8,
                label: "ada".into(),
                words: String::new(),
                file: Some("zotero.bib".into()),
                ready: None,
                names: None,
                names_at: None,
                page: false,
            },
        );
        assert_eq!(
            v.source,
            "As shown @ada.\n\n#bibliography((\"refs.bib\", \"/zotero.bib\"))\n"
        );
        assert_eq!(v.caret, Some(8 + " @ada".len()));
        assert_eq!(edit(&mut doc, Edit::Undo).source, source);

        // Before a word, the cursor stays on its side of the new space.
        let v = edit(
            &mut doc,
            Edit::InsertReference {
                at: 3,
                label: "ada".into(),
                words: String::new(),
                file: None,
                ready: None,
                names: None,
                names_at: None,
                page: false,
            },
        );
        assert!(v.source.starts_with("As @ada shown."), "{}", v.source);
        assert_eq!(v.caret, Some("As @ada".len()));

        // One it cannot follow: it says so, and leaves the text alone.
        let source = "#let files = (\"refs.bib\",)\n\nAs shown.\n\n#bibliography(files)\n";
        let mut doc = EditorDoc::open(source, None);
        let why = doc
            .edit(&Edit::InsertReference {
                at: source.find("shown").unwrap(),
                label: "ada".into(),
                words: String::new(),
                file: Some("zotero.bib".into()),
                ready: None,
                names: None,
                names_at: None,
                page: false,
            })
            .unwrap_err();
        assert!(why.contains("Add \"/zotero.bib\" to that list"), "{why}");
        assert_eq!(doc.source(), source);
    }

    #[test]
    fn a_reference_to_a_heading_without_a_number_gets_what_it_needs() {
        let point = |at: usize| Edit::InsertReference {
            at,
            label: "tides".into(),
            words: String::new(),
            file: None,
            ready: Some("heading".into()),
            names: None,
            names_at: None,
            page: false,
        };
        let source = "= Tides <tides>\n\nSee.\n";
        let mut doc = EditorDoc::open(source, None);
        let v = edit(&mut doc, point(20));
        assert!(v.source.starts_with("#show ref: it => "), "{}", v.source);
        assert!(v.source.ends_with("\n\n= Tides <tides>\n\nSee @tides.\n"));
        assert_eq!(v.caret, Some(v.source.len() - 2));
        assert_eq!(edit(&mut doc, Edit::Undo).source, source);
        // For one in another file, once.
        let ready = |kind: &str| Edit::ReadyReferences { kind: kind.into() };
        let once = edit(&mut doc, ready("heading")).source;
        assert_eq!(edit(&mut doc, ready("heading")).source, once);
        assert_eq!(edit(&mut doc, Edit::Undo).source, source);
    }

    #[test]
    fn a_reference_to_an_item_names_it_and_adds_its_rule_in_one_step() {
        let source = "+ One\n+ Two\n\nSee.\n";
        let mut doc = EditorDoc::open(source, None);
        let item = doc.document().nameless()[1].block;
        let see = Edit::InsertReference {
            at: source.find('.').unwrap(),
            label: "item:two".into(),
            words: String::new(),
            file: None,
            ready: Some("item".into()),
            names: Some(item),
            names_at: None,
            page: false,
        };
        let v = edit(&mut doc, see);
        let words = "\n+ One\n+ Two <item:two>\n\nSee @item:two.\n";
        assert_eq!(v.source, format!("{}{words}", quoin_source::ITEMS));
        assert_eq!(v.caret, Some(v.source.len() - 2));
        assert_eq!(v.targets[0].number.as_deref(), Some("2"));
        assert_eq!(edit(&mut doc, Edit::Undo).source, source);
    }

    #[test]
    fn a_list_counts_as_clauses_and_the_cursor_stays() {
        let source = "+ One\n+ Two\n";
        let mut doc = EditorDoc::open(source, None);
        let v = edit(&mut doc, Edit::SetClauses { block: 0, at: 3 });
        let list = v.source.find("+ One").unwrap();
        assert_eq!(v.caret, Some(list + 3));
        // Enter goes on with the list, as in any other.
        let end = v.source.len() - 1;
        let v = edit(&mut doc, Edit::SplitBlock { at: end });
        assert!(v.source.ends_with("+ One\n+ Two\n+ \n"), "{}", v.source);
    }

    /// Select all starts at the bracket of a title or of centred words, where
    /// the settings are above it.
    /// What a few letters stand for is a step of its own (issue #510).
    #[test]
    fn letters_become_words_and_undo_gives_them_back() {
        let mut doc = EditorDoc::open("All of teh day.\n", None);
        let was = edit(
            &mut doc,
            Edit::InsertText {
                at: 15,
                text: " So wrt ".into(),
            },
        );
        let from = was.source.find("wrt").unwrap();
        let v = edit(
            &mut doc,
            Edit::ReplaceText {
                from,
                to: from + 3,
                text: "with regard to".into(),
                typed: was.caret,
            },
        );
        let now = "All of teh day. So with regard to ";
        assert_eq!(
            (v.source.trim_end(), v.caret),
            (now.trim_end(), Some(now.len()))
        );
        let v = edit(&mut doc, Edit::Undo);
        assert_eq!((v.source, v.caret), (was.source, was.caret));
    }

    #[test]
    fn words_typed_over_everything_stay_in_the_title() {
        for (source, left) in [
            ("#title[Untitled]\n", "#title[S]\n"),
            ("#title[Untitled]\n\n= Tides\n\nHigh.\n", "#title[S]\n"),
            ("#align(center)[Mid]\n\nMore.\n", "#align(center)[S]\n"),
            ("#quote(block: true)[Mid]\n", "#quote(block: true)[S]\n"),
        ] {
            let mut doc = EditorDoc::open(source, None);
            let all = Edit::DeleteRange {
                from: source.find('[').unwrap(),
                to: source.trim_end().len(),
                then: true,
                pressed: false,
            };
            let at = edit(&mut doc, all).caret.unwrap();
            let typed = Edit::InsertText {
                at,
                text: "S".into(),
            };
            assert_eq!(edit(&mut doc, typed).source, left);
        }
    }

    #[test]
    fn pasted_markdown_is_what_its_signs_mean() {
        let paste = |at, plain, text: &str| Edit::PasteText {
            at,
            text: text.into(),
            plain,
        };
        let answer = "### Boats\n\nThe **Ann** and\n[others](https://example.org).\n\n| Boat | Crew |\n|---|---|\n| Ann | 3 |\n";
        let mut doc = EditorDoc::open("One.\n", None);
        let v = edit(&mut doc, paste(4, false, answer));
        assert_eq!(
            v.source,
            "One.\n\n=== Boats\n\nThe *Ann* and #link(\"https://example.org\")[others].\n\n#table(\n  columns: 2,\n  table.header[Boat][Crew],\n  [Ann], [3],\n)\n"
        );
        assert_eq!(edit(&mut doc, Edit::Undo).source, "One.\n");
        // Among the words of a paragraph.
        let v = edit(&mut doc, paste(3, false, " **or two**"));
        assert_eq!(v.source, "One *or two*.\n");
        assert_eq!(v.caret, Some("One *or two*".len()));
        edit(&mut doc, Edit::Undo);
        let v = edit(&mut doc, paste(3, true, " **or two**"));
        assert_eq!(v.source, "One \\*\\*or two\\*\\*.\n");
        // Into the cells of a table.
        let mut doc = EditorDoc::open("#table(columns: 2, [a], [b], [c], [d])\n", None);
        let v = edit(
            &mut doc,
            paste(20, false, "| **1** | 2 |\n|---|---|\n| 3 | 4 |"),
        );
        assert_eq!(v.source, "#table(columns: 2, [*1*], [2], [3], [4])\n");
    }

    #[test]
    fn what_was_made_by_hand_becomes_real_in_one_step() {
        let source =
            "#set page(paper: \"a4\")\n\n*1\\. Boats*\n\nA.\n\n*2\\. Nets*\n\n• rope\n\n• lamp\n";
        let mut doc = EditorDoc::open(source, None);
        let all = |of| Edit::MakeReal {
            chosen: vec![0, 1, 2, 3],
            of,
        };
        assert!(doc.edit(&all(3)).is_err());
        assert_eq!(
            edit(&mut doc, all(4)).source,
            "#set page(paper: \"a4\")\n#set heading(numbering: \"1.1\")\n\n= Boats\n\nA.\n\n= Nets\n\n- rope\n- lamp\n"
        );
        assert_eq!(edit(&mut doc, Edit::Undo).source, source);
    }

    #[test]
    fn equations_are_put_in_words_in_one_step() {
        let source = "So $x^2$.\n\n$ y = 1 $\n";
        let mut doc = EditorDoc::open(source, None);
        assert_eq!(
            edit(&mut doc, Edit::SayEquations).source,
            "So #math.equation(alt: \"x squared\", $x^2$).\n\n#math.equation(block: true, alt: \"y equals 1\", $ y = 1 $)\n"
        );
        assert!(doc.edit(&Edit::SayEquations).is_err());
        assert_eq!(edit(&mut doc, Edit::Undo).source, source);
    }

    #[test]
    fn long_tables_go_on_once_asked() {
        let source = "#set page(paper: \"a4\")\n\nWords.\n";
        let mut doc = EditorDoc::open(source, None);
        let once = edit(&mut doc, Edit::LongTables).source;
        let rule = quoin_source::LONG_TABLES;
        assert_eq!(once, format!("#set page(paper: \"a4\")\n{rule}\nWords.\n"));
        assert_eq!(edit(&mut doc, Edit::LongTables).source, once);
        assert_eq!(edit(&mut doc, Edit::Undo).source, source);
    }

    #[test]
    fn a_reference_names_what_has_no_name_yet_in_one_step() {
        let point = |at: usize, names: usize| Edit::InsertReference {
            at,
            label: "sec:tides".into(),
            words: String::new(),
            file: None,
            ready: Some("heading".into()),
            names: Some(names),
            names_at: None,
            page: false,
        };
        // Before the words that point at it, and after them.
        for (source, now) in [
            (
                "= Tides\n\nSee.\n",
                "= Tides <sec:tides>\n\nSee @sec:tides.\n",
            ),
            (
                "See.\n\n= Tides\n",
                "See @sec:tides.\n\n= Tides <sec:tides>\n",
            ),
        ] {
            let mut doc = EditorDoc::open(source, None);
            let heading = doc.document().nameless()[0].block;
            let at = source.find("See").unwrap() + 3;
            let v = edit(&mut doc, point(at, heading));
            assert!(v.source.ends_with(now), "{}", v.source);
            let caret = v.source.find("@sec:tides").unwrap() + "@sec:tides".len();
            assert_eq!(v.caret, Some(caret));
            assert_eq!(edit(&mut doc, Edit::Undo).source, source);
            assert_eq!(edit(&mut doc, Edit::Redo).source, v.source);
        }
        // Not twice.
        let mut doc = EditorDoc::open("= Tides <a>\n\nSee.\n", None);
        assert!(doc.edit(&point(16, 0)).is_err());
        assert_eq!(doc.source(), "= Tides <a>\n\nSee.\n");
    }

    #[test]
    fn a_list_of_references_is_added_once_and_undone() {
        let list = |file: &str| Edit::ListBibliography { file: file.into() };
        let mut doc = EditorDoc::open("Words.\n", None);
        let source = "Words.\n\n#bibliography(\"/refs.bib\")\n";
        assert_eq!(edit(&mut doc, list("refs.bib")).source, source);
        assert!(doc.edit(&list("refs.bib")).is_err());
        assert_eq!(edit(&mut doc, Edit::Undo).source, "Words.\n");
        let mut by_hand = EditorDoc::open("#bibliography(files)\n", None);
        assert!(by_hand.edit(&list("refs.bib")).is_err());
    }

    #[test]
    fn notes_links_and_references_change_once_they_are_there() {
        let source =
            "See #link(\"https://a.org\")[this] and @a.#footnote[One.]\n\n= A <a>\n\n= B <b>\n";
        let mut doc = EditorDoc::open(source, None);
        let note = doc.view(None).notes[0].clone();
        assert_eq!(note.words, "One.");
        let v = edit(
            &mut doc,
            Edit::SetNote {
                from: note.range.start,
                to: note.range.end,
                text: "One more.".into(),
            },
        );
        assert!(v.source.contains("#footnote[One more.]"));
        assert_eq!(v.caret, Some(v.source.find("\n").unwrap()));
        let from = v.source.find("@a").unwrap();
        let v = edit(
            &mut doc,
            Edit::PointReference {
                from,
                to: from + 2,
                label: "b".into(),
                words: None,
                file: None,
                ready: None,
                names: None,
                names_at: None,
                page: None,
            },
        );
        assert!(v.source.contains("and @b.#foot"));
        let (from, to) = (4, v.source.find(" and").unwrap());
        let v = edit(
            &mut doc,
            Edit::SetLink {
                from,
                to,
                url: "https://b.org".into(),
            },
        );
        let to = v.source.find(" and").unwrap();
        assert_eq!(v.caret, Some(to));
        let v = edit(&mut doc, Edit::RemoveLink { from, to });
        assert!(v.source.starts_with("See this and @b."));
        assert_eq!(v.caret, Some("See this".len()));
        for _ in 0..4 {
            edit(&mut doc, Edit::Undo);
        }
        assert_eq!(doc.source(), source);
    }

    #[test]
    fn a_footnote_marked_twice_keeps_its_words_when_the_first_mark_goes() {
        let source = "One#footnote[Said.]<n> here.\n\nTwo#footnote(<n>) there.\n";
        let mut doc = EditorDoc::open(source, None);
        let to = source.find(" here").unwrap();
        let v = edit(
            &mut doc,
            Edit::DeleteRange {
                from: 3,
                to,
                then: false,
                pressed: false,
            },
        );
        let kept = "One here.\n\nTwo#footnote[Said.]<n> there.\n";
        assert_eq!(v.source, kept);
        assert_eq!(v.caret, Some(3));
        assert_eq!(edit(&mut doc, Edit::Undo).source, source);
        assert_eq!(edit(&mut doc, Edit::Redo).source, kept);
    }

    #[test]
    fn footnotes_references_links_and_names_go_through_the_mapper() {
        let mut doc = EditorDoc::open("= Method\n\nSee here.\n", None);
        let v = edit(
            &mut doc,
            Edit::AddLabel {
                block: 0,
                name: "method".into(),
                at: None,
            },
        );
        assert_eq!(v.targets.len(), 1);
        assert_eq!(v.targets[0].text, "Method");

        let at = v.source.find("here").unwrap();
        let v = edit(
            &mut doc,
            Edit::InsertReference {
                at,
                label: "method".into(),
                words: String::new(),
                file: None,
                ready: None,
                names: None,
                names_at: None,
                page: false,
            },
        );
        assert!(v.source.contains("See @method here."), "{:?}", v.source);
        assert_eq!(v.caret, Some(at + "@method".len()));

        let end = v.source.find("here.").unwrap() + 4;
        let v = edit(
            &mut doc,
            Edit::InsertFootnote {
                at: end,
                text: "A [note].".into(),
            },
        );
        assert!(
            v.source.contains("here#footnote[A \\[note\\].]."),
            "{:?}",
            v.source
        );

        let at = v.source.find("See").unwrap();
        let v = edit(
            &mut doc,
            Edit::MakeLink {
                from: at,
                to: at + 3,
                url: "https://example.org".into(),
                typed: None,
            },
        );
        assert!(
            v.source.contains("#link(\"https://example.org\")[See]"),
            "{:?}",
            v.source
        );
        assert!(v.caret.is_some());

        // One made of what was typed leaves the cursor where the page had
        // it, and one Undo takes it off (issue #242).
        let end = v.source.len() - 1;
        let was = edit(
            &mut doc,
            Edit::InsertText {
                at: end,
                text: " https://a.org/b ".into(),
            },
        );
        let from = was.source.rfind("https:").unwrap();
        let v = edit(
            &mut doc,
            Edit::MakeLink {
                from,
                to: from + was.source[from..].find(' ').unwrap(),
                url: "https://a.org/b".into(),
                typed: was.caret,
            },
        );
        assert!(v.source.contains(" #link(\"https://a.org/b\") "));
        assert_eq!(v.caret, Some(v.source.len() - 1));
        let back = edit(&mut doc, Edit::Undo);
        assert_eq!(back.source, was.source);
        assert_eq!(back.caret, was.caret);
        assert_eq!(edit(&mut doc, Edit::Redo).caret, v.caret);
        edit(&mut doc, Edit::Undo);
        edit(&mut doc, Edit::Undo);

        let taken = doc.edit(&Edit::AddLabel {
            block: 0,
            name: "other".into(),
            at: None,
        });
        assert_eq!(
            taken.unwrap_err(),
            "That name is taken, or this already has one."
        );
        for _ in 0..4 {
            edit(&mut doc, Edit::Undo);
        }
        assert_eq!(doc.source(), "= Method\n\nSee here.\n");
    }

    #[test]
    fn the_drawer_changes_locked_typst_and_undo_puts_it_back() {
        let src = "#set page(margin: 1cm)\n\nText.\n";
        let mut doc = EditorDoc::open(src, None);
        let e: Edit = serde_json::from_value(serde_json::json!({
            "op": "replaceLocked", "from": 0, "to": 22, "text": "#set page(margin: 2cm)"
        }))
        .unwrap();
        let v = doc.edit(&e).unwrap();
        assert!(v.source.starts_with("#set page(margin: 2cm)\n"));
        let at = v.source.find("Text").unwrap();
        edit(
            &mut doc,
            Edit::InsertText {
                at,
                text: "More ".into(),
            },
        );
        edit(&mut doc, Edit::Undo);
        edit(&mut doc, Edit::Undo);
        assert_eq!(doc.source(), src);
        edit(&mut doc, Edit::Redo);
        assert!(doc.source().starts_with("#set page(margin: 2cm)\n"));
        let broken = Edit::ReplaceLocked {
            from: 0,
            to: 22,
            text: "#set page(".into(),
        };
        assert_eq!(
            doc.edit(&broken).unwrap_err(),
            "That would not fit with what is around it, so nothing changed."
        );
    }

    #[test]
    fn styles_come_from_the_settings_and_change_one_call() {
        let settings = "[editor]\nparagraph-styles = [\"note\"]\ncharacter-styles = [\"term\"]\n";
        let mut doc = EditorDoc::open("Hello world\n", Some(settings));
        let v = doc.view(None);
        assert_eq!(v.styles.paragraph[0].label, "Note");
        assert_eq!(v.styles.character[0].name, "term");
        let e: Edit = serde_json::from_value(serde_json::json!({
            "op": "setParagraphStyle", "block": 0, "style": "note"
        }))
        .unwrap();
        let v = doc.edit(&e).unwrap();
        assert_eq!(v.source, "#note[Hello world]\n");
        assert_eq!(v.blocks[0].style.as_deref(), Some("note"));
        let e: Edit = serde_json::from_value(serde_json::json!({
            "op": "setCharacterStyle", "from": 12, "to": 17, "style": "term"
        }))
        .unwrap();
        let v = doc.edit(&e).unwrap();
        assert_eq!(v.source, "#note[Hello #term[world]]\n");
        let v = edit(&mut doc, Edit::ClearCharacterStyle { at: 20 });
        assert_eq!(v.source, "#note[Hello world]\n");
        let v = edit(
            &mut doc,
            Edit::SetParagraphStyle {
                block: 0,
                last: None,
                selected: None,
                style: None,
                around: false,
            },
        );
        assert_eq!(v.source, "Hello world\n");
        let refused = Edit::SetParagraphStyle {
            block: 0,
            last: None,
            selected: None,
            style: Some("aside".into()),
            around: false,
        };
        assert_eq!(
            doc.edit(&refused).unwrap_err(),
            "The document's settings do not offer that style. Check quoin.toml."
        );
    }

    #[test]
    fn bold_keeps_the_same_words_selected_and_a_second_press_undoes_it() {
        // #119.
        let mut doc = EditorDoc::open("One two three four.", None);
        let at = doc.source().find("four").unwrap();
        let v = doc
            .edit(&Edit::MakeStrong {
                from: at,
                to: at + 4,
            })
            .unwrap();
        let [a, b] = v.selection.unwrap();
        assert_eq!(&v.source[a..b], "four");
        let v = doc.edit(&Edit::MakeStrong { from: a, to: b }).unwrap();
        assert_eq!(v.source, "One two three four.");
        let [a, b] = v.selection.unwrap();
        assert_eq!(&v.source[a..b], "four");
    }

    /// The style's name goes in at the top of the file as well (#454).
    #[test]
    fn the_first_use_of_a_style_keeps_the_same_words_selected() {
        let mut config = Config::default();
        config.add_own_styles("#let boxed(body) = block(fill: luma(240), body)\n");
        let mut doc = EditorDoc::with("= One\n\nTwo three.\n\n- Four\n", config);
        let style = |last, selected| Edit::SetParagraphStyle {
            block: 0,
            last: Some(last),
            selected: Some(selected),
            style: Some("boxed".into()),
            around: true,
        };
        let v = doc.edit(&style(4, [2, 26])).unwrap();
        assert!(
            v.source
                .starts_with("#import \"/quoin-styles.typ\": boxed\n"),
            "{}",
            v.source
        );
        let [from, to] = v.selection.unwrap();
        assert_eq!(&v.source[from..to], "One\n\nTwo three.\n\n- Four");
        let v = edit(&mut doc, Edit::Undo);
        // Back to the blocks, not to the import at the top.
        assert_eq!(v.caret, Some("= One\n\nTwo three.\n\n- Four".len()));
        let v = edit(&mut doc, Edit::Redo);
        assert_eq!(v.caret, v.source.find("\n\n]"));
    }

    /// The caption was asked for with the picture, so what is typed next
    /// goes on below, not in it.
    #[test]
    fn a_row_of_new_pictures_goes_by_their_files() {
        let mut doc = EditorDoc::open("", None);
        let one = |path: &str| quoin_source::NewPicture {
            path: path.into(),
            alt: "Quay".into(),
        };
        let edit = Edit::InsertPictures {
            at: 0,
            pictures: vec![one("a.jpg"), one("b.jpg")],
            across: 2,
        };
        doc.measures_for(&edit, &|path| match path {
            "/a.jpg" => Some(1.5),
            "/b.jpg" => Some(0.75),
            _ => None,
        });
        let view = doc.edit(&edit).unwrap();
        assert!(view.source.contains("(1.5fr, 0.75fr)"), "{}", view.source);
    }

    #[test]
    fn writing_goes_on_after_a_new_picture() {
        for (source, at, after) in [
            ("One.\n\n\n", 6, "\n\nNext\n"),
            ("One.\n\n\n= Two", 6, "\n\nNext\n\n= Two"),
            ("One.\n\nTwo.", 4, "\n\nNext\n\nTwo."),
            ("One. Two.", 5, "\n\nNextTwo."),
            ("One.", 0, "\n\nNextOne."),
        ] {
            for caption in ["", "Steps"] {
                let mut doc = EditorDoc::open(source, None);
                let picture = Edit::InsertPicture {
                    at,
                    path: "a.png".into(),
                    alt: "Steps".into(),
                    alt_from: None,
                    caption: caption.into(),
                };
                let v = doc.edit(&picture).unwrap();
                let text = "Next".into();
                let at = v.caret.unwrap();
                let v = doc.edit(&Edit::InsertText { at, text }).unwrap();
                let (_, rest) = v.source.rsplit_once(')').unwrap();
                assert_eq!(rest, after, "{source:?} {caption:?}: {:?}", v.source);
            }
        }
    }

    /// A heading or a slot under a new table left no line to write on
    /// between the two.
    #[test]
    fn there_is_a_line_to_write_on_under_a_new_table() {
        for (source, at, after) in [
            ("One.\n\n\n= Two", 6, "\n\n\n\n= Two"),
            ("One.\n\n= Two", 4, "\n\n\n\n= Two"),
            ("One.\n\nTwo.", 4, "\n\nTwo."),
            ("One. Two.", 5, "\n\nTwo."),
            (
                "#slot(\"a\")\n\n\n\n#slot(\"b\")\n",
                12,
                "\n\n\n\n#slot(\"b\")\n",
            ),
        ] {
            let mut config = Config::default();
            config
                .add_declarations("[tool.quoin]\nfunctions = [\"slot\"]\n")
                .unwrap();
            let mut doc = EditorDoc::with(source, config);
            let table = Edit::InsertTable {
                at,
                rows: 2,
                columns: 2,
                header: true,
                caption: String::new(),
            };
            let v = doc.edit(&table).unwrap();
            let [from, to] = v.selection.unwrap();
            assert_eq!(&v.source[from..to], "Heading 1");
            let (_, rest) = v.source.split_once("\n)").unwrap();
            assert_eq!(rest, after, "{source:?}: {:?}", v.source);
        }
    }

    #[test]
    fn places_to_sign_go_in_and_the_writing_goes_on_under_them() {
        // #417.
        let mut doc = EditorDoc::open("First.\n", None);
        let sign =
            r#"{"op": "insertSigning", "at": 6, "people": ["For the Trust"], "words": ["Signed"]}"#;
        let v = edit(&mut doc, serde_json::from_str(sign).unwrap());
        assert!(v.source.contains("[*For the Trust*],"), "{}", v.source);
        let caret = v.caret.unwrap();
        assert!(v.source[..caret].contains("numbering: none,\n)"), "{caret}");
        let undone = edit(&mut doc, Edit::Undo);
        assert_eq!(undone.source, "First.\n");
        // So it does under a month (#513).
        let month = r#"{"op": "insertMonth", "at": 6, "title": "May", "days": ["M", "T", "W", "T", "F", "S", "S"], "before": 5, "count": 31}"#;
        let v = edit(&mut doc, serde_json::from_str(month).unwrap());
        assert!(
            v.source.contains("[], [], [], [], [], [1], [2],"),
            "{}",
            v.source
        );
        assert!(v.source[..v.caret.unwrap()].contains("numbering: none,\n)"));
        assert_eq!(edit(&mut doc, Edit::Undo).source, "First.\n");
        // Lines and a colour are one step each.
        let table = "#table(columns: 2, [a], [b])\n";
        let mut doc = EditorDoc::open(table, None);
        let look = r#"{"op": "setTableLook", "from": 1, "to": 28, "lines": "none"}"#;
        let v = edit(&mut doc, serde_json::from_str(look).unwrap());
        assert_eq!(v.source, "#table(columns: 2, stroke: none, [a], [b])\n");
        let fill = r#"{"op": "fillCells", "from": 1, "to": 42, "block": {"rows": [0, 0], "columns": [1, 1]}, "colour": [255, 242, 184]}"#;
        let v = edit(&mut doc, serde_json::from_str(fill).unwrap());
        let yellow = r##"table.cell(fill: rgb("#fff2b8"))[b]"##;
        assert!(v.source.contains(yellow), "{}", v.source);
        edit(&mut doc, Edit::Undo);
        assert_eq!(edit(&mut doc, Edit::Undo).source, table);
    }

    #[test]
    fn a_picture_goes_in_the_step_or_the_cell_with_the_cursor() {
        // #420.
        let mut doc = EditorDoc::open("+ Open\n+ Pay\n\n#table(columns: 2, [Boat], [])\n", None);
        let picture = |at: usize| Edit::InsertPicture {
            at,
            path: "a.png".into(),
            alt: "A".into(),
            alt_from: None,
            caption: String::new(),
        };
        let v = doc.edit(&picture(5)).unwrap();
        let step =
            "+ Open\n\n  #figure(\n    image(\"/a.png\", alt: \"A\"),\n    numbering: none,\n  )";
        assert_eq!(v.caret, Some(step.len()));
        assert!(
            v.source.starts_with(&format!("{step}\n+ Pay\n")),
            "{}",
            v.source
        );
        let cell = v.source.find("[])").unwrap() + 1;
        let v = doc.edit(&picture(cell)).unwrap();
        let end = "[Boat], [#image(\"/a.png\", alt: \"A\", width: 4cm)])\n";
        assert!(v.source.ends_with(end), "{}", v.source);
        let from = v.source.find("image(").unwrap();
        let text = "What you see".to_string();
        let to = from + "image(\"/a.png\", alt: \"A\")".len();
        let v = doc.edit(&Edit::SetCaption { from, to, text }).unwrap();
        assert!(
            v.source
                .contains("    caption: [What you see],\n  )\n+ Pay"),
            "{}",
            v.source
        );
    }

    #[test]
    fn a_picture_and_a_table_go_in_as_figures() {
        // #121.
        let mut doc = EditorDoc::open("First.\n\nSecond.", None);
        let at = doc.source().find("First.").unwrap() + 6;
        let v = doc
            .edit(&Edit::InsertPicture {
                at,
                path: "assets/dog.png".into(),
                alt: "A dog".into(),
                alt_from: None,
                caption: String::new(),
            })
            .unwrap();
        assert!(
            v.source
                .contains("image(\"/assets/dog.png\", alt: \"A dog\")"),
            "{}",
            v.source
        );
        let end = v.source.len();
        let v = doc
            .edit(&Edit::InsertTable {
                at: end,
                rows: 2,
                columns: 2,
                header: true,
                caption: "Sales".into(),
            })
            .unwrap();
        assert!(
            v.source.contains("table.header([Heading 1], [Heading 2])"),
            "{}",
            v.source
        );
        // The first thing typed goes in the first cell.
        let [from, to] = v.selection.unwrap();
        assert_eq!(&v.source[from..to], "Heading 1");
        assert!(v.source.starts_with("First.\n\n#figure("), "{}", v.source);
        for path in ["../secret.png", "/etc/x.png", "C:/x.png"] {
            let refused = doc.edit(&Edit::InsertPicture {
                at: 0,
                path: path.into(),
                alt: String::new(),
                alt_from: None,
                caption: String::new(),
            });
            assert!(refused.is_err(), "{path}");
        }
        assert!(
            doc.edit(&Edit::InsertTable {
                at: 0,
                rows: 0,
                columns: 2,
                header: false,
                caption: String::new(),
            })
            .is_err()
        );
    }
}
