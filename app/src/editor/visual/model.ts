// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The visual editor's model (issue #12). The shell's source mapper sends a
// view of the file: blocks of inline runs, each tied to its byte range in
// the Typst source. This turns that view into a ProseMirror document and
// keeps a map both ways between ProseMirror positions and source bytes, so
// every keystroke can be sent back as an edit at a source offset. The
// ProseMirror document is only ever drawn from the shell's answer; it is
// never edited on its own.
//
// Figures, pictures and tables (issue #18) are drawn as cards: a caption
// and each table cell are text the person edits like a paragraph, and the
// picture shows its file and alt text, which changes through a dialog.

import { Schema } from 'prosemirror-model';
import type { DOMOutputSpec, Mark as PMMark, Node as PMNode } from 'prosemirror-model';

import type { GrammarFinding } from '../../app/backend.ts';
import { isDark } from '../../template/look.ts';
import { bytesOf } from './bytes.ts';
import type { Rich } from './clipboard.ts';
import { columnsStyle, widthsOf } from './columns.ts';
import type { HeldCopy } from './copied.ts';
import { isAnother, languageName } from './language.ts';
import type { StyleLook } from './styleLook.ts';
import { sizeOf } from './sizes.ts';

export interface SourceRange {
  start: number;
  end: number;
}

export type Mark = 'strong' | 'emph';

/** What a button does to words: the marks, and the calls that have a button (issue #198). */
export type Dressing = Mark | 'underline' | 'super' | 'sub' | 'highlight' | 'strike';
export const DRESSINGS: readonly Dressing[] = ['strong', 'emph', 'underline', 'super', 'sub', 'highlight', 'strike'];

/** An argument of a call the mapper owns. */
export type Arg =
  | { type: 'content'; name: string | null; inlines: Inline[]; range: SourceRange }
  | { type: 'value'; name: string | null; source: string; range: SourceRange }
  | { type: 'call'; name: string | null; callee: string; args: Arg[]; range: SourceRange }
  | { type: 'chip'; name: string | null; range: SourceRange };

export type Inline =
  | { type: 'text'; text: string; range: SourceRange; exact: boolean; marks: Mark[] }
  | { type: 'chip'; label: string; range: SourceRange }
  | { type: 'math'; source: string; block: boolean; range: SourceRange; alt?: string }
  | { type: 'raw'; text: string; lang?: string | null; block: boolean; range: SourceRange }
  | { type: 'ref'; target: string; /** The page or other words after it. */ words?: string; range: SourceRange }
  | { type: 'label'; name: string; range: SourceRange }
  | { type: 'link'; url: string; range: SourceRange }
  | { type: 'linebreak'; range: SourceRange }
  | { type: 'call'; name: string; args?: Arg[]; range: SourceRange; marks: Mark[] }
  | { type: 'comment'; range: SourceRange }
  /** Where an item of a list in a cell starts (issue #441). Its words follow, up to `end`. */
  | { type: 'item'; sign: 'bullet' | 'enum' | 'tick' | 'done' | 'heading'; number?: number; depth: number; /** How many numbered lists it is in, or the level of a heading. */ level: number; range: SourceRange; end: number };

export type BlockKind =
  | { type: 'paragraph' }
  | { type: 'heading'; level: number }
  | { type: 'list_item' }
  /** An item of a list to tick off (issue #404). */
  | { type: 'tick_item'; done: boolean }
  | { type: 'enum_item' }
  | { type: 'term_item' }
  | { type: 'break' }
  | { type: 'comment' }
  | { type: 'locked' };

export interface BlockView {
  index: number;
  kind: BlockKind;
  range: SourceRange;
  depth: number;
  inlines: Inline[];
  /** A paragraph's style, when the whole paragraph is one call to it (issue #17). */
  style?: string;
  /** It says what to write here, in a document new from a template (issue #363). */
  prompt?: boolean;
  /** The level of the heading that a prompt is for (issue #365). */
  promptLevel?: number;
  /** The slot this block starts, when it is a `#slot("...")` marker (issue #30). */
  slot?: string;
  /** One end of a box round several blocks, whose style is `style`: true where it starts (issue #454). */
  boxStarts?: boolean;
  /** A heading that takes no number where others have one (issue #387). */
  unnumbered?: boolean;
  /** A heading written as a call, such as `#heading(numbering: none)[Notes]`, which Quoin can write as any other. */
  calledHeading?: boolean;
}

/** One of the template's slots, and what the file puts in it (issue #30). */
export interface Slot {
  name: string;
  /** The name as a person reads it. */
  label: string;
  /** What goes in it, in a few words. */
  hint: string;
  kind: 'line' | 'text' | 'picture';
  /** Takes any writing no marker claims. */
  main: boolean;
  /** False for a name the file uses and the template does not have. */
  declared: boolean;
  /** Missing when the file has no marker for it. */
  marker?: SourceRange;
  /** From its marker to the next. */
  content: SourceRange;
  empty: boolean;
  /** The first words in it. */
  text: string;
}

/** A style the document's template offers (issue #17). */
export interface Style {
  /** The function's name in the source. */
  name: string;
  /** The name as a person reads it. */
  label: string;
  /** How it looks, for one the document made for itself (#305). */
  look?: StyleLook;
  /** The one Return goes on with after a paragraph in this, or `none`, where that is not this one again (#520). */
  next?: string;
}

/** A label and the thing it names, for the cross-reference picker. */
export interface RefTarget {
  name: string;
  kind: 'heading' | 'figure' | 'table' | 'equation' | 'item' | 'other';
  /** A heading's words or a figure's caption, short. */
  text: string;
  range: SourceRange;
  /** Where it is, when that is not the file on screen. */
  file?: string;
  /** Its place among the `counted` things of its kind, which the numbers go by. */
  nth?: number;
  /** The number of an item in a list, such as `2(a)` (issue #414). */
  number?: string;
  /** How many `counted` headings are before an item that counts under the number of the last of them. */
  under?: number;
}

/** The number of an item as the pages have it, when they print `headings` beside the headings of its file. */
export function itemNumber(item: { number?: string; under?: number }, headings: readonly string[] = []): string | null {
  if (item.number === undefined) return null;
  const over = item.under === undefined ? undefined : headings.slice(0, item.under).findLast((h) => h);
  return `${over ? `${over.trim().replace(/\.$/, '')}.` : ''}${item.number}`;
}

/** A heading, as the outline lists it (issue #351). */
export interface Heading {
  level: number;
  text: string;
  /** Where its line begins, in source bytes. */
  start: number;
  /** The block it is. */
  block: number;
  /** Its place among `counted.headings`, which the numbers go by. */
  nth: number;
}

/** Where a heading goes with all that is under it: past the one beside it, before the heading in a block, or after the rest. */
export type SectionPlace = 'up' | 'down' | 'in' | 'out' | 'end' | { before: number };

/** Something a cross-reference could point at, but for a name. */
export interface Unnamed {
  file: string;
  /** The block it is there. */
  block: number;
  kind: Exclude<RefTarget['kind'], 'other'>;
  text: string;
  start: number;
  /** As for a `RefTarget`. */
  nth?: number;
  /** Where it starts, when it is a figure beside others in that block. */
  at?: number;
  /** As for a `RefTarget`. */
  number?: string;
  under?: number;
}

/** A bibliography entry a citation can point at (issue #21). */
export interface Citation {
  key: string;
  title: string;
  /** Family names, short: "Ada", "Ada and Byron", "Ada et al.". */
  authors: string;
  year: number | null;
  /** The bibliography file it came from. */
  file: string;
}

/** How numbers from a file are written (issue #27). Nothing set writes them as the file does. */
export interface NumberStyle {
  digits?: number | null;
  percent?: boolean;
  thousands?: string | null;
}

export type ChartKind = 'column' | 'bar' | 'line' | 'points';

/** A number, table or chart taken from a data file, as the shell's `DataItem`. */
export type DataItem = { file: string; at?: string[] } & NumberStyle &
  (
    | { type: 'value'; at: string[] }
    | { type: 'cell'; column: string; row: number | string }
    /** What each copy's own row says, where there is a copy for each. */
    | { type: 'each'; column: string }
    | { type: 'table'; columns?: string[] | null; headings?: string[] | null; rows?: number | null }
    | { type: 'chart'; kind: ChartKind; x: string; y: string[]; names?: string[] | null; xTitle?: string | null; yTitle?: string | null }
  );

/** One use of live data in the source: the call, without its `#`. */
/** What a mark says of the words before it (issue #307). */
export type Entry = { type: 'index'; word: string; /** The word that it goes under. */ under?: string | null } | { type: 'glossary'; word: string; meaning: string };

/** A mark for the index or the glossary in the writing. */
export interface EntryUse {
  range: SourceRange;
  /** Null when its dialog could not write it back. */
  entry: Entry | null;
}

export interface DataUse {
  range: SourceRange;
  source: string;
  /** Missing when the call is written in a way the dialog could not write back. */
  item?: DataItem;
}

/** A footnote and its words, for changing them (issue #186). */
export interface Note {
  /** The whole call, from its `#`. */
  range: SourceRange;
  words: string;
}

/** A link in the writing: all of it in source bytes, and its address, or null when Typst works that out. */
export interface Link {
  from: number;
  to: number;
  url: string | null;
  /** An address with no words of its own. */
  bare?: boolean;
}

/** A number, table or chart as Typst draws it now. */
/** An equation as Typst draws it. The lengths are shares of the size of the words. */
export interface EquationDrawing {
  svg: string;
  width: number;
  height: number;
  /** How far it goes below the line it stands on. */
  below: number;
  /** The same as MathML, for a copy of it. */
  mathml?: string;
}

export interface DataDrawing {
  text: string;
  svg?: string;
  /** Size in points. */
  width: number;
  height: number;
  /** Why there is nothing to draw. */
  problem?: string;
}

/** How a citation reads in the editor: "Lovelace et al. 1843". */
export function citationLabel(c: Citation): string {
  return [c.authors, c.year ?? ''].filter(Boolean).join(' ') || c.key;
}

/** What the shell answers: the file's text, its blocks, its labels, and where the cursor goes. */
/** A document's settings as its form shows them; strings without quotes, sizes as Typst. */
export interface DocSettings {
  title?: string;
  author?: string;
  paper?: string;
  margin?: string;
  /** Whether the paper lies on its side, as Typst. */
  flipped?: string;
  lang?: string;
  region?: string;
  size?: string;
  /** How headings are numbered, as Typst: `"1.1"`. */
  headings?: string;
  font?: string;
  headingFont?: string;
  /** The colour of the headings and the title, as Typst has it (issue #486). */
  headingFill?: string;
  /** The sign of its bulleted lists, as Typst has it: `[–]` (issue #493). */
  bullet?: string;
  /** Typst other than a name says which font. */
  fontByHand?: boolean;
  headingFontByHand?: boolean;
  /** The space between lines and between paragraphs, as Typst. */
  leading?: string;
  spacing?: string;
  /** How far in the first line of a paragraph starts (issue #374), as Typst. */
  indent?: string;
  justify?: string;
  /** Whether long words are broken at the ends of lines, as Typst. Left out, they are where both edges line up (issue #458). */
  hyphenate?: string;
  /** The colour of the pages, as Typst. */
  fill?: string;
  /** How many columns the text is in, as Typst. */
  columns?: string;
  /** How the lines are numbered, as Typst: `"1"`. */
  lines?: string;
  /** Each main heading starts a page (issue #383), or one on the right (issue #445). */
  chapters?: 'true' | 'right';
  /** Each main heading has a line under it (issue #507). */
  ruled?: boolean;
  /** The captions of tables are above them (issue #554). */
  captionsAbove?: boolean;
  /** Whether the words of a dark cell are white (#549). */
  light?: boolean;
  /** Where the title stands, if not where lines start (issue #430). */
  titleSide?: Side;
  /** The same for the headings of each level that say (issue #438). */
  headingSides?: HeadingSides;
}

/** Where the headings of a level stand, by that level. */
export type HeadingSides = Partial<Record<number, Side>>;

/** Whether the first line of a paragraph starts further in: `1.5em`, or `(amount: 1.5em, all: true)`. */
export const isIndented = (indent: string | undefined) => /[1-9]/.test(indent ?? '');

/** Whether that is every paragraph, and not only one that follows another (issue #551). */
export const allIndented = (indent: string | undefined) => isIndented(indent) && /\ball: *true\b/.test(indent!);

/** The header, footer and page numbers (issue #197), as the shell reads them. */
/** A picture that fills the page, on all of them or on the first. */
export interface Behind {
  path: string;
  first?: boolean;
}

export interface Running {
  /** How pages are numbered, as Typst: `"1"`. */
  numbers?: string;
  top: boolean;
  side: 'left' | 'center' | 'right';
  header: string;
  footer: string;
  /** Written in Typst that is more than plain words, so the form leaves it alone. */
  headerByHand: boolean;
  footerByHand: boolean;
  /** The function that lays out the whole document, which may set all of this again. */
  look?: string;
  /** A part of the document further down sets its own. */
  later: boolean;
  /** Words across every page, such as DRAFT. */
  mark?: string;
  /** Something else is over the pages. */
  markByHand?: boolean;
  /** A line round every page (issue #428). */
  frame?: 'thin' | 'thick' | 'double';
  /** The colour of that line, such as #1f3a5f. Black without. */
  frameColour?: string;
  /** The picture behind their words, such as a letterhead (issue #471). */
  behind?: Behind;
  /** Something else is behind the words of the pages. */
  frameByHand?: boolean;
  /** The first page has no header, footer or number. */
  bareFirst?: boolean;
  /** The words are right before the number, as in Page 1. */
  beside?: boolean;
  /** The header has the main heading that each page is under (issue #445). */
  chapter?: boolean;
}

/** Whether the pages have numbers, or a template or Typst written by hand sees to that. */
export const hasNumbers = (running: Running | undefined) => !running || running.numbers !== undefined || running.look !== undefined || running.footerByHand;

/** The numbers that the pages print for one file (issue #325). */
export interface Printed {
  /** What each cross-reference prints, such as "Table 1", by how it is written: `days`, `days[Tab.]` with a word of its own, or `days(page)` for its page. */
  references: ReadonlyMap<string, string>;
  /** What stands before each heading and each caption, and at the side of each equation, in the order of the view's `counted`. Empty where nothing does. */
  headings?: readonly string[];
  figures?: readonly string[];
  equations?: readonly string[];
  /** What each table of contents lists, by how many times `#outline(` is written before it. */
  contents?: readonly (readonly ContentsLine[])[];
  /** The same for the sources, by `#bibliography(`. */
  sources?: readonly (readonly ContentsLine[])[];
}

/** A line of a table of contents, or a source in the list of them, as the pages have it. */
export interface ContentsLine {
  level: number;
  /** What stands before the words, such as "1.1", "Figure 2" or "[1]". */
  number: string;
  words: string;
  page: string;
}

export interface EditorView {
  source: string;
  blocks: BlockView[];
  targets?: RefTarget[];
  /** Where each heading and display equation begins, and each call of a figure or an equation without its `#`, as source bytes. */
  counted?: { headings: number[]; figures: number[]; equations?: number[] };
  /** The headings that have words; missing where there are none. */
  sections?: Heading[];
  /** Paragraph and character styles the document's settings declare. */
  styles?: { paragraph: Style[]; character: Style[] };
  /** Numbers, tables and charts taken from data files. */
  data?: DataUse[];
  entries?: EntryUse[];
  /** Footnotes that have words of their own. */
  notes?: Note[];
  /** The template's slots; missing for a document with no template. */
  slots?: Slot[];
  /** How numbered lists count where the file starts, where the template or the main file says (issue #257). */
  counting?: string;
  caret?: number;
  /** True when undo or redo has just stepped over a connected assistant's change (issue #50). */
  assistant?: boolean;
  /** The call of the frame just placed, as byte offsets (issue #34). */
  frame?: [number, number];
  /** Words and characters in the text a reader sees. */
  counts?: { words: number; characters: number; blocks: number; /** Which of the words are no part of the text itself. */ apart?: { headings: number; notes: number; tables: number } };
  /** The document's settings for its form (#124). */
  settings?: DocSettings;
  /** True when the pages have more than one column (issue #354). */
  columns?: boolean;
  /** What runs along the top and bottom of every page, for the same form. */
  running?: Running;
  /** What stays selected after the edit, as source bytes [from, to]. */
  selection?: [number, number];
}

/** Block kinds the person can choose for a one-line block. */
export type ChosenKind = { type: 'title' } | { type: 'paragraph' } | { type: 'heading'; level: number } | { type: 'listItem' } | { type: 'tickItem' } | { type: 'enumItem' };

/** How letters are to be. `next` goes round small letters, a capital for each word or sentence, and capitals. */
export type Case = 'next' | 'upper' | 'lower' | 'words' | 'sentences';

/** An edit, at byte offsets in the source, as the shell's `Edit` takes it. */
export type Edit =
  | { op: 'insertText'; at: number; text: string }
  /** Signs of Markdown in it mean what they do there, unless it is `plain` (issue #529). */
  | { op: 'pasteText'; at: number; text: string; plain?: boolean }
  | { op: 'pasteRich'; at: number; blocks: Rich[]; text: string }
  /** Puts in words each equation that nobody has (issue #570). */
  | { op: 'sayEquations' }
  /** What was copied in Quoin, whole. Refused where it does not fit. */
  | { op: 'pasteHeld'; at: number; held: HeldCopy }
  /** Refused when what is about to be cut could not be pasted whole. */
  | { op: 'canPaste'; held: HeldCopy }
  | { op: 'replaceText'; from: number; to: number; text: string; /** Where the cursor is, past letters just typed. */ typed?: number }
  | { op: 'replaceAll'; query: string; text: string; matchCase: boolean }
  | { op: 'setDocSetting'; rule: 'document' | 'page' | 'text' | 'heading' | 'heading text' | 'list' | 'table' | 'par' | 'par.line' | 'chapters' | 'title'; name: string; value: string | null }
  /** Has the list of references read `file`, a path from the document's folder; one is added at the end where there is none. */
  | { op: 'listBibliography'; file: string }
  /** Has the document ready for references to such things in its other files (#215). */
  | { op: 'readyReferences'; kind: 'heading' | 'equation' | 'item' | 'page' }
  /** Lets long tables in figures go on over the pages (issue #359). */
  | { op: 'longTables' }
  /** Makes real headings, lists and so on of those chosen from the `of` that were made by hand (issue #528). */
  | { op: 'makeReal'; chosen: number[]; of: number }
  | { op: 'setRunning'; numbers: string | null; top: boolean; side: Running['side']; header: string; footer: string; mark: string; frame: NonNullable<Running['frame']> | null; frameColour?: string; behind: Behind | null; bareFirst: boolean; chapter: boolean; beside: boolean }
  /** With `then`, the next edit takes its place, and one Undo takes back both. */
  | { op: 'deleteRange'; from: number; to: number; then?: boolean; pressed?: boolean }
  | { op: 'splitBlock'; at: number }
  | { op: 'breakLine'; at: number }
  | { op: 'returnInCell'; at: number }
  | { op: 'leaveList'; at: number }
  | { op: 'listInCell'; from: number; to: number; kind: ChosenKind }
  /** An empty paragraph after a figure or a frame, with the cursor in it. */
  | { op: 'startAfter'; block: number }
  /** The same after words in the middle or to one side, and the paragraph goes there too. */
  | { op: 'goOnSide'; block: number }
  | { op: 'joinWithNext'; block: number }
  | { op: 'setHeadingLevel'; block: number; level: number }
  | { op: 'setBlockKind'; block: number; kind: ChosenKind; /** Where the cursor is, which stays there in the words. */ at?: number }
  /** The same for all the blocks from `first` to `last`, with `from` to `to` selected in them. */
  | { op: 'setBlockKinds'; first: number; last: number; kind: ChosenKind; from: number; to: number }
  | { op: 'setNumbered'; block: number; on: boolean }
  /** Ticks an item off, or takes the tick off it. */
  | { op: 'setTick'; block: number; done: boolean }
  | { op: 'signHeading'; at: number }
  | { op: 'startBlock'; at: number; kind: ChosenKind }
  | { op: 'insertMarked'; at: number; text: string; mark: Dressing; on: boolean }
  /** Capitals or small letters; `word` is where the cursor is, when they are those of the word it is in (issue #385). */
  /** Takes every mark, colour and size off. `word` is as in `changeCase`. */
  | { op: 'makePlain'; from: number; to: number; word?: number }
  /** Has the words look as others do: these marks, this colour, this size and this character style, and nothing else (issue #458). `word` is as in `changeCase`. */
  | { op: 'makeAlike'; from: number; to: number; marks: Dressing[]; colour: [number, number, number] | null; size: number | null; style: string | null; word?: number }
  | { op: 'changeCase'; from: number; to: number; case: Case; word?: number }
  | { op: 'makeMarked'; from: number; to: number; mark: Dressing }
  /** Sets the words in a colour, as three numbers to 255, or back in the document's (issue #281). */
  | { op: 'colour'; from: number; to: number; colour: [number, number, number] | null }
  /** Makes the words larger or smaller than those around them, in hundredths, or the same again (issue #475). */
  | { op: 'resize'; from: number; to: number; size: number | null }
  /** Says which language the words are in, by its code, or that they are in the document's (issue #497). */
  | { op: 'sayLanguage'; from: number; to: number; language: string | null }
  | { op: 'setQuotation'; first: number; last: number; on: boolean; /** Where the cursor is. */ at: number; /** What is selected, which stays so. */ selected?: [number, number] }
  | { op: 'startQuotation'; at: number }
  | { op: 'setClauses'; block: number; /** Where the cursor is. */ at: number }
  | { op: 'setNumber'; block: number; number: number; /** Where the cursor is. */ at: number }
  | { op: 'setCounting'; block: number; sign: string; before: string; after: string; /** Where the cursor is. */ at: number }
  | { op: 'setSide'; first: number; last: number; side: Side | null; /** Where the cursor is. */ at: number; /** What is selected, which stays so. */ selected?: [number, number] }
  | { op: 'startSide'; at: number; side: Side }
  | { op: 'setQuotationSource'; block: number; words: string }
  | { op: 'makeStrong'; from: number; to: number }
  | { op: 'makeEmph'; from: number; to: number }
  | { op: 'indentItem'; block: number }
  | { op: 'outdentItem'; block: number }
  /** The same for the items from `first` to `last`, with `from` to `to` selected in them. */
  | { op: 'shiftItems'; first: number; last: number; inwards: boolean; from: number; to: number }
  | { op: 'setText'; from: number; to: number; name: string; text: string }
  | { op: 'setArg'; from: number; to: number; name: string; value: string }
  | { op: 'changeTable'; from: number; to: number; row: number; column: number; change: TableChange }
  /** The same for all the cells in `block`, or with their words. */
  | { op: 'changeCells'; from: number; to: number; block: CellBlock; change: CellsChange }
  | { op: 'markCells'; from: number; to: number; block: CellBlock; look: CellsLook }
  /** Gives a table other lines or shades (issue #416), in greys or in `colour` (issue #564). */
  | { op: 'setTableLook'; from: number; to: number; lines?: Lines; shades?: Shades; colour?: [number, number, number] | null; room?: Room }
  /** Puts a colour behind the cells in `block`, or takes it off. */
  /** New words for cells of a table, by row and column, all in one go (issue #466). */
  | { op: 'writeCells'; from: number; to: number; cells: { row: number; column: number; text: string }[] }
  | { op: 'fillCells'; from: number; to: number; block: CellBlock; colour: [number, number, number] | null }
  | { op: 'replaceLocked'; from: number; to: number; text: string }
  | { op: 'assistant'; id: number }
  | { op: 'setFrame'; from: number; to: number; x?: number; y?: number; width?: number; height?: number; rotate?: number }
  | { op: 'setFrameLook'; from: number; to: number; fill?: string; border?: { colour?: string; width?: number }; radius?: number; inset?: number; ellipse?: boolean }
  | { op: 'fillFrame'; from: number; to: number; path: string; alt: string; crop: boolean }
  | { op: 'layerFrame'; from: number; to: number; page: [number, number][]; layer: 'forward' | 'backward' | 'front' | 'back' }
  | { op: 'deleteFrame'; from: number; to: number }
  | { op: 'linkFrame'; from: number; to: number; into: [number, number]; page: [number, number][] }
  | { op: 'unlinkFrame'; from: number; to: number; rest: boolean }
  | { op: 'insertLink'; at: number; text: string; url: string }
  | { op: 'insertFootnote'; at: number; text: string }
  | { op: 'insertPicture'; at: number; path: string; alt: string; /** Where the page reads the alt text instead, so that it follows the picture (issue #286). */ altFrom?: DataItem; caption: string }
  /** Places for `people` to sign, with a line after each of `words` (issue #417). */
  | { op: 'insertSigning'; at: number; people: string[]; words: string[] }
  /** Several pictures in rows of `across` (issue #514). */
  | { op: 'insertPictures'; at: number; pictures: { path: string; alt: string }[]; across: number }
  /** A month as a table: `count` days, after `before` empty cells (issue #513). */
  | { op: 'insertPapers'; at: number; path: string; pages: number[]; wide: number[]; said: string; own: boolean; name: string | null }
  | { op: 'setPapers'; block: number; path: string; pages: number[]; wide: number[]; said: string; own: boolean; name: string | null }
  | { op: 'insertMonth'; at: number; title: string; days: string[]; before: number; count: number }
  | { op: 'insertBlanks'; at: number; lines: number }
  /** An empty box to draw or write in, `high` centimetres high (issue #483). */
  | { op: 'insertEmptyBox'; at: number; high: number }
  | { op: 'insertToRight'; at: number }
  | { op: 'dots'; from: number; to: number }
  /** What follows starts at the next stop (issue #437). */
  | { op: 'insertTab'; at: number }
  /** What is on the page goes in the middle of it, top to bottom, or back (issue #478). */
  | { op: 'pageMiddle'; at: number }
  | { op: 'stopAppendices' }
  | { op: 'startAppendices'; at: number; /** What a new heading says, where the cursor is in none. */ title: string }
  | { op: 'insertTable'; at: number; rows: number; columns: number; header: boolean; caption: string }
  | { op: 'insertContents'; at: number; /** Headings when missing. */ of?: Listed; /** Typst's own when missing, and none when empty. */ title?: string; depth?: number }
  | { op: 'setContents'; block: number; /** Missing, it lists what it did. */ of?: Listed; title?: string; depth?: number }
  | { op: 'insertEntry'; at: number; entry: Entry }
  | { op: 'setEntry'; from: number; to: number; entry: Entry }
  | { op: 'insertPageBreak'; at: number; /** Any when missing. */ next?: NextPage; restart?: Restart }
  /** A line from one side of the text to the other (issue #374). */
  | { op: 'insertColumnBreak'; at: number }
  | { op: 'insertLine'; at: number; /** Three stars, as between two scenes (issue #445). */ stars?: true }
  /** Empty space, such as `3em`, or `1fr` for what the page has left (issue #427). */
  | { op: 'insertSpace'; at: number; high: string }
  | { op: 'setSpace'; block: number; high: string }
  | { op: 'setPageBreak'; block: number; next: NextPage; /** Whether the pages after it lie on their side, where it says. */ side?: boolean; restart?: Restart }
  /** A new chapter of that name, or the document's file of that path (#207). */
  | { op: 'addChapter'; at: number; chapter: string; new: boolean; /** Lettered, as are those after it. */ appendix?: boolean }
  | { op: 'moveBlocks'; first: number; last: number; up: boolean; from: number; to: number }
  | { op: 'putInOrder'; first: number; last: number; /** From Z to A. */ down: boolean; at: number }
  | { op: 'linesToTable'; first: number; last: number }
  | { op: 'tableToLines'; from: number; to: number }
  | { op: 'turnTable'; from: number; to: number; row: number; column: number }
  | { op: 'moveSection'; block: number; place: SectionPlace }
  | { op: 'removePiece'; block: number }
  /** Code on lines of its own, or among the words (issue #506). */
  | { op: 'insertCode'; at: number; text: string; language?: string | null; lines: boolean }
  | { op: 'changeCode'; from: number; to: number; text: string; language?: string | null; lines: boolean }
  | { op: 'replaceMath'; from: number; to: number; math: string; alt?: string }
  | { op: 'insertMath'; at: number; math: string; alt?: string }
  | { op: 'insertReference'; at: number; label: string; /** What a citation says after the work, such as `p. 14`. */ words?: string; file?: string; /** What it points at, for this file to have what that needs. */ ready?: 'heading' | 'equation' | 'item' | 'page'; /** Says the page that is on, not what it is (issue #533). */ page?: boolean; /** The block of this file that becomes `label`, having no name yet. */ names?: number; /** As for `addLabel`'s `at`. */ namesAt?: number }
  | { op: 'makeLink'; from: number; to: number; url: string; typed?: number }
  | { op: 'setNote'; from: number; to: number; text: string }
  | { op: 'pointReference'; from: number; to: number; label: string; /** Left out, the words after it stay. */ words?: string; file?: string; ready?: 'heading' | 'equation' | 'item' | 'page'; /** Left out, it goes on saying the page, or what is there. */ page?: boolean; names?: number; namesAt?: number }
  | { op: 'setLink'; from: number; to: number; url: string }
  | { op: 'removeLink'; from: number; to: number }
  | { op: 'putBeside'; block: number }
  | { op: 'changeRow'; from: number; to: number; change: RowChange }
  | { op: 'addLabel'; block: number; name: string; /** Where the figure starts, for one beside others. */ at?: number }
  | { op: 'setParagraphStyle'; block: number; /** The last of several. */ last?: number; style: string | null; /** What is selected, which stays so. */ selected?: [number, number]; /** Once round all of them, or off the box that `block` is in or an end of (issue #454). */ around?: true }
  | { op: 'setCharacterStyle'; from: number; to: number; style: string }
  | { op: 'clearCharacterStyle'; at: number }
  | { op: 'insertData'; at: number; item: DataItem; caption?: string; alt?: string }
  | { op: 'replaceData'; from: number; to: number; item: DataItem }
  | { op: 'openSlot'; name: string }
  | { op: 'textToSlot'; name: string; text: string }
  | { op: 'pictureToSlot'; name: string; file: string }
  /** Changes a picture's file, alt text, width (empty for its own size) or side. What is left out stays (issue #276). */
  | { op: 'setPicture'; from: number; to: number; path?: string; alt?: string; width?: string; stands?: Stands; across?: boolean }
  /** Has the table at `from..to` run across all the columns of the page, or stay in one (issue #354). */
  | { op: 'addCaption'; from: number; to: number }
  | { op: 'takeCaption'; from: number; to: number }
  /** Gives a picture this caption, or none when it is empty (issue #420). */
  | { op: 'setCaption'; from: number; to: number; text: string }
  | { op: 'oneCaption'; block: number; on: boolean }
  | { op: 'setAcross'; from: number; to: number; across: boolean }
  /** Makes changes from a reviewed Word file, as the shell gave them (issue #278). */
  | { op: 'takeChanges'; takes: unknown[] }
  | { op: 'moveToSlot'; from: number; to: number; name: string }
  | { op: 'undo' }
  | { op: 'redo' };

/** A picture or chart, as its card and the alt text dialog need it. */
export interface Picture {
  /** The call the alt text goes on: `image(...)`, or a chart's `#figure(...)`. */
  call: SourceRange;
  path: string;
  /** Which page of a PDF it is, where it says. */
  page?: number;
  /** The alt text, or null when there is none. */
  alt: string | null;
  /** The live data its alt text is read from, so that it changes with the picture (issue #286). */
  altFrom?: SourceRange;
  /** How wide it was made and where it stands, for a picture that can be changed so (issue #276). */
  look?: PictureLook;
  /**
   * What its caption says, for one among words, such as in an item of a list
   * (issue #420). Missing where the caption is written on the page, and null
   * where it has more in it than plain words.
   */
  caption?: string | null;
}

export type Stands = 'left' | 'middle' | 'right';

export interface PictureLook {
  /** As Typst: `50%` of the text, or `6cm`. Null for its own size. */
  width: string | null;
  stands: Stands;
  /** With a caption or a name it is a figure, which stays in the middle. */
  fixed: boolean;
  /** Whether it runs across all the columns of the page; missing where there is one. */
  across?: boolean;
  /** It is next to others, and as wide as they leave it. */
  beside?: boolean;
  /** It is on a line of words, as a letter is, so it has no side (issue #420). */
  onLine?: boolean;
}

/** Where a picture is among those side by side (issue #370). One alone is the first of one. */
export interface RowPlace {
  nth: number;
  of: number;
  /** The picture above it could have it at its side. */
  joins: boolean;
}

/** The picture whose caption the cursor is in. */
export interface PicturePlace extends RowPlace {
  block: number;
  /** The `image(...)` or `data-chart(...)`. */
  call: SourceRange;
  /** Where its `figure(...)` starts. */
  figure: number;
  /** Its name, for references to it. */
  label: string | null;
  /** What its caption says. */
  words: string;
}

/** What to do with one picture of a row. */
export type RowChange = 'left' | 'right' | 'out' | 'remove';

/** What can be done to a table from the cell the cursor is in. */
export type TableChange =
  | 'rowAbove'
  | 'rowBelow'
  | 'deleteRow'
  | 'rowUp'
  | 'rowDown'
  | 'copyRow'
  | 'columnBefore'
  | 'columnAfter'
  | 'deleteColumn'
  | 'columnLeft'
  | 'columnRight'
  | 'header'
  | 'mergeRight'
  | 'mergeDown'
  | 'split'
  | 'alignLeft'
  | 'alignCentre'
  | 'alignRight'
  | 'sortUp'
  | 'sortDown'
  | 'wide'
  | 'fit'
  | 'suit'
  | 'even';

/** A block of a table's cells: its first and last row and its first and last column. */
export interface CellBlock {
  rows: [number, number];
  columns: [number, number];
}

/** What can be done to a block of cells. */
export type CellsChange = 'clear' | 'merge' | 'rowsAbove' | 'rowsBelow' | 'columnsBefore' | 'columnsAfter' | 'deleteRows' | 'deleteColumns' | 'alignLeft' | 'alignCentre' | 'alignRight' | 'turnUp' | 'turnDown' | 'upright';

/** What the words in a block of cells are to look like. */
export type CellsLook = { type: 'mark'; mark: Dressing } | { type: 'colour'; colour: [number, number, number] | null } | { type: 'size'; size: number | null } | { type: 'language'; language: string | null } | { type: 'plain' };

/** Where a table cell sits, for the table controls. */
export interface CellPlace {
  /** The `table(...)` call. */
  table: SourceRange;
  /** The block it is in, with its caption and name. */
  block: number;
  /** Its first row and column, counted from 0 down the whole table with the header first. */
  row: number;
  column: number;
  /** How many columns and rows it covers. */
  span: number;
  deep: number;
  /** The part of the table it is in, by its first row and the one after its last. */
  part: { name: 'header' | 'body' | 'footer'; from: number; to: number };
  rows: number;
  columns: number;
  /** The `columns:` value as written. */
  widths: string | null;
  /** The side its words stand at, when the table or the cell says. */
  side: Side | null;
  /** Whether the table has a header row. */
  hasHeader: boolean;
  /** The lines and shades of the table. */
  lines: LinesNow;
  shades: Shades | 'own';
  /** What those are in, where it isn't grey, as `#1f3a5f` (issue #564). */
  tint: string | null;
  /** How much room its words have over and under them. */
  room: Room | 'own';
  /** The colour behind this cell, when it has one of its own. */
  behind: string | null;
  /** Its words are on their side (issue #542). */
  turned: Turned | null;
  /** It has no caption, and could have one (issue #372). */
  bare: boolean;
  /** Whether it runs across all the columns of the page; missing where there is one. */
  across?: boolean;
}

/** One setting of a layout call, such as a block's `fill`. */
export interface FrameSetting {
  name: string;
  /** The value as written, or null when it is Typst the editor leaves alone. */
  source: string | null;
  range: SourceRange;
}

/** The layout call the cursor is in, for the frame controls (issue #58). */
export interface FramePlace {
  /** The call, `#` included. */
  call: SourceRange;
  callee: string;
  settings: FrameSetting[];
  /** Whole paragraphs set to one side or in the middle, which `#align` with nothing more to it does (issue #226). */
  side?: Side;
}

/** Where paragraphs are set. */
export type Side = 'left' | 'center' | 'right';
export const SIDE_WORDS: Record<Side, string> = { left: 'On the left', center: 'Centred', right: 'On the right' };
const SIDES: Record<string, Side> = { left: 'left', start: 'left', center: 'center', right: 'right', end: 'right' };

/** Whether a frame holds paragraphs that read as part of the text: a quotation, or some set to one side. */
export const inText = (frame: FramePlace | undefined) => frame?.callee === 'quote' || frame?.side !== undefined;

/** What a frame's tag calls each layout call. */
const FRAME_WORDS: Record<string, string> = { block: 'Block', box: 'Box', grid: 'Grid', columns: 'Columns', place: 'Placed', stack: 'Stack', pad: 'Padding', align: 'Aligned', frame: 'Frame on the page', quote: 'Quotation' };

/** Layout calls drawn as a frame whose content is edited in place (issue #58). */
export const FRAME_CALLS = ['block', 'box', 'grid', 'columns', 'place', 'stack', 'pad', 'align'];

/** Calls that only change how their words look, and the element each is drawn as. */
const DRESS: Record<string, string> = { underline: 'u', strike: 's', highlight: 'mark', smallcaps: 'span', sub: 'sub', super: 'sup' };

/** Where a picture is among others, as attributes that compare as they are. */
const rowAttrs = { nth: { default: 0 }, of: { default: 1 }, joins: { default: false }, /** It has no caption (issue #372). */ bare: { default: false }, /** It shares one with those next to it (issue #373). */ shares: { default: false } };

/** What the card of a picture or a chart offers to do with it and those next to it, each with its words. */
export function cardActions(n: PMNode): [action: 'caption' | 'words' | 'beside' | 'left' | 'out', words: string][] {
  const { nth, of, joins, bare, shares, plain } = n.attrs as RowPlace & { bare: boolean; shares: boolean; plain?: boolean };
  if (shares) return [];
  if (n.type.name === 'shot') return bare ? [['words', 'Add a caption']] : plain ? [['words', 'Change caption']] : [];
  return [...(bare ? [['caption', 'Add a caption'] as const] : []), ...(joins ? [['beside', 'Put beside the one above'] as const] : []), ...(nth > 0 ? [['left', 'Move left'] as const] : []), ...(of > 1 ? [['out', 'Take out of the row'] as const] : [])].map(([a, w]) => [a, w]);
}

const blockAttrs = { index: { default: 0 }, from: { default: 0 }, to: { default: 0 } };

/** What a copy of a chip needs that it does not show (issue #206): where a reference points, and what a footnote says. */
function copyOf(chip: PMNode): Record<string, string | undefined> {
  const { kind, target, words, note } = chip.attrs as Record<string, string | null>;
  if (kind === 'footnote') return { 'data-words': note ?? undefined };
  if (kind === 'entry') return { 'data-entry': note ?? undefined };
  if (kind === 'cite') return { 'data-target': target ?? undefined, 'data-words': words ?? undefined, 'data-form': note ?? undefined };
  return kind === 'ref' ? { 'data-target': target ?? undefined, 'data-words': words ?? undefined, 'data-form': note ?? undefined } : {};
}

/** The code a chip stands for, or null for another. The Typst that makes a cell has no language, not even an empty one. */
export function codeIn(chip: PMNode): Code | null {
  const { from, to, label, kind, target, note } = chip.attrs as { from: number; to: number } & Record<string, string | null>;
  if (chip.type.name !== 'chip' || kind !== 'raw' || target === null) return null;
  return { range: { start: from, end: to }, text: label ?? '', language: target || null, lines: note === 'lines' };
}

/** Code in the writing, and what it is written in, if it says (issue #506). */
export interface Code {
  range: SourceRange;
  text: string;
  language: string | null;
  lines: boolean;
}

/** What is a stretch of code by the backtick before `pos` and the one it goes with, both among plain words. */
export function codeBefore(doc: PMNode, pos: number): { from: number; to: number; text: string } | null {
  const $pos = doc.resolve(pos);
  if (!$pos.parent.inlineContent) return null;
  const words = $pos.parent.textBetween(0, $pos.parentOffset, undefined, '\ufffc');
  const found = /(?:^|[^`\\])`([^`\ufffc\s](?:[^`\ufffc]*[^`\ufffc\s])?)`$/.exec(words);
  if (!found) return null;
  return { from: pos - found[1]!.length - 2, to: pos, text: found[1]! };
}

/** What a few letters stand for, once they are typed (issue #510). */
export interface Swap {
  typed: string;
  becomes: string;
}

/** What ends a word as it is typed. */
export const ENDS = /[\s.,;:!?)\]”"]/g;

/** The letters before `pos` that stand for something, and what. With a capital at their start it gets one too. */
export function swapBefore(doc: PMNode, pos: number, swaps: readonly Swap[]): { from: number; to: number; text: string } | null {
  if (swaps.length === 0) return null;
  const $pos = doc.resolve(pos);
  if (!$pos.parent.inlineContent) return null;
  const words = $pos.parent.textBetween(0, $pos.parentOffset, undefined, '\ufffc');
  const last = /[^\s\ufffc]*$/.exec(words)![0].replace(/^[([“‘"']+/, '');
  if (!last) return null;
  const from = pos - last.length;
  if (doc.rangeHasMark(from, pos, schema.marks['link']!)) return null;
  const same = swaps.find((s) => s.typed === last);
  if (same) return { from, to: pos, text: same.becomes };
  const small = last[0]!.toLowerCase() + last.slice(1);
  const found = small === last ? undefined : swaps.find((s) => s.typed === small);
  return found ? { from, to: pos, text: found.becomes[0]!.toUpperCase() + found.becomes.slice(1) } : null;
}

/** What a chip is in a copy as plain words. */
export function chipText(chip: PMNode): string {
  const { kind, label, note } = chip.attrs as Record<string, string>;
  if (kind === 'linebreak' || kind === 'parbreak') return '\n';
  // As the pages have it: no brackets round a year alone, nor round authors in the sentence.
  if (kind === 'cite') return note ? label! : `(${label!})`;
  // As other apps write them, or the words at both sides would run together.
  if (kind?.startsWith('gap')) return '\t';
  if (kind?.startsWith('blank')) return '____________';
  return ['raw', 'link', 'math', 'ref', 'data', 'fixed-text'].includes(kind!) ? label! : '';
}

/** Puts Typst's drawing of the person's own document in `el`. It holds no script; a link in it would take the window away. */
function drawIn(el: HTMLElement, svg: string) {
  el.innerHTML = svg;
  for (const a of el.querySelectorAll('a')) {
    a.removeAttribute('href');
    a.removeAttribute('xlink:href');
  }
}

/** Puts the drawing of an equation in `el`, as big as the words around it. */
export function drawEquationIn(el: HTMLElement, drawn: EquationDrawing) {
  drawIn(el, drawn.svg);
  const svg = el.querySelector('svg');
  if (!svg) return;
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('width', `${drawn.width}em`);
  svg.setAttribute('height', `${drawn.height}em`);
  svg.style.verticalAlign = `${-drawn.below}em`;
}

/** An equation, or a table or code in an item, as the pages show it (issues #291, #423). A copy of it holds its source, as `toDOM` has it. */
export function drawnEquation(chip: PMNode): HTMLElement {
  const { drawn, label, target, title, ownLine, number } = chip.attrs as { drawn: EquationDrawing; label: string; target: string | null; title: string | null; ownLine: boolean; number: string | null };
  const el = document.createElement('span');
  const { kind, words } = chip.attrs as { kind: string; words: string | null };
  el.className = `q-chip q-chip-math q-drawn${ownLine ? ' q-own-line' : ''}${kind === 'math' ? '' : ' q-drawn-piece'}`;
  el.contentEditable = 'false';
  el.title = title ?? label;
  el.setAttribute('role', 'img');
  el.setAttribute('aria-label', number ? `${target ?? label} ${number}` : (target ?? words ?? label));
  if (number) el.dataset['number'] = number;
  drawEquationIn(el, drawn);
  return el;
}

const SIGNS: Readonly<Record<string, string>> = { tick: '☐', done: '☑', heading: '' };

export const schema = new Schema({
  nodes: {
    doc: { content: 'block+' },
    paragraph: {
      group: 'block',
      content: 'inline*',
      attrs: { ...blockAttrs, style: { default: null }, title: { default: false }, side: { default: null }, prompt: { default: false }, level: { default: null } },
      toDOM: (n) => {
        if (n.attrs['title']) return ['p', { class: 'q-block q-paragraph q-title', role: 'heading', 'aria-level': '1', style: n.attrs['side'] ? `text-align: ${n.attrs['side'] as Side}` : undefined }, 0];
        if (n.attrs['prompt']) {
          const level = n.attrs['level'] as number | null;
          const tag = level === null ? 'p' : `h${level}`;
          return [tag, { class: `q-block ${level === null ? 'q-paragraph' : 'q-heading'} q-prompt`, 'aria-description': 'What to write here. What you type takes its place.' }, 0];
        }
        const style = n.attrs['style'] as string | null;
        return ['p', style ? { class: 'q-block q-paragraph q-styled', 'data-style': style } : { class: 'q-block q-paragraph' }, 0];
      },
    },
    heading: {
      group: 'block',
      content: 'inline*',
      attrs: { ...blockAttrs, level: { default: 1 }, before: { default: null } },
      // The role is said again, because WebKit leaves an editable page's own headings out of what it tells a screen reader.
      toDOM: (n) => [`h${Math.min(6, n.attrs['level'] as number)}`, { class: 'q-block q-heading', role: 'heading', 'aria-level': String(n.attrs['level']), 'data-before': (n.attrs['before'] as string | null) ?? undefined }, 0],
    },
    item: {
      group: 'block',
      content: 'inline*',
      attrs: { ...blockAttrs, depth: { default: 0 }, marker: { default: 'bullet' }, number: { default: null } },
      toDOM: (n) => ['p', { class: `q-block q-item q-${n.attrs['marker'] as string}`, 'data-number': (n.attrs['number'] as string | null) ?? undefined, 'data-depth': String(n.attrs['depth']), style: `--q-in: ${1.5 + 1.5 * (n.attrs['depth'] as number)}em` }, 0],
    },
    fixed: {
      group: 'block',
      atom: true,
      selectable: true,
      attrs: { ...blockAttrs, label: { default: '' }, comment: { default: false }, setting: { default: false } },
      toDOM: (n) => [
        'div',
        { class: n.attrs['comment'] ? 'q-block q-fixed q-comment' : 'q-block q-fixed', 'data-setting': n.attrs['setting'] ? '' : undefined, contenteditable: 'false', title: n.attrs['comment'] ? 'A comment. Edit it in the Typst view.' : BY_ITSELF },
        ['span', { class: 'q-chip' }, n.attrs['label'] as string],
      ],
    },
    // A table of contents, a page break (issue #199), a chapter (#207) or a line across the
    // page (#374), drawn as what it is: the pages show the headings and the new page.
    piece: {
      group: 'block',
      atom: true,
      selectable: true,
      attrs: { ...blockAttrs, name: { default: 'pagebreak' }, label: { default: '' }, detail: { default: null }, /** Of empty space. */ high: { default: null }, /** Of a table of contents: its lines, as JSON. */ lines: { default: null }, /** Of pages of a PDF (issue #531): its path, and which. */ papers: { default: null }, /** How many more there are than are drawn. */ more: { default: 0 }, title: { default: 'Click to change it or take it out.' } },
      toDOM: (n) => {
        if (n.attrs['name'] === 'line') return ['div', { class: 'q-block q-piece q-piece-line', contenteditable: 'false', role: 'separator', 'aria-label': n.attrs['label'] as string, title: 'A line across the page. To take it out, click it and press Delete.' }];
        const detail = n.attrs['detail'] as string | null;
        const high = n.attrs['high'] as string | null;
        const label = ['span', { class: 'q-piece-label' }, n.attrs['label'] as string];
        return ['div', { class: `q-block q-piece q-piece-${n.attrs['name'] as string}`, contenteditable: 'false', title: n.attrs['title'] as string, ...(high ? { style: `height: ${high.endsWith('fr') ? '6em' : high}` } : {}) }, label, ...(detail ? [['span', { class: 'q-piece-detail' }, detail]] : []), ...(n.attrs['lines'] ? [drawnContents(JSON.parse(n.attrs['lines'] as string) as ContentsLine[])] : [])];
      },
    },
    // Where a box round several blocks starts, or ends (issue #454). What it
    // holds is the blocks between the two.
    edge: {
      group: 'block',
      atom: true,
      selectable: true,
      attrs: { ...blockAttrs, starts: { default: true }, style: { default: '' }, label: { default: '' } },
      toDOM: (n) => {
        const { starts, style, label } = n.attrs as { starts: boolean; style: string; label: string };
        const kept = style === KEPT;
        const columns = partColumns(style) > 0;
        const said = kept || columns ? `${starts ? 'What follows' : 'What comes before'} is ${columns ? label.toLowerCase() : 'kept on one page'}` : `${label}: ${starts ? 'the box starts here' : 'the box ends here'}`;
        const title = kept ? 'The edge of what is kept on one page. To let it run over two, click here and press Delete.' : columns ? 'The edge of what is in columns on the pages. To take it out of them, click here and press Delete.' : 'The edge of a box. To take the box off, click here and press Delete.';
        return ['div', { class: `q-block q-edge ${starts ? 'q-edge-start' : 'q-edge-end'}`, 'data-box': style, contenteditable: 'false', role: 'separator', 'aria-label': said, title }, ...(starts ? [['span', { class: 'q-edge-label', 'aria-hidden': 'true' }, label]] : [])];
      },
    },
    // Where one of the template's slots starts (issue #30): its name, and
    // what goes in it while it is empty. What it holds is the blocks after.
    slot: {
      group: 'block',
      atom: true,
      selectable: false,
      attrs: { ...blockAttrs, name: { default: '' }, label: { default: '' }, hint: { default: null }, /** It is for a picture and no words. */ picture: { default: false } },
      toDOM: (n) => {
        const hint = n.attrs['hint'] as string | null;
        const label = ['span', { class: 'q-slot-label' }, n.attrs['label'] as string];
        return ['div', { class: 'q-block q-slot', contenteditable: 'false', 'data-slot': n.attrs['name'] as string }, label, ...(hint ? [['span', { class: 'q-slot-hint' }, hint]] : []), ...(hint && n.attrs['picture'] ? [['button', { type: 'button', class: 'q-slot-action', 'data-action': 'fill', 'data-name': n.attrs['name'] as string }, 'Add a picture']] : [])];
      },
    },
    // A figure, or a picture or table standing alone: a card holding its
    // body and, for a figure, its caption.
    figure: {
      group: 'block',
      content: '(picture | table | data | several) caption?',
      attrs: { ...blockAttrs, label: { default: null } },
      toDOM: (n) => ['figure', { class: 'q-block q-figure', 'data-label': (n.attrs['label'] as string | null) ?? undefined }, 0],
    },
    // Pictures side by side, each a card of its own (issue #370).
    pictures: {
      group: 'block',
      content: 'figure+',
      attrs: { ...blockAttrs, columns: { default: 2 } },
      toDOM: (n) => ['div', { class: 'q-block q-pictures', role: 'group', 'aria-label': 'Pictures side by side', style: `grid-template-columns: repeat(${n.attrs['columns'] as number}, minmax(0, 1fr))` }, 0],
    },
    // Pictures under one caption (issue #373).
    several: {
      content: 'picture+',
      attrs: { columns: { default: 2 } },
      toDOM: (n) => ['div', { class: 'q-several', role: 'group', 'aria-label': 'Pictures under one caption', style: `grid-template-columns: repeat(${n.attrs['columns'] as number}, minmax(0, 1fr))` }, 0],
    },
    picture: {
      atom: true,
      selectable: true,
      attrs: { from: { default: 0 }, to: { default: 0 }, path: { default: '' }, page: { default: null }, alt: { default: null }, width: { default: null }, stands: { default: 'middle' }, ...rowAttrs },
      toDOM: (n) => {
        const alt = n.attrs['alt'] as string | null;
        return [
          'div',
          { class: 'q-picture', contenteditable: 'false' },
          ['span', { class: 'q-picture-file' }, n.attrs['path'] as string],
          alt
            ? ['span', { class: 'q-picture-alt' }, ['span', { class: 'q-picture-tag' }, 'Alt text'], ` ${alt}`]
            : ['span', { class: 'q-picture-alt q-picture-missing' }, 'No alt text. Readers who cannot see the picture get nothing.'],
          ['button', { type: 'button', class: 'q-picture-action', 'data-action': 'alt', 'data-from': String(n.attrs['from']), 'data-to': String(n.attrs['to']) }, alt ? 'Change alt text' : 'Add alt text'],
        ];
      },
    },
    table: {
      content: 'row+',
      attrs: { from: { default: 0 }, to: { default: 0 }, columns: { default: 1 }, lines: { default: 'document' }, room: { default: 'document' }, widths: { default: null }, stands: { default: 'left' } },
      // Seven columns or more get smaller letters, so that words fit whole in them.
      toDOM: (n) => ['div', { class: `q-table q-lines-${n.attrs['lines'] as string} q-room-${n.attrs['room'] as string}${(n.attrs['columns'] as number) > 6 ? ' q-table-many' : ''}`, role: 'table', style: columnsStyle(widthsOf(n.attrs as { widths: string | null; columns: number }), n.attrs['stands'] as Stands) }, 0],
    },
    // Only there so that a screen reader can say which row and column the cursor is in (issue #265).
    row: { content: 'cell+', toDOM: () => ['div', { class: 'q-row', role: 'row' }, 0] },
    cell: {
      content: 'inline*',
      attrs: { from: { default: 0 }, to: { default: 0 }, header: { default: false }, row: { default: 0 }, column: { default: 0 }, span: { default: 1 }, deep: { default: 1 }, side: { default: null }, behind: { default: null }, edges: { default: '' }, turned: { default: null } },
      toDOM: (n) => {
        const { header, row, column, span, deep, side, behind, edges, turned } = n.attrs as { header: boolean; row: number; column: number; span: number; deep: number; side: Side | null; behind: string | null; edges: string; turned: Turned | null };
        // Said outright, since a cell over several rows leaves no gap for the web view to go by.
        const style = `grid-area: ${row + 1} / ${column + 1} / span ${deep} / span ${span}${side ? `; text-align: ${side}` : ''}${behind ? `; --behind: ${behind}` : ''}`;
        const wide = { ...(span > 1 ? { 'aria-colspan': String(span) } : {}), ...(deep > 1 ? { 'aria-rowspan': String(deep) } : {}) };
        return ['div', { class: `q-cell${header ? ' q-cell-header' : ''}${row === 0 ? ' q-cell-first' : ''}${column % 2 === 1 ? ' q-cell-odd' : ''}${behind ? ` q-cell-behind${isDark(behind) ? ' q-cell-dark' : ''}` : ''}${edges.replace(/\w+/g, ' q-edge-$&').replace(/ +/g, ' ')}`, role: header ? 'columnheader' : 'cell', style, ...wide }, turned ? ['div', { class: `q-turned-${turned}` }, 0] : 0];
      },
    },
    // A table or chart drawn from a data file (issue #27), as Typst draws it.
    data: {
      atom: true,
      selectable: true,
      attrs: { from: { default: 0 }, to: { default: 0 }, chart: { default: false }, file: { default: '' }, svg: { default: null }, words: { default: '' }, problem: { default: null }, altOn: { default: null }, alt: { default: null }, ...rowAttrs },
      toDOM: (n) => {
        const chart = n.attrs['chart'] as boolean;
        const svg = n.attrs['svg'] as string | null;
        const problem = n.attrs['problem'] as string | null;
        const alt = n.attrs['alt'] as string | null;
        const file = n.attrs['file'] as string;
        const card = document.createElement('div');
        card.className = 'q-data';
        card.contentEditable = 'false';
        const drawn = document.createElement('div');
        if (svg) {
          drawn.className = 'q-data-drawing';
          drawn.setAttribute('role', 'img');
          drawn.setAttribute('aria-label', `${chart ? 'Chart' : 'Table'} from ${file}. ${alt ?? (n.attrs['words'] as string)}`);
          drawIn(drawn, svg);
        } else {
          drawn.className = problem ? 'q-data-problem' : 'q-data-waiting';
          drawn.textContent = problem ?? `Drawing ${file}…`;
        }
        card.append(drawn);
        const foot = document.createElement('div');
        foot.className = 'q-data-foot';
        const from = document.createElement('span');
        from.className = 'q-picture-tag';
        from.textContent = `From ${file}`;
        foot.append(from);
        const button = (words: string, action: string, at: number) => {
          const b = document.createElement('button');
          b.type = 'button';
          b.className = 'q-picture-action';
          b.dataset['action'] = action;
          b.dataset['from'] = String(at);
          b.textContent = words;
          b.setAttribute('aria-label', `${words}: ${file}`);
          foot.append(b);
        };
        button(chart ? 'Change chart' : 'Change table', 'data', n.attrs['from'] as number);
        const altOn = n.attrs['altOn'] as number | null;
        if (altOn !== null) button(alt ? 'Change alt text' : 'Add alt text', 'alt', altOn);
        for (const [action, words] of cardActions(n)) button(words, action, n.attrs['from'] as number);
        card.append(foot);
        return card;
      },
    },
    caption: {
      content: 'inline*',
      attrs: { from: { default: 0 }, to: { default: 0 }, before: { default: null } },
      toDOM: (n) => ['figcaption', { class: 'q-caption', 'data-before': (n.attrs['before'] as string | null) ?? undefined }, 0],
    },
    // A layout call such as a block or a grid (issue #58): a frame naming
    // the call, around each piece of content it holds.
    frame: {
      group: 'block',
      content: 'part+',
      attrs: { ...blockAttrs, callee: { default: 'block' }, columns: { default: 1 }, filled: { default: false }, side: { default: null } },
      toDOM: (n) => [
        'div',
        { class: `q-block q-frame q-frame-${n.attrs['callee'] as string}${n.attrs['side'] ? ` q-side q-side-${n.attrs['side'] as string}` : ''}` },
        ['div', { class: 'q-frame-tag', contenteditable: 'false' }, `${SIDE_WORDS[n.attrs['side'] as Side] ?? FRAME_WORDS[n.attrs['callee'] as string] ?? (n.attrs['callee'] as string)}${n.attrs['filled'] ? ', filled with text from another frame' : ''}`],
        ['div', { class: 'q-frame-parts', style: `grid-template-columns: repeat(${n.attrs['columns'] as number}, minmax(0, 1fr))` }, 0],
      ],
    },
    part: {
      content: 'inline*',
      // `source` says who or what a quotation is from.
      attrs: { from: { default: 0 }, to: { default: 0 }, source: { default: false } },
      toDOM: (n) => ['div', { class: n.attrs['source'] ? 'q-part q-quote-source' : 'q-part' }, 0],
    },
    text: { group: 'inline' },
    // A picture among words, such as in an item of a list or a cell (issue #420).
    shot: {
      group: 'inline',
      inline: true,
      atom: true,
      selectable: true,
      attrs: { from: { default: 0 }, to: { default: 0 }, path: { default: '' }, page: { default: null }, alt: { default: null }, width: { default: null }, stands: { default: 'middle' }, /** Its caption, with the number the pages print. */ caption: { default: null }, /** That caption is plain words. */ plain: { default: false }, /** It is as a letter on the line. */ within: { default: false }, ...rowAttrs },
      toDOM: (n) => ['span', { class: 'q-picture q-shot', contenteditable: 'false' }, n.attrs['path'] as string],
    },
    // What an item of a list in a cell starts with (issue #441), or a heading there: its number, if the pages print one.
    sign: {
      group: 'inline',
      inline: true,
      atom: true,
      selectable: false,
      attrs: { from: { default: 0 }, to: { default: 0 }, marker: { default: 'bullet' }, number: { default: null }, depth: { default: 0 } },
      toDOM: (n) => ['span', { class: `q-sign q-sign-${n.attrs['marker'] as string}`, contenteditable: 'false' }, (n.attrs['number'] as string | null) ?? SIGNS[n.attrs['marker'] as string] ?? '•'],
    },
    chip: {
      group: 'inline',
      inline: true,
      atom: true,
      attrs: { from: { default: 0 }, to: { default: 0 }, label: { default: '' }, kind: { default: 'chip' }, title: { default: null }, target: { default: null }, words: { default: null }, note: { default: null }, drawn: { default: null }, ownLine: { default: false }, number: { default: null }, /** Of the list of sources: what is in it, as JSON. */ lines: { default: null } },
      toDOM: (n) => ['span', { ...copyOf(n), class: `q-chip q-chip-${n.attrs['kind'] as string}${n.attrs['kind'] === 'raw' && n.attrs['ownLine'] ? ' q-code-lines' : ''}${n.attrs['kind'] === 'label' && n.attrs['note'] ? ' q-chip-note-name' : ''}${n.attrs['lines'] ? ' q-sources' : ''}`, contenteditable: 'false', title: (n.attrs['title'] as string | null) ?? undefined }, n.attrs['label'] as string, ...(n.attrs['lines'] ? [drawnContents(JSON.parse(n.attrs['lines'] as string) as ContentsLine[])] : [])],
    },
  },
  marks: {
    // The line of a list in a cell that words are in, or the heading, whose level is its `depth`. First, so that it is around the others.
    line: {
      attrs: { from: { default: 0 }, depth: { default: 0 }, marker: { default: 'bullet' }, number: { default: null } },
      toDOM: ({ attrs: { marker, depth } }) => (marker === 'heading' ? ['span', { class: `q-line q-line-heading q-line-h${depth as number}`, role: 'heading', 'aria-level': String(depth) }, 0] : ['span', { class: 'q-line', style: `margin-inline-start: ${1.3 + 1.3 * (depth as number)}em` }, 0]),
    },
    strong: { toDOM: () => ['strong', 0] },
    emph: { toDOM: () => ['em', 0] },
    // A character style the template declares, such as #term[...].
    cstyle: {
      attrs: { name: { default: '' } },
      excludes: '',
      toDOM: (m) => ['span', { class: 'q-cstyle', 'data-style': m.attrs['name'] as string }, 0],
    },
    // Words that link somewhere (issue #186). Not an <a>: a click puts the
    // cursor in the words, and nothing here may take the window elsewhere.
    link: {
      attrs: { from: { default: 0 }, to: { default: 0 }, url: { default: null } },
      excludes: '',
      toDOM: (m) => {
        const url = m.attrs['url'] as string | null;
        return ['span', { class: 'q-link', role: 'link', 'data-url': url ?? undefined, title: url ? `A link to ${url}. Choose Link to change it.` : 'A link to a place in the document.' }, 0];
      },
    },
    // Words Typst underlines, strikes out, raises and so on.
    dress: {
      attrs: { name: { default: '' }, colour: { default: null }, /** As a style sheet has it. */ size: { default: null }, /** The code of the language its words say they are in (issue #497). */ lang: { default: null } },
      excludes: '',
      toDOM: (m) => {
        const { name, colour, size, lang } = m.attrs as { name: string; colour: string | null; size: string | null; lang: string | null };
        const given = colour ? { style: `color: ${colour}` } : size ? { style: `font-size: ${size}` } : lang ? { lang, title: `These words are in ${languageName(lang)}.` } : {};
        return [DRESS[name] ?? 'span', { class: `q-dress-${name}`, ...given }, 0];
      },
    },
  },
});

/** One stretch of a block: text that maps byte for byte, or an atom. */
interface Run {
  /** ProseMirror positions. */
  pmFrom: number;
  pmTo: number;
  src: SourceRange;
  /** Text that equals its source, so any offset inside maps straight across. */
  exactText?: string;
  /** Where what is typed goes at the start of a link's first run: before the link, not into it. */
  before?: number;
  /** The same at the end of its last run: after the link. */
  after?: number;
  /** It is the sign of an item in a cell. */
  sign?: true;
}

/**
 * One stretch of text the person types in: a paragraph, heading or list
 * item (`block`), a figure's caption or a table cell.
 */
export interface BlockMap {
  /** The block's index in the shell's view, for block edits. */
  index: number;
  kind: BlockKind;
  /** How deep a list item is nested, from 0. */
  depth?: number;
  role: 'block' | 'caption' | 'cell' | 'part';
  /** ProseMirror positions of the content. */
  pmFrom: number;
  pmTo: number;
  src: SourceRange;
  /** Where typing goes when there is no text yet. */
  empty: number;
  runs: Run[];
  editable: boolean;
  cell?: CellPlace;
  frame?: FramePlace;
  /** The picture that a caption is for. */
  picture?: PicturePlace;
  /** What a caption is for: the call that shows the picture, table or chart. */
  captions?: SourceRange;
  /** It is for several pictures (issue #373). */
  shared?: true;
  /** A paragraph's style (issue #17). */
  style?: string;
  /** It is the title of the document, on the page. */
  title?: true;
  /** Where the title stands, if not where lines start (issue #430). */
  side?: Side;
  /** It says what to write here, until something is written (issue #363). */
  prompt?: true;
  /** The level of the heading that it is for. */
  promptLevel?: number;
  /**
   * An empty paragraph: the blank line Enter leaves at the end of a block,
   * which Typst reads as nothing until something is typed there. Deleting
   * it takes out these source bytes.
   */
  blank?: SourceRange;
  /**
   * A paragraph inside a frame on the page that follows another one there:
   * the break between the two, which goes when they are joined.
   */
  breakBefore?: SourceRange;
  /** A table of contents, a page break, a line or a chapter, which takes no words. */
  piece?: Piece['name'] | 'chapter' | 'box';
  /** Where a box round several blocks starts or ends, with its style (issue #454). */
  box?: { starts: boolean; style: string };
  /** It says who or what a quotation is from. */
  source?: true;
  /** The one empty line of an empty slot, which stays so there is somewhere to write. */
  keep?: boolean;
}

export interface Built {
  doc: PMNode;
  blocks: BlockMap[];
  /** Every picture and captioned chart, in order, for the alt text check. */
  pictures: Picture[];
  /** The template's slots, in its order. */
  slots: readonly Slot[];
  /** Where this file says that its headings stand. */
  headingSides: HeadingSides;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const bytes = (s: string) => encoder.encode(s).length;

/** What the chips need to know about the whole file. */
/** A footnote with words of its own: its number, and where it is in the source. */
interface SeenNote {
  number: number;
  words: string;
  range: SourceRange;
}

interface ChipContext {
  targets: Map<string, RefTarget>;
  citations: Map<string, Citation>;
  /** Uses of live data by where their call starts, and what each looks like now. */
  data: Map<number, DataUse>;
  entries: Map<number, EntryUse>;
  drawings: ReadonlyMap<string, DataDrawing>;
  equations: Equations;
  printed: Printed;
  /** Footnotes seen so far, for their numbers. */
  footnotes: number;
  /** The last of them, until its name is seen. */
  lastNote: SeenNote | null;
  /** Those with a name, which another mark may say. */
  notes: Map<string, SeenNote>;
}

/** The words of some inlines, as a reader would see them. */
export function wordsOf(inlines: Inline[]): string {
  return inlines
    .map((i) => (i.type === 'text' ? i.text : i.type === 'math' ? i.source : i.type === 'raw' ? i.text : i.type === 'item' ? ' ' : i.type === 'call' ? wordsOf(i.args?.flatMap((a) => (a.type === 'content' ? a.inlines : [])) ?? []) : ''))
    .join('')
    // Not a space that keeps "p." and its number on one line.
    .replace(/[ \t\r\n]+/g, ' ')
    .trim();
}

const WHAT: Record<RefTarget['kind'], string> = { heading: 'the heading', figure: 'the figure', table: 'the table', equation: 'the equation', item: 'the item', other: '' };

/** What a citation shows and says of itself. */
function citationChip(key: string, c: Citation | undefined, words: string | undefined, form?: string | null) {
  // Only the year, after a sentence that names the authors, or the authors as part of it.
  const note = form === 'year' || form === 'prose' ? form : null;
  const after = words ? `, ${words}` : '';
  const known = c?.authors && c.year ? c : null;
  const label = note === 'prose' && known ? `${known.authors} (${known.year}${after})` : `${c ? ((note === 'year' && c.year) || citationLabel(c)) : `@${key}`}${after}`;
  const title = c ? `A citation of ${c.title ? `“${c.title}”` : c.key}${c.authors ? ` by ${c.authors}` : ''}. The citation style sets how it reads on the page. Click to change it.` : `A citation of ${key}, which no bibliography file in this document has. Click to change it.`;
  return { label, kind: 'cite', target: key, title, ...(words ? { words } : {}), ...(note ? { note } : {}) };
}

/** An empty box with a line under it, up to the side of the page: something to write an answer on (issue #423). */
function isBlank(i: Inline): boolean {
  if (i.type !== 'call' || i.name !== 'box') return false;
  const said = (name: string) => i.args?.find((a) => a.type === 'value' && a.name === name) as { source: string } | undefined;
  return (i.args ?? []).every((a) => a.name !== null) && /^\d*\.?\d*fr$/.test(said('width')?.source.trim() ?? '') && /^\(\s*bottom:[^,]*,?\s*\)$/.test(said('stroke')?.source.trim() ?? '');
}

/** How high an empty box is that goes on to the side of the page, to draw or write in, in centimetres (issue #483). */
function emptyBox(i: Inline): string | null {
  if (i.type !== 'call' || i.name !== 'box' || i.args?.length !== 3) return null;
  const said = (name: string) => (i.args?.find((a) => a.type === 'value' && a.name === name) as { source: string } | undefined)?.source.trim() ?? '';
  return said('width') === '1fr' && /^[\d.]+pt$/.test(said('stroke')) ? (/^([\d.]+)cm$/.exec(said('height'))?.[1] ?? null) : null;
}

/** What puts the words after it at the right of the line (issue #424), and whether it has dots, as before the prices of a menu (issue #485). */
function isGap(i: Inline, dots: boolean): boolean {
  if (i.type !== 'call' || i.name !== 'h' || i.args?.length !== (dots ? 2 : 1)) return false;
  const [much, more] = i.args;
  if (dots && more?.name !== 'dots') return false;
  return much?.type === 'value' && much.name === null && /^\d*\.?\d*fr$/.test(much.source.trim());
}

/** What a cross-reference shows: what the page prints for one `written` this way or, before there is a page, what it points at. */
function referenceChip(target: string, written: string, words: string | undefined, ctx?: ChipContext, page = false) {
  const t = ctx?.targets.get(target);
  const c = t ? undefined : ctx?.citations.get(target);
  if (c) return citationChip(target, c, words);
  if (!t) return { label: `@${target}`, kind: 'ref', target, ...(page ? { note: 'page' } : {}), title: `A cross-reference to ${target}. Nothing in the document has that name. Click to change it.` };
  const what = WHAT[t.kind];
  const it = `${what ? `${what} ` : ''}${t.text ? `“${t.text}”` : target}`;
  if (page) return { label: ctx?.printed.references.get(written) || `page of ${t.text || target}`, kind: 'ref', target, note: 'page', title: `The page of ${it}. It follows any change. Click to change it.` };
  return { label: ctx?.printed.references.get(written) || t.text || target, kind: 'ref', target, title: `A cross-reference to ${it}. Its number follows the page. Click to change it.` };
}

/** `target` is the label a reference points at, the address of a link or an equation in words, for the dialog that changes it; `words` are those after a citation. */
function chipLabel(i: Inline, ctx?: ChipContext): { label: string; kind: string; title?: string; target?: string; words?: string; note?: string; drawn?: EquationDrawing; ownLine?: boolean } {
  switch (i.type) {
    case 'chip':
      return { label: i.label, kind: 'chip', title: BY_ITSELF };
    case 'math': {
      const drawn = ctx?.equations.get(i.source);
      return { label: i.source, kind: 'math', ...(i.alt ? { target: i.alt, title: i.alt } : {}), ...(drawn ? { drawn, ownLine: i.block } : {}) };
    }
    case 'raw':
      return { label: i.text, kind: 'raw', target: i.lang ?? '', ...(i.block ? { note: 'lines', ownLine: true } : {}) };
    case 'ref':
      return referenceChip(i.target, i.words === undefined ? i.target : `${i.target}[${i.words}]`, i.words, ctx);
    case 'label':
      if (ctx?.lastNote?.range.end === i.range.start) {
        ctx.notes.set(i.name, ctx.lastNote);
        return { label: i.name, kind: 'label', note: 'footnote', title: 'The name of this footnote, by which it is marked again.' };
      }
      return { label: i.name, kind: 'label', title: `Cross-references point here as @${i.name}.` };
    case 'link':
      return { label: i.url, kind: 'link', target: i.url, title: 'A web address. Click to change it.' };
    case 'linebreak':
      return { label: '↵', kind: 'linebreak', title: 'A new line in the same paragraph.' };
    case 'call':
      if ((i.name === 'data-value' || i.name === 'data-each') && ctx) {
        // The view's range has the `#`; the use's has not.
        const use = ctx.data.get(i.range.start + 1) ?? ctx.data.get(i.range.start);
        const drawing = use ? ctx.drawings.get(use.source) : undefined;
        const where = use?.item ? dataWhere(use.item) : 'a data file';
        if (drawing?.problem && !use?.item) return { label: 'Live data', kind: 'data', title: `${BY_HAND} The pages show it. Click to edit it.` };
        if (drawing?.problem) return { label: 'Not found', kind: 'data-problem', title: `${drawing.problem}. Click to change it.` };
        if (use?.item?.type === 'each') return { label: use.item.column, kind: 'data', title: `Each copy has its own ${where} here.${drawing?.text ? ` The pages show “${drawing.text}” now.` : ''} Click to change it.` };
        return { label: drawing?.text || '…', kind: 'data', title: `From ${where}. It follows the file. Click to change it.` };
      }
      if (i.name === 'index-mark' || i.name === 'glossary-mark') {
        const entry = ctx?.entries.get(i.range.start)?.entry;
        const label = i.name === 'index-mark' ? 'index' : 'glossary';
        if (!entry) return { label, kind: 'entry', title: `Marked for the ${label} by hand in Typst.` };
        const says = entry.type === 'glossary' ? `In the glossary: ${entry.word}, ${entry.meaning}` : `In the index as ${entry.word}${entry.under ? `, under ${entry.under}` : ''}`;
        return { label, kind: 'entry', note: JSON.stringify(entry), title: `${says}${/[.?!…]$/.test(says) ? '' : '.'} Click to change it.` };
      }
      if (isBlank(i)) return { label: '', kind: 'blank', title: 'A line to write on, up to the side of the page. To take it out, click it and press Delete.' };
      const high = emptyBox(i);
      if (high) return { label: `Empty box, ${high} cm high`, kind: 'draw', title: 'An empty box to draw or write in, up to the side of the page. To take it out, click it and press Delete.' };
      if (isGap(i, true)) return { label: '', kind: 'gap q-chip-dots', title: 'Dots up to what is at the right of the line. To take them away, put the cursor after them and press Backspace.' };
      if (isGap(i, false)) return { label: '', kind: 'gap', title: 'What follows is at the right of the line. To take that away, put the cursor after this and press Backspace.' };
      const key = (i.args ?? []).map((a) => (a.type === 'value' && a.name === null ? /^<(.+)>$/.exec(a.source.trim())?.[1] : undefined)).find(Boolean);
      // How Quoin writes a reference that touches a word.
      const after = i.args?.find((a) => a.name === 'supplement');
      const words = after?.type === 'content' ? wordsOf(after.inlines) : after?.type === 'value' ? (stringValue(after.source) ?? '') : '';
      if (i.name === 'ref' && key) {
        const page = i.args?.some((a) => a.type === 'value' && a.name === 'form' && stringValue(a.source) === 'page');
        const own = after && !(after.type === 'value' && after.source.trim() === 'auto');
        return referenceChip(key, page ? `${key}(page)` : own ? `${key}[${words}]` : key, words, ctx, page);
      }
      const form = i.args?.find((a) => a.name === 'form');
      if (i.name === 'cite' && key) return citationChip(key, ctx?.citations.get(key), words, form?.type === 'value' ? stringValue(form.source) : null);
      // A link with no words of its own shows its address.
      const url = i.name === 'link' ? linkUrl(i) : null;
      if (url !== null) return { label: url, kind: 'link', target: url, title: 'A web address. Click to change it.' };
      if (i.name === 'footnote' && ctx && key) {
        // Another mark of a footnote that has its words elsewhere.
        const first = ctx.notes.get(key);
        if (!first) return { label: '*', kind: 'footnote', title: 'Another mark of a footnote that is written elsewhere. The pages have its number.' };
        return { label: String(first.number), kind: 'footnote', note: first.words, target: String(first.range.start), title: `Footnote ${first.number} again${first.words ? `: ${first.words}` : ''}. Click to change it.`.replace(/([.?!…])\. Click/, '$1 Click') };
      }
      if (i.name === 'footnote' && ctx) {
        ctx.footnotes += 1;
        const words = wordsOf(i.args?.flatMap((a) => (a.type === 'content' ? a.inlines : [])) ?? []);
        ctx.lastNote = { number: ctx.footnotes, words, range: i.range };
        return { label: String(ctx.footnotes), kind: 'footnote', note: words, title: `Footnote ${ctx.footnotes}${words ? `: ${words}` : ''}. Click to change it.`.replace(/([.?!…])\. Click/, '$1 Click') };
      }
      if (i.name === 'heading') {
        const said = wordsOf(i.args?.flatMap((a) => (a.type === 'content' ? a.inlines : [])) ?? []);
        return { label: said || 'heading', kind: 'call', title: 'A heading written as Typst. Click to change it, or to write in it here.' };
      }
      if (i.name === 'bibliography') {
        const own = i.args?.find((a) => a.name === 'title');
        const name = own?.type === 'content' ? wordsOf(own.inlines) : own?.type === 'value' ? stringValue(own.source) : null;
        // One under a heading of the document's own has no name.
        return { label: name || CALL_NAMES[i.name]!, ...(own?.type === 'value' && own.source.trim() === 'none' ? { note: 'none' } : {}), kind: 'call', title: 'The sources, as the pages list them. Choose Citation to cite one or to change the style. Click to edit this in Typst.' };
      }
      return CALL_NAMES[i.name] ? { label: CALL_NAMES[i.name]!, kind: 'call', title: `#${i.name} in Typst. Click to edit it.` } : { label: i.name, kind: 'call', title: BY_ITSELF };
    case 'item':
    case 'comment':
      return { label: '//', kind: 'comment' };
    case 'text':
      return { label: i.text, kind: 'fixed-text' };
  }
}

/** A Typst string literal's text, or null when `source` is not one. */
export function stringValue(source: string): string | null {
  const m = /^"((?:[^"\\]|\\.)*)"$/s.exec(source.trim());
  if (!m) return null;
  return m[1]!.replace(/\\(u\{([0-9a-fA-F]+)\}|.)/g, (_, e: string, hex?: string) => {
    if (hex) return String.fromCodePoint(parseInt(hex, 16));
    return ({ n: '\n', r: '\r', t: '\t' } as Record<string, string>)[e] ?? e;
  });
}

/** How many columns a `columns:` value makes: a count, or an array of widths. */
export function columnCount(source: string | null): number {
  if (!source) return 1;
  const t = source.trim();
  if (/^\d+$/.test(t)) return Math.max(1, parseInt(t, 10));
  if (t.startsWith('(') && t.endsWith(')')) {
    const inner = t.slice(1, -1).trim().replace(/,$/, '');
    return inner === '' ? 1 : inner.split(',').length;
  }
  return 1;
}

const named = (args: Arg[], name: string) => args.find((a) => a.name === name);
const positional = (args: Arg[]) => args.filter((a) => a.name === null);

/** The picture an `image` call shows, or null when its file is not plain text. */
function picture(a: Arg): Picture | null {
  if (a.type !== 'call' || a.callee !== 'image') return null;
  const file = positional(a.args)[0];
  const path = file?.type === 'value' ? stringValue(file.source) : null;
  if (path === null) return null;
  const alt = named(a.args, 'alt');
  const which = named(a.args, 'page');
  const page = which?.type === 'value' && /^\d+$/.test(which.source.trim()) ? { page: Number(which.source) } : {};
  if (alt?.type === 'call' && alt.callee === 'data-value') return { call: a.range, path, ...page, alt: null, altFrom: alt.range };
  return { call: a.range, path, ...page, alt: alt?.type === 'value' ? stringValue(alt.source) : null };
}

/** Alt text read from a file, until Typst has said what it is. */
const FOLLOWS = 'Read from the figures, so it changes with the picture.';

const STANDS: Record<Side, Stands> = { left: 'left', center: 'middle', right: 'right' };

/** The picture an `align` with a side and nothing more puts there. */
function putAside(callee: string, args: Arg[]): { stands: Stands; body: Arg } | null {
  const [where, body, ...rest] = args;
  const side = callee === 'align' && where?.type === 'value' && where.name === null ? SIDES[where.source.trim()] : undefined;
  return side && body && rest.length === 0 && picture(body) ? { stands: STANDS[side], body } : null;
}

/** Where a number or word comes from, in words: "Wales, share in data/survey.csv". */
export function dataWhere(item: DataItem): string {
  if (item.type === 'value') return `${item.at.join(' › ')} in ${item.file}`;
  if (item.type === 'cell') return `${typeof item.row === 'number' ? `row ${item.row}` : item.row}, ${item.column} in ${item.file}`;
  if (item.type === 'each') return `${item.column} from ${item.file}`;
  return item.file;
}

/**
 * Said of live data the dialog could not write back. It may use names that
 * only the document knows, so failing to draw it alone says nothing about
 * the page.
 */
const BY_HAND = 'Live data written by hand in Typst.';

const BY_ITSELF = 'Typst the visual editor leaves alone. Click to edit it.';

const DATA_BLOCKS = ['data-table', 'data-chart'];

/** A picture, table or chart with what is said of it. */
interface Shown {
  /** What the call itself is told, such as a figure's `alt`. */
  args: Arg[];
  body: Arg;
  caption: Arg | null;
  call: SourceRange;
  /** The call and its name. */
  range: SourceRange;
  label: string | null;
  stands: Stands;
  fixed: boolean;
  across: boolean;
  /** It has no caption of any kind. */
  bare: boolean;
}

/** The pictures in a grid that has nothing else in it, and how many are in a row. */
function severalIn(grid: Arg): { pictures: Picture[]; columns: number } | null {
  if (grid.type !== 'call' || grid.callee !== 'grid') return null;
  const pictures = positional(grid.args).map((a) => {
    if (a.type !== 'content') return picture(a);
    const [one, ...rest] = a.inlines.filter((i) => !(i.type === 'text' && i.text.trim() === ''));
    if (one?.type !== 'call' || rest.length > 0) return null;
    return picture({ type: 'call', name: null, callee: one.name, args: one.args ?? [], range: { start: one.range.start + 1, end: one.range.end } });
  });
  if (pictures.length < 2 || !pictures.every((p) => p !== null)) return null;
  const columns = named(grid.args, 'columns');
  return { pictures, columns: Math.min(columns?.type === 'value' ? columnCount(columns.source) : 1, pictures.length) };
}

/** What is in `inlines` when that is one figure, picture or table call, with perhaps a label after it. */
function figureIn(inlines: Inline[]): Shown | null {
  const parts = inlines.filter((i) => !(i.type === 'text' && i.text.trim() === ''));
  const [first, second, ...rest] = parts;
  if (!first || first.type !== 'call' || rest.length > 0) return null;
  if (second && second.type !== 'label') return null;
  const label = second?.type === 'label' ? second.name : null;
  const range = { start: first.range.start, end: (second ?? first).range.end };
  const args = first.args ?? [];
  if (first.name === 'figure') {
    const given = positional(args)[0];
    const aside = given?.type === 'call' ? putAside(given.callee, given.args) : null;
    const body = aside?.body ?? given;
    const caption = named(args, 'caption');
    if (!body || body.type !== 'call' || !(picture(body) || severalIn(body) || body.callee === 'table' || DATA_BLOCKS.includes(body.callee))) return null;
    const scope = named(args, 'scope');
    const across = scope?.type === 'value' && stringValue(scope.source) === 'parent';
    // Without what a figure has only for the columns, or to go without a number.
    const others = args.filter((a) => !(across && ['scope', 'placement'].includes(a.name ?? '')) && !(a.name === 'numbering' && a.type === 'value' && a.source.trim() === 'none'));
    return { args, body, caption: caption?.type === 'content' ? caption : null, call: first.range, range, label, stands: 'middle', fixed: others.length > 1 || label !== null, across, bare: caption === undefined };
  }
  const aside = putAside(first.name, args);
  if (aside) return { args, body: aside.body, caption: null, call: first.range, range, label, stands: aside.stands, fixed: false, across: false, bare: true };
  // A picture or table on its own: the call itself, without its `#`.
  if (first.name === 'image' || first.name === 'table' || DATA_BLOCKS.includes(first.name)) {
    const body: Arg = { type: 'call', name: null, callee: first.name, args, range: { start: first.range.start + 1, end: first.range.end } };
    if (first.name === 'image' && !picture(body)) return null;
    return { args, body, caption: null, call: first.range, range, label, stands: 'left', fixed: false, across: false, bare: true };
  }
  return null;
}

const isPicture = (fig: Shown) => fig.body.type === 'call' && (fig.body.callee === 'image' || fig.body.callee === 'data-chart');

/** The most pictures there can be next to each other, as in the shell. */
const MOST_BESIDE = 4;

/** The pictures side by side that are all of a block (issue #370), or null. */
function rowOf(b: BlockView): { shown: Shown[]; columns: number } | null {
  if (b.kind.type !== 'paragraph') return null;
  const [grid, name, ...rest] = b.inlines.filter((i) => !(i.type === 'text' && i.text.trim() === ''));
  if (grid?.type !== 'call' || grid.name !== 'grid' || rest.length > 0 || (name && name.type !== 'label')) return null;
  const args = grid.args ?? [];
  const shown = positional(args).map((a) => {
    // One without content of its own, as in `grid(image(...))`.
    const call: Inline[] = a.type === 'call' ? [{ type: 'call', name: a.callee, args: a.args, range: { start: a.range.start - 1, end: a.range.end }, marks: [] }] : [];
    const fig = figureIn(a.type === 'content' ? a.inlines : call);
    return fig && isPicture(fig) ? fig : null;
  });
  const columns = named(args, 'columns');
  if (shown.length === 0 || !shown.every((s) => s !== null)) return null;
  const count = columns?.type === 'value' ? columnCount(columns.source) : 1;
  // The last of several rows, with one in it, keeps the room at its end.
  return { shown, columns: shown.length === 1 ? count : Math.min(count, shown.length) };
}

/** A cell of a table, with where Typst puts it. */
interface LaidCell {
  /** As an argument of the table or its header. */
  arg: Arg;
  /** Its words, or null for Typst that gives a cell of its own. */
  content: (Arg & { type: 'content' }) | null;
  row: number;
  column: number;
  span: number;
  deep: number;
  part: CellPlace['part'];
  side: Side | null;
  /** The colour behind it that is its own. */
  behind: string | null;
  /** The sides it has lines of its own at, with a space between them. */
  edges: string;
  /** Its words are on their side. */
  turned: Turned | null;
}

/** The side in an alignment such as `right + horizon`. */
const sideIn = (source: string): Side | null => source.split('+').map((p) => SIDES[p.trim()]).find(Boolean) ?? null;

/** The side of each column: from one alignment for them all, or a list that starts again at its end. */
function sidesOf(args: Arg[]): (column: number) => Side | null {
  const align = named(args, 'align');
  const source = align?.type === 'value' ? align.source.trim() : '';
  if (!source.startsWith('(')) return () => sideIn(source);
  const each = source.slice(1, -1).split(',').map((p) => p.trim()).filter(Boolean);
  return (column) => (each.length > 0 ? sideIn(each[column % each.length]!) : null);
}

/** Which lines a table can be given (issue #416). */
export type Lines = 'document' | 'all' | 'across' | 'top' | 'none';
/** The same, with those that are not for choosing: written by hand in Typst, or one under each place to sign (#417). */
export type LinesNow = Lines | 'own' | 'signing';
/** Which of its rows are shaded. */
export type Shades = 'document' | 'top' | 'rows' | 'both';
/** Which way words on their side read: from the bottom up or from the top down. */
export type Turned = 'up' | 'down';
/** How much room is over and under its words: `write` is enough for a pen (issue #487). */
export type Room = 'document' | 'more' | 'write';

/** What the shell writes for each: `table/look.rs` in quoin-source has the same. */
const LINES: Record<string, LinesNow> = {
  '0.5pt': 'all',
  '(x: none, y: 0.5pt)': 'across',
  '(_, y) => if y == 0 { (bottom: 0.5pt) }': 'top',
  none: 'none',
  '(x, _) => if calc.odd(x) { (bottom: 0.5pt) }': 'signing',
};
const SHADES: Record<string, Shades> = {
  '(_, y) => if y == 0 { top }': 'top',
  '(_, y) => if y > 0 and calc.even(y) { rows }': 'rows',
  '(_, y) => if y == 0 { top } else if calc.even(y) { rows }': 'both',
};
/** A pale one of a colour, as Typst's `lighten(80%)` has it. */
export const pale = (hex: string) => `#${[1, 3, 5].map((i) => Math.round(255 - (255 - parseInt(hex.slice(i, i + 2), 16)) * 0.2).toString(16).padStart(2, '0')).join('')}`;
/** What is behind a row, counted from the first, in greys or in `tint`. */
export function shadeBehind(shades: Shades | 'own', tint: string | null, row: number): string | null {
  if (row === 0) return shades === 'top' || shades === 'both' ? (tint ?? '#e1e1e1') : null;
  return row % 2 === 0 && (shades === 'rows' || shades === 'both') ? (tint ? pale(tint) : '#f2f2f2') : null;
}

const ROOMS: Record<string, Room> = { '(y: 9pt)': 'more', '(y: 14pt)': 'write' };

/** The lines, shades and room a table says it has. */
function linesOf(args: Arg[]): { lines: LinesNow; shades: Shades | 'own'; tint: string | null; room: Room | 'own'; behind: (row: number) => string | null } {
  const known = <T>(name: string, all: Record<string, T>): T | 'document' | 'own' => {
    const is = named(args, name);
    return !is ? 'document' : ((is.type === 'value' && all[is.source]) || 'own');
  };
  const fill = named(args, 'fill');
  const written = fill?.type === 'value' ? fill.source : '';
  const tint = /rgb\("(#[\da-f]{6})"\)/.exec(written)?.[1] ?? null;
  // The same words for the greys and for each colour.
  const [top, every] = tint ? [`rgb("${tint}")`, `rgb("${tint}").lighten(80%)`] : ['luma(225)', 'luma(242)'];
  const shades = !fill ? 'document' : (SHADES[written.replaceAll(`{ ${every} }`, '{ rows }').replaceAll(`{ ${top} }`, '{ top }')] ?? 'own');
  const own = shades === 'own' && fill ? fillOf(fill) : null;
  const behind = (row: number) => shadeBehind(shades, tint, row) ?? own;
  return { lines: known('stroke', LINES), shades, tint: shades === 'own' ? null : tint, room: known('inset', ROOMS), behind };
}

/** The sides in the `stroke:` of one cell, such as `(top: 0.5pt, bottom: 0.5pt)`. */
function edgesIn(stroke: Arg | undefined): string {
  const source = stroke?.type === 'value' ? stroke.source : '';
  const sides = [...source.matchAll(/(top|right|bottom|left): 0\.5pt/g)].map((m) => m[1]!);
  return source === `(${sides.map((side) => `${side}: 0.5pt`).join(', ')})` ? sides.join(' ') : '';
}

/** Puts the cells of a table where Typst does: each in the first place that no cell above reaches into. */
function layCells(args: Arg[], columns: number): { cells: LaidCell[]; rows: number; hasHeader: boolean } {
  const partOf = (name: 'header' | 'footer') => args.find((a) => a.type === 'call' && a.callee === `table.${name}`);
  const header = partOf('header');
  const footer = partOf('footer');
  const inPart = (a: Arg | undefined) => (a?.type === 'call' ? positional(a.args) : []);
  const isCell = (a: Arg) => !(a.type === 'call' && a.callee.startsWith('table.') && a.callee !== 'table.cell');
  const side = sidesOf(args);
  const cells: LaidCell[] = [];
  let rows = 0;
  for (const [name, own] of [['header', inPart(header)], ['body', positional(args)], ['footer', inPart(footer)]] as const) {
    const taken = new Set<number>();
    const part = { name, from: rows, to: rows };
    let next = 0;
    for (const arg of own.filter(isCell)) {
      const settings = arg.type === 'call' && arg.callee === 'table.cell' ? arg.args : null;
      const count = (key: string) => {
        const v = settings && named(settings, key);
        return Math.max(1, Math.min(1000, Math.trunc(Number(v?.type === 'value' ? v.source : 1)) || 1));
      };
      while (taken.has(next)) next += 1;
      const row = Math.floor(next / columns);
      const column = next % columns;
      const span = Math.min(count('colspan'), columns - column);
      const deep = count('rowspan');
      for (let r = row; r < row + deep; r += 1) for (let c = column; c < column + span; c += 1) taken.add(r * columns + c);
      part.to = Math.max(part.to, part.from + row + deep);
      const body = settings ? positional(settings).find((x) => x.type === 'content') : arg;
      const at = settings && named(settings, 'align');
      const fill = settings && named(settings, 'fill');
      cells.push({ arg, content: body?.type === 'content' ? body : null, row: part.from + row, column, span, deep, part, side: (at?.type === 'value' && sideIn(at.source)) || side(column), behind: fill ? fillOf(fill) : null, edges: settings ? edgesIn(named(settings, 'stroke')) : '', turned: body?.type === 'content' ? turnedWay(body.inlines) : null });
    }
    rows = part.to;
  }
  return { cells, rows, hasHeader: header !== undefined };
}

/** The way that the words of a cell are turned, when one call turns them all. */
function turnedWay(inlines: Inline[]): Turned | null {
  const [only, ...rest] = inlines.filter((i) => !(i.type === 'text' && i.text.trim() === ''));
  if (only?.type !== 'call' || only.name !== 'rotate' || rest.length > 0) return null;
  const [angle] = positional(only.args ?? []);
  return angle?.type === 'value' && angle.source.startsWith('-') ? 'up' : 'down';
}

/** The one content argument of a style call written `#name[...]`. */
function styledBody(call: Inline & { type: 'call' }): (Arg & { type: 'content' }) | null {
  const args = call.args ?? [];
  const [only, ...rest] = args;
  return only && only.type === 'content' && only.name === null && rest.length === 0 ? only : null;
}

/** Where a link call goes, or null when it is no plain address. */
function linkUrl(call: Inline & { type: 'call' }): string | null {
  const to = positional(call.args ?? [])[0];
  return to?.type === 'value' ? stringValue(to.source) : null;
}

/** The colours Typst has names for. */
const NAMED: Record<string, string> = {
  black: '#000000',
  gray: '#aaaaaa',
  silver: '#dddddd',
  white: '#ffffff',
  navy: '#001f3f',
  blue: '#0074d9',
  aqua: '#7fdbff',
  teal: '#39cccc',
  eastern: '#239dad',
  purple: '#b10dc9',
  fuchsia: '#f012be',
  maroon: '#85144b',
  red: '#ff4136',
  orange: '#ff851b',
  yellow: '#ffdc00',
  olive: '#3d9970',
  green: '#2ecc40',
  lime: '#01ff70',
};

/** A grey as `luma(240)` or `luma(94%)` says it. */
function greyOf(given: string): string | null {
  const [, number, share] = /^(\d+(?:\.\d+)?)(%?)$/.exec(given) ?? [];
  if (number === undefined) return null;
  const grey = Math.round(share ? (Number(number) * 255) / 100 : Number(number));
  return grey > 255 ? null : `#${grey.toString(16).padStart(2, '0').repeat(3)}`;
}

/** The colour a `fill` gives, as `#rrggbb`; null when Typst works it out. */
function fillOf(fill: Arg): string | null {
  if (fill.type === 'value') return NAMED[fill.source] ?? null;
  if (fill.type !== 'call') return null;
  const given = fill.args.map((a) => (a.type === 'value' ? a.source : ''));
  if (fill.callee === 'luma' && given.length === 1) return greyOf(given[0]!);
  if (fill.callee !== 'rgb') return null;
  const hex = /^"#?([0-9a-f]{6})(?:[0-9a-f]{2})?"$/i.exec(given[0] ?? '');
  if (hex && given.length === 1) return `#${hex[1]!.toLowerCase()}`;
  const parts = given.map(Number);
  return parts.length === 3 && parts.every((n) => Number.isInteger(n) && n >= 0 && n <= 255) ? `#${parts.map((n) => n.toString(16).padStart(2, '0')).join('')}` : null;
}

/** The colour, the size or the language that a call to `text` gives its words, or null when it does more. */
function onlyGiven(call: Inline & { type: 'call' }): Arg | null {
  const named = call.name === 'text' ? (call.args ?? []).filter((a) => a.name !== null) : [];
  return named.length === 1 && ['fill', 'size', 'lang'].includes(named[0]!.name!) ? named[0]! : null;
}

/** The words of a call that only dresses them, such as a link or `#strong[...]`, or null when it has none to show. */
function dressedBody(call: Inline & { type: 'call' }): (Arg & { type: 'content' }) | null {
  const link = call.name === 'link';
  // An address or an angle comes before the words.
  const second = link || call.name === 'rotate';
  if (!second && call.name !== 'strong' && call.name !== 'emph' && !(call.name in DRESS) && !onlyGiven(call)) return null;
  const given = positional(call.args ?? []);
  const body = given[second ? 1 : 0];
  return body?.type === 'content' && body.inlines.length > 0 && given.length === (second ? 2 : 1) ? body : null;
}

/** The mark that shows what a dressing call does. */
function dressMark(call: Inline & { type: 'call' }) {
  if (call.name === 'link') return schema.marks['link']!.create({ from: call.range.start, to: call.range.end, url: linkUrl(call) });
  if (call.name === 'strong' || call.name === 'emph') return schema.marks[call.name]!.create();
  const given = onlyGiven(call);
  const size = given?.name === 'size' && given.type === 'value' ? sizeOf(given.source) : null;
  return schema.marks['dress']!.create({ name: call.name, colour: given?.name === 'fill' ? fillOf(given) : null, size, lang: spokenIn(call) });
}

/** The language that a call to `text` says its words are in, as `cy`, or null. */
function spokenIn(call: Inline & { type: 'call' }): string | null {
  const given = onlyGiven(call);
  return given?.name === 'lang' && given.type === 'value' ? (/^"([a-z]{2,3})"$/i.exec(given.source)?.[1]?.toLowerCase() ?? null) : null;
}

/** The language that words with these marks say they are in: the one nearest them. */
export const languageAmong = (marks: readonly PMMark[]): string | null => (marks.findLast((m) => m.type.name === 'dress' && m.attrs['lang'])?.attrs['lang'] as string | undefined) ?? null;

/** Whether any words between two places in a paragraph are in another language than the document. */
export function inAnother(block: PMNode, from: number, to: number, document: string | null): boolean {
  let found = false;
  block.nodesBetween(from, to, (n) => {
    if (n.isText && isAnother(languageAmong(n.marks), document)) found = true;
  });
  return found;
}

/** The text of a styled paragraph or a prompt: the content of its one call. */
function paragraphBody(b: BlockView): (Arg & { type: 'content' }) | null {
  const parts = b.inlines.filter((i) => !(i.type === 'text' && i.text.trim() === ''));
  const [only, ...rest] = parts;
  if (!only || rest.length > 0 || only.type !== 'call' || (only.name !== b.style && !b.prompt)) return null;
  // One for a heading says of what level first (issue #365), and one for a style which (#520).
  return styledBody(b.prompt && only.args ? { ...only, args: only.args.slice(-1) } : only);
}

/** What the document calls Quoin's frames on the page (issue #34), or null when it has none. */
export function pageFrameName(source: string): string | null {
  const found = /#import\s+"[./]*quoin-frames\.typ"\s*:\s*frame(?:\s+as\s+([\w-]+))?/.exec(source);
  return found ? (found[1] ?? 'frame') : null;
}

/** A block that is one layout call holding content, with perhaps a label after it. */
function frameOf(b: BlockView, source: Uint8Array, pageFrame: string | null): { call: Inline & { type: 'call' }; parts: (Arg & { type: 'content' })[]; frame: FramePlace; columns: number; /** Who or what a quotation is from. */ from: (Arg & { type: 'content' }) | null } | null {
  if (b.kind.type !== 'paragraph') return null;
  const parts = b.inlines.filter((i) => !(i.type === 'text' && i.text.trim() === ''));
  const [first, second, ...rest] = parts;
  if (!first || first.type !== 'call' || rest.length > 0 || (second && second.type !== 'label')) return null;
  const onPage = first.name === pageFrame;
  const args = first.args ?? [];
  // A quotation set apart from the text; one inside a line is a chip.
  const block = named(args, 'block');
  const quote = first.name === 'quote' && block?.type === 'value' && block.source.trim() === 'true';
  if (!onPage && !quote && !FRAME_CALLS.includes(first.name)) return null;
  const contents: (Arg & { type: 'content' })[] = [];
  for (const a of positional(args)) {
    if (a.type === 'content') contents.push(a);
    else if (a.type === 'call' && a.callee === 'grid.cell') {
      const body = positional(a.args).find((x) => x.type === 'content');
      if (body?.type === 'content') contents.push(body);
    }
  }
  if (contents.length === 0) return null;
  const from = named(args, 'attribution');
  const settings: FrameSetting[] = args
    .filter((a) => a.name !== null && a.type !== 'content')
    .map((a) => ({ name: a.name!, source: a.type === 'value' ? a.source : a.type === 'call' ? decoder.decode(source.slice(a.range.start, a.range.end)) : null, range: a.range }));
  const cols = first.name === 'grid' || first.name === 'columns' ? named(args, 'columns') : undefined;
  const fromPositional = first.name === 'columns' ? positional(args).find((a) => a.type === 'value') : undefined;
  const count = cols?.type === 'value' ? columnCount(cols.source) : fromPositional?.type === 'value' ? columnCount(fromPositional.source) : 1;
  const [where] = positional(args);
  const side = first.name === 'align' && args.length === 2 && where?.type === 'value' ? SIDES[where.source.trim()] : undefined;
  return { call: first, parts: contents, frame: { call: first.range, callee: onPage ? 'frame' : first.name, settings, ...(side ? { side } : {}) }, columns: first.name === 'grid' ? count : 1, from: (quote && from?.type === 'content' ? from : null) };
}

/** One paragraph of the words in a frame on the page (issue #39). */
interface FrameParagraph {
  inlines: Inline[];
  src: SourceRange;
  /** Where typing goes when it has no text. */
  empty: number;
  breakBefore?: SourceRange;
  /** Who or what a quotation is from, and not its words. */
  source?: true;
}

/**
 * The paragraphs of a frame's words. Two line breaks part them; two more
 * are an empty paragraph, as Enter leaves for the next words.
 */
function frameParagraphs(part: Arg & { type: 'content' }, source: Uint8Array): FrameParagraph[] {
  const inside = { start: part.range.start + 1, end: part.range.end - 1 };
  const out: FrameParagraph[] = [{ inlines: [], src: { ...part.range }, empty: inside.start }];
  const open = (at: number, breakBefore: SourceRange) => {
    out.at(-1)!.src.end = breakBefore.start;
    out.push({ inlines: [], src: { start: at, end: part.range.end }, empty: at, breakBefore });
  };
  for (const i of part.inlines) {
    if (!(i.type === 'text' && !i.exact && i.text.trim() === '' && /\n[ \t]*\r?\n/.test(i.text))) {
      out.at(-1)!.inlines.push(i);
      continue;
    }
    // Spaces before the break end the paragraph, as while a person types.
    let from = i.range.start;
    while (source[from] === 32) from += 1;
    if (from > i.range.start) out.at(-1)!.inlines.push({ type: 'text', text: ' '.repeat(from - i.range.start), range: { start: i.range.start, end: from }, exact: true, marks: [] });
    const lines: number[] = [];
    for (let at = i.range.start; at < i.range.end; at++) if (source[at] === 10) lines.push(at + 1);
    const last = i.range.end === inside.end;
    // The first two line breaks end a paragraph; each two after that hold
    // an empty one.
    const breaks = Math.max(1, Math.floor(lines.length / 2));
    for (let n = 0; n < breaks; n++) {
      const to = n === breaks - 1 && !last ? i.range.end : lines[n * 2 + 1]!;
      open(to, { start: from, end: to });
      from = to;
    }
  }
  return out;
}

const NO_DRAWINGS: ReadonlyMap<string, DataDrawing> = new Map();
/** Equations by their source; one that will not draw has null. */
export type Equations = ReadonlyMap<string, EquationDrawing | null>;
export const NO_EQUATIONS: Equations = new Map();
export const NO_CHAPTERS: ReadonlyMap<string, string> = new Map();
export const NOTHING_PRINTED: Printed = { references: new Map() };
export const NO_TARGETS: readonly RefTarget[] = [];

const NUMERALS: readonly (readonly [number, string])[] = [[1000, 'm'], [900, 'cm'], [500, 'd'], [400, 'cd'], [100, 'c'], [90, 'xc'], [50, 'l'], [40, 'xl'], [10, 'x'], [9, 'ix'], [5, 'v'], [4, 'iv'], [1, 'i']];

/** A number as Typst counts with `sign`: letters, Roman numerals or figures. */
function counted(sign: string, n: number): string {
  // Nobody can read longer numerals, and Typst's own signs go beyond these.
  if (!/^[aAiI]$/.test(sign) || n < 1 || n > 9999) return String(n);
  let out = '';
  if (sign.toLowerCase() === 'a') {
    for (let left = n; left > 0; left = Math.floor((left - 1) / 26)) out = String.fromCharCode(97 + ((left - 1) % 26)) + out;
  } else {
    let left = n;
    for (const [worth, letters] of NUMERALS) for (; left >= worth; left -= worth) out += letters;
  }
  return sign === sign.toUpperCase() ? out.toUpperCase() : out;
}

/** Stands for the pattern of a list that counts under the number of its heading, 2.1 and then (a) (issue #414). */
export const CLAUSES = 'clauses';
const INNER = ['(a)', '(i)', '(A)'];

/** A number in a list `level` numbered lists deep, in Typst's `pattern`, such as `(1.a)`. `over` is the number of its heading, for clauses. */
export function inPattern(pattern: string, level: number, n: number, over = ''): string {
  if (pattern === CLAUSES) return level === 0 ? `${over}${String(n)}` : inPattern(INNER[level - 1] ?? '(1)', 0, n);
  const signs = [...pattern.matchAll(/[1aAiI]/g)];
  const first = signs[0];
  const last = signs.at(-1);
  if (!first || !last) return `${String(n)}.`;
  // What stands around the number goes for every level, and the last sign
  // for every level below it.
  return pattern.slice(0, first.index) + counted((signs[level] ?? last)[0], n) + pattern.slice(last.index + 1);
}

/** The pattern a `#set enum(numbering: "...")` gives the lists after it. One worked out by code shows as plain numbers. */
function patternSet(text: string): string | null {
  if (/^#set\s+enum\(full: true, numbering: \(\.\.n\) => context /.test(text) && text.includes('counter(heading)')) return CLAUSES;
  const set = /^#set\s+enum\([^"]*?\bnumbering:\s*(?:"((?:[^"\\]|\\.)*)")?/.exec(text);
  return set ? (set[1]?.replace(/\\(.)/g, '$1') ?? '1.') : null;
}

export interface Counted {
  number: number;
  /** What another number in its place would show. */
  as: (number: number) => string;
  /** What the item shows, such as `(c)`. */
  shown: string;
  /** What a first item would show, such as `(a)`, or `CLAUSES`. */
  form: string;
}

/** Whether a block is in a list, which Tab nests. */
export const isItem = (kind: BlockKind): boolean => ['list_item', 'tick_item', 'enum_item', 'term_item'].includes(kind.type);

/** The first and last item of the list that `item` is in. */
export function listRound(built: Built, item: BlockMap): [BlockMap, BlockMap] {
  const { blocks } = built;
  let first = blocks.indexOf(item);
  let last = first;
  const goesOn = (b: BlockMap | undefined) => b?.role === 'block' && isItem(b.kind);
  while (goesOn(blocks[first - 1])) first -= 1;
  while (goesOn(blocks[last + 1])) last += 1;
  return [blocks[first]!, blocks[last]!];
}

/** What stands in front of an item, by which it is drawn. */
const markerOf = (kind: BlockKind) => (kind.type === 'enum_item' ? 'enum' : kind.type === 'term_item' ? 'term' : kind.type === 'tick_item' ? (kind.done ? 'done' : 'tick') : 'bullet');

/** How each numbered item counts, by its block, as Typst does on the pages (issues #246 and #257). */
function itemNumbers(view: EditorView, source: Uint8Array, /** What the pages print beside each heading. */ headings: readonly string[] = [], /** Filled with how lists count from each block that says so. */ patterns = new Map<number, string>()): Map<number, Counted> {
  const out = new Map<number, Counted>();
  let pattern = view.counting ?? '1.';
  patterns.set(-1, pattern);
  /** The last number of the list open at each depth, or null where it has none. */
  let open: (number | null)[] = [];
  /** The number of the last heading that has one, with a full stop. */
  let over = '';
  const beside = new Map(view.counted?.headings.map((at, i) => [at, headings[i]]));
  for (const { index, kind, depth, range } of view.blocks) {
    const printed = beside.get(range.start)?.trim();
    if (printed) over = printed.replace(/\.?$/, '.');
    // Empty lines and comments do not end a list.
    if (kind.type === 'break' || kind.type === 'comment') continue;
    if (!isItem(kind)) {
      open = [];
      if (kind.type === 'locked') pattern = patternSet(new TextDecoder().decode(source.subarray(range.start, range.end))) ?? pattern;
      patterns.set(index, pattern);
      continue;
    }
    open.length = Math.min(open.length, depth + 1);
    let number: number | null = null;
    if (kind.type === 'enum_item') {
      const written = /^\s*(\d+)\./.exec(new TextDecoder().decode(source.subarray(range.start, range.start + 24)));
      number = written ? Number(written[1]) : (open[depth] ?? 0) + 1;
      const level = open.slice(0, depth).filter((n) => n !== null).length;
      const now = pattern;
      const before = over;
      const as = (n: number) => inPattern(now, level, n, before);
      out.set(index, { number, as, shown: as(number), form: now === CLAUSES ? CLAUSES : as(1) });
    }
    open[depth] = number;
  }
  return out;
}

/** How the numbered item that is block `index` counts, or null when it is not one. */
export function countingOf(view: EditorView, index: number, headings?: readonly string[]): Counted | null {
  return itemNumbers(view, encoder.encode(view.source), headings).get(index) ?? null;
}

/** Builds the ProseMirror document and the position map from the shell's view. */
export function build(view: EditorView, citations: readonly Citation[] = [], drawings: ReadonlyMap<string, DataDrawing> = NO_DRAWINGS, chapters: ReadonlyMap<string, string> = NO_CHAPTERS, /** What other files of the document name. */ elsewhere: readonly RefTarget[] = NO_TARGETS, equations: Equations = NO_EQUATIONS, printed: Printed = NOTHING_PRINTED): Built {
  const nodes: PMNode[] = [];
  const blocks: BlockMap[] = [];
  const pictures: Picture[] = [];
  let pos = 0;
  const raw = bytesOf(view.source);
  const patterns = new Map<number, string>();
  const numbers = itemNumbers(view, raw, printed.headings, patterns);
  /** How numbered lists count where the block now drawn is. */
  let pattern = patterns.get(-1)!;
  const pageFrame = pageFrameName(view.source);
  const ctx: ChipContext = { targets: new Map([...elsewhere, ...(view.targets ?? [])].map((t) => [t.name, t])), citations: new Map(citations.map((c) => [c.key, c])), data: new Map((view.data ?? []).map((u) => [u.range.start, u])), entries: new Map((view.entries ?? []).map((u) => [u.range.start, u])), drawings, equations, printed, footnotes: 0, lastNote: null, notes: new Map() };
  /** What the pages print beside each heading, caption and equation, by where it begins. */
  const before = new Map<number, string>();
  for (const what of ['headings', 'figures', 'equations'] as const) view.counted?.[what]?.forEach((at, i) => before.set(at, printed[what]?.[i] ?? ''));
  /** The number of the equation that begins at `at`, or of the call after a `#` there. */
  const numbered = (at: number) => before.get(at) || before.get(at + 1) || null;
  const characterStyles = new Set((view.styles?.character ?? []).map((s) => s.name));

  /**
   * Inline content for runs starting at ProseMirror position `at`. A call
   * to a character style shows its text, marked with the style, and
   * `outer` carries those marks inward.
   */
  const slots = new Map((view.slots ?? []).map((s) => [s.name, s]));
  /** The slot whose marker was the last block drawn, while it is empty. */
  let emptySlot = false;
  /** The node of a picture, which can then be asked about too. */
  const shows = (pic: Picture, look: PictureLook, attrs: object, type: 'picture' | 'shot' = 'picture') => {
    if (pic.altFrom) pic.alt = drawings.get(ctx.data.get(pic.altFrom.start)?.source ?? '')?.text || null;
    pictures.push({ ...pic, look });
    return schema.nodes[type]!.create({ from: pic.call.start, to: pic.call.end, path: pic.path, page: pic.page ?? null, alt: pic.alt ?? (pic.altFrom ? FOLLOWS : null), width: look.width, stands: look.stands, ...attrs });
  };
  /** A picture among words, or null when `fig` is something else. */
  const shot = (fig: Shown | null) => {
    const pic = fig && picture(fig.body);
    if (!fig || !pic || fig.body.type !== 'call') return null;
    const width = named(fig.body.args, 'width');
    const said = fig.caption?.type === 'content' ? fig.caption.inlines : [];
    const plain = said.every((i) => i.type === 'text' && i.marks.length === 0);
    const words = fig.bare ? null : [before.get(fig.call.start + 1), wordsOf(said)].filter(Boolean).join(' ');
    return shows({ ...pic, caption: plain ? wordsOf(said) : null }, { width: width?.type === 'value' ? width.source.trim() : null, stands: fig.stands, fixed: fig.fixed }, { bare: fig.bare, caption: words, plain }, 'shot');
  };
  /** A picture in a box, which stands on the line as a letter does, or null. */
  const onLine = (i: Inline) => {
    const [held, ...more] = i.type === 'call' && i.name === 'box' ? positional(i.args ?? []) : [];
    const [one, ...rest] = held?.type === 'content' ? held.inlines : [];
    const call: Arg | undefined = one?.type === 'call' && rest.length === 0 ? { type: 'call', name: null, callee: one.name, args: one.args ?? [], range: { start: one.range.start + 1, end: one.range.end } } : held;
    const pic = call && more.length === 0 ? picture(call) : null;
    if (!pic || call?.type !== 'call') return null;
    const width = named(call.args, 'width');
    return shows(pic, { width: width?.type === 'value' ? width.source.trim() : null, stands: 'left', fixed: true, onLine: true }, { within: true }, 'shot');
  };
  const inline = (inlines: Inline[], at: number, outer: readonly ReturnType<typeof schema.mark>[] = [], block?: BlockKind) => {
    const content: PMNode[] = [];
    const runs: Run[] = [];
    const around = outer;
    /** The items of a list that this is in, with where each ends. */
    const lines: { mark: ReturnType<typeof schema.mark>; end: number }[] = [];
    for (const [n, i] of inlines.entries()) {
      while (lines.length > 0 && i.range.start >= lines.at(-1)!.end) lines.pop();
      if (i.type === 'item') {
        const heading = i.sign === 'heading';
        const number = heading ? (before.get(i.range.start) ?? null) : i.number === undefined ? null : inPattern(pattern === CLAUSES ? '1.' : pattern, i.level, i.number);
        const depth = heading ? i.level : i.depth;
        const mark = schema.marks['line']!.create({ from: i.range.start, depth, marker: i.sign, number });
        lines.push({ mark, end: i.end });
        content.push(schema.nodes['sign']!.create({ from: i.range.start, to: i.range.end, marker: i.sign, number, depth }, null, [...around, mark]));
        runs.push({ pmFrom: at, pmTo: at + 1, src: i.range, sign: true });
        at += 1;
        continue;
      }
      const line = lines.at(-1)?.mark;
      const outer = line ? [...around, line] : around;
      const styled = i.type === 'call' && characterStyles.has(i.name) ? styledBody(i) : null;
      const body = styled ?? (i.type === 'call' ? dressedBody(i) : null);
      if (i.type === 'call' && body) {
        const own = [...outer, ...i.marks.map((m) => schema.marks[m]!.create()), styled ? schema.marks['cstyle']!.create({ name: i.name }) : dressMark(i)];
        const inner = inline(body.inlines, at, own);
        if (i.name === 'link' && inner.runs.length > 0) {
          inner.runs[0]!.before = i.range.start;
          inner.runs.at(-1)!.after = i.range.end;
        }
        content.push(...inner.content);
        runs.push(...inner.runs);
        at = inner.end;
        continue;
      }
      const seen = i.type === 'call' ? (shot(figureIn([i])) ?? onLine(i)) : null;
      if (seen) {
        content.push(line ? seen.mark([line]) : seen);
        runs.push({ pmFrom: at, pmTo: at + 1, src: i.range });
        at += 1;
        continue;
      }
      // A paragraph break inside a frame shows as a mark; other spacing that
      // is not plain text (a line end after a call) has nothing to show. A tab
      // and a space that keeps a line together are there on purpose (issue #437).
      if (i.type === 'text' && !i.exact && !/^[\t\u00a0]$/.test(i.text) && i.text.trim() === '') {
        if (!/\n[ \t]*\n/.test(i.text)) {
          // A space, or a line end inside a paragraph, reads as one space.
          // Show it, so a space typed at the end of a paragraph stays put
          // and the next word goes after it.
          // The line end that closes a block is not a space, though.
          const last = n === inlines.length - 1;
          // Nor is one before the first word of a cell.
          if (n === 0 && raw[i.range.start] !== 32) continue;
          if (i.range.end <= i.range.start || (last && raw[i.range.start] !== 32)) continue;
          content.push(schema.text(' ', [...outer]));
          runs.push({ pmFrom: at, pmTo: at + 1, src: { start: i.range.start, end: i.range.start + 1 }, exactText: ' ' });
          at += 1;
          continue;
        }
        content.push(schema.nodes['chip']!.create({ from: i.range.start, to: i.range.end, label: '¶', kind: 'parbreak', title: 'A new paragraph.' }));
        runs.push({ pmFrom: at, pmTo: at + 1, src: i.range });
        at += 1;
        continue;
      }
      // One that the source writes with a backslash, or a dash it writes as
      // hyphens, is a letter like the others (issue #376).
      const one = i.type === 'text' && [...i.text].length === 1;
      if (i.type === 'text' && i.text.length > 0 && (i.exact || one)) {
        content.push(schema.text(i.text, [...outer, ...i.marks.map((m) => schema.marks[m]!.create())]));
        runs.push({ pmFrom: at, pmTo: at + i.text.length, src: i.range, ...(i.exact ? { exactText: i.text } : {}) });
        at += i.text.length;
      } else {
        const said = chipLabel(i, ctx);
        const { label, kind: is, title, target, note } = said;
        const source = block ? standsIn(block, inlines, n, (r) => new TextDecoder().decode(raw.subarray(r.start, r.end))) : null;
        const piece = source === null ? null : ctx.equations.get(source);
        const drawn = piece ?? said.drawn;
        const ownLine = piece ? true : said.ownLine;
        // What a screen reader says for one that is drawn.
        const words = piece && i.type === 'call' ? `${label}: ${wordsOf([i])}` : said.words;
        // Words after it on the same line need room of their own.
        const next = inlines.slice(n + 1).find((o) => o.type !== 'text' || o.text.trim() !== '');
        const kind = is === 'blank' && next && next.type !== 'linebreak' ? 'blank-short' : is;
        const marks = [...outer, ...(i.type === 'text' || i.type === 'call' ? i.marks.map((m) => schema.marks[m]!.create()) : [])];
        content.push(schema.nodes['chip']!.create({ from: i.range.start, to: i.range.end, label, kind, title: title ?? null, target: target ?? null, words: words ?? null, note: note ?? null, drawn: drawn ?? null, ownLine: ownLine ?? false, number: ownLine ? numbered(i.range.start) : null, lines: i.type === 'call' && i.name === 'bibliography' ? listedAt(i.range.start, raw, '#bibliography(', printed.sources) : null }, null, marks));
        runs.push({ pmFrom: at, pmTo: at + 1, src: i.range });
        at += 1;
      }
    }
    return { content, runs, end: at };
  };

  /**
   * The card of a figure, a picture, a table or a chart in `b`, and where it
   * ends. `row` is its place among pictures side by side.
   */
  const card = (b: BlockView, fig: Shown, open: number, row: RowPlace): [PMNode, number] => {
    const beside = row.of > 1;
    const across = !beside && (view.columns || fig.across) ? { across: fig.across } : {};
    // <figure> opens at `open`; its first child starts after that.
    let at = open + 1;
    const children: PMNode[] = [];
    const pic = picture(fig.body);
    const several = severalIn(fig.body);
    if (several) {
      const all = several.pictures.map((one, nth) => shows(one, { width: null, stands: 'middle', fixed: true, beside: true }, { nth, of: several.pictures.length, shares: true }));
      children.push(schema.nodes['several']!.create({ columns: several.columns }, all));
      at += all.length + 2;
    } else if (pic && fig.body.type === 'call') {
      const width = named(fig.body.args, 'width');
      const look = { width: width?.type === 'value' ? width.source.trim() : null, stands: fig.stands, fixed: fig.fixed, ...across, ...(beside ? { beside } : {}) };
      children.push(shows(pic, look, { ...row, bare: fig.bare }));
      at += 1;
    } else if (fig.body.type === 'call' && DATA_BLOCKS.includes(fig.body.callee)) {
      const { range, callee, args } = fig.body;
      const use = ctx.data.get(range.start);
      const drawing = use ? drawings.get(use.source) : undefined;
      const first = positional(args)[0];
      const file = use?.item?.file ?? (first?.type === 'value' ? stringValue(first.source)?.replace(/^\//, '') : null) ?? 'a data file';
      const chart = callee === 'data-chart';
      // A chart has no words of its own, so the figure around it carries them.
      let alt: string | null = null;
      const inFigure = chart && fig.call.start !== range.start - 1;
      if (inFigure) {
        const given = named(fig.args, 'alt');
        alt = given?.type === 'value' ? stringValue(given.source) : null;
        pictures.push({ call: fig.call, path: `the chart from ${file}`, alt });
      }
      children.push(schema.nodes['data']!.create({ from: range.start, to: range.end, chart, file, svg: drawing?.svg ?? null, words: drawing?.text ?? '', problem: drawing?.problem && !use?.item ? `${BY_HAND} The pages show it.` : (drawing?.problem ?? null), altOn: inFigure ? fig.call.start : null, alt, ...row, bare: fig.bare }));
      at += 1;
    } else if (fig.body.type === 'call') {
      const table = fig.body;
      const widthsArg = named(table.args, 'columns');
      const widths = widthsArg?.type === 'value' ? widthsArg.source : null;
      const columns = columnCount(widths);
      const laid = layCells(table.args, columns);
      const { lines, shades, tint, room, behind: shadeOf } = linesOf(table.args);
      const single = laid.cells.some((c) => c.edges !== '');
      const rows: PMNode[][] = [];
      let cellAt = at + 1;
      /** The row the cells now go in. */
      let filling = -1;
      for (const { arg, content, row, column, span, deep, part, side, behind, edges, turned } of laid.cells) {
        if (row !== filling) {
          // Past the end of the last row and into the next.
          cellAt += rows.length > 0 ? 2 : 1;
          rows.push([]);
          filling = row;
        }
        const attrs = { from: arg.range.start, to: arg.range.end, header: part.name === 'header', row, column, span, deep, side, behind: behind ?? shadeOf(row), edges, turned };
        if (!content) {
          // Typst that gives a cell of its own, which stays as it is.
          const label = arg.type === 'value' ? arg.source : arg.type === 'call' ? `${arg.callee}()` : 'Typst';
          const call: Inline[] = arg.type === 'call' ? [{ type: 'call', name: arg.callee, args: arg.args, range: { start: arg.range.start - 1, end: arg.range.end }, marks: [] }] : [];
          const chip = schema.nodes['chip']!.create({ from: arg.range.start, to: arg.range.end, label, kind: 'raw', title: 'Typst that makes this cell. Change it in the Typst view.' });
          rows.at(-1)!.push(schema.nodes['cell']!.create(attrs, shot(figureIn(call)) ?? chip));
          cellAt += 3;
          continue;
        }
        const { content: kids, runs, end } = inline(content.inlines, cellAt + 1);
        blocks.push({
          index: b.index,
          kind: b.kind,
          role: 'cell',
          pmFrom: cellAt + 1,
          pmTo: end,
          src: content.range,
          empty: content.range.start + 1,
          runs,
          editable: true,
          cell: { table: table.range, block: b.index, row, column, span, deep, part, rows: laid.rows, columns, widths, side, hasHeader: laid.hasHeader, lines: single ? 'own' : lines, shades, tint, room, behind, turned, bare: fig.bare, ...across },
        });
        rows.at(-1)!.push(schema.nodes['cell']!.create(attrs, kids));
        cellAt = end + 1;
      }
      if (rows.length === 0) {
        rows.push([schema.nodes['cell']!.create({ from: table.range.start, to: table.range.start })]);
        cellAt += 3;
      }
      children.push(schema.nodes['table']!.create({ from: table.range.start, to: table.range.end, columns, lines, room, widths, stands: fig.stands }, rows.map((cells) => schema.nodes['row']!.create(null, cells))));
      // Past the ends of the last row and the table.
      at = cellAt + 2;
    }
    if (fig.caption && fig.caption.type === 'content') {
      const { content, runs, end } = inline(fig.caption.inlines, at + 1);
      blocks.push({ index: b.index, kind: b.kind, role: 'caption', pmFrom: at + 1, pmTo: end, src: fig.caption.range, empty: fig.caption.range.start + 1, runs, editable: true, captions: fig.body.range, ...(several ? { shared: true } : {}), ...(isPicture(fig) ? { picture: { block: b.index, call: fig.body.range, figure: fig.call.start + 1, label: fig.label, words: wordsOf(fig.caption.inlines), ...row } } : {}) });
      children.push(schema.nodes['caption']!.create({ from: fig.caption.range.start, to: fig.caption.range.end, before: before.get(fig.call.start + 1) || null }, content));
      at = end + 1;
    }
    const { start: from, end: to } = beside ? fig.range : b.range;
    return [schema.nodes['figure']!.create({ index: b.index, from, to, label: fig.label }, children), at + 1];
  };

  /** How many pictures the block just drawn has next to each other. */
  let together = 0;
  for (const b of view.blocks) {
    pattern = patterns.get(b.index) ?? pattern;
    if (b.kind.type === 'break') {
      // Two line breaks end a paragraph; a third is a blank line that
      // Enter left, shown as an empty paragraph after the second.
      let lines = 0;
      let at = -1;
      let blankOnly = true;
      for (let i = b.range.start; i < b.range.end; i++) {
        const c = raw[i];
        if (c === 10) {
          lines += 1;
          if (lines === 2) at = i + 1;
        } else if (c !== 32 && c !== 9 && c !== 13) blankOnly = false;
      }
      if (blankOnly && lines >= 3 && at >= 0) {
        nodes.push(schema.nodes['paragraph']!.create({ index: -1, from: at, to: at }));
        blocks.push({ index: -1, kind: { type: 'paragraph' }, role: 'block', pmFrom: pos + 1, pmTo: pos + 1, src: { start: at, end: at }, empty: at, runs: [], editable: true, blank: { start: at, end: b.range.end }, ...(emptySlot ? { keep: true } : {}) });
        pos += 2;
      }
      continue;
    }
    const above = together;
    together = 0;
    const attrs = { index: b.index, from: b.range.start, to: b.range.end };
    const slot = b.slot === undefined ? undefined : slots.get(b.slot);
    emptySlot = slot?.empty ?? false;
    if (slot) {
      nodes.push(schema.nodes['slot']!.create({ ...attrs, name: slot.name, label: slot.label, hint: slot.empty && slot.hint ? slot.hint : null, picture: slot.kind === 'picture' }));
      blocks.push({ index: b.index, kind: b.kind, role: 'block', pmFrom: pos, pmTo: pos + 1, src: b.range, empty: b.range.end, runs: [], editable: false });
      pos += 1;
      continue;
    }
    if (b.boxStarts !== undefined) {
      const style = b.style ?? '';
      const label = roundLabel(style) ?? (view.styles?.paragraph.find((s) => s.name === style)?.label ?? style);
      nodes.push(schema.nodes['edge']!.create({ ...attrs, starts: b.boxStarts, style, label }));
      blocks.push({ index: b.index, kind: b.kind, role: 'block', pmFrom: pos, pmTo: pos + 1, src: b.range, empty: b.range.end, runs: [], editable: false, piece: 'box', box: { starts: b.boxStarts, style } });
      pos += 1;
      continue;
    }
    if (b.kind.type === 'locked' || b.kind.type === 'comment') {
      const first = b.inlines[0];
      const text = new TextDecoder().decode(raw.subarray(b.range.start, b.range.end));
      const chapter = chapterFile(text);
      if (chapter !== null) {
        const title = 'Click to open it. To take it out of here, select it with the arrow keys and press Delete.';
        nodes.push(schema.nodes['piece']!.create({ ...attrs, name: 'chapter', label: 'Chapter', detail: chapters.get(chapter) ?? chapter, title }));
        blocks.push({ index: b.index, kind: b.kind, role: 'block', pmFrom: pos, pmTo: pos + 1, src: b.range, empty: b.range.end, runs: [], editable: false, piece: 'chapter' });
        pos += 1;
        continue;
      }
      const turn = turnOf(view, b, raw);
      if (turn) {
        nodes.push(schema.nodes['piece']!.create({ ...attrs, name: turn.name, label: CALL_NAMES[turn.name]!, detail: pieceDetail(turn), ...(turn.name === 'papers' ? { papers: JSON.stringify([turn.path, ...turn.pages.slice(0, MOST_DRAWN)]), more: Math.max(0, turn.pages.length - MOST_DRAWN), title: 'Click to choose which pages, or to take them out.' } : {}) }));
        blocks.push({ index: b.index, kind: b.kind, role: 'block', pmFrom: pos, pmTo: pos + 1, src: b.range, empty: b.range.end, runs: [], editable: false, piece: turn.name });
        pos += 1;
        continue;
      }
      const title = /^#title\(\s*\)$/.test(text.trim()) && view.settings?.title;
      const label = title ? `Title: ${title}` : describeLocked(text) ?? (first ? chipLabel(first).label : '');
      // They print nothing, so Basic hides them (#124, #215).
      const setting = isSetting(text.trim());
      nodes.push(schema.nodes['fixed']!.create({ ...attrs, label, comment: b.kind.type === 'comment', setting }));
      blocks.push({ index: b.index, kind: b.kind, role: 'block', pmFrom: pos, pmTo: pos + 1, src: b.range, empty: b.range.end, runs: [], editable: false });
      pos += 1;
      continue;
    }

    const piece = pieceOf(b);
    if (piece) {
      nodes.push(schema.nodes['piece']!.create({ ...attrs, name: piece.name, ...(piece.name === 'space' ? { high: piece.high } : {}), ...(piece.name === 'outline' ? { lines: listedAt(b.range.start, raw, '#outline(', printed.contents) } : {}), ...(piece.name === 'column' ? { title: 'To take it out, click it and press Delete.' } : {}), label: piece.name === 'space' ? 'Empty space' : piece.name === 'column' ? 'Column break' : piece.name !== 'outline' || piece.of === 'headings' ? CALL_NAMES[piece.name]! : piece.of === 'index' ? 'Index' : piece.of === 'glossary' ? 'Glossary' : `List of ${piece.of}`, detail: pieceDetail(piece) }));
      blocks.push({ index: b.index, kind: b.kind, role: 'block', pmFrom: pos, pmTo: pos + 1, src: b.range, empty: b.range.end, runs: [], editable: false, piece: piece.name });
      pos += 1;
      continue;
    }

    const fig = b.kind.type === 'paragraph' ? figureIn(b.inlines) : null;
    if (fig) {
      const [node, end] = card(b, fig, pos, { nth: 0, of: 1, joins: isPicture(fig) && above > 0 && above < MOST_BESIDE });
      nodes.push(node);
      pos = end;
      together = isPicture(fig) ? 1 : 0;
      continue;
    }

    const row = rowOf(b);
    if (row) {
      const cards: PMNode[] = [];
      let at = pos + 1;
      for (const [nth, one] of row.shown.entries()) {
        const [node, end] = card(b, one, at, { nth, of: row.shown.length, joins: nth === 0 && above > 0 && above + row.shown.length <= MOST_BESIDE });
        cards.push(node);
        at = end;
      }
      nodes.push(schema.nodes['pictures']!.create({ ...attrs, columns: row.columns }, cards));
      pos = at + 1;
      together = row.shown.length;
      continue;
    }

    const frame = frameOf(b, raw, pageFrame);
    if (frame) {
      // <frame> opens at pos; each part opens one further in.
      let at = pos + 1;
      const parts: PMNode[] = [];
      const flows = frame.frame.callee === 'frame' || inText(frame.frame);
      const pieces: FrameParagraph[] = flows ? frame.parts.flatMap((part) => frameParagraphs(part, raw)) : frame.parts.map((part) => ({ inlines: part.inlines, src: part.range, empty: part.range.start + 1 }));
      if (frame.from) pieces.push({ inlines: frame.from.inlines, src: frame.from.range, empty: frame.from.range.start + 1, source: true });
      for (const { inlines, src, empty, breakBefore, source } of pieces) {
        const { content, runs, end } = inline(inlines, at + 1);
        blocks.push({ index: b.index, kind: b.kind, role: 'part', pmFrom: at + 1, pmTo: end, src, empty, runs, editable: true, frame: frame.frame, ...(breakBefore ? { breakBefore } : {}), ...(source ? { source } : {}) });
        parts.push(schema.nodes['part']!.create({ from: src.start, to: src.end, source: source ?? false }, content));
        at = end + 1;
      }
      // A linked frame with no words of its own shows another one's (issue #39).
      const filled = frame.frame.callee === 'frame' && frame.frame.settings.some((s) => s.name === 'link') && pieces.every((p) => p.inlines.length === 0);
      nodes.push(schema.nodes['frame']!.create({ ...attrs, callee: frame.frame.callee, columns: frame.columns, filled, side: frame.frame.side ?? null }, parts));
      pos = at + 1;
      continue;
    }

    // A styled paragraph shows the text inside its style's call.
    const styled = b.style || b.prompt ? paragraphBody(b) : null;
    const prompt = b.prompt === true && styled !== null;
    const title = styled !== null && b.style === 'title' && !view.styles?.paragraph.some((s) => s.name === 'title');
    const { content, runs, end } = inline(styled ? styled.inlines : b.inlines, pos + 1, [], b.kind);
    const type = b.kind.type === 'heading' ? 'heading' : b.kind.type === 'paragraph' ? 'paragraph' : 'item';
    const extra = b.kind.type === 'heading' ? { level: b.kind.level, before: before.get(b.range.start) || null } : type === 'item' ? { depth: b.depth, marker: markerOf(b.kind), number: numbers.get(b.index)?.shown ?? null } : title ? { title, side: view.settings?.titleSide ?? null } : prompt ? { prompt, level: b.promptLevel ?? null } : styled ? { style: b.style } : {};
    nodes.push(schema.nodes[type]!.create({ ...attrs, ...extra }, content));
    blocks.push({
      index: b.index,
      kind: b.kind,
      role: 'block',
      depth: b.depth,
      pmFrom: pos + 1,
      pmTo: end,
      src: styled && !prompt ? styled.range : b.range,
      empty: styled ? styled.range.start + 1 : b.range.end,
      runs,
      editable: true,
      ...(title ? { title, ...(view.settings?.titleSide ? { side: view.settings.titleSide } : {}) } : prompt ? { prompt, ...(b.promptLevel ? { promptLevel: b.promptLevel } : {}) } : styled ? { style: b.style } : {}),
    });
    pos = end + 1;
  }
  // With nothing in it, or nothing but settings, there is still a line to write on.
  if (nodes.every((n) => n.attrs['setting'] || n.attrs['comment'])) {
    const end = bytes(view.source);
    nodes.push(schema.nodes['paragraph']!.create({ index: -1, from: end, to: end }));
    blocks.push({ index: -1, kind: { type: 'paragraph' }, role: 'block', pmFrom: pos + 1, pmTo: pos + 1, src: { start: end, end }, empty: end, runs: [], editable: true, blank: { start: end, end }, keep: true });
  }
  placed.set(view, pictures);
  return { doc: schema.nodes['doc']!.create(null, nodes), blocks, pictures, slots: view.slots ?? [], headingSides: view.settings?.headingSides ?? {} };
}

/** The pictures of each view that has been built. */
const placed = new WeakMap<EditorView, readonly Picture[]>();

/** The pictures in a view. The editor has built it already when it is on screen, and in a long document that takes a while. */
export const picturesIn = (view: EditorView): readonly Picture[] => placed.get(view) ?? build(view).pictures;

/** What a quotation says it is from, or null where that is more than words. */
export function quotationSource(view: EditorView, index: number): string | null {
  const call = view.blocks[index]?.inlines.find((i) => i.type === 'call' && i.name === 'quote');
  const from = call?.type === 'call' ? named(call.args ?? [], 'attribution') : undefined;
  if (!from) return '';
  return from.type === 'content' && from.inlines.every((i) => i.type === 'text' && i.marks.length === 0) ? wordsOf(from.inlines) : null;
}

/** Which page the words after a page break go on. */
export type NextPage = 'any' | 'odd' | 'even';

/** What a table of contents lists. */
export type Listed = 'headings' | 'figures' | 'tables' | 'index' | 'glossary';

const TARGETS: Record<string, Listed> = { image: 'figures', table: 'tables' };
/** The lists of marked words (issue #307). */
const MARKED: Record<string, Listed> = { 'index-list': 'index', 'glossary-list': 'glossary' };

/** Where the pages start to count again (issue #447). */
export interface Restart {
  from: number;
  /** How the numbers look from there on, as Typst has it: `"1"` or `"i"`. As before when missing. */
  look?: string;
}

/** A table of contents, a page break (issue #199), a line (#374) or empty space (#427) that is a block of its own. */
export type Piece = {
  /** Its index in the shell's view. */
  block: number;
  /** All it says is what its form can set. */
  plain: boolean;
} & ({ name: 'outline'; of: Listed; /** Null for Typst's own, and empty for none. */ title: string | null; depth: number | null } | { name: 'pagebreak'; next: NextPage; /** The pages after it lie on their side, or upright, where it says (issue #277). */ side: boolean | null; restart?: Restart } | { name: 'line' } | { name: 'column' } | { name: 'space'; /** As it is written, such as `3em` or `1fr`. */ high: string } | ({ name: 'papers' } & Papers));

/** Pages of a PDF that are one piece of the writing (issue #531). */
export interface Papers {
  path: string;
  /** Counted from 1, in the order that they go in. */
  pages: number[];
  /** What a screen reader says for each, before its number. */
  said: string;
  /** Each fills a page of its own, or else they stand in the text. */
  own: boolean;
  /** What a cross-reference to them names, where they are in the table of contents (issue #533). */
  listed: string | null;
}

/** How many of its pages are drawn small in the writing. */
export const MOST_DRAWN = 12;

/** Pages of a PDF, as the shell writes them. */
const PAPERS = /^#for (?:n|\(i, n\)) in (?:range\((\d{1,5}), (\d{1,5})\)|\(([\d, ]+)\))(?:\.enumerate\(\))? \{\n {2}(page\(margin: 0pt, columns: 1, flipped: [^"]*, header: none, footer: none, )?(?:\{\n {4}if i == 0 \[\n {6}#show heading: none\n {6}= .+ <([^<>\s]+)>\n {4}\]\n {4})?image\(("(?:[^"\\]|\\.)*"), page: n, (?:width: 100%, height: 100%, fit: "contain", )?alt: ("(?:[^"\\]|\\.)*") \+ str\(n\)\)(?:\n {2}\}\)|\))?\n\}$/;

/** The pages of a PDF that `source` puts in, or null when it is anything else. */
export function papersOf(source: string): Papers | null {
  const m = PAPERS.exec(source);
  if (!m) return null;
  const [first, end] = [Number(m[1]), Number(m[2])];
  const pages = m[3] === undefined ? Array.from({ length: Math.max(0, Math.min(end - first, 1000)) }, (_, i) => first + i) : m[3].split(',').filter((n) => n.trim() !== '').map(Number);
  const [path, said] = [stringValue(m[6]!), stringValue(m[7]!)];
  return path === null || said === null || pages.length === 0 ? null : { path, pages, said, own: m[4] !== undefined, listed: m[5] ?? null };
}

/** All of those in a view. */
export function papersIn(view: EditorView): Papers[] {
  // Most documents have none, and this is asked at each letter.
  if (!view.source.includes(', page: n, ')) return [];
  const raw = new TextEncoder().encode(view.source);
  return view.blocks.flatMap((b) => (b.kind.type === 'locked' ? (papersOf(written(view, b, raw)) ?? []) : []));
}

/** The table of contents, page break, line or space that is all there is in a block, or null. */
export function pieceOf(b: BlockView): Piece | null {
  const [only, ...more] = b.inlines.filter((i) => i.type !== 'text' || i.text.trim() !== '');
  if (b.kind.type !== 'paragraph' || more.length > 0 || only?.type !== 'call') return null;
  const args = only.args ?? [];
  /** What an argument is set to: undefined when it is not there, and empty when it is worked out by code. */
  const value = (name: string) => {
    const a = named(args, name);
    return a && (a.type === 'value' ? a.source.trim() : '');
  };
  if (only.name === 'pagebreak') {
    const to = value('to') ?? 'none';
    const next = to === 'none' ? 'any' : stringValue(to);
    const known = next === 'any' || next === 'odd' || next === 'even';
    return { name: 'pagebreak', block: b.index, next: known ? next : 'any', side: null, plain: known && positional(args).length === 0 };
  }
  // One of some other length, or at a slant, stays as it was written.
  if (only.name === 'line') return value('length') === '100%' && args.every((a) => a.name === 'length' || a.name === 'stroke') ? { name: 'line', block: b.index, plain: true } : null;
  if (only.name === 'colbreak') return { name: 'column', block: b.index, plain: true };
  if (only.name === 'v') {
    const [much] = positional(args);
    const high = much?.type === 'value' ? much.source.trim() : '';
    return args.length === 1 && /^\d*\.?\d+(em|cm|mm|pt|in|fr)$/.test(high) ? { name: 'space', block: b.index, high, plain: true } : null;
  }
  const marked = MARKED[only.name];
  if (only.name !== 'outline' && !marked) return null;
  const heading = named(args, 'title');
  let title: string | null = null;
  let known = true;
  if (heading?.type === 'content' && heading.inlines.every((i) => i.type === 'text' && i.marks.length === 0)) title = wordsOf(heading.inlines);
  else if (value('title') === 'none') title = '';
  else if (heading && value('title') !== 'auto') known = (title = stringValue(value('title')!)) !== null;
  if (marked) return { name: 'outline', block: b.index, of: marked, title, depth: null, plain: known && positional(args).length === 0 };
  const depth = value('depth') ?? 'none';
  const deep = /^[1-6]$/.test(depth) ? Number(depth) : null;
  // What it lists: headings, or what the form can set.
  const target = value('target');
  const of = target === undefined || target === 'heading' ? 'headings' : TARGETS[/^figure\.where\(kind:\s*(\w+)\)$/.exec(target)?.[1] ?? ''];
  return { name: 'outline', block: b.index, of: of ?? 'headings', title, depth: deep, plain: known && (deep !== null || depth === 'none') && positional(args).length === 0 && of !== undefined };
}

/** The block's words in the source, as they are written. */
function written(view: EditorView, b: BlockView, raw: Uint8Array = new TextEncoder().encode(view.source)): string {
  return new TextDecoder().decode(raw.subarray(b.range.start, b.range.end)).trim();
}

/** Settings, rules, names and what brings in the template (#31) or live data print nothing of their own. */
const isSetting = (text: string) => /^#(set|show|import|let)(?![\w-])/.test(text);

/** A page break after which the pages count from the start again, as the shell writes it. */
const COUNTS_AGAIN = /^#pagebreak\((?:to: "(odd|even)")?\)(?:\n#set page\(numbering: ("[^"\\\n]+")\))?\n#counter\(page\)\.update\((\d+)\)\n#pagebreak\(weak: true\)$/;

/** A page break that turns the pages after it (issue #277) or has them count again (#447), or pages of a PDF (#531), or null. A turn before the first words is a setting of the whole document. */
function turnOf(view: EditorView, b: BlockView, raw?: Uint8Array): Piece | null {
  if (b.kind.type !== 'locked') return null;
  const papers = papersOf(written(view, b, raw));
  if (papers) return { name: 'papers', block: b.index, plain: true, ...papers };
  const again = COUNTS_AGAIN.exec(written(view, b, raw));
  if (again) return { name: 'pagebreak', block: b.index, next: (again[1] as NextPage | undefined) ?? 'any', side: null, restart: { from: Number(again[3]), ...(again[2] ? { look: again[2] } : {}) }, plain: true };
  const side = /^#set page\(flipped: *(true|false),? *\);?$/.exec(written(view, b, raw));
  const words = (o: BlockView) => o.kind.type !== 'break' && o.kind.type !== 'comment' && !(o.kind.type === 'locked' && isSetting(written(view, o, raw)));
  if (!side || !view.blocks.slice(0, b.index).some(words)) return null;
  return { name: 'pagebreak', block: b.index, next: 'any', side: side[1] === 'true', plain: true };
}

/** The table of contents or page break at `block`, or null, and whether the pages before it lie on their side. `whole` is whether the whole document's do, which in a chapter is another file's to say. */
export function pieceIn(view: EditorView, block: number, whole = view.settings?.flipped === 'true'): { piece: Piece; before: boolean } | null {
  const at = view.blocks[block];
  const raw = new TextEncoder().encode(view.source);
  const piece = at && (pieceOf(at) ?? turnOf(view, at, raw));
  if (!piece) return null;
  const turns = view.blocks.slice(0, block).map((b) => turnOf(view, b, raw));
  const last = turns.findLast((t) => t?.name === 'pagebreak' && t.side !== null);
  return { piece, before: last?.name === 'pagebreak' ? last.side === true : whole };
}

/** Which file is all there is in a block, as it is written there: a chapter (issue #207). */
export function chapterFile(source: string): string | null {
  const m = /^#include\s+("(?:[^"\\]|\\.)*")\s*;?$/.exec(source.trim());
  return m && stringValue(m[1]!);
}

/** The chapters in a view: each block that is one, with its file as it is written there. */
export function chaptersIn(view: EditorView): Map<number, string> {
  const locked = view.blocks.filter((b) => b.kind.type === 'locked');
  if (locked.length === 0) return new Map();
  const [raw, decoder] = [new TextEncoder().encode(view.source), new TextDecoder()];
  return new Map(locked.flatMap((b) => [[b.index, chapterFile(decoder.decode(raw.subarray(b.range.start, b.range.end)))] as const]).filter((x): x is [number, string] => x[1] !== null));
}

/** The document's file that `from` means by `path`, or null for one outside its folder. */
export function fileFrom(from: string, path: string): string | null {
  const parts = path.startsWith('/') ? [] : from.split('/').slice(0, -1);
  for (const part of path.split('/')) {
    if (part === '..') {
      if (parts.pop() === undefined) return null;
    } else if (part !== '' && part !== '.') parts.push(part);
  }
  return parts.join('/');
}

/** How high a line of words is, which is what people count empty space in. */
export const LINE = 1.5;

/** How much space `high` is, for a person. */
function spaceIn(high: string): string {
  const much = parseFloat(high);
  if (high.endsWith('fr')) return 'all that the page has left';
  if (!high.endsWith('em')) return high.replace(/[a-z]+$/, ' $&');
  const lines = Math.round((much / LINE) * 10) / 10;
  return `${lines} ${lines === 1 ? 'line' : 'lines'}`;
}

/** The lines of a table of contents or a list of sources, under its name in the writing. */
function drawnContents(lines: readonly ContentsLine[]): DOMOutputSpec {
  // Lists of figures and of deeper headings alone start at the side too.
  const least = Math.min(...lines.map((l) => l.level));
  return [
    'ul',
    { class: 'q-contents' },
    ...lines.map((l): DOMOutputSpec => [
      'li',
      { style: `padding-inline-start: ${(l.level - least) * 1.5}em` },
      ...(l.number ? [['span', { class: 'q-contents-number' }, l.number] as DOMOutputSpec] : []),
      ['span', { class: 'q-contents-words' }, l.words],
      ...(l.page ? [['span', { class: 'q-contents-page' }, l.page] as DOMOutputSpec] : []),
    ]),
  ];
}

/** What the `call` at byte `at` lists on the pages, as JSON, or null before they are drawn. */
function listedAt(at: number, raw: Uint8Array, call: string, all: Printed['contents']): string | null {
  if (!all) return null;
  const lines = all[decoder.decode(raw.subarray(0, at)).split(call).length - 1];
  return lines?.length ? JSON.stringify(lines) : null;
}

/** What a PDF is, from what a screen reader says for each of its pages. */
export const whatIs = (said: string) => said.replace(/, (?:page )?$/, '').trim();

/** `1, 2, 3, 5` as `1-3, 5`. */
export function pagesShort(pages: readonly number[]): string {
  const runs: [number, number][] = [];
  for (const n of pages) {
    const last = runs.at(-1);
    if (last && last[1] === n - 1) last[1] = n;
    else runs.push([n, n]);
  }
  return runs.map(([a, b]) => (a === b ? `${a}` : b === a + 1 ? `${a}, ${b}` : `${a}-${b}`)).join(', ');
}

const pagesInWords = (pages: readonly number[]) => (pages.length === 1 ? `page ${pages[0]}` : `pages ${pagesShort(pages).replace(/(\d)-(\d)/g, '$1 to $2')}`);

/** What a table of contents or page break says of itself in the writing. */
function pieceDetail(p: Piece): string | null {
  if (p.name === 'line' || p.name === 'column') return null;
  if (p.name === 'space') return spaceIn(p.high);
  if (p.name === 'papers') return `${whatIs(p.said)}, ${pagesInWords(p.pages)}${p.own ? `, ${p.pages.length > 1 ? 'each ' : ''}on a page of its own` : ''}${p.listed === null ? '' : ', in the table of contents'}`;
  if (p.name === 'pagebreak' && p.side !== null) return p.side ? 'to pages on their side' : 'to upright pages';
  if (p.name === 'pagebreak') {
    const to = p.next === 'any' ? null : p.next === 'odd' ? 'to a right-hand page' : 'to a left-hand page';
    const { from, look } = p.restart ?? {};
    // The first is one that people know by its look.
    const again = from === undefined ? null : `page numbers start again at ${from === 1 && look ? look.slice(1, -1) : from}`;
    return [to, again].filter((x) => x !== null).join(', ') || null;
  }
  const depth = p.depth === null ? null : p.depth === 1 ? 'top headings only' : `down to heading ${p.depth}`;
  return [p.title === '' ? 'no title' : p.title, depth].filter((x) => x !== null).join(', ') || null;
}

/** Whole-block calls a writer meets in starters and templates, in plain words. */
const CALL_NAMES: Record<string, string> = {
  outline: 'Table of contents',
  bibliography: 'Bibliography',
  pagebreak: 'Page break',
  line: 'Line across the page',
  colbreak: 'Column break',
  v: 'Empty space',
  papers: 'Pages of a PDF',
};

const SET_NAMES: Record<string, string> = {
  document: 'Document settings',
  page: 'Page settings',
  text: 'Text settings',
  par: 'Paragraph settings',
  heading: 'Heading settings',
  figure: 'Figure settings',
  table: 'Table settings',
  list: 'List settings',
  enum: 'Numbered list settings',
  math: 'Maths settings',
  bibliography: 'Bibliography settings',
  footnote: 'Footnote settings',
  outline: 'Contents settings',
};

/** Whether a locked block of Typst letters the headings after it, as Quoin writes it before the first appendix. */
const startsAppendices = (source: string): boolean => /^#set heading\(numbering: "A/.test(source.trim());

/** Whether the appendices of a file start somewhere in it. */
export const hasAppendices = (view: EditorView): boolean => /^#set heading\(numbering: "A\.1", supplement: \[Appendix\]\)\n#counter\(heading\)\.update\(0\)$/m.test(view.source);

/** Whether the headings at byte `at` of a file are lettered, as appendices. */
export function letteredAt(view: EditorView, at: number): boolean {
  const raw = new TextEncoder().encode(view.source);
  return view.blocks.some((b) => b.kind.type === 'locked' && b.range.end <= at && startsAppendices(new TextDecoder().decode(raw.subarray(b.range.start, b.range.end))));
}

/**
 * A plain name for a locked block of Typst, from its source: a new
 * document starts with three `#set` rules, and "set" told nobody what
 * they were for. Answers undefined when there is nothing better to say
 * than the mapper's own label.
 */
export function describeLocked(source: string): string | undefined {
  const text = source.trim();
  if (startsAppendices(text)) return 'Appendices start here, with letters';
  if (/^#counter\(heading\)\.update\(0\)$/.test(text)) return 'Heading numbers start again';
  const set = /^#set\s+([\w.-]+)\s*\(([\s\S]*)\)\s*$/.exec(text);
  if (set) {
    const name = SET_NAMES[set[1]!] ?? `${set[1]} settings`;
    const args = set[2]!.replace(/\s+/g, ' ').trim();
    return args ? `${name}: ${args.length > 60 ? `${args.slice(0, 59)}…` : args}` : name;
  }
  if (text.startsWith('#show list: it =>') && text.includes('[☐☑☒]')) return 'Boxes to tick in place of bullets';
  const show = /^#show\b/.test(text);
  const layout = /^#show:\s*([\w-]+)\s*$/.exec(text);
  if (layout) return `Page layout: ${layout[1]!.replaceAll('-', ' ')}`;
  if (show) return 'Style rule';
  const use = /^#import\s+"([^"]+)"/.exec(text);
  if (use?.[1] === 'template/lib.typ') return 'Uses this document’s template';
  if (use) return `Uses ${use[1]}`;
  const def = /^#let\s+([\w-]+)/.exec(text);
  if (def) return `Defines ${def[1]}`;
  const call = /^#([\w.-]+)\s*\(/.exec(text);
  if (call && CALL_NAMES[call[1]!]) return CALL_NAMES[call[1]!];
  return undefined;
}

/**
 * The figure, frame, box, table of contents or page break that ends the document, by its index in the shell's
 * view. Nothing after it takes the cursor, so the keys and clicks that
 * would go there make a paragraph instead (issue #178).
 */
export function lastFigure(doc: PMNode): number | null {
  const last = doc.lastChild;
  return last && ['figure', 'pictures', 'frame', 'piece', 'edge'].includes(last.type.name) ? (last.attrs['index'] as number) : null;
}

/** Is this position in the last thing of the document's last block: its caption, its last row of cells, or its only picture? */
export function inLastLine(built: Built, pm: number): boolean {
  const { doc } = built;
  const last = doc.lastChild;
  if (last?.type.name === 'piece') return pm >= doc.content.size - last.nodeSize;
  // The last line in the box that ends it.
  if (last?.type.name === 'edge') return pm >= doc.content.size - last.nodeSize - (doc.childCount > 1 ? doc.child(doc.childCount - 2).nodeSize : 0);
  if (!last?.lastChild) return false;
  const end = doc.content.size - 1;
  if (pm < end - last.lastChild.nodeSize) return false;
  const here = blockAt(built, pm);
  if (here?.role !== 'cell') return true;
  const cells = built.blocks.filter((b) => b.role === 'cell' && b.cell!.table.start === here.cell!.table.start);
  return here.cell!.row === cells.at(-1)!.cell!.row;
}

/** What the shell calls the style of blocks that are kept on one page, which is none of the document's (issue #455). */
export const KEPT = 'block';

/** What the shell calls the style of blocks that are in `count` columns while the rest of the page is not (issue #501). */
export const inColumns = (count: number) => `columns(${count})`;

/** How many columns a style of that kind has, or 0 for any other. */
export const partColumns = (style: string) => [2, 3].find((n) => style === inColumns(n)) ?? 0;

/** What to call blocks with one of these round them, or null where the style is one of the document's. */
export function roundLabel(style: string): string | null {
  if (style === KEPT) return 'Kept on one page';
  const count = partColumns(style);
  return count > 0 ? `In ${count === 2 ? 'two' : 'three'} columns` : null;
}

/** What can go round blocks: a box in a style of the document, one page for all of them, or columns. */
export type Round = 'box' | 'kept' | 'columns';

/** The box round several blocks that this one is in, or an end of: its style, and the block it starts with (issue #454). With `kind`, what is kept on one page or in columns. */
export function boxRound(built: Built, block: BlockMap, kind: Round = 'box'): { style: string; index: number } | null {
  const open: BlockMap[] = [];
  const counts = (b: BlockMap) => (b.box!.style === KEPT ? 'kept' : partColumns(b.box!.style) > 0 ? 'columns' : 'box') === kind;
  for (const b of built.blocks) {
    if (b === block) {
      if (b.box && counts(b)) return { style: b.box.style, index: b.index };
      // From an end of the other kind, what is round that.
      const round = open.findLast(counts);
      return round ? { style: round.box!.style, index: round.index } : null;
    }
    if (b.box?.starts) open.push(b);
    else if (b.box) open.pop();
  }
  return null;
}

/** Each block in a box round several, with the style of the box, in the order they come. */
export function boxed(doc: PMNode): { from: number; to: number; style: string }[] {
  const out: { from: number; to: number; style: string }[] = [];
  const open: string[] = [];
  doc.forEach((node, from) => {
    if (node.type.name !== 'edge') {
      if (open.length > 0) out.push({ from, to: from + node.nodeSize, style: open.at(-1)! });
    } else if (node.attrs['starts']) open.push(node.attrs['style'] as string);
    else open.pop();
  });
  return out;
}

/** The block a ProseMirror position is in. */
export function blockAt(built: Built, pm: number): BlockMap | undefined {
  return built.blocks.find((b) => pm >= b.pmFrom && pm <= b.pmTo);
}

/**
 * The source byte offset for a ProseMirror position. Between two runs it
 * takes the end of the one before, so typing carries on the formatting
 * there, as ProseMirror itself does.
 */
export function toSource(built: Built, pm: number, side: 'before' | 'after' = 'before'): number | undefined {
  const block = blockAt(built, pm);
  if (!block || !block.editable) return undefined;
  if (block.runs.length === 0) return contentStart(block);
  if (side === 'after') {
    // The start of a selected range belongs to the run after it, so that
    // selecting a whole bold word never takes in its `*`.
    for (const [n, r] of block.runs.entries()) {
      // From the end of the line before an item, so that what is left of both joins.
      if (pm === r.pmFrom) return r.sign && n > 0 ? block.runs[n - 1]!.src.end : r.src.start;
      if (pm < r.pmTo) return r.exactText !== undefined ? r.src.start + bytes(r.exactText.slice(0, pm - r.pmFrom)) : r.src.start;
    }
  }
  for (let i = block.runs.length - 1; i >= 0; i--) {
    const r = block.runs[i]!;
    if (pm > r.pmTo) return r.src.end;
    if (pm === r.pmTo) return r.src.end;
    if (pm > r.pmFrom) return r.exactText !== undefined ? r.src.start + bytes(r.exactText.slice(0, pm - r.pmFrom)) : r.src.end;
    if (pm === r.pmFrom && i === 0) return r.src.start;
  }
  return block.runs[0]!.src.start;
}

/** A selection's source range: its start belongs to the run after, its end to the run before. */
export function toSourceRange(built: Built, from: number, to: number): { from: number; to: number } | undefined {
  let end = toSource(built, to);
  let start = toSource(built, from, from < to ? 'after' : 'before');
  if (from === to) {
    // What is typed at either end of a link goes beside it.
    const runs = blockAt(built, from)?.runs ?? [];
    const here = runs.findLast((r) => r.pmTo === from && r.pmFrom < from);
    const aside = here ? here.after : runs[0]?.pmFrom === from ? runs[0].before : undefined;
    if (aside !== undefined) start = end = aside;
  }
  if (from < to) {
    // A selection that starts or ends on something the editor leaves alone,
    // as select all does on a document's settings, takes in whole text
    // blocks up to it; the shell keeps the settings (#114).
    if (start === undefined) start = built.blocks.find((b) => b.editable && b.role === 'block' && b.pmFrom >= from && b.pmFrom < to)?.src.start;
    if (end === undefined) end = [...built.blocks].reverse().find((b) => b.editable && b.role === 'block' && b.pmTo <= to && b.pmTo > from)?.src.end;
  }
  if (start === undefined || end === undefined) return undefined;
  return { from: Math.min(start, end), to: end };
}

/** Where typing starts in a block with no text: after a block's marker, inside a cell's brackets. */
function contentStart(block: BlockMap): number {
  return block.empty;
}

/** The ProseMirror position for a source byte offset, the nearest one when it falls inside markup. */
export function toPm(built: Built, src: number): number {
  let best = built.blocks[0]?.pmFrom ?? 1;
  // Who a quotation is from is drawn after its words and written before them.
  const from = built.blocks.find((b) => b.source && src > b.src.start && src < b.src.end);
  let table = -1;
  for (const block of from ? [from] : built.blocks) {
    // Before the first cell of a table is what the table is, and not a place of its own.
    if (src < block.src.start) return block.cell && src > block.cell.table.start && block.cell.table.start !== table ? block.pmFrom : best;
    table = block.cell?.table.start ?? -1;
    if (!block.editable) {
      best = block.pmTo;
      continue;
    }
    best = block.pmTo;
    if (src > block.src.end) continue;
    for (const r of block.runs) {
      if (src < r.src.start) return r.pmFrom;
      if (src <= r.src.end) {
        if (r.exactText === undefined) return src === r.src.start ? r.pmFrom : r.pmTo;
        // Walk characters until their bytes reach the offset.
        let b = r.src.start;
        let i = 0;
        for (const ch of r.exactText) {
          if (b >= src) break;
          b += bytes(ch);
          i += ch.length;
        }
        return r.pmFrom + i;
      }
    }
    return block.pmTo;
  }
  return best;
}

/**
 * Where the cursor goes for `caret`, a place that the shell names. One among
 * the settings of a table, as when a change to them is undone, leaves a cursor
 * at `was` in its cell of that table.
 */
export function caretAt(built: Built, caret: number, was?: number): number {
  const within = ({ start, end }: SourceRange, at: number) => start <= at && at <= end;
  const cell = was === undefined ? undefined : built.blocks.find((b) => b.cell && within(b.src, was))?.cell;
  const stays = cell && within(cell.table, caret) && !built.blocks.some((b) => within(b.src, caret));
  return stays ? was! : caret;
}

/**
 * The link that the selection is in or at the end of. `mixed` when it takes
 * in some words of a link and some that are not.
 */
export function linkAt(doc: PMNode, from: number, to: number): Link | 'mixed' | null {
  const of = (n: PMNode | null | undefined): Link | null => {
    if (n?.type.name === 'chip' && n.attrs['kind'] === 'link') return { from: n.attrs['from'] as number, to: n.attrs['to'] as number, url: n.attrs['target'] as string, bare: true };
    const mark = n?.marks.find((m) => m.type.name === 'link');
    return mark ? { from: mark.attrs['from'] as number, to: mark.attrs['to'] as number, url: mark.attrs['url'] as string | null } : null;
  };
  if (from === to) {
    const $at = doc.resolve(from);
    // A bare address is a chip: beside one, the cursor is not in it.
    const beside = [$at.nodeBefore, $at.nodeAfter].filter((n) => n?.type.name !== 'chip' || n.attrs['kind'] !== 'link');
    return of(beside[0]) ?? of(beside[1]);
  }
  const found: (Link | null)[] = [];
  doc.nodesBetween(from, to, (n) => {
    if (n.isInline) found.push(of(n));
  });
  const first = found[0] ?? null;
  if (found.every((l) => l?.from === first?.from)) return first;
  return 'mixed';
}

/** The file's `#bibliography(...)` call and the style it names, for the style picker (issue #21). */
export function bibliographyCall(view: EditorView): { call: SourceRange; style: string | null } | null {
  for (const b of view.blocks) {
    for (const i of b.inlines) {
      if (i.type !== 'call' || i.name !== 'bibliography') continue;
      const style = named(i.args ?? [], 'style');
      return { call: i.range, style: style?.type === 'value' ? stringValue(style.source) : null };
    }
  }
  return null;
}

/** What the pages lay out as a block, drawn in the writing where it stands in an item. */
const DRAWN = new Set(['align', 'block', 'data-chart', 'data-table', 'figure', 'grid', 'line', 'quote', 'rect', 'stack', 'table']);

/** The source of `i` when it stands on its own in the item `b` and is drawn as the pages have it (issue #423). */
function standsIn(kind: BlockKind, inlines: Inline[], n: number, source: (range: SourceRange) => string): string | null {
  if (!['list_item', 'enum_item', 'tick_item'].includes(kind.type)) return null;
  const i = inlines[n]!;
  if (!(i.type === 'raw' ? i.block : i.type === 'call' && DRAWN.has(i.name))) return null;
  // A picture has a place of its own.
  const shown = figureIn([i]);
  if (shown && isPicture(shown)) return null;
  const apart = (o: Inline | undefined) => o === undefined || (o.type === 'text' && /^\s*\n/.test(o.text)) || o.type === 'label';
  return apart(inlines[n - 1]) && apart(inlines[n + 1]) ? source(i.range) : null;
}

/** The sources of what stands on its own in the items of a view. */
export function piecesIn(view: EditorView): string[] {
  const raw = new TextEncoder().encode(view.source);
  const source = (r: SourceRange) => new TextDecoder().decode(raw.subarray(r.start, r.end));
  return view.blocks.flatMap((b) => b.inlines.flatMap((_, n) => standsIn(b.kind, b.inlines, n, source) ?? []));
}

/** Every equation in a view, those in notes, captions and cells too. */
export function mathsIn(view: EditorView): (Inline & { type: 'math' })[] {
  const out: (Inline & { type: 'math' })[] = [];
  const inArgs = (args: Arg[]) => {
    for (const a of args) {
      if (a.type === 'content') walk(a.inlines);
      else if (a.type === 'call') inArgs(a.args);
    }
  };
  const walk = (inlines: Inline[]) => {
    for (const i of inlines) {
      if (i.type === 'math') out.push(i);
      else if (i.type === 'call') inArgs(i.args ?? []);
    }
  };
  for (const b of view.blocks) walk(b.inlines);
  return out;
}

/** Words for spelling (issue #22): letters, with apostrophes inside. */
const WORD = /\p{L}(?:[\p{L}\p{M}]|['’](?=\p{L}))*/gu;

/** Each word in `text` and where it starts. */
export function wordsIn(text: string): { word: string; index: number }[] {
  return [...text.matchAll(WORD)].map((m) => ({ word: m[0], index: m.index }));
}

/**
 * `wordsIn` for something read again after every letter: a paragraph that
 * reads as it did before is not looked through again. `next` starts a new
 * reading, and forgets the paragraphs that the last one did not meet.
 */
export class WordReader {
  private last = new Map<string, readonly { word: string; index: number }[]>();
  private now = new Map<string, readonly { word: string; index: number }[]>();

  next(): this {
    this.last = this.now;
    this.now = new Map();
    return this;
  }

  read(text: string): readonly { word: string; index: number }[] {
    const known = this.now.get(text) ?? this.last.get(text) ?? wordsIn(text);
    this.now.set(text, known);
    return known;
  }
}

/** Every word the visual editor shows of a view that is in the document's language, for the spelling check. */
export function wordsInView(view: EditorView, words = new WordReader(), document: string | null = null): string[] {
  const out: string[] = [];
  const styles = new Set((view.styles?.character ?? []).map((s) => s.name));
  /** The text as it is drawn: a word that is bold only in part is one word. */
  const read = (inlines: Inline[]): string =>
    inlines
      .map((i) => {
        if (i.type === 'text') return i.exact ? i.text : ' ';
        if (i.type !== 'call') return ' ';
        const body = styles.has(i.name) ? styledBody(i) : dressedBody(i);
        if (body) return isAnother(spokenIn(i), document) ? ' ' : read(body.inlines);
        walkArgs(i.args ?? []);
        return ' ';
      })
      .join('');
  const walk = (inlines: Inline[]) => {
    for (const w of words.read(read(inlines))) out.push(w.word);
  };
  const walkArgs = (args: Arg[]) => {
    for (const a of args) {
      if (a.type === 'content') walk(a.inlines);
      else if (a.type === 'call') walkArgs(a.args);
    }
  };
  words.next();
  for (const b of view.blocks) walk(b.inlines);
  return out;
}

/**
 * How far Backspace or Delete reaches from `pos` in its paragraph: over one
 * character as a person sees it, or over a word with the space beside it.
 */
export function reach(doc: PMNode, pos: number, back: boolean, word: boolean): number {
  const $pos = doc.resolve(pos);
  const all = $pos.parent.textBetween(0, $pos.parent.content.size, undefined, '\ufffc');
  const text = back ? all.slice(0, $pos.parentOffset) : all.slice($pos.parentOffset);
  if (!text) return pos;
  const parts = [...new Intl.Segmenter(undefined, { granularity: word ? 'word' : 'grapheme' }).segment(text)].map((s) => s.segment);
  if (back) parts.reverse();
  let length = parts[0]!.length;
  if (word) {
    const space = (s: string | undefined) => s !== undefined && /^\s+$/.test(s);
    let n = 0;
    while (space(parts[n])) n += 1;
    // At the start of a word, Delete takes the space after it too.
    const lead = n > 0;
    if (n < parts.length) n += 1;
    if (!back && !lead) while (space(parts[n])) n += 1;
    length = parts.slice(0, n).join('').length;
  }
  return back ? pos - length : pos + length;
}

/** Whether the sign of an item in a cell is right before `pos`, or with `ahead` right after it (issue #441). */
export function signBeside(doc: PMNode, pos: number, ahead = false): boolean {
  const $pos = doc.resolve(pos);
  return (ahead ? $pos.nodeAfter : $pos.nodeBefore)?.type.name === 'sign';
}

/** A paragraph's words as they are read, one letter for each position in it. What is not words is U+FFFC. */
export function readOut(block: PMNode): string {
  return block.textBetween(0, block.content.size, undefined, '\ufffc');
}

/** Each paragraph of the page with words to check for grammar (issue #288), once. */
export function paragraphsIn(doc: PMNode): string[] {
  const out = new Set<string>();
  doc.descendants((node) => {
    if (!node.isTextblock) return true;
    const text = node.attrs['prompt'] ? '' : readOut(node);
    if (/\p{L}\s+\p{L}/u.test(text)) out.add(text);
    return false;
  });
  return [...out];
}

/** What was found at a ProseMirror position, with its paragraph and its ProseMirror range. */
export function findingAt(doc: PMNode, pos: number, found: ReadonlyMap<string, readonly GrammarFinding[]>): { paragraph: string; finding: GrammarFinding; from: number; to: number } | null {
  const $pos = doc.resolve(Math.max(0, Math.min(pos, doc.content.size)));
  if (!$pos.parent.isTextblock) return null;
  const paragraph = readOut($pos.parent);
  const finding = found.get(paragraph)?.find((f) => f.from <= $pos.parentOffset && $pos.parentOffset <= f.to);
  return finding ? { paragraph, finding, from: $pos.start() + finding.from, to: $pos.start() + finding.to } : null;
}

/** The word at a ProseMirror position, with its ProseMirror range. */
export function wordAt(doc: PMNode, pos: number): { word: string; from: number; to: number } | null {
  const $pos = doc.resolve(Math.max(0, Math.min(pos, doc.content.size)));
  const parent = $pos.parent;
  if (!parent.inlineContent) return null;
  // Atoms count as one character, so offsets match positions.
  const text = parent.textBetween(0, parent.content.size, undefined, '\ufffc');
  const at = $pos.parentOffset;
  const hit = wordsIn(text).find((w) => w.index <= at && at <= w.index + w.word.length);
  if (!hit) return null;
  const start = $pos.start();
  return { word: hit.word, from: start + hit.index, to: start + hit.index + hit.word.length };
}

/** A web or mail address written as plain words, and where it leads. */
export interface Address {
  from: number;
  to: number;
  url: string;
}

const MAIL = /^[\p{L}\p{N}._%+-]+@(?:[\p{L}\p{N}-]+\.)+\p{L}{2,}$/u;

/** The address that `words` are, without what a sentence puts round one. */
export function addressIn(words: string): Address | null {
  const from = words.length - words.replace(/^[([{<"'“‘]+/, '').length;
  let to = words.length;
  for (; to > from; to--) {
    const last = words[to - 1]!;
    // A bracket belongs to the address when it opens in there.
    const open = last === ')' && words.slice(from, to).split('(').length >= words.slice(from, to).split(')').length;
    if (open || !'.,;:!?…"\'’”)]}>'.includes(last)) break;
  }
  const text = words.slice(from, to);
  if (/^https?:\/\/[\p{L}\p{N}[]/iu.test(text)) return { from, to, url: text.replace(/^https?/i, (s) => s.toLowerCase()) };
  if (/^www\.[\p{L}\p{N}-]+\.\p{L}/iu.test(text)) return { from, to, url: `https://${text}` };
  return MAIL.test(text) ? { from, to, url: `mailto:${text}` } : null;
}

/** The address in plain words that ends at `pos`, or just before the mark that ends its sentence. */
export function addressBefore(doc: PMNode, pos: number): Address | null {
  const $pos = doc.resolve(pos);
  if (!$pos.parent.inlineContent) return null;
  const words = /[^\s\ufffc]*$/.exec($pos.parent.textBetween(0, $pos.parentOffset, undefined, '\ufffc'))![0];
  const found = addressIn(words);
  if (!found) return null;
  const start = pos - words.length;
  const at = { ...found, from: start + found.from, to: start + found.to };
  return doc.rangeHasMark(at.from, at.to, schema.marks['link']!) ? null : at;
}
