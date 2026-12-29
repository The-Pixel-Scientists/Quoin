// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The visual editor pane (issue #12): paragraphs, headings, emphasis and
// lists edited as text, and every piece of Typst the editor does not own
// shown as a chip it never changes. ProseMirror draws the text and keeps
// the cursor; each keystroke goes to the shell as an edit at a source
// offset (see model.ts), and the pane is redrawn from the shell's answer.
// Edits run one at a time in the order they were made, each against the
// newest answer, so fast typing never lands in the wrong place.

import { AllSelection, EditorState, NodeSelection, Selection, TextSelection } from 'prosemirror-state';
import type { Mark as PMMark, Node as PMNode } from 'prosemirror-model';
import { Decoration, DecorationSet, EditorView as PMView } from 'prosemirror-view';
import 'prosemirror-view/style/prosemirror.css';
import type { CSSProperties } from 'react';
import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from 'react';

import { movedWith } from '../../assistant/edits.ts';
import { setVisualEditCommands } from '../../shell/editCommands.ts';
import { matches, moveOf, resolveShortcuts } from '../../shell/shortcuts.ts';
import type { ShortcutCommand } from '../../shell/shortcuts.ts';
import { isMac } from '../../ui/icons.tsx';
import { cellAround, cellBeside, CellsSelection, columnOf, leaving, onwards, rowsOf, saidBeside } from './cells.ts';
import { isAnother, isFromRight } from './language.ts';
import { CLAUSES, DRESSINGS, KEPT, NOTHING_PRINTED, NO_CHAPTERS, NO_EQUATIONS, NO_TARGETS, SIDE_WORDS, WordReader, addressBefore, addressIn, blockAt, boxRound, codeBefore, codeIn, partColumns, inColumns, roundLabel, boxed, build, caretAt, findingAt, inAnother, inLastLine, inText, isItem, languageAmong, lastFigure, linkAt, listRound, paragraphsIn, reach, readOut, signBeside, swapBefore, ENDS, toPm, toSource, toSourceRange, wordAt } from './model.ts';
import type { GrammarFinding } from '../../app/backend.ts';
import { asDropped, hasFiles } from '../../app/drops.ts';
import { actsOnCursor, pressAgain } from './inTurn.ts';
import { Copier, copiedText, heldCopy, hold } from './copied.ts';
import type { HeldCopy } from './copied.ts';
import { readCopied, withPaths } from './clipboard.ts';
import type { Rich } from './clipboard.ts';
import { SvgPictures } from './svgPictures.ts';
import { DropLine } from './dropLine.ts';
import { findIn } from './find.ts';
import { dragEdge, edgeUnder } from './columnDrag.ts';
import { written as columnsOf } from './columns.ts';
import { fitGaps } from './gaps.ts';
import { NO_LOOKS, PapersView, PictureView } from './pictures.ts';
import { halfway, STAYING } from './stay.ts';
import { carryOn } from './series.ts';
import { chartData } from './tableData.ts';
import { givesWay, productsOf, sumOf } from './sums.ts';
import type { Sum } from './sums.ts';
import type { Looks, PictureChange } from './pictures.ts';
import { dragCorner } from './pictureDrag.ts';
import type { BlockKind, Address, BlockMap, Built, Case, CellBlock, ChosenKind, Citation, Code, DataDrawing, DataUse, Dressing, Edit, EditorView, Equations, Heading, HeadingSides, Link, Picture, Printed, RefTarget, Side, SourceRange, Stands, Swap } from './model.ts';
import { nextSize, shareOf } from './sizes.ts';

/** A cursor at `pm`, or the nearest place a cursor can go (never inside a chip or a fixed block). */
const near = (doc: PMNode, pm: number) => Selection.near(doc.resolve(Math.max(0, Math.min(pm, doc.content.size))));

/** A range from `a` to `b` when both are in text, else a cursor at `b`. */
function range(doc: PMNode, a: number, b: number): Selection {
  const from = near(doc, a);
  const to = near(doc, b);
  return from instanceof TextSelection && to instanceof TextSelection ? TextSelection.create(doc, from.head, to.head) : to;
}

/** What a picture and live data are in the document drawn. */
const PICTURES: readonly string[] = ['picture', 'shot', 'data'];

/** Somewhere in the source to come back to; `whole` when it is one thing chosen, such as a chapter or a picture. */
/** Something chosen as one thing, such as a picture: which of its kind it is, and where. */
interface Chosen {
  type: string;
  nth: number;
  at: number;
}

type Spot = { from: number; to: number; whole?: boolean; chosen?: Chosen; cells?: { nth: number; block: CellBlock } };

/** The place of a selection, or undefined where the source has none for it. */
function spotIn(built: Built, selection: Selection): Spot | undefined {
  const { from, to } = selection;
  if (selection instanceof CellsSelection) return { ...(toSourceRange(built, from, to) ?? { from: 0, to: 0 }), ...cellsIn(built.doc, selection) };
  if (selection instanceof NodeSelection && PICTURES.includes(selection.node.type.name)) {
    const at = selection.node.attrs['from'] as number;
    return { from: at, to: at, whole: true };
  }
  const whole = built.blocks.find((b) => !b.editable && b.pmFrom === from && b.pmTo === to);
  return whole ? { from: whole.src.start, to: whole.src.start, whole: true } : toSourceRange(built, from, to);
}

/** Where the block that begins at `at` stands when it is one thing, not text to write in. */
const wholeAt = (built: Built, at: number) => built.blocks.find((b) => !b.editable && b.src.start === at)?.pmFrom;

/** Those of the same kind as what is `chosen`. */
function alike(doc: PMNode, ...types: string[]): number[] {
  const all: number[] = [];
  doc.descendants((n, pos) => void (types.includes(n.type.name) && all.push(pos)));
  return all;
}

/** Which table of the document a block of cells is in, to find them again. */
const cellsIn = (doc: PMNode, sel: CellsSelection) => ({ cells: { nth: alike(doc, 'table').indexOf(sel.table), block: sel.block } });

/** The table that a block of cells is in, in the source, and the block. */
function blockIn({ doc, selection }: EditorState): { from: number; to: number; block: CellBlock } | null {
  if (!(selection instanceof CellsSelection)) return null;
  const { from, to } = doc.nodeAt(selection.table)!.attrs as { from: number; to: number };
  return { from, to, block: selection.block };
}

/** It again after an edit to it, or the nearest place to write when it is gone. */
function sameAs(doc: PMNode, chosen: Chosen): Selection {
  const again = alike(doc, chosen.type)[chosen.nth];
  return again === undefined ? near(doc, chosen.at) : NodeSelection.create(doc, again);
}

/** The selection that a place in the source stands for. */
function chosenAt(built: Built, spot: Spot): Selection {
  if (spot.chosen) return sameAs(built.doc, spot.chosen);
  if (spot.cells) {
    const table = alike(built.doc, 'table')[spot.cells.nth];
    const again = table === undefined ? null : CellsSelection.again(built.doc, table, spot.cells.block);
    if (again) return again;
  }
  const whole = spot.whole ? wholeAt(built, spot.from) : undefined;
  const picture = spot.whole && whole === undefined ? pictureAt(built.doc, spot.from) : null;
  if (picture) return picture;
  return whole === undefined ? range(built.doc, toPm(built, spot.from), toPm(built, spot.to)) : near(built.doc, whole);
}

/** How long letters may be on their way before they show at the cursor. In most documents they are in by then. */
const COMING_MS = 40;
/** Letters that are on their way. A screen reader hears them once they are in. */
function comingLetters(letters: string): HTMLElement {
  const el = document.createElement('span');
  el.setAttribute('aria-hidden', 'true');
  el.className = 'q-coming';
  el.textContent = letters;
  return el;
}

/**
 * Edits that may leave the cursor out of sight: the line that Enter starts at
 * the foot of the window, the end of what was pasted, or what Undo brings back.
 */
const MAY_LEAVE_SIGHT: readonly Edit['op'][] = ['insertText', 'splitBlock', 'breakLine', 'returnInCell', 'leaveList', 'listInCell', 'startAfter', 'goOnSide', 'insertPageBreak', 'insertColumnBreak', 'insertLine', 'insertSpace', 'deleteRange', 'joinWithNext', 'pasteText', 'pasteRich', 'pasteHeld', 'putInOrder', 'linesToTable', 'tableToLines', 'undo', 'redo'];

/** How near the edge of the window the cursor may be, in pixels: there is always a line to see under it. */
const EDGES = { top: 8, bottom: 48, left: 5, right: 5 };

/** How long after the mouse button goes down the cursor may still follow the pointer, while the page is busy. */
const POINTING_MS = 500;

/** The picture or live data whose call begins at `at`. */
function pictureAt(doc: PMNode, at: number): NodeSelection | null {
  let found: number | null = null;
  doc.descendants((n, pos) => {
    if (PICTURES.includes(n.type.name) && n.attrs['from'] === at) found = pos;
    return found === null;
  });
  return found === null ? null : NodeSelection.create(doc, found);
}

export interface VisualEditorHandle {
  /** The page's paragraphs, for the grammar check. */
  paragraphs: () => string[];
  /** The picture that is selected, or whose caption the cursor is in, or the one at a source byte offset. */
  picture: (at?: number) => Picture | null;
  /** Sets the kind of the block the cursor is in. */
  setKind: (kind: ChosenKind) => void;
  /** Puts the cursor at a source byte offset. */
  /** `quiet` puts the cursor there and leaves the keyboard where it is, and `top` brings its line to the top of the window. */
  reveal: (offset: number, how?: 'quiet' | 'top') => void;
  focus: () => void;
  /**
   * Selects match `index` of `query` (wrapping round) and answers how many
   * there are, or 0 (#125). With `from` "cursor", picks the first match
   * at or after the cursor instead of `index`.
   */
  find: (query: string, matchCase: boolean, index: number | 'cursor') => { count: number; index: number };
  /** Stops showing matches. */
  endFind: () => void;
  /** Replaces the selected match of `query`, if it is one, then selects the next. */
  replaceMatch: (query: string, text: string, matchCase: boolean) => Promise<void>;
  /** Bold, italic and the like, as Ctrl+B and Ctrl+I do. */
  toggleMark: (mark: Dressing) => void;
  /** Capitals or small letters, for the selection or the word the cursor is in (issue #385). */
  changeCase: (how: Case) => void;
  /** Takes bold, colours and the like off the selection, or the word the cursor is in. */
  makePlain: () => void;
  /** Remembers how the words at the cursor or selected look, for `giveLook` to give to others. */
  copyLook: () => void;
  /** Makes the selected words, or the one the cursor is in, the next size larger or smaller (issue #475). */
  resize: (up: boolean) => void;
  giveLook: () => void;
  /** Puts the list item the cursor is in, or those selected, under the one above or back out. */
  shiftItems: (inwards: boolean) => boolean;
  /** Puts the cursor at a point of the window, or selects the picture there. What is selected stays so where the point is in it. */
  pointAt: (x: number, y: number) => void;
  /** Where the cursor is in the window: the foot of its line. */
  caretPoint: () => [x: number, y: number] | null;
  /** Types `text` where the cursor is, over what is selected. */
  type: (text: string) => void;
  /** Selects all of the rows, or of the columns, of what is selected in a table, or the whole table. */
  selectCells: (what: 'rows' | 'columns' | 'table') => void;
  /** Writes the sum of the numbers above the cell the cursor is in, or before it, or their average, and answers what it is of (issue #426). Null if there is none. */
  addUp: (language: string, average?: boolean) => Promise<Sum | null>;
  /** Multiplies the two columns before the one the cursor is in, and answers for how many rows (issue #466). */
  multiply: (language: string) => Promise<number>;
  /** The table the cursor is in as a data file for a chart, or null where it has no numbers (issue #492). */
  tableData: () => string | null;
  /** Goes on with the days, dates or numbers of the column or row the cursor is in, and answers in how many cells (issue #489). */
  carryOn: (language: string, along: boolean) => Promise<number>;
  /** Starts a new line in the same paragraph, as Shift+Enter does. */
  breakLine: () => void;
  /** Sets the paragraphs of the selection apart as a quotation, or takes that away. */
  toggleQuotation: () => void;
  /** Has the numbered list the cursor is in count as `form` does, such as `(a)` (issue #257). */
  setCounting: (form: string) => void;
  /** Gives the paragraphs of the selection a style, or takes theirs away, and answers why it was refused, or null. */
  setStyle: (style: string | null, round?: boolean) => Promise<string | null>;
  /** Keeps what is selected on one page, or lets what the cursor is in run over two (issue #455). */
  keepTogether: (on: boolean) => Promise<string | null>;
  /** Makes code of the words that are selected, or answers false when none are (issue #506). */
  makeCode: () => Promise<string | null> | false;
  /** Puts what is selected, or the block or list the cursor is in, in `count` columns while the rest of the page is not, or with 0 takes it out of them (issue #501). */
  putInColumns: (count: number) => Promise<string | null>;
  /** Sets what is selected in the middle or on the right, or back. Answers whether some of it stays where it is, such as a table. */
  toggleSide: (side: Side) => Promise<boolean>;
  /** Moves what the cursor is in, or all that is selected, past the block above or below it. */
  move: (up: boolean) => void;
  /** Puts the list the cursor is in, or what is selected, in order from A to Z or back, or makes a table of the lines (issue #440). */
  arrange: (how: 'up' | 'down' | 'table') => void;
  /** Puts the cursor in a slot of the template, making a line there if it is empty. */
  openSlot: (name: string) => void;
  /** What is selected, as source bytes, or null: words, or a picture or other fixed block. */
  selected: () => { from: number; to: number } | null;
  /** Puts the cursor where a new document's writing starts, and focuses. */
  startWriting: () => void;
  /**
   * Queues one edit, such as alt text or a table change, after any being
   * typed. Answers why it was refused, or null. With `quiet`, a refusal is
   * only answered, not also said. What is put in goes in place of the words
   * `over`, where it says some.
   */
  apply: (edit: Edit, quiet?: boolean, over?: { from: number; to: number }) => Promise<string | null>;
  /** Resolves once everything typed so far is in the document. */
  settled: () => Promise<void>;
  /** Whether an input method is part way through a word. */
  composing: () => boolean;
  /** The source as it is drawn now, after every edit answered so far. */
  source: () => string;
  /** The headings in it. */
  sections: () => readonly Heading[];
  /** The selection in source bytes, and the block it is in. */
  selection: () => { from: number; to: number; place: Place | null; link: Link | 'mixed' | null; /** The cursor is on an empty line. */ blank: boolean; /** The word the cursor is in or after, when nothing is selected. */ word: { from: number; to: number } | null } | null;
}

/**
 * The selection for `now` where its end is before the sign of an item in a
 * cell, or null where it stays. Nothing is written before the first item, and
 * Home goes to where the words of a line start, not to the end of the line
 * above, which is the same place (issue #441).
 */
function pastSign(was: EditorState, now: EditorState, home: boolean): Selection | null {
  const { selection, doc } = now;
  if (!(selection instanceof TextSelection) || !signBeside(doc, selection.head, true)) return null;
  const { $anchor, $head, head } = selection;
  const first = $head.parentOffset === 0 && selection.empty;
  if (!first && !(home && was.selection.head > head)) return null;
  // Left from there goes on to the cell before.
  if (first && !home && was.selection.head === head + 1) return Selection.findFrom(doc.resolve($head.before()), -1, true);
  return TextSelection.create(doc, selection.empty ? head + 1 : $anchor.pos, head + 1);
}

/** A new line in the same paragraph, or what Return does in a cell, in place of what is selected. */
function newLine(b: Built, { selection }: EditorState, op: 'breakLine' | 'returnInCell' = 'breakLine'): Edit[] {
  const r = toSourceRange(b, selection.from, selection.to);
  const here = blockAt(b, selection.head);
  // On an empty line there is nothing to stay with.
  if (!r || !here?.editable || here.blank) return [];
  const add: Edit = { op, at: r.from };
  return r.to > r.from ? [{ op: 'deleteRange', from: r.from, to: r.to }, add] : [add];
}

/** How many words are selected, counted as the shell counts those of a document. */
function wordsBetween({ doc, selection }: EditorState): number {
  if (selection.empty) return 0;
  return selection.ranges.reduce((words, { $from, $to }) => words + wordsFrom(doc, $from.pos, $to.pos), 0);
}

function wordsFrom(doc: PMNode, from: number, to: number): number {
  let words = 0;
  doc.nodesBetween(from, to, (node, pos) => {
    // What the person has not written, such as settings, is no part of it.
    if (['fixed', 'piece', 'edge', 'data'].includes(node.type.name) || node.attrs['prompt'] === true) return false;
    if (!node.isTextblock) return true;
    const said = node.textBetween(Math.max(0, from - pos - 1), Math.min(node.content.size, to - pos - 1), ' ', ({ type, attrs: { kind, note } }) => (type.name === 'sign' ? ' ' : kind === 'math' ? ' x ' : kind === 'footnote' ? ` ${note as string} ` : kind === 'linebreak' || kind === 'parbreak' ? ' ' : ''));
    words += said.split(/\s+/).filter((w) => !/^[.,;:!?)\]}”’»]*$/.test(w)).length;
    return false;
  });
  return words;
}

/** One word, as the shell replaces it in place. */
const PLAIN_WORD = /^[\p{L}\p{N}\p{M}'’-]+$/u;

/** A footnote, cross-reference, citation, bare address or marked word to change (issue #186). */
export interface ChipToChange {
  kind: 'footnote' | 'ref' | 'cite' | 'link' | 'entry';
  from: number;
  to: number;
  /** The label it points at, or the address. */
  target: string | null;
  /** The page or other words after a citation. */
  words?: string;
  /** A cross-reference that says the page (issue #533). */
  page?: boolean;
}

const CHANGEABLE: readonly string[] = ['footnote', 'ref', 'cite', 'link', 'entry'] satisfies ChipToChange['kind'][];

/** Where the cursor is, for the toolbar: the kind of text and, in a table, the cell. */
export type Place = Pick<BlockMap, 'index' | 'kind' | 'role' | 'cell' | 'frame' | 'picture' | 'shared' | 'style' | 'title' | 'side' | 'promptLevel'> & {
  /** Bold, italic and the like at the cursor, counting a choice made before typing (#123). */
  marks?: readonly Dressing[];
  /** The colour the words were given, as `#rrggbb`, or `mixed` (issue #281). */
  colour?: string | null;
  /** The size they were given, such as `1.5em`, or `mixed` (issue #475). */
  size?: string | null;
  /** The code of the language they say they are in, or `mixed` (issue #497). */
  language?: string | null;
  /** The character style the cursor is in, by its name in the source. */
  wordStyle?: string | null;
  /** The cursor is in a link, or the selection is all of one. */
  link?: boolean;
  /** The block an empty line that is not in the source yet comes after. */
  after?: number;
  /** The cells that are selected, when they are more than one. */
  cells?: CellBlock;
  /** In a cell, what the line is (issue #441). */
  line?: BlockKind;
  /** Several paragraphs or items are selected. */
  several?: boolean;
  /** The line has a tab in it (issue #437). */
  tabbed?: boolean;
  /** The style of the box round several blocks that it is in (issue #454). */
  box?: string;
  /** Whether that is kept on one page (issue #455). */
  kept?: boolean;
  /** How many columns it is in where the rest of the page is not, or 0. */
  columns?: number;
};

interface Props {
  /** What is being dragged out of the writing, in source bytes; null once it is let go (issue #31). */
  onDrag?: (range: { from: number; to: number } | null) => void;
  /** Something was dropped on a slot's name or its empty line. */
  onDropSlot?: (name: string, data: DataTransfer) => void;
  /** Files were dropped on the writing, at a source byte offset where they fell in some text. */
  onDropFiles?: (data: DataTransfer, at: number | null) => void;
  /** The copied picture, for a paste that brought nothing; empty when there is none. */
  pastedPicture?: (() => Promise<ArrayBuffer>) | undefined;
  /** Puts the pictures of a paste in the document's folder. `done`, once the words are in, takes back those that nothing names. */
  onPastedFiles?: ((files: File[]) => Promise<{ paths: (string | null)[]; done: () => void }>) | undefined;
  file: string;
  view: EditorView;
  /** Basic hides the document's settings (#124); the cursor steps past them. */
  hideSettings?: boolean;
  /** Paragraphs start with an indented line, and have no space between them (issue #374). */
  indented?: boolean;
  /** So do those that follow no other (issue #551). */
  indentedAll?: boolean;
  /** What a few letters stand for, as the person has it in Preferences. */
  swaps?: readonly Swap[];
  /** Main headings have a line under them (issue #507). */
  ruled?: boolean;
  captionsAbove?: boolean;
  /** Whether the words of a dark cell are white. */
  light?: boolean;
  /** Where the headings of each level stand, in a chapter as its main file says. */
  headingSides?: HeadingSides;
  /** The document's language, or null when it does not say. */
  language?: string | null;
  /** Sends one edit; answers the new view, or throws with why it was refused. */
  send: (edit: Edit) => Promise<EditorView>;
  /** The new view after an edit, for the store and the preview. */
  onView: (view: EditorView) => void;
  /** Whether something open remembers a place in the text, so an assistant's change must wait. */
  isHeld?: () => boolean;
  /** An edit was refused. */
  onRefused: (why: string) => void;
  /** The cursor moved, as a source byte offset. */
  onCaret?: (offset: number) => void;
  /** How many words are selected. */
  onChosen?: (words: number) => void;
  /** Where the cursor is, for the toolbar. */
  onPlace?: (place: Place | null) => void;
  /** What the cursor is on, in words, when it is no paragraph, heading or list item. */
  onThing?: (what: string) => void;
  /** The person asked to change a picture: its alt text, its size and side, or what of it shows. */
  onAlt?: (picture: Picture, what?: Exclude<PictureChange, 'alt'>) => void;
  /** A picture is to be chosen for where the cursor is. */
  onAddPicture?: () => void;
  /** The person asked to edit a locked piece of Typst, at these source bytes. */
  onLocked?: (range: SourceRange) => void;
  /** The person pressed the keys for a footnote, cross-reference, citation or link. */
  onAsk?: (what: (typeof ASKS)[number]) => void;
  /** The person chose a footnote, reference, citation or address to change. */
  onChip?: (chip: ChipToChange) => void;
  /** The person chose a table of contents or page break to change, or a chapter to open, by its index in the shell's view. */
  onPiece?: (block: number) => void;
  /** Bibliography entries, so citations read as their authors and year (issue #21). */
  citations?: readonly Citation[];
  /** What each use of live data looks like now, by its source (issue #27). */
  drawings?: ReadonlyMap<string, DataDrawing>;
  /** What each equation looks like, by its source. */
  equations?: Equations;
  /** What each chapter is called, by its file as it is written here (issue #207). */
  chapters?: ReadonlyMap<string, string>;
  /** What the document's other files name, for cross-references to read as words (#212). */
  elsewhere?: readonly RefTarget[];
  /** The numbers that the pages print (issue #325). */
  printed?: Printed;
  /** The pictures, by the path each is written with (#169). */
  pictures?: Looks;
  /** The person asked to change a number, table or chart from a data file. */
  onData?: (use: DataUse) => void;
  /** Words to underline as misspelt (issue #22). */
  misspelt?: ReadonlySet<string>;
  /** The person asked to edit an equation: its whole `$...$` and where it is (issue #20). */
  onMath?: (math: { range: SourceRange; source: string; alt: string }) => void;
  /** The person asked to change code, or to write some in place of the fence they typed (issue #506). */
  onCode?: (code: Code | { fence: { from: number; to: number }; language: string }) => void;
  /** Source byte ranges with a comment on them, to mark (issue #28). */
  commented?: readonly { from: number; to: number }[];
  /** Tab, or Shift+Tab, is about to move the keyboard out of the writing. */
  onTabOut?: (back: boolean) => void;
  /** Every command's keys, from the workspace preset. Quoin's own when left out. */
  shortcuts?: Record<ShortcutCommand, string>;
  /** The person asked about a word's spelling (F7, or a right-click on an underlined word); its range is in source bytes. */
  onSpelling?: (word: { word: string; from: number; to: number }) => void;
  /** What the grammar check found, by the paragraph it is in (issue #288). */
  grammar?: Grammar;
  /** The person asked about one of those, with the same key or click as for spelling. */
  onGrammar?: (asked: GrammarAsked) => void;
}

type Grammar = ReadonlyMap<string, readonly GrammarFinding[]>;

/** A finding asked about: its words, and their range in source bytes, or null where they cannot be changed in one go. */
export interface GrammarAsked {
  paragraph: string;
  finding: GrammarFinding;
  words: string;
  at: { from: number; to: number } | null;
}

const NO_GRAMMAR: Grammar = new Map();

/** Two lines under what the grammar check found, so that it does not look like a spelling. */
function grammarMarks(doc: PMNode, found: Grammar, language: string | null): Decoration[] {
  const marks: Decoration[] = [];
  if (found.size === 0) return marks;
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    for (const f of found.get(readOut(node)) ?? []) if (!inAnother(node, f.from, f.to, language)) marks.push(Decoration.inline(pos + 1 + f.from, pos + 1 + f.to, { class: 'q-grammar' }));
    return false;
  });
  return marks;
}

/** Underlines each misspelt word, also one that is bold only in part. */
function spellingMarks(doc: PMNode, misspelt: ReadonlySet<string>, words: WordReader, language: string | null): Decoration[] {
  const marks: Decoration[] = [];
  if (misspelt.size === 0) return marks;
  words.next();
  doc.descendants((node, pos) => {
    if (!node.isTextblock || node.attrs['prompt']) return !node.isTextblock;
    // Atoms count as one character, so offsets match positions.
    for (const w of words.read(node.textBetween(0, node.content.size, undefined, '\ufffc'))) {
      if (misspelt.has(w.word) && !inAnother(node, w.index, w.index + w.word.length, language)) marks.push(Decoration.inline(pos + 1 + w.index, pos + 1 + w.index + w.word.length, { class: 'q-misspelt' }));
    }
    return false;
  });
  return marks;
}

const NO_WORDS: ReadonlySet<string> = new Set();
const NO_RANGES: readonly { from: number; to: number }[] = [];

/** A soft highlight under text that has a comment on it. */
function commentMarks(doc: PMNode, built: Built, ranges: readonly { from: number; to: number }[]): Decoration[] {
  const out: Decoration[] = [];
  for (const r of ranges) {
    const from = toPm(built, r.from);
    const to = toPm(built, r.to);
    if (to > from && to <= doc.content.size) out.push(Decoration.inline(from, to, { class: 'q-commented' }));
  }
  return out;
}

/**
 * "Start writing here." on the first empty paragraph of a document that has
 * no writing yet (#128). It is a hint drawn by the editor, never text in
 * the document, so it goes when typing starts and never prints.
 */
function startHint(doc: PMNode, built: Built): Decoration[] {
  const blocks = built.blocks.filter((b) => b.role === 'block');
  if (blocks.some((b) => b.kind.type !== 'heading' && b.pmTo > b.pmFrom)) return [];
  const empty = blocks.find((b) => b.blank || (b.kind.type === 'paragraph' && b.pmTo === b.pmFrom));
  if (!empty) return [];
  const $at = doc.resolve(empty.pmFrom);
  if ($at.depth < 1) return [];
  const node = $at.node($at.depth);
  if (node.content.size > 0) return [];
  const from = $at.before($at.depth);
  return [Decoration.node(from, from + node.nodeSize, { class: 'q-start-hint', 'data-hint': 'Start writing here.' })];
}

/** What one key or input asks for, worked out against the newest answer. */
type Intent = (built: Built, state: EditorState) => Edit[];

const NO_CITATIONS: readonly Citation[] = [];
const NO_DRAWINGS: ReadonlyMap<string, DataDrawing> = new Map();

/** Whether a letter typed after `before` can go in with it: only plain words, so that nothing Quoin does at a mark or a space is missed. */
const goesWith = (before: string, next: string) => /^[\p{L}\p{N}]/u.test(before) && (/^[\p{L}\p{N}]$/u.test(next) || (next === ' ' && /\p{L}$/u.test(before)));

const isMod = (e: KeyboardEvent) => e.metaKey || e.ctrlKey;

const placeOf = (block: BlockMap | undefined | null): Place | null => (block && (!block.piece || block.box) ? { index: block.index, kind: block.kind, role: block.role, cell: block.cell, frame: block.frame, picture: block.picture, shared: block.shared, style: block.style, title: block.title, side: block.frame?.side ?? block.side, promptLevel: block.promptLevel } : null);

/**
 * In Basic the document's settings are hidden (#124), so the cursor never
 * rests on one: it moves on to the text after, or before at the end.
 */
function pastHidden(state: EditorState, hide: boolean, back = false): Selection | null {
  if (!hide) return null;
  const sel = state.selection;
  const hidden = (n: PMNode | null | undefined) => n?.type.name === 'fixed' && n.attrs['setting'] === true;
  if (sel instanceof NodeSelection && hidden(sel.node)) {
    const $at = state.doc.resolve(back ? sel.from : sel.to);
    return Selection.findFrom($at, back ? -1 : 1, true) ?? Selection.findFrom($at, back ? 1 : -1, true);
  }
  if (sel instanceof AllSelection || !sel.empty) return null;
  return null;
}

/** Whether what is selected is one of the template's prompts, all of it (issue #363). */
const onPrompt = ({ $from, $to, empty }: Selection): boolean => !empty && $from.parent.attrs['prompt'] === true && $from.parentOffset === 0 && $to.pos === $from.end();

/** A prompt is chosen as a whole when the cursor gets there, so that what is typed takes its place. */
function wholePrompt({ doc, selection: sel }: EditorState): Selection | null {
  if (!(sel instanceof TextSelection) || !sel.empty || !sel.$head.parent.attrs['prompt'] || sel.$head.parent.content.size === 0) return null;
  return TextSelection.create(doc, sel.$head.start(), sel.$head.end());
}

/** The prompt after the line the cursor is in, or before it, in what the same slot holds. */
function besidePrompt({ doc, selection: sel }: EditorState, back: boolean): Selection | null {
  const step = back ? -1 : 1;
  for (let n = sel.$from.index(0) + step, at = back ? sel.$from.before(1) : sel.$from.after(1); n >= 0 && n < doc.childCount; n += step) {
    const node = doc.child(n);
    if (node.type.name === 'slot') return null;
    if (back) at -= node.nodeSize;
    if (node.attrs['prompt']) return Selection.near(doc.resolve(at + 1));
    if (!back) at += node.nodeSize;
  }
  return null;
}

/**
 * The prompt under the paragraph or heading that the cursor is at the end
 * of. Enter goes on to it, so that none is left behind. One for a heading
 * starts another section, and there may be more to write in this one.
 */
function nextPrompt({ doc, selection: sel }: EditorState): Selection | null {
  if (!(sel instanceof TextSelection) || !sel.empty || sel.$head.depth !== 1) return null;
  const { parent } = sel.$head;
  if (!['paragraph', 'heading'].includes(parent.type.name) || parent.content.size === 0 || sel.head !== sel.$head.end()) return null;
  const after = sel.$head.after(1);
  const next = doc.resolve(after).nodeAfter?.attrs;
  return next?.['prompt'] && !next['level'] ? Selection.near(doc.resolve(after + 1)) : null;
}

/**
 * Where an arrow key leads when the name of one of the template's slots is
 * in the way, or from a prompt. The web view stops beside a name, where the
 * next words would go in the slot before it.
 */
function pastSlot(view: PMView, key: string): Selection | null {
  const back = key === 'ArrowUp' || key === 'ArrowLeft';
  if (!back && key !== 'ArrowDown' && key !== 'ArrowRight') return null;
  const { doc, selection: sel } = view.state;
  const across = key === 'ArrowLeft' || key === 'ArrowRight';
  const prompt = onPrompt(sel);
  if (!prompt && sel instanceof TextSelection && (!sel.empty || !view.endOfTextblock(across ? (back ? 'backward' : 'forward') : back ? 'up' : 'down'))) return null;
  const $at = back ? sel.$from : sel.$to;
  const $edge = $at.depth > 0 ? doc.resolve(back ? $at.before(1) : $at.after(1)) : $at;
  if (!prompt && (back ? $edge.nodeBefore : $edge.nodeAfter)?.type.name !== 'slot') return null;
  return Selection.findFrom($edge, back ? -1 : 1);
}

/**
 * Where Tab leads from the edge of what one of the template's slots holds:
 * to the slot after it, or the one before, as in a form. From the middle of
 * a slot, and past the last, Tab leaves the writing as it does elsewhere.
 * It goes past a slot for a picture, which has no words to type, and to the
 * first prompt in one that has any, not to the heading over it. A slot with no
 * line to write on yet, such as the last, is answered by its name.
 */
function besideSlot(state: EditorState, back: boolean): Selection | string | null {
  const { doc, selection: sel } = state;
  const prompt = onPrompt(sel);
  if (!(sel instanceof TextSelection) || !(sel.empty || prompt)) return null;
  // From one prompt to the next, also once something is written there.
  const atEdge = prompt || (sel.$head.depth === 1 && sel.head === (back ? sel.$head.start() : sel.$head.end()));
  const beside = atEdge && besidePrompt(state, back);
  if (beside) return beside;
  const held: { name: string; from: number; to: number; blocks: number; picture: boolean }[] = [];
  doc.forEach((node, offset) => {
    if (node.type.name === 'slot') held.push({ name: node.attrs['name'] as string, from: offset + node.nodeSize, to: offset + node.nodeSize, blocks: 0, picture: node.attrs['picture'] as boolean });
    else if (held.length > 0) {
      const slot = held[held.length - 1]!;
      slot.to = offset + node.nodeSize;
      slot.blocks += 1;
    }
  });
  const n = held.findIndex((s) => sel.head > s.from && sel.head < s.to);
  const to = back ? held.slice(0, Math.max(n, 0)).findLast((s) => !s.picture) : held.slice(n + 1).find((s) => !s.picture);
  if (n < 0 || !to) return null;
  const first = Selection.findFrom(doc.resolve(held[n]!.from), 1, true)?.from;
  const last = Selection.findFrom(doc.resolve(held[n]!.to), -1, true)?.to;
  if (!prompt && sel.head !== last && !(back && sel.head === first)) return null;
  if (to.blocks === 0) return to.name;
  let ask: number | null = null;
  doc.nodesBetween(to.from, to.to, (node, pos) => {
    if (ask === null && node.attrs['prompt']) ask = pos + 1;
    return false;
  });
  if (ask !== null) return Selection.near(doc.resolve(ask));
  // After a line that is there already, or before several.
  const end = to.blocks === 1;
  return Selection.findFrom(doc.resolve(end ? to.to : to.from), end ? -1 : 1, true);
}

/** The slots with room for one line: a second would be as large as the title, say. */
const ONE_LINE = ['title', 'subtitle', 'subject', 'date', 'issue', 'role'];

/**
 * What Enter does at the end of a template's slot that takes a line or two:
 * the cursor goes on to the next slot, as in a form, and the letter is not
 * written in the title. An address has lines of its own, so there it takes
 * Enter on an empty one, which goes.
 */
export function pastLine(state: EditorState, bb: Built): Edit[] | null {
  const { slots } = bb;
  const { doc, selection: sel } = state;
  if (!(sel instanceof TextSelection) || !sel.empty) return null;
  const block = blockAt(bb, sel.head);
  if (block?.role !== 'block' || sel.head !== block.pmTo) return null;
  const at = sel.$head.index(0);
  // The last of what the slot holds.
  if (doc.maybeChild(at + 1)?.type.name !== 'slot') return null;
  let first = at;
  while (first > 0 && doc.child(first - 1).type.name !== 'slot') first -= 1;
  const here = slots.findIndex((s) => first > 0 && s.name === doc.child(first - 1).attrs['name']);
  const slot = slots[here];
  if (slot?.kind !== 'line') return null;
  const empty = block.blank && !block.keep;
  if (!empty && !ONE_LINE.includes(slot.name)) return null;
  let to = at + 1;
  while (slots.find((s) => s.name === doc.maybeChild(to)?.attrs['name'])?.kind === 'picture') {
    to += 1;
    while (to < doc.childCount && doc.child(to).type.name !== 'slot') to += 1;
  }
  const next = doc.maybeChild(to);
  if (next?.type.name !== 'slot') return null;
  const go: Edit = { op: 'openSlot', name: next.attrs['name'] as string };
  return empty && at > first ? [{ op: 'deleteRange', from: block.blank!.start, to: block.blank!.end }, go] : [go];
}

/**
 * The end of what is selected for what goes in its place. A selection of
 * whole paragraphs often ends at the start of the next, which what is typed
 * over them does not join.
 */
function lastOf(sel: Selection): number {
  if (!(sel instanceof TextSelection) || sel.empty || sel.$to.parentOffset > 0 || sel.$from.sameParent(sel.$to)) return sel.to;
  const last = Selection.findFrom(sel.$to.doc.resolve(sel.$to.before()), -1, true);
  return last && last.to > sel.from ? last.to : sel.to;
}

/**
 * Puts the browser's cursor in the words it is after, where the next line of a
 * list in a cell starts. Between the two lines, where the browser may have
 * left it, WebKit draws it outside the cell.
 */
function endLine(view: PMView) {
  const { selection, doc } = view.state;
  if (!(selection instanceof TextSelection) || !selection.empty || !signBeside(doc, selection.head, true) || !view.hasFocus()) return;
  const { node, offset } = view.domAtPos(selection.head, -1);
  const now = view.dom.ownerDocument.getSelection();
  if (now && node.nodeType === Node.TEXT_NODE && now.anchorNode !== node) now.collapse(node, offset);
}

/** What the line of a cell with the cursor is: an item of a list, a heading, or neither. */
function lineIn({ $head }: Selection): BlockKind {
  const marks = [...$head.marks(), ...($head.nodeBefore?.marks ?? [])];
  const { marker, depth } = (marks.find((m) => m.type.name === 'line')?.attrs ?? {}) as { marker?: string; depth?: number };
  if (marker === 'heading') return { type: 'heading', level: depth! };
  return { type: marker === undefined ? 'paragraph' : marker === 'enum' ? 'enum_item' : 'list_item' };
}

/** The first and the last block that is selected, or the one with the cursor. */
function blocksOf(b: Built, { from, to }: Selection): [first?: BlockMap, last?: BlockMap] {
  // A selection that only touches the edge of a block has nothing in it.
  const first = from === to ? blockAt(b, from) : b.blocks.find((x) => x.pmTo > from);
  return [first, from === to ? first : b.blocks.findLast((x) => x.pmFrom < to)];
}

/** Where the cursor is and what is selected, for an edit that leaves the words as they are. */
function keeping(b: Built, sel: Selection, otherwise: number): { at: number; selected?: [number, number] } {
  const to = lastOf(sel);
  const at = toSource(b, Math.min(sel.head, to)) ?? otherwise;
  const r = sel.from < to ? toSourceRange(b, sel.from, to) : null;
  return r ? { at, selected: [r.from, r.to] } : { at };
}

/**
 * Where Ctrl and Up or Down lead, or Option on a Mac: the start of the
 * paragraph the cursor is in or of the one before, or the start of the next,
 * and the end of the last. The web views do not agree about it, and some do
 * nothing.
 */
function byParagraph({ doc, selection: sel }: EditorState, back: boolean, extend: boolean): Selection | null {
  const { head } = sel;
  let to: number | null = null;
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return to === null || back;
    const start = pos + 1;
    if (back ? start < head : start > head && to === null) to = start;
    return false;
  });
  if (to === null && !back) to = Selection.atEnd(doc).head;
  if (to === null) return null;
  return extend ? TextSelection.between(sel.$anchor, doc.resolve(to), back ? -1 : 1) : Selection.near(doc.resolve(to), back ? -1 : 1);
}

/** The other way along the row, for a table that starts at the right. */
const turned = (key: string) => (key === 'ArrowLeft' ? 'ArrowRight' : key === 'ArrowRight' ? 'ArrowLeft' : key);

/**
 * The cells that Shift and an arrow select: one more on that side, or the
 * first two, from the edge of the words in one. `pressed` is the key as it is
 * on the keyboard. At the edge of the table they stay as they are.
 */
function moreCells(view: PMView, key: string, pressed: string): CellsSelection | null {
  const { doc, selection: sel } = view.state;
  if (sel instanceof CellsSelection) return sel.extended(doc, key) ?? sel;
  const from = sel instanceof TextSelection && sel.$anchor.sameParent(sel.$head) ? cellAround(sel.$head) : null;
  if (from === null || !view.endOfTextblock(pressed.slice(5).toLowerCase() as 'up')) return null;
  const to = cellBeside(doc, from, key);
  return to === null ? null : new CellsSelection(doc, from, to);
}

/** The blocks of the document that something is selected in. */
const heldIn = (b: Built, { from, to }: Selection) => b.blocks.filter((x) => x.pmTo > from && x.pmFrom < to && x.index >= 0);

/** The block the selection ends in. All of the document, as Ctrl+A selects it, ends after the last. */
const blockOfHead = (b: Built, sel: Selection) => blockAt(b, sel.head) ?? (sel.empty ? undefined : heldIn(b, sel).at(-1));

/** The edit that puts `style` once round all that is selected, or round the whole list or table that `here` is in. */
function putRound(b: Built, sel: Selection, here: BlockMap, style: string): Edit {
  const held = heldIn(b, sel);
  const several = held.length > 1 && held[0]!.index !== held.at(-1)!.index;
  const [first, last] = several ? [held[0]!, held.at(-1)!] : isItem(here.kind) ? listRound(b, here) : [here, here];
  const { selected } = keeping(b, sel, first.src.start);
  return { op: 'setParagraphStyle', block: first.index, last: last.index, style, around: true, ...(selected ? { selected } : {}) };
}

/**
 * Where an arrow key leads from the edge of a table's cell: the cell above
 * or below, or the one beside. The web view takes each cell for a line of
 * its own, so Down went along the row, and Right could miss one out (#265).
 */
function acrossCells(view: PMView, key: string): Selection | null {
  const back = key === 'ArrowUp' || key === 'ArrowLeft';
  const beside = key === 'ArrowLeft' || key === 'ArrowRight';
  if (!back && !beside && key !== 'ArrowDown') return null;
  const { doc, selection: sel } = view.state;
  if (!(sel instanceof TextSelection) || !sel.empty || sel.$head.parent.type.name !== 'cell') return null;
  if (!view.endOfTextblock(beside ? (back ? 'backward' : 'forward') : back ? 'up' : 'down')) return null;
  const { $head } = sel;
  if (beside) return Selection.findFrom(doc.resolve(back ? $head.before() : $head.after()), back ? -1 : 1);
  const table = $head.node(-2);
  const here = $head.parent.attrs as { row: number; column: number; deep: number };
  const row = back ? here.row - 1 : here.row + here.deep;
  // The cell that covers the place above or below, which may start further up.
  let found: { at: number; size: number } | null = null;
  table.descendants((cell, pos) => {
    const { row: top, column: left, span, deep } = cell.attrs as { row: number; column: number; span: number; deep: number };
    if (cell.type.name === 'cell' && top <= row && row < top + deep && left <= here.column && here.column < left + span) found = { at: $head.start(-2) + pos + 1, size: cell.content.size };
    return cell.type.name === 'row';
  });
  // Out of the table: what is above it, or its caption, or what is below.
  if (!found) return Selection.findFrom(doc.resolve(back ? $head.before(-2) : $head.after(-2)), back ? -1 : 1);
  const { at, size } = found as { at: number; size: number };
  return TextSelection.create(doc, at + Math.min($head.parentOffset, size));
}

/** Three backticks, and perhaps a language, that are all there is on the line before the cursor: Enter asks for the code (issue #506). */
function fenceAt(b: Built, state: EditorState): { fence: { from: number; to: number }; language: string } | null {
  const { from } = state.selection;
  const block = blockAt(b, from);
  if (block?.role !== 'block' || (block.kind.type !== 'paragraph' && !isItem(block.kind)) || from !== block.pmTo) return null;
  // The line it is on may be one of several (Shift+Enter).
  let start = block.pmFrom;
  state.doc.nodesBetween(start, from, (n, pos) => void (n.attrs['kind'] === 'linebreak' && pos >= start && (start = pos)));
  const line = start === block.pmFrom ? start : start + 1;
  const found = /^```\s*([\w+#-]*)$/.exec(state.doc.textBetween(line, from, undefined, '\ufffc').trim());
  const fence = found && toSourceRange(b, start, from);
  return fence ? { fence, language: found[1]! } : null;
}

/** Three hyphens or stars that are all there is before the cursor in a paragraph with nothing else: Enter makes a line of them (issue #374). */
function lineAt(b: Built, state: EditorState): { from: number; to: number } | null {
  const { from } = state.selection;
  const block = blockAt(b, from);
  if (block?.role !== 'block' || block.kind.type !== 'paragraph' || from !== block.pmTo) return null;
  return ['---', '***'].includes(state.doc.textBetween(block.pmFrom, block.pmTo, undefined, '\ufffc').trim()) ? (toSourceRange(b, block.pmFrom, block.pmTo) ?? null) : null;
}

const THINGS = { outline: 'Table of contents', pagebreak: 'Page break', line: 'Line', column: 'Column break', chapter: 'Chapter', space: 'Empty space', box: 'Box', papers: 'Pages of a PDF' };

/** What the cursor is on, as the person would say it, for the kind menu (#173). */
function thingAt(state: EditorState, block: BlockMap | undefined | null): string {
  const node = state.selection instanceof NodeSelection ? state.selection.node : null;
  if (node?.type.name === 'picture' || node?.type.name === 'shot') return 'Picture';
  if (node?.type.name === 'data') return node.attrs['chart'] ? 'Chart' : 'Table';
  if (block?.piece) return (block.box && roundLabel(block.box.style)) ?? THINGS[block.piece];
  if (block?.role === 'cell') return 'Table';
  if (block?.role === 'caption') return 'Caption';
  if (block?.frame?.callee === 'quote') return 'Quotation';
  if (block?.frame?.side) return SIDE_WORDS[block.frame.side];
  if (block?.role === 'part') return 'Frame';
  if (block?.kind.type === 'heading') return `Heading ${block.kind.level}`;
  if (block?.promptLevel) return `Heading ${block.promptLevel}`;
  if (block?.kind.type === 'term_item') return 'Term';
  return 'Other';
}

/** Bold, italic and the like at the cursor, or over all of the selection. */
function marksAt(state: EditorState): Dressing[] {
  const { from, to, empty, $head } = state.selection;
  const has = (marks: readonly PMMark[], d: Dressing) => marks.some((m) => m.type.name === d || (m.type.name === 'dress' && m.attrs['name'] === d));
  if (empty) return DRESSINGS.filter((d) => has(state.storedMarks ?? $head.marks(), d));
  const words: (readonly PMMark[])[] = [];
  state.doc.nodesBetween(from, to, (node) => {
    if (node.isText) words.push(node.marks);
  });
  return DRESSINGS.filter((d) => words.length > 0 && words.every((marks) => has(marks, d)));
}

/** The character style of the words at the cursor or selected. */
const styleAt = (state: EditorState) => (state.selection.$to.marks().findLast((m) => m.type.name === 'cstyle')?.attrs['name'] as string | undefined) ?? null;

/** How some words look, to give to others (issue #458). It is for all documents, as what is copied is. */
type Look = { marks: Dressing[]; colour: [number, number, number] | null; size: number | null; style: string | null };
let copiedLook: Look | null = null;

/** The colour, size or language given to the words at the cursor or selected; `mixed` when they differ. */
function givenAt(state: EditorState, what: 'colour' | 'size' | 'lang'): string | null {
  const { from, to, empty, $head } = state.selection;
  // The one nearest the words is the one they have.
  const of = (marks: readonly PMMark[]) => (marks.findLast((m) => m.type.name === 'dress' && m.attrs[what])?.attrs[what] as string | undefined) ?? null;
  if (empty) return of($head.marks());
  const all = new Set<string | null>();
  state.doc.nodesBetween(from, to, (node) => {
    if (node.isText || node.type.name === 'chip') all.add(of(node.marks));
  });
  return all.size > 1 ? 'mixed' : ([...all][0] ?? null);
}
const colourAt = (state: EditorState) => givenAt(state, 'colour');

/** What is selected, in source bytes: words, or a picture or other fixed block that can move. */
function selectedIn(built: Built, state: EditorState): { from: number; to: number } | null {
  const sel = state.selection;
  if (sel instanceof NodeSelection && (sel.node.type.name === 'slot' || sel.node.attrs['setting'])) return null;
  if (sel instanceof NodeSelection && typeof sel.node.attrs['from'] === 'number' && (sel.node.attrs['to'] as number) > 0) {
    return { from: sel.node.attrs['from'], to: sel.node.attrs['to'] as number };
  }
  const r = sel.empty ? undefined : toSourceRange(built, sel.from, sel.to);
  return r && r.to > r.from ? r : null;
}

/** The source of a selection. With a table of contents or page break selected, the place after it. */
function chosen(built: Built, sel: Selection): { from: number; to: number } | undefined {
  const piece = sel instanceof NodeSelection && built.blocks.find((b) => b.piece && b.pmFrom === sel.from);
  return piece ? { from: piece.src.end, to: piece.src.end } : toSourceRange(built, sel.from, sel.to);
}

/** The slot a drop at `pos` is for: its name was under the pointer, or its one empty line. */
function slotDropped(built: Built, doc: PMNode, pos: number): string | null {
  const $at = doc.resolve(pos);
  const node = $at.nodeAfter;
  if (node?.type.name === 'slot') return node.attrs['name'] as string;
  if (!blockAt(built, pos)?.keep) return null;
  const before = $at.depth > 0 ? doc.resolve($at.before(1)).nodeBefore : $at.nodeBefore;
  return before?.type.name === 'slot' ? (before.attrs['name'] as string) : null;
}

/** The item to tick off whose box is under the pointer. */
function boxAt(view: PMView, e: MouseEvent): PMNode | null {
  const el = e.target instanceof HTMLElement && e.button === 0 ? e.target.closest<HTMLElement>('.q-tick, .q-done') : null;
  if (!el || !view.dom.contains(el)) return null;
  const { left, right } = el.getBoundingClientRect();
  if (getComputedStyle(el).direction === 'rtl' ? e.clientX <= right : e.clientX >= left) return null;
  const $at = view.state.doc.resolve(view.posAtDOM(el, 0));
  return $at.parent.type.name === 'item' ? $at.parent : null;
}

/** The commands whose keys ask for a dialog. */
const ASKS = ['footnote', 'reference', 'citation', 'link', 'math', 'comment'] as const;

const DEFAULT_KEYS = resolveShortcuts();

/** Chips that are not deleted while selected: Typst the editor leaves alone, and calls it has no dialog for. */
const LEFT_ALONE: readonly string[] = ['chip', 'call', 'comment', 'label'];

/** Whether pasting what is selected would leave something out, or make plain words of it. */
function losesInPaste(state: EditorState, view: EditorView): boolean {
  return state.selection.ranges.some(({ $from, $to }) => losesBetween(state.doc, $from.pos, $to.pos, view));
}

function losesBetween(doc: PMNode, from: number, to: number, view: EditorView): boolean {
  let lost = false;
  doc.nodesBetween(from, to, (node, pos) => {
    // Of what is only partly selected, just the words inside go.
    if (pos < from || pos + node.nodeSize > to) return !lost;
    const { kind, callee, note, from: at } = node.attrs as Record<string, unknown>;
    if (['fixed', 'piece', 'edge', 'slot', 'figure', 'picture', 'shot', 'data'].includes(node.type.name)) lost = true;
    else if (node.type.name === 'frame') lost ||= callee !== 'quote' && callee !== 'align';
    else if (node.type.name === 'chip') lost ||= [...LEFT_ALONE, 'parbreak', 'data', 'data-problem'].includes(kind as string) || (kind === 'entry' && !note) || (kind === 'footnote' && !view.notes?.some((n) => n.range.start === at));
    return !lost;
  });
  return lost;
}

/** Where the picture before or after `at` stands, when it has lines of its own among the words. */
function shotBeside(doc: PMNode, at: number, before: boolean): number | null {
  const $at = doc.resolve(at);
  const node = before ? $at.nodeBefore : $at.nodeAfter;
  return node?.type.name === 'shot' && !node.attrs['within'] ? at - (before ? node.nodeSize : 0) : null;
}

/** The picture, table or drawing that a selection of one thing is, or is part of. */
function cardOf(sel: Selection): PMNode | null {
  if (!(sel instanceof NodeSelection)) return null;
  if (sel.node.type.name === 'figure') return sel.node;
  for (let depth = sel.$from.depth; depth > 0; depth -= 1) if (sel.$from.node(depth).type.name === 'figure') return sel.$from.node(depth);
  return null;
}

/** The picture or chart in a card that is in a row with others, or null. */
function inRow(card: PMNode): PMNode | null {
  const shown = card.firstChild;
  return shown && (shown.attrs['of'] as number) > 1 ? shown : null;
}

/** What is selected as Typst, when a paste would lose something of it and Quoin can keep it whole. */
function toHold(file: string, built: Built, view: EditorView, state: EditorState): HeldCopy | null {
  const sel = state.selection;
  if (!losesInPaste(state, view)) return null;
  const card = cardOf(sel);
  // From the middle of a caption or a cell it is not whole.
  if (!card && [sel.from, sel.to].some((at) => (blockAt(built, at)?.role ?? 'block') !== 'block')) return null;
  const range = card ? { from: card.attrs['from'] as number, to: card.attrs['to'] as number } : toSourceRange(built, sel.from, sel.to);
  if (range && card && inRow(card)) return { file, source: new TextDecoder().decode(new TextEncoder().encode(view.source).subarray(range.from, range.to)), from: 0, to: range.to - range.from };
  const on = range ? view.blocks.filter((b) => b.range.start < range.to && b.range.end > range.from) : [];
  if (!range || on.length === 0) return null;
  const raw = new TextEncoder().encode(view.source);
  let start = Math.min(on[0]!.range.start, range.from);
  // With the spaces before an item in a list.
  while (start > 0 && raw[start - 1] === 0x20) start -= 1;
  return { file, source: new TextDecoder().decode(raw.subarray(start, Math.max(on.at(-1)!.range.end, range.to))), from: range.from - start, to: range.to - start };
}

/** The source of a locked block or locked inline piece, which opens in the drawer. */
function lockedOf(node: PMNode): SourceRange | null {
  const locked = (node.type.name === 'fixed' && !node.attrs['comment']) || (node.type.name === 'chip' && (['chip', 'call'].includes(node.attrs['kind'] as string) || (node.attrs['kind'] === 'raw' && node.attrs['drawn'] !== null)));
  return locked ? { start: node.attrs['from'] as number, end: node.attrs['to'] as number } : null;
}

const NO_SIDES: HeadingSides = {};

/** Where the headings of each level stand, for the style sheet. */
const sidesOf = (sides: HeadingSides) => Object.fromEntries(Object.entries(sides).map(([level, side]) => [`--h${level}-side`, side])) as CSSProperties;

const NO_SWAPS: readonly Swap[] = [];

export const VisualEditor = forwardRef<VisualEditorHandle, Props>(function VisualEditor({ file, view, hideSettings = false, indented = false, indentedAll = false, ruled = false, captionsAbove = false, light = false, headingSides = NO_SIDES, swaps = NO_SWAPS, language = null, send, onView, onRefused, onCaret, onChosen, onPlace, onThing, onAlt, onAddPicture, onLocked, onAsk, citations = NO_CITATIONS, drawings = NO_DRAWINGS, equations = NO_EQUATIONS, chapters = NO_CHAPTERS, elsewhere = NO_TARGETS, printed = NOTHING_PRINTED, pictures = NO_LOOKS, onData, misspelt = NO_WORDS, onSpelling, grammar = NO_GRAMMAR, onGrammar, onMath, onCode, commented = NO_RANGES, shortcuts = DEFAULT_KEYS, onDrag, onDropSlot, isHeld, onTabOut, onChip, onPiece, onDropFiles, pastedPicture, onPastedFiles }, ref) {
  const host = useRef<HTMLDivElement>(null);
  const pm = useRef<PMView | null>(null);
  const cites = useRef(citations);
  cites.current = citations;
  const looks = useRef(drawings);
  looks.current = drawings;
  const charts = useRef(new SvgPictures());
  useEffect(() => charts.current.ready([...drawings.values()].flatMap((d) => d.svg ?? [])), [drawings]);
  const sums = useRef(equations);
  sums.current = equations;
  const names = useRef(chapters);
  names.current = chapters;
  const others = useRef(elsewhere);
  others.current = elsewhere;
  const numbers = useRef(printed);
  numbers.current = printed;
  const pics = useRef(pictures);
  pics.current = pictures;
  const shownPictures = useRef(new Set<PictureView>());
  const papersViews = useRef(new Set<PapersView>());
  /** What was copied last, when it can be pasted whole. */
  const keeps = useRef<HeldCopy | null>(null);
  // Made once here, not at every render: in a long document it is work.
  const [first] = useState(() => build(view, citations, drawings, chapters, elsewhere, equations, printed));
  const built = useRef<Built>(first);
  /** The cursor is to be brought into sight when the keyboard comes back. */
  const seek = useRef(false);
  /** Until when a picture that comes up may push the cursor out of sight, having just been put in. */
  const pushed = useRef(0);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  /** How much of the queue is still to be done, and how much of that is keys and clicks held until it is. */
  const behind = useRef(0);
  const held = useRef(0);
  /** The editor itself is at work: a held key pressed again, or an edit that chooses something first. */
  const ownWork = useRef(false);
  /** Where clicks that are held were, which each edit before them may move. */
  const aims = useRef(new Set<Spot>());
  /** When the mouse last pointed somewhere in the page. */
  const pointedAt = useRef(-Infinity);
  /** The source the pane was last drawn from, and the view itself. */
  const shownSource = useRef(view.source);
  const shownView = useRef(view);
  /** The views handed out since the last one from outside: the page gives each back, late when typing is fast. */
  const handedOut = useRef(new WeakSet<EditorView>());
  /** Where an input method's composition began, in source bytes (issue #84). */
  const composing = useRef<{ from: number; to: number } | null>(null);
  /** Ctrl+Shift+V was pressed: what is pasted next is only its words (issue #206). */
  const pastePlain = useRef(false);
  /** Escape came last, so Tab goes on to the buttons. */
  const escaped = useRef(false);
  /** Whether the key just pressed goes to the start of a line. */
  const homing = useRef(false);
  const latest = useRef({ send, onView, onRefused, onCaret, onChosen, onPlace, onThing, onAlt, onAddPicture, onLocked, onAsk, onSpelling, onGrammar, onMath, onCode, onData, shortcuts, hideSettings, onDrag, onDropSlot, isHeld, onTabOut, onChip, onPiece, onDropFiles, pastedPicture, onPastedFiles, language, headingSides, swaps });
  /** Opens an equation chip in the maths editor. */
  const openMath = useCallback((node: PMNode) => {
    if (node.type.name !== 'chip' || node.attrs['kind'] !== 'math' || !latest.current.onMath) return false;
    const range = { start: node.attrs['from'] as number, end: node.attrs['to'] as number };
    latest.current.onMath({ range, source: node.attrs['label'] as string, alt: (node.attrs['target'] as string | null) ?? '' });
    return true;
  }, []);
  /** Opens code for changing. */
  const openCode = useCallback((node: PMNode) => {
    const code = codeIn(node);
    if (!code || !latest.current.onCode) return false;
    latest.current.onCode(code);
    return true;
  }, []);
  /** Opens a footnote, reference, citation or bare address for changing. */
  const openChip = useCallback((node: PMNode) => {
    const { kind, from, to, target, words, note } = node.attrs;
    if (node.type.name !== 'chip' || !CHANGEABLE.includes(kind as string) || !latest.current.onChip) return false;
    latest.current.onChip({ kind: kind as ChipToChange['kind'], from: from as number, to: to as number, target: target as string | null, ...(words ? { words: words as string } : {}), ...(kind === 'ref' && note === 'page' ? { page: true } : {}) });
    return true;
  }, []);
  /** Opens a table of contents or a page break for changing, or a chapter to write in. */
  const openPiece = useCallback((node: PMNode) => {
    if (node.type.name !== 'piece' || ['line', 'column'].includes(node.attrs['name'] as string) || !latest.current.onPiece) return false;
    latest.current.onPiece(node.attrs['index'] as number);
    return true;
  }, []);
  /** A mouse button has just gone down in the page, which moves the cursor itself. */
  const clicking = useRef(false);
  /** Opens a number, table or chart from a data file for changing. */
  const openData = useCallback((node: PMNode) => {
    const chip = node.type.name === 'chip' && String(node.attrs['kind']).startsWith('data');
    if (!(chip || node.type.name === 'data') || !latest.current.onData) return false;
    const from = node.attrs['from'] as number;
    // A chip's range has the `#`; the use's has not.
    const use = shownView.current.data?.find((u) => u.range.start === from || (chip && u.range.start === from + 1));
    if (use) latest.current.onData(use);
    return use !== undefined;
  }, []);
  latest.current = { send, onView, onRefused, onCaret, onChosen, onPlace, onThing, onAlt, onAddPicture, onLocked, onAsk, onSpelling, onGrammar, onMath, onCode, onData, shortcuts, hideSettings, onDrag, onDropSlot, isHeld, onTabOut, onChip, onPiece, onDropFiles, pastedPicture, onPastedFiles, language, headingSides, swaps };
  const spelling = useRef({ misspelt, grammar, commented, doc: null as PMNode | null, set: DecorationSet.empty });
  spelling.current.misspelt = misspelt;
  spelling.current.grammar = grammar;
  spelling.current.commented = commented;
  /** Matches shown while finding (#125), drawn even while the find box has focus. */
  const finds = useRef<{ all: { from: number; to: number }[]; current: number }>({ all: [], current: -1 });
  /** Asks about the word at a ProseMirror position, if it has one. */
  const askSpelling = useCallback((doc: PMNode, pos: number, onlyMisspelt: boolean) => {
    const w = wordAt(doc, pos);
    if (!w || (onlyMisspelt && !spelling.current.misspelt.has(w.word))) return false;
    if (isAnother(languageAmong(doc.resolve(w.from).nodeAfter?.marks ?? []), latest.current.language)) return false;
    const r = toSourceRange(built.current, w.from, w.to);
    if (!r || !latest.current.onSpelling) return false;
    latest.current.onSpelling({ word: w.word, from: r.from, to: r.to });
    return true;
  }, []);

  /** Asks about what the grammar check found at a ProseMirror position, if anything. */
  const askGrammar = useCallback((doc: PMNode, pos: number) => {
    const at = findingAt(doc, pos, spelling.current.grammar);
    if (!at || !latest.current.onGrammar || inAnother(doc.resolve(at.from).parent, at.finding.from, at.finding.to, latest.current.language)) return false;
    const { paragraph, finding } = at;
    latest.current.onGrammar({ paragraph, finding, words: paragraph.slice(finding.from, finding.to), at: toSourceRange(built.current, at.from, at.to) ?? null });
    return true;
  }, []);

  /** What was selected when the mouse button went down. */
  const pressedOn = useRef<{ from: number; to: number } | null>(null);
  /** The page is off the screen, and only what was typed before that is still going in. */
  const gone = useRef(false);
  /** Bold or italic chosen with nothing selected, for the next text typed here (#123). */
  const pendingMark = useRef<{ mark: Dressing; on: boolean; at: number } | null>(null);
  const tellCaret = useCallback((state: EditorState) => {
    if (gone.current) return;
    const b = built.current;
    const at = toSource(b, state.selection.head);
    if (at !== undefined) latest.current.onCaret?.(at);
    latest.current.onChosen?.(wordsBetween(state));
    // Moving away drops a choice made for the next text.
    if (pendingMark.current && pendingMark.current.at !== state.selection.head) pendingMark.current = null;
    const block = blockAt(b, state.selection.head);
    const place = placeOf(block);
    if (place) {
      if (place.index < 0) place.after = b.blocks.findLast((x) => x.index >= 0 && x.pmFrom <= state.selection.head)?.index ?? -1;
      const here = new Set(marksAt(state));
      const p = pendingMark.current;
      if (p) p.on ? here.add(p.mark) : here.delete(p.mark);
      if (place.role === 'block' && place.kind.type === 'heading') place.side = latest.current.headingSides[place.kind.level];
      place.marks = [...here];
      place.colour = colourAt(state);
      place.size = givenAt(state, 'size');
      place.language = givenAt(state, 'lang');
      place.wordStyle = styleAt(state);
      const link = linkAt(state.doc, state.selection.from, state.selection.to);
      place.link = link !== null && link !== 'mixed';
      if (state.selection instanceof CellsSelection) place.cells = state.selection.block;
      else if (place.role === 'cell') place.line = lineIn(state.selection);
      const [first, last] = blocksOf(b, state.selection);
      place.box = block && boxRound(b, block)?.style;
      place.kept = Boolean(block && boxRound(b, block, 'kept'));
      place.columns = partColumns((block && boxRound(b, block, 'columns')?.style) ?? '');
      place.several = first !== undefined && first.index !== last?.index;
      place.tabbed = block?.kind.type === 'paragraph' && state.selection.$head.parent.textContent.includes('\t');
    }
    latest.current.onPlace?.(place);
    latest.current.onThing?.(thingAt(state, block));
  }, []);

  /** Redraws from a view, putting the cursor at `caret` (source bytes) or where it was. */
  const show = useCallback(
    (next: EditorView, keep?: Spot) => {
      const v = pm.current;
      if (!v) return;
      const b = build(next, cites.current, looks.current, names.current, others.current, sums.current, numbers.current);
      built.current = b;
      shownSource.current = next.source;
      shownView.current = next;
      // Matches found in the old text no longer line up; finding again redraws them.
      finds.current = { all: [], current: -1 };
      const state = EditorState.create({ doc: b.doc, plugins: v.state.plugins });
      let selection;
      if (next.selection) {
        selection = range(b.doc, toPm(b, next.selection[0]), toPm(b, next.selection[1]));
      } else if (next.caret !== undefined) {
        const whole = keep?.whole ? wholeAt(b, next.caret) : undefined;
        selection = near(b.doc, whole ?? toPm(b, caretAt(b, next.caret, keep?.from)));
      } else if (keep) selection = chosenAt(b, keep);
      let drawn = selection ? state.apply(state.tr.setSelection(selection)) : state;
      const skip = pastHidden(drawn, latest.current.hideSettings === true);
      if (skip) drawn = drawn.apply(drawn.tr.setSelection(skip));
      const item = pastSign(drawn, drawn, false);
      if (item) drawn = drawn.apply(drawn.tr.setSelection(item));
      const prompt = wholePrompt(drawn);
      if (prompt) drawn = drawn.apply(drawn.tr.setSelection(prompt));
      const half = halfway(v.state.doc, drawn.doc);
      if (half) v.updateState(EditorState.create({ doc: half, selection: TextSelection.between(half.resolve(drawn.selection.anchor), half.resolve(drawn.selection.head)), plugins: v.state.plugins }));
      v.updateState(drawn);
      endLine(v);
      fitGaps(v.dom);
      tellCaret(v.state);
    },
    [tellCaret],
  );

  /**
   * Letters typed, or presses of Backspace or Delete, that still wait for an
   * edit before them. The next of the same kind joins them, so that typing
   * keeps up in a very long file (issue #238). Null once they are taken, or
   * something else comes after them.
   */
  const waiting = useRef<{ text: string } | { key: string; times: number } | null>(null);
  /**
   * Letters typed that are not in the document yet, where nothing else is on
   * its way. In a very long file that takes a while, so they show at the
   * cursor until then (issue #526).
   */
  const coming = useRef<readonly { text: string }[]>([]);
  /** Those that show now. */
  const shownComing = useRef('');
  const showing = useRef<ReturnType<typeof setTimeout> | null>(null);
  const redrawComing = useCallback(() => {
    showing.current ??= setTimeout(() => {
      showing.current = null;
      const v = pm.current;
      if (v && !v.isDestroyed && coming.current.map((c) => c.text).join('') !== shownComing.current) v.updateState(v.state);
    }, COMING_MS);
  }, []);

  /** Queues an intent: it runs after the edits before it, against their answer. */
  const run = useCallback(
    (intent: Intent, quiet = false, more: () => boolean = () => false, /** The letters it puts in. */ typed: { text: string } | null = null): Promise<string | null> => {
      waiting.current = null;
      const once = async (): Promise<string | null> => {
        const v = pm.current;
        if (!v) return null;
        ownWork.current = true;
        let edits: Edit[];
        try {
          edits = intent(built.current, v.state);
        } finally {
          ownWork.current = false;
        }
        if (edits.length === 0) return null;
        const sel = v.state.selection;
        const from = toSource(built.current, sel.from);
        let keep = { from: from ?? 0, to: toSource(built.current, sel.to) ?? 0 };
        // It has no words that the cursor could stay on.
        const type = sel instanceof NodeSelection && (from === undefined || sel.node.type.name === 'shot') ? sel.node.type.name : null;
        let chosen: Partial<Spot> = sel instanceof CellsSelection ? cellsIn(v.state.doc, sel) : type === null ? {} : { chosen: { type, nth: alike(v.state.doc, type).indexOf(sel.from), at: sel.from } };
        // Without its caption, the picture or table itself is what is left to be on.
        const card = sel.$from.depth - 1;
        if (edits[0]?.op === 'takeCaption' && card > 0 && sel.$from.node(card).type.name === 'figure') {
          const at = sel.$from.before(card);
          chosen = { chosen: { type: 'figure', nth: alike(v.state.doc, 'figure').indexOf(at), at } };
        }
        // What is chosen as one thing still is after it has moved.
        const whole = edits.some((e) => ['moveBlocks', 'undo', 'redo'].includes(e.op));
        const before = shownSource.current;
        // What the answer so far says, for where the cursor is in it.
        let was = before;
        let answer: EditorView | null = null;
        let refused: string | null = null;
        for (const [n, each] of edits.entries()) {
          // Deleting all of a link's words takes the link too, so what
          // replaces them goes where the shell left the cursor.
          const last = edits[n - 1];
          let edit = last?.op === 'deleteRange' && 'at' in each && each.at === last.from ? { ...each, at: answer?.caret ?? each.at } : each;
          if (edit.op === 'deleteRange' && n < edits.length - 1) edit = { ...edit, then: true };
          try {
            answer = await latest.current.send(edit);
          } catch (e) {
            refused = e instanceof Error ? e.message : String(e);
            if (!quiet) latest.current.onRefused(refused);
            // What was to go in place of the selection did not, so that stays.
            if (last?.op === 'deleteRange') answer = await latest.current.send({ op: 'undo' }).catch(() => answer);
            break;
          }
          if (n < edits.length - 1) {
            // The next one may not say where the cursor goes, or change words
            // somewhere else (issue #438).
            const [start, end] = answer.selection ?? [answer.caret, answer.caret];
            keep = start === undefined || end === undefined ? movedWith(was, answer.source, keep) : { from: start, to: end };
            was = answer.source;
          }
        }
        if (answer) {
          // Where the answer does not say, the cursor stays on its words, as
          // when a list item loses the spaces before it or an assistant
          // writes above.
          const elsewhere = edits.some((e) => e.op === 'assistant');
          if (elsewhere && composing.current) composing.current = movedWith(before, answer.source, composing.current);
          for (const aim of aims.current) Object.assign(aim, movedWith(before, answer.source, aim, true));
          coming.current = coming.current.filter((c) => c !== typed);
          show(answer, { ...movedWith(was, answer.source, keep), whole, ...chosen });
          if (v.hasFocus() && edits.some((e) => MAY_LEAVE_SIGHT.includes(e.op))) v.dispatch(v.state.tr.scrollIntoView());
          // What a dialog puts in shows once the dialog gives the keyboard back.
          const added = edits.some((e) => e.op.startsWith('insert'));
          seek.current = !v.hasFocus() && added;
          if (added) pushed.current = Date.now() + 3000;
          handedOut.current.add(answer);
          latest.current.onView(answer);
        }
        return refused;
      };
      // Again while `more` says so, each time against the answer before it.
      behind.current += 1;
      const done = queue.current
        .then(async () => {
          let refused = await once();
          while (refused === null && more()) refused = await once();
          return refused;
        })
        .finally(() => {
          behind.current -= 1;
          if (!typed || !coming.current.includes(typed)) return;
          coming.current = coming.current.filter((c) => c !== typed);
          redrawComing();
        });
      queue.current = done.catch(() => null);
      return done;
    },
    [show],
  );

  /** Holds a key or a click until what was typed before it is in, and what it does goes before anything typed since. */
  const inTurn = useCallback((step: (v: PMView) => void) => {
    waiting.current = null;
    behind.current += 1;
    held.current += 1;
    queue.current = queue.current
      .then(async () => {
        const v = pm.current;
        if (!v) return;
        const since = queue.current;
        queue.current = Promise.resolve();
        ownWork.current = true;
        let mine: Promise<unknown>;
        try {
          step(v);
        } finally {
          ownWork.current = false;
          mine = queue.current;
          queue.current = since;
        }
        await mine;
      })
      .catch(() => null)
      .finally(() => {
        behind.current -= 1;
        held.current -= 1;
      });
  }, []);
  /** Holds a click at `spot`, which is where it was by the time it is done. */
  const aimAt = useCallback(
    (spot: Spot, step: (v: PMView) => void) => {
      aims.current.add(spot);
      inTurn((v) => {
        aims.current.delete(spot);
        step(v);
      });
    },
    [inTurn],
  );
  const settled = useCallback(async () => {
    while (behind.current > 0) await queue.current;
  }, []);

  /**
   * Makes a link of an address that a space or Enter has just ended (issue
   * 242). It is a step of its own, so one Undo makes it words again.
   */
  const linkAddress = useCallback(
    (b: Built, address: Address | null) => {
      const r = address && toSourceRange(b, address.from, address.to);
      if (!r) return;
      const written = () => new TextDecoder().decode(new TextEncoder().encode(shownSource.current).subarray(r.from, r.to));
      const was = written();
      // Only while it is still there: other edits may have gone before this one.
      void run((now, state) => {
        const typed = toSource(now, state.selection.head);
        return written() === was && typed !== undefined && typed >= r.to ? [{ op: 'makeLink', ...r, url: address.url, typed }] : [];
      }, true);
    },
    [run],
  );

  /** Puts what a few letters stand for in their place, once they are typed (issue #510). It is a step of its own too. */
  const swapTyped = useCallback(
    (b: Built, swap: ReturnType<typeof swapBefore>) => {
      const r = swap && toSourceRange(b, swap.from, swap.to);
      if (!r) return;
      const written = () => new TextDecoder().decode(new TextEncoder().encode(shownSource.current).subarray(r.from, r.to));
      const was = written();
      void run((now, state) => {
        const typed = toSource(now, state.selection.head);
        return written() === was && typed !== undefined && typed >= r.to ? [{ op: 'replaceText', ...r, text: swap.text, typed }] : [];
      }, true);
    },
    [run],
  );

  /** Has words between two backticks be code, once the second is typed. */
  const codeTyped = useCallback(
    (b: Built, code: ReturnType<typeof codeBefore>) => {
      const r = code && toSourceRange(b, code.from, code.to);
      if (!r) return;
      const written = () => new TextDecoder().decode(new TextEncoder().encode(shownSource.current).subarray(r.from, r.to));
      const was = written();
      void run(() => (written() === was ? [{ op: 'deleteRange', ...r }, { op: 'insertCode', at: r.from, text: code.text, lines: false }] : []), true);
    },
    [run],
  );

  /** Makes code of what is selected, on lines of its own where that is whole paragraphs. False when nothing is. */
  const makeCode = useCallback((): Promise<string | null> | false => {
    const { doc, selection } = pm.current!.state;
    if (selection.empty || !(selection instanceof TextSelection)) return false;
    const { from, to } = selection;
    const chosen = heldIn(built.current, selection);
    const words = chosen.length > 0 && chosen.every((b) => b.role === 'block' && b.editable);
    const text = doc.textBetween(from, to, '\n', (n) => (n.attrs['kind'] === 'linebreak' ? '\n' : '\ufffc'));
    if (!words || !text.trim() || text.includes('\ufffc')) return Promise.resolve('Only plain words can be made code. Leave out what is not, such as an equation or a footnote.');
    const whole = chosen[0]!.kind.type === 'paragraph' && from === chosen[0]!.pmFrom && to === chosen.at(-1)!.pmTo;
    return run((b, state) => {
      const r = toSourceRange(b, state.selection.from, state.selection.to);
      return r ? [{ op: 'deleteRange', ...r }, { op: 'insertCode', at: r.from, text, lines: whole || text.includes('\n') }] : [];
    }, true);
  }, [run]);

  // Edits at the selection: what is selected goes first, then the new text.
  const replaceSelection = useCallback(
    (text: string | null, paste: boolean | Rich[] | 'plain' = false): Intent =>
      (b, state) => {
        // A paste with a picture selected goes under it.
        const card = paste ? cardOf(state.selection) : null;
        // One in a row has the whole row above what is pasted.
        const above = card && inRow(card) ? state.doc.resolve(state.selection.from).node(1) : card;
        const r = above ? { from: above.attrs['to'] as number, to: above.attrs['to'] as number } : toSourceRange(b, state.selection.from, text || paste ? lastOf(state.selection) : state.selection.to);
        if (!r) return [];
        const { from: start, to: end } = r;
        const edits: Edit[] = [];
        if (end > start) edits.push({ op: 'deleteRange', from: start, to: end });
        if (typeof paste === 'object') edits.push({ op: 'pasteRich', at: start, blocks: paste, text: text ?? '' });
        else if (text) edits.push(paste ? { op: 'pasteText', at: start, text, ...(paste === 'plain' ? { plain: true } : {}) } : { op: 'insertText', at: start, text });
        return edits;
      },
    [],
  );

  const remember = useCallback(
    ({ state }: PMView): boolean => {
      if (state.selection.empty) return false;
      keeps.current = toHold(file, built.current, shownView.current, state);
      hold(keeps.current);
      return false;
    },
    [file],
  );

  // Takes away what is selected: Backspace, Delete and Cut.
  const takeSelection = useCallback<Intent>(
    (b, state) => {
      const sel = state.selection;
      const cells = blockIn(state);
      if (cells) return [{ op: 'changeCells', ...cells, change: 'clear' }];
      if (sel instanceof NodeSelection) {
        // A piece the editor can write anew can also go.
        if (sel.node.type.name === 'shot' || (sel.node.type.name === 'chip' && !LEFT_ALONE.includes(sel.node.attrs['kind'] as string))) return replaceSelection(null)(b, state);
        if (sel.node.type.name === 'piece') return [{ op: 'removePiece', block: sel.node.attrs['index'] as number }];
        if (sel.node.type.name === 'edge') return [{ op: 'setParagraphStyle', block: sel.node.attrs['index'] as number, style: null, around: true }];
        const card = cardOf(sel);
        const one = card && inRow(card);
        if (one) return [{ op: 'changeRow', from: one.attrs['from'] as number, to: one.attrs['to'] as number, change: 'remove' }];
        if (card) return [{ op: 'removePiece', block: card.attrs['index'] as number }];
        latest.current.onRefused(lockedOf(sel.node) ? 'That part is Typst the visual editor leaves alone. Press Enter to edit it.' : 'That part is edited on its own. Edit it in the Typst view.');
        return [];
      }
      return replaceSelection(null)(b, state);
    },
    [replaceSelection],
  );

  /**
   * Bold, italic and the like: over a selection it wraps the words, or takes the
   * markup off when they are all bold already (#119); with nothing
   * selected it applies to the next text typed (#123).
   */
  const toggleMark = useCallback(
    (mark: Dressing) => {
      const v = pm.current;
      if (!v) return;
      if (v.state.selection.empty) {
        const now = marksAt(v.state).includes(mark);
        const p = pendingMark.current;
        const on = p && p.mark === mark && p.at === v.state.selection.head ? !p.on : !now;
        pendingMark.current = on === now ? null : { mark, on, at: v.state.selection.head };
        tellCaret(v.state);
        return;
      }
      void run((bb, state) => {
        const cells = blockIn(state);
        if (cells) return [{ op: 'markCells', ...cells, look: { type: 'mark', mark } }];
        const r = toSourceRange(bb, state.selection.from, state.selection.to);
        if (!r || r.to <= r.from) return [];
        if (mark === 'strong' || mark === 'emph') return [{ op: mark === 'strong' ? 'makeStrong' : 'makeEmph', ...r }];
        return [{ op: 'makeMarked', ...r, mark }];
      });
    },
    [run, tellCaret],
  );

  /** Changes the selection, or the word the cursor is in, which the cursor stays in. */
  const changeWords = useCallback(
    (edit: { op: 'changeCase'; case: Case } | { op: 'makePlain' } | ({ op: 'makeAlike' } & Look)) =>
      void run((bb, state) => {
        const { empty, from, to, head } = state.selection;
        const cells = blockIn(state);
        if (cells && edit.op === 'makePlain') return [{ op: 'markCells', ...cells, look: { type: 'plain' } }];
        if (cells) {
          latest.current.onRefused(`${edit.op === 'changeCase' ? 'Capitals change' : 'A look goes'} in one cell at a time. Select the words in it first.`);
          return [];
        }
        const range = empty ? wordAt(state.doc, head) : { from, to };
        const r = range && toSourceRange(bb, range.from, range.to);
        if (!r || r.to <= r.from) return [];
        const word = empty ? toSource(bb, head) : null;
        return [{ ...edit, ...r, ...(word === null ? {} : { word }) }];
      }),
    [run],
  );
  /** The next size up or down for the selected words, or the one the cursor is in (issue #475). */
  const resize = useCallback(
    (up: boolean) =>
      void run((bb, state) => {
        const { empty, from, to, head } = state.selection;
        const now = nextSize(shareOf(givenAt(state, 'size')), up);
        const size = now === 100 ? null : now;
        const cells = blockIn(state);
        if (cells) return [{ op: 'markCells', ...cells, look: { type: 'size', size } }];
        const range = empty ? wordAt(state.doc, head) : { from, to };
        const r = range && toSourceRange(bb, range.from, range.to);
        return r && r.to > r.from ? [{ op: 'resize', ...r, size }] : [];
      }),
    [run],
  );
  const changeCase = useCallback((how: Case) => changeWords({ op: 'changeCase', case: how }), [changeWords]);
  const makePlain = useCallback(() => {
    // What was to be bold from here on is not.
    pendingMark.current = null;
    changeWords({ op: 'makePlain' });
  }, [changeWords]);

  /** Remembers how the selected words look, or those at the cursor. */
  const copyLook = useCallback(() => {
    const state = pm.current?.state;
    if (!state) return;
    const colour = /^#(..)(..)(..)$/.exec(colourAt(state) ?? '');
    const size = shareOf(givenAt(state, 'size'));
    copiedLook = { size: size === 100 ? null : size, marks: marksAt(state), colour: colour && [parseInt(colour[1]!, 16), parseInt(colour[2]!, 16), parseInt(colour[3]!, 16)], style: styleAt(state) };
  }, []);
  const giveLook = useCallback(() => {
    if (!copiedLook) return latest.current.onRefused('Copy the look of some words first, then select the words to give it to.');
    pendingMark.current = null;
    // Another document may not have the style.
    const known = shownView.current.styles?.character.some((s) => s.name === copiedLook?.style);
    changeWords({ op: 'makeAlike', ...copiedLook, style: known ? copiedLook.style : null });
  }, [changeWords]);

  /** Puts the item the cursor is in, or those selected, under the one above or back out. False when it is in none. */
  const shiftItems = useCallback(
    (inwards: boolean): boolean => {
      const state = pm.current?.state;
      if (!state) return false;
      const { from, to, head } = state.selection;
      const items = from === to ? [] : built.current.blocks.filter((b) => b.pmTo > from && b.pmFrom < to && b.index >= 0 && isItem(b.kind));
      if (items.length > 1) {
        void run((bb, now) => {
          const r = toSourceRange(bb, now.selection.from, lastOf(now.selection));
          return r ? [{ op: 'shiftItems', first: items[0]!.index, last: items.at(-1)!.index, inwards, ...r }] : [];
        });
        return true;
      }
      const block = blockAt(built.current, head);
      if (!block || !isItem(block.kind)) return false;
      void run(() => [{ op: inwards ? 'indentItem' : 'outdentItem', block: block.index }]);
      return true;
    },
    [run],
  );

  /** The paragraphs of the selection as one quotation, or the one the cursor is in as plain paragraphs (issue #198). */
  const toggleQuotation = useCallback(
    () =>
      void run((bb, state) => {
        const held = heldIn(bb, state.selection);
        const first = blockAt(bb, state.selection.from) ?? held[0];
        const last = blockAt(bb, lastOf(state.selection)) ?? held.at(-1);
        if (!first || !last) return [];
        const kept = keeping(bb, state.selection, first.src.start);
        if (first.frame?.callee === 'quote') return [{ op: 'setQuotation', first: first.index, last: first.index, on: false, ...kept }];
        if (first.blank && first === last) return [{ op: 'startQuotation', at: first.empty }];
        if ([first, last].some((b) => b.index < 0 || b.role !== 'block')) {
          latest.current.onRefused(first.index < 0 ? 'Write something first, then choose Quotation.' : 'Only paragraphs can become a quotation.');
          return [];
        }
        return [{ op: 'setQuotation', first: first.index, last: last.index, on: true, ...kept }];
      }),
    [run],
  );

  const setCounting = useCallback(
    (form: string) =>
      void run((bb, state) => {
        const block = blockOfHead(bb, state.selection);
        const sign = /[1aAiI]/.exec(form);
        if (block?.kind.type !== 'enum_item') return [];
        const at = toSource(bb, state.selection.head) ?? block.src.start;
        if (form === CLAUSES) return [{ op: 'setClauses', block: block.index, at }];
        if (!sign) return [];
        return [{ op: 'setCounting', block: block.index, sign: sign[0], before: form.slice(0, sign.index), after: form.slice(sign.index + 1), at }];
      }),
    [run],
  );

  /** The paragraphs of the selection in the middle or on one side, or back from there (issue #226). */
  const toggleSide = useCallback(
    async (side: Side) => {
      let stays = false;
      const refused = await run((bb, state) => {
        const held = heldIn(bb, state.selection);
        const first = blockAt(bb, state.selection.from) ?? held[0];
        const last = blockAt(bb, lastOf(state.selection)) ?? held.at(-1);
        if (!first || !last) return [];
        if (held.length > 1 && held[0]!.index !== held.at(-1)!.index) {
          // The title, the headings and the paragraphs of it go, in one step (issue #473).
          const goes = held.filter((b) => b.title || b.frame?.side || (b.role === 'block' && ['paragraph', 'heading'].includes(b.kind.type)));
          if (goes.length > 0) {
            const there = goes.every((b) => (b.kind.type === 'heading' ? bb.headingSides[b.kind.level] : (b.frame?.side ?? b.side)) === side);
            stays = !there && held.some((b) => !goes.includes(b) && (b.role !== 'block' || b.picture || isItem(b.kind)));
            return [{ op: 'setSide', first: held[0]!.index, last: held.at(-1)!.index, side: there ? null : side, ...keeping(bb, state.selection, first.src.start) }];
          }
        }
        const now = (first.frame?.side ?? first.side) === side ? null : side;
        if (first.title) return [{ op: 'setDocSetting', rule: 'title', name: 'align', value: now }];
        if (first.blank && first === last) return [{ op: 'startSide', at: first.empty, side }];
        // The headings of a level look alike, so all of them go there (issue #438).
        if (first === last && first.role === 'block' && first.kind.type === 'heading') {
          const { level } = first.kind;
          const back = bb.headingSides[level] === undefined ? 'left' : null;
          return [{ op: 'setDocSetting', rule: 'heading', name: `align ${level}`, value: latest.current.headingSides[level] === side ? back : side }];
        }
        if ([first, last].some((b) => b.index < 0 || (b.role !== 'block' && !b.frame?.side))) {
          latest.current.onRefused(first.index < 0 ? 'Write something first, then choose where it goes.' : 'Only paragraphs and headings can go in the middle or to one side.');
          return [];
        }
        return [{ op: 'setSide', first: first.index, last: last.index, side: now, ...keeping(bb, state.selection, first.src.start) }];
      });
      return stays && refused === null;
    },
    [run],
  );

  const setStyle = useCallback(
    (style: string | null, goesRound?: boolean) =>
      run((bb, state) => {
        const here = blockOfHead(bb, state.selection);
        const held = heldIn(bb, state.selection);
        const box = here && boxRound(bb, here);
        const plain = (held.length > 0 || !here ? held : [here]).every((b) => b.role === 'block' && b.kind.type === 'paragraph');
        // A box goes once round all that is selected, and a list or a table is in it whole (issue #454).
        const look = shownView.current.styles?.paragraph.find((s) => s.name === style)?.look;
        const round = goesRound ?? (look ? Boolean(look.fill || look.bar) : !plain);
        const several = held.length > 1 && held[0]!.index !== held.at(-1)!.index;
        // It has one already, and it is all of what is selected or all round it.
        const within = box && [held[0], held.at(-1)].every((b) => !b || boxRound(bb, b)?.index === box.index);
        if (within && (style === null ? !here.style : round && (here.box || several || !plain))) return [{ op: 'setParagraphStyle', block: box.index, style, around: true }];
        if (here && style !== null && round && (several || here.role !== 'block' || here.kind.type !== 'paragraph')) {
          return [putRound(bb, state.selection, here, style)];
        }
        const chosen = held.filter((b) => b.role === 'block' && b.kind.type === 'paragraph');
        const [first, last] = chosen.length > 1 ? [chosen[0]!, chosen.at(-1)!] : [];
        if (first && last) return [{ op: 'setParagraphStyle', block: first.index, last: last.index, style, selected: keeping(bb, state.selection, first.src.start).selected }];
        return here && here.index >= 0 ? [{ op: 'setParagraphStyle', block: here.index, style }] : [];
      }, true),
    [run],
  );

  const keepTogether = useCallback(
    (on: boolean) =>
      run((bb, state) => {
        const here = blockOfHead(bb, state.selection);
        const kept = here && boxRound(bb, here, 'kept');
        if (!here || (kept && on)) return [];
        if (!on) return kept ? [{ op: 'setParagraphStyle', block: kept.index, style: null, around: true }] : [];
        return here.index < 0 ? [] : [putRound(bb, state.selection, here, KEPT)];
      }, true),
    [run],
  );

  const putInColumns = useCallback(
    (count: number) =>
      run((bb, state) => {
        const here = blockOfHead(bb, state.selection);
        const there = here && boxRound(bb, here, 'columns');
        if (!here || (there ? partColumns(there.style) === count : count === 0)) return [];
        // Those that are there go, or change their number.
        if (there) return [{ op: 'setParagraphStyle', block: there.index, style: count ? inColumns(count) : null, around: true }];
        return here.index < 0 ? [] : [putRound(bb, state.selection, here, inColumns(count))];
      }, true),
    [run],
  );

  /** Makes the block the cursor is in another kind, or all that are selected. */
  const setKind = useCallback(
    (kind: ChosenKind) =>
      void run((bb, state) => {
        const { from, to } = state.selection;
        // One that the selection only touches the edge of has nothing in it.
        const chosen = bb.blocks.filter((b) => b.pmTo > from && b.pmFrom < to && b.index >= 0 && b.role === 'block' && b.editable);
        const several = chosen.length > 1 && kind.type !== 'title' ? toSourceRange(bb, from, to) : null;
        if (several) return [{ op: 'setBlockKinds', first: chosen[0]!.index, last: chosen.at(-1)!.index, kind, ...several }];
        const block = blockOfHead(bb, state.selection);
        // One in the middle comes out, and the first of its level is there again as a heading.
        const side = block?.frame?.side;
        const at = state.selection.empty || side ? toSource(bb, state.selection.head) : undefined;
        const here = at === undefined ? {} : { at };
        if (block && side && kind.type !== 'paragraph') {
          const level = kind.type === 'heading' && !bb.blocks.some((b) => b.kind.type === 'heading' && b.kind.level === kind.level) ? kind.level : null;
          const put: Edit = { op: 'setBlockKind', block: block.index, kind, ...here };
          return level === null || latest.current.headingSides[level] === side ? [put] : [put, { op: 'setDocSetting', rule: 'heading', name: `align ${level}`, value: side }];
        }
        if (block?.role === 'cell' && ['paragraph', 'heading', 'listItem', 'enumItem'].includes(kind.type)) {
          const r = state.selection instanceof TextSelection ? toSourceRange(bb, from, to) : null;
          return r ? [{ op: 'listInCell', ...r, kind }] : [];
        }
        if (!block || !block.editable || block.role !== 'block') return [];
        // The empty line Return leaves becomes the heading or item (#122).
        if (block.blank) return kind.type === 'paragraph' ? [] : [{ op: 'startBlock', at: block.src.start, kind }];
        return block.index >= 0 ? [{ op: 'setBlockKind', block: block.index, kind, ...here }] : [];
      }),
    [run],
  );

  /** Puts the list, or what is selected, in order, or makes a table of it (issue #440). */
  const arrange = useCallback(
    (how: 'up' | 'down' | 'table') =>
      void run((bb, state) => {
        const [first, last] = blocksOf(bb, state.selection);
        if (!first || !last || first.index < 0 || last.index < first.index) return [];
        const lines = { first: first.index, last: last.index };
        return [how === 'table' ? { op: 'linesToTable', ...lines } : { op: 'putInOrder', ...lines, down: how === 'down', at: toSource(bb, state.selection.head) ?? first.src.start }];
      }),
    [run],
  );

  /** Moves whole blocks up or down (issue #224). */
  const moveBlocks = useCallback(
    (up: boolean) =>
      void run((bb, state) => {
        const { from, to } = state.selection;
        const [first, last] = blocksOf(bb, state.selection);
        if (!first || !last || first.index < 0 || last.index < first.index) return [];
        const start = (first.editable ? toSource(bb, Math.max(from, first.pmFrom), 'after') : undefined) ?? first.src.start;
        const end = state.selection.empty || !first.editable ? start : (toSource(bb, Math.min(to, last.pmTo)) ?? last.src.end);
        return [{ op: 'moveBlocks', first: first.index, last: last.index, up, from: start, to: end }];
      }).then(() => pm.current && pm.current.dispatch(pm.current.state.tr.scrollIntoView())),
    [run],
  );

  useEffect(() => {
    if (!host.current) return;
    const b = build(view, cites.current, looks.current, names.current, others.current, sums.current, numbers.current);
    built.current = b;
    shownSource.current = view.source;
    const dropLine = new DropLine(host.current);
    const words = new WordReader();
    const shownPicture = (node: PMNode) => {
      const one = new PictureView(node, (path) => pics.current.get(path));
      shownPictures.current.add(one);
      return Object.assign(one, { destroy: () => shownPictures.current.delete(one) });
    };
    const shownPapers = (node: PMNode) => {
      const one = new PapersView(node, (key) => pics.current.get(key));
      papersViews.current.add(one);
      return Object.assign(one, { destroy: () => papersViews.current.delete(one) });
    };
    const v = new PMView(host.current, {
      scrollThreshold: EDGES,
      scrollMargin: EDGES,
      state: (() => {
        const first = EditorState.create({ doc: b.doc });
        // The comments and settings a file begins with are not writing, so nothing could go in there.
        const top = first.selection;
        const skip = top instanceof NodeSelection && top.node.type.name === 'fixed' ? Selection.findFrom(first.doc.resolve(top.to), 1, true) : null;
        return skip ? first.apply(first.tr.setSelection(skip)) : first;
      })(),
      // Quoin checks spelling itself, with the dictionary the person chose.
      attributes: (state) => ({ 'aria-label': `Visual editor for ${file}`, role: 'textbox', 'aria-multiline': 'true', class: state.selection instanceof CellsSelection ? 'q-visual q-choosing-cells' : 'q-visual', spellcheck: 'false' }),
      createSelectionBetween: (_view, $anchor, $head) => CellsSelection.between($anchor, $head),
      nodeViews: {
        ...STAYING,
        picture: shownPicture,
        shot: shownPicture,
        piece: (node, ...rest) => (node.attrs['papers'] ? shownPapers(node) : STAYING['piece']!(node, ...rest)),
      },
      decorations(state) {
        const sp = spelling.current;
        if (sp.doc !== state.doc) {
          sp.doc = state.doc;
          const marks = [...spellingMarks(state.doc, sp.misspelt, words, latest.current.language), ...grammarMarks(state.doc, sp.grammar, latest.current.language), ...commentMarks(state.doc, built.current, sp.commented), ...startHint(state.doc, built.current), ...boxed(state.doc).map((b) => Decoration.node(b.from, b.to, { class: 'q-held', 'data-box': b.style })), ...finds.current.all.map((f, i) => Decoration.inline(f.from, f.to, { class: i === finds.current.current ? 'q-found q-found-current' : 'q-found' }))];
          sp.set = DecorationSet.create(state.doc, marks);
        }
        const { selection } = state;
        const letters = coming.current.map((c) => c.text).join('');
        shownComing.current = letters;
        if (letters && selection instanceof TextSelection && selection.empty) return sp.set.add(state.doc, [Decoration.widget(selection.head, () => comingLetters(letters), { side: -1, key: letters, raw: true, marks: state.storedMarks ?? selection.$head.marks() })]);
        if (selection instanceof CellsSelection) return sp.set.add(state.doc, selection.cells.map((c) => Decoration.node(c.pos, c.pos + c.node.nodeSize, { class: 'q-cell-chosen', 'aria-selected': 'true' })));
        // The browser shows no selection over what has its own look, so a
        // name from a list seemed not to be selected.
        if (selection.empty || selection instanceof NodeSelection) return sp.set;
        const chosen: Decoration[] = [];
        state.doc.nodesBetween(selection.from, selection.to, (n, pos) => {
          if (n.type.name === 'chip') chosen.push(Decoration.node(pos, pos + n.nodeSize, { class: 'q-chip-chosen' }));
        });
        // Where a selection starts with a chip, WebKit fills the line up to
        // it, over the words before (issue #576). That is in the colour of
        // the paragraph, so it has none there, and what is chosen its own.
        const { $from } = selection;
        if ($from.nodeAfter?.type.name === 'chip' && $from.parentOffset > 0) chosen.push(Decoration.node($from.before(), $from.after(), { class: 'q-chip-first' }), Decoration.inline($from.pos, Math.min(selection.to, $from.end()), { class: 'q-chosen' }));
        return chosen.length > 0 ? sp.set.add(state.doc, chosen) : sp.set;
      },
      // Nothing changes the document but the shell's answers.
      dispatchTransaction(tr) {
        if (tr.docChanged) {
          // By now the browser holds what was cut.
          if (tr.getMeta('uiEvent') !== 'cut') return;
          void run((b, state) => {
            const held = keeps.current;
            if (held) return [{ op: 'canPaste', held }, ...takeSelection(b, state)];
            if (!losesInPaste(state, shownView.current)) return takeSelection(b, state);
            latest.current.onRefused('Nothing was cut. Something you selected cannot be pasted, such as a picture, live data or a piece of Typst. The rest is copied, and it is all still here.');
            return [];
          });
          return;
        }
        // A click while letters are still on their way: they go where they
        // were typed, and the cursor to where the click was after them.
        if (tr.selectionSet && !tr.docChanged && behind.current > 0 && !ownWork.current && performance.now() - pointedAt.current < POINTING_MS) {
          const spot = spotIn(built.current, tr.selection);
          const backwards = tr.selection.anchor > tr.selection.head;
          if (spot) {
            return aimAt(spot, (now) => {
              const chosen = chosenAt(built.current, spot);
              now.dispatch(now.state.tr.setSelection(backwards && chosen instanceof TextSelection ? TextSelection.between(chosen.$to, chosen.$from) : chosen));
            });
          }
        }
        const before = v.state.selection.from;
        let next = v.state.apply(tr);
        const skip = pastHidden(next, latest.current.hideSettings === true, next.selection.from < before);
        if (skip) next = next.apply(next.tr.setSelection(skip));
        const item = pastSign(v.state, next, homing.current);
        if (tr.selectionSet) homing.current = false;
        if (item) next = next.apply(next.tr.setSelection(item));
        const prompt = wholePrompt(next);
        if (prompt) next = next.apply(next.tr.setSelection(prompt));
        v.updateState(next);
        // What is typed next goes in the new place, not with what waits.
        if (tr.selectionSet) waiting.current = null;
        if (tr.selectionSet) tellCaret(v.state);
      },
      handleTextInput(view, _from, _to, text) {
        // While an input method composes, the browser shows its preview
        // text; the whole word goes to the shell at compositionend.
        if (view.composing || composing.current) return false;
        // After a held key, which may put the cursor somewhere else or choose bold.
        if (held.current > 0 && !ownWork.current) {
          const last = waiting.current;
          if (last && 'text' in last && goesWith(last.text, text)) {
            last.text += text;
            return true;
          }
          const typed = { text };
          inTurn((now) => {
            if (waiting.current === typed) waiting.current = null;
            now.someProp('handleTextInput', (f) => f(now, now.state.selection.from, now.state.selection.to, typed.text, () => now.state.tr));
          });
          waiting.current = typed;
          return true;
        }
        const pending = pendingMark.current;
        if (pending && view.state.selection.empty) {
          pendingMark.current = null;
          run((bb, state) => {
            const at = toSourceRange(bb, state.selection.head, state.selection.head);
            return at === undefined ? [] : [{ op: 'insertMarked', at: at.from, text, mark: pending.mark, on: pending.on }];
          });
          return true;
        }
        // What waits now was typed after one that was held, so they stay apart.
        const first = ownWork.current;
        const last = waiting.current;
        if (!first && last && 'text' in last && goesWith(last.text, text)) {
          last.text += text;
          if (coming.current.includes(last)) redrawComing();
          return true;
        }
        const typed = { text };
        // Not after a new paragraph, say, that is still to come.
        if (!first && view.state.selection instanceof TextSelection && view.state.selection.empty && behind.current === coming.current.length) {
          coming.current = [...coming.current, typed];
          redrawComing();
        }
        const put: Intent = (bb, state) => {
          if (waiting.current === typed) waiting.current = null;
          return replaceSelection(typed.text)(bb, state);
        };
        void run(put, false, undefined, typed).then((refused) => {
          if (refused !== null || view.isDestroyed) return;
          const { doc, selection } = view.state;
          const start = selection.head - typed.text.length;
          if (typed.text.endsWith('`')) codeTyped(built.current, codeBefore(doc, selection.head));
          const { swaps } = latest.current;
          // From the last, as each moves what comes after it.
          for (const end of [...typed.text.matchAll(ENDS)].reverse()) if (start + end.index > 0) swapTyped(built.current, swapBefore(doc, start + end.index, swaps));
          for (const space of typed.text.matchAll(/\s/g)) if (start + space.index > 0) linkAddress(built.current, addressBefore(doc, start + space.index));
        });
        if (!first) waiting.current = typed;
        return true;
      },
      clipboardSerializer: new Copier((node) => [...shownPictures.current].find((p) => p.node.eq(node))?.asData() ?? null, (svg) => charts.current.drawn(svg)),
      clipboardTextSerializer: copiedText,
      handlePaste(view, event) {
        const data = event.clipboardData;
        const plain = pastePlain.current;
        pastePlain.current = false;
        const text = data?.getData('text/plain') ?? '';
        // A picture, such as a screenshot: it goes in as one dropped here does.
        const picture = (files: DataTransfer) => latest.current.onDropFiles?.(files, toSourceRange(built.current, view.state.selection.from, view.state.selection.to)?.to ?? null);
        if (!text.trim() && hasFiles(data)) {
          picture(data);
          return true;
        }
        const { blocks, pictures: left, files, word, id } = readCopied(data?.getData('text/html') ?? '', { plain, fromRight: isFromRight(latest.current.language), rtf: () => data?.getData('text/rtf') ?? '' });
        const held = plain ? null : heldCopy(id);
        if (held) {
          const words = replaceSelection(text, blocks ? withPaths(blocks, []) : []);
          void run((bb, state) => words(bb, state).map((e) => (e.op === 'pasteRich' ? { op: 'pasteHeld', at: e.at, held } : e)), true).then(async (why) => {
            if (why === null || (await run(words)) !== null) return;
            // The cells of a table go in those of another.
            if (blocks?.length !== 1 || blocks[0]!.type !== 'table') latest.current.onRefused(why);
          });
          return true;
        }
        // An address on its own is a link, unless it goes into another's words.
        const alone = text.trim();
        const address = plain || blocks || /\s/.test(alone) ? null : addressIn(alone);
        if (address && address.to - address.from === alone.length && !linkAt(view.state.doc, view.state.selection.from, view.state.selection.to)) {
          run((bb, state) => replaceSelection(alone)(bb, state).map((e) => (e.op === 'insertText' ? { op: 'insertLink', at: e.at, text: address.url === alone ? '' : alone, url: address.url } : e)));
          return true;
        }
        if (text || blocks) {
          void (async () => {
            const { onPastedFiles } = latest.current;
            const saved = files.length > 0 && onPastedFiles ? await onPastedFiles(files) : null;
            const paths = saved?.paths ?? [];
            const refused = await run(replaceSelection(text, blocks ? withPaths(blocks, paths) : plain ? 'plain' : true));
            saved?.done();
            // A web page hands over only where a picture is, not the picture (#270).
            const missing = left + files.length - paths.filter((p) => p !== null).length;
            if (refused !== null || missing === 0) return;
            const next = word && missing > 1 ? 'Copy each one on its own and paste it here, or choose Import to bring in the whole Word file.' : `Copy ${missing === 1 ? 'it' : 'each one'} on its own and paste it here, or choose Picture.`;
            latest.current.onRefused(`${missing === 1 ? 'A picture was' : `${missing} pictures were`} left out of what you pasted. ${next}`);
          })();
        }
        // Nothing the page can see. On Linux that may be a picture.
        else void latest.current.pastedPicture?.().then((png) => png.byteLength > 0 && !view.isDestroyed && picture(asDropped([new File([png], 'image.png', { type: 'image/png' })])), latest.current.onRefused);
        return true;
      },
      // The editor's own drops go through the shell, like every edit: only
      // a slot's name or empty line takes one (issue #31).
      handleDrop(view, event) {
        const e = event as DragEvent;
        const at = view.posAtCoords({ left: e.clientX, top: e.clientY });
        const name = at && slotDropped(built.current, view.state.doc, at.inside >= 0 ? at.inside : at.pos);
        if (name && e.dataTransfer) latest.current.onDropSlot?.(name, e.dataTransfer);
        else if (hasFiles(e.dataTransfer)) {
          const spot = at ? near(view.state.doc, at.pos).head : null;
          latest.current.onDropFiles?.(e.dataTransfer, spot === null ? null : (toSourceRange(built.current, spot, spot)?.from ?? null));
        }
        return true;
      },
      // One click on a locked piece opens its Typst in the drawer.
      handleClickOn(view, pos, clicked) {
        // On the sign of an item in a cell, the cursor goes to its words.
        if (clicked.type.name === 'sign') {
          view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, pos + 1)));
          return true;
        }
        const open = (node: PMNode): boolean => {
          if (openMath(node) || openCode(node) || openChip(node)) return true;
          if (openPiece(node)) return true;
          // A card has buttons; one click selects it. A chip opens.
          if (node.type.name === 'chip' && openData(node)) return true;
          // A slot's name leads to its first line, made if there is none.
          if (node.type.name === 'slot') {
            run(() => [{ op: 'openSlot', name: node.attrs['name'] as string }]);
            return true;
          }
          const locked = lockedOf(node);
          if (!locked) return false;
          latest.current.onLocked?.(locked);
          return true;
        };
        const from = clicked.attrs['from'] as unknown;
        if (behind.current === 0 || typeof from !== 'number') return open(clicked);
        // Letters on their way move it, and its window goes by where it is.
        const aim: Spot = { from, to: from };
        aimAt(aim, (now) => {
          let found = false;
          now.state.doc.descendants((n) => {
            if (!found && n.type === clicked.type && n.attrs['from'] === aim.from) found = open(n);
            return !found;
          });
        });
        return true;
      },
      handleDOMEvents: {
        // The buttons on a picture or data card take their own keys, so Enter
        // on one presses it and does not split a paragraph.
        keydown: (_view, e) => e.target instanceof Element && e.target.closest('[data-action]') !== null,
        keypress: (_view, e) => e.target instanceof Element && e.target.closest('[data-action]') !== null,
        // WebKit puts the cursor at the top of the document whenever the
        // focus comes back other than by a click, as it does from a dialog,
        // and the next words would go there. This puts it where it was, once
        // WebKit has moved it and before anything hears of the move.
        focus(view) {
          if (!clicking.current) queueMicrotask(() => {
            if (view.isDestroyed || !view.hasFocus()) return;
            view.focus();
            endLine(view);
          });
          if (seek.current && !clicking.current) requestAnimationFrame(() => !view.isDestroyed && view.hasFocus() && view.dispatch(view.state.tr.scrollIntoView()));
          seek.current = false;
          return false;
        },
        // Scrolled away by hand, it stays there when a picture comes up.
        wheel: () => void (pushed.current = 0),
        // Before any of it goes on the clipboard.
        copy: remember,
        cut: remember,
        dragstart(view) {
          latest.current.onDrag?.(pressedOn.current ?? selectedIn(built.current, view.state));
          return false;
        },
        // A line shows where a file would go.
        dragover(view, e) {
          const at = hasFiles(e.dataTransfer) ? view.posAtCoords({ left: e.clientX, top: e.clientY }) : null;
          if (at && !slotDropped(built.current, view.state.doc, at.inside >= 0 ? at.inside : at.pos)) dropLine.show(view.coordsAtPos(near(view.state.doc, at.pos).head));
          else dropLine.hide();
          return false;
        },
        dragleave(view, e) {
          if (!(e.relatedTarget instanceof Node && view.dom.contains(e.relatedTarget))) dropLine.hide();
          return false;
        },
        drop() {
          dropLine.hide();
          return false;
        },
        dragend() {
          latest.current.onDrag?.(null);
          return false;
        },
        // A right-click on an underlined word offers spellings, or says what is wrong with its grammar.
        contextmenu(view, e) {
          const at = view.posAtCoords({ left: e.clientX, top: e.clientY });
          if (!at || !(askSpelling(view.state.doc, at.pos, true) || askGrammar(view.state.doc, at.pos))) return false;
          e.preventDefault();
          return true;
        },
        // Input methods, dead keys and dictation compose text in the DOM
        // (issue #84). Note where it began; send the finished text as one
        // edit when it ends.
        compositionstart: (view) => {
          const b = built.current;
          composing.current = toSourceRange(b, view.state.selection.from, view.state.selection.to) ?? null;
          return false;
        },
        compositionend: (_view, e) => {
          const at = composing.current;
          composing.current = null;
          const text = e.data;
          if (!at || !text) {
            // Cancelled: draw what the shell holds again, over the preview.
            setTimeout(() => show(shownView.current, at ?? undefined));
            return false;
          }
          run(() => {
            const edits: Edit[] = [];
            if (at.to > at.from) edits.push({ op: 'deleteRange', from: at.from, to: at.to });
            edits.push({ op: 'insertText', at: at.from, text });
            return edits;
          });
          return false;
        },
        // Autocorrect and dictation replace a word in place.
        beforeinput: (view, e) => {
          // Letters go straight to the shell. Otherwise the browser first puts
          // them in the page, and has to lay it all out twice before
          // ProseMirror has seen them and taken them out again (issue #526).
          if (e.inputType === 'insertText') {
            const { selection } = view.state;
            const { data } = e;
            const target = e.getTargetRanges?.()[0];
            if (!data || !target || e.isComposing || view.composing || composing.current || !(selection instanceof TextSelection)) return false;
            // An accent chosen for the letter before, say, goes in its place.
            const here = view.dom.contains(target.startContainer) && view.dom.contains(target.endContainer) && view.posAtDOM(target.startContainer, target.startOffset) === selection.from && view.posAtDOM(target.endContainer, target.endOffset) === selection.to;
            if (!here || !view.someProp('handleTextInput', (f) => f(view, selection.from, selection.to, data, () => view.state.tr))) return false;
            e.preventDefault();
            return true;
          }
          if (e.inputType !== 'insertReplacementText') return false;
          e.preventDefault();
          const text = e.dataTransfer?.getData('text/plain') ?? e.data;
          const target = e.getTargetRanges?.()[0];
          if (!target || text == null) return true;
          const b = built.current;
          const r = toSourceRange(b, view.posAtDOM(target.startContainer, target.startOffset), view.posAtDOM(target.endContainer, target.endOffset));
          if (!r) return true;
          const { from, to } = r;
          const was = b.doc.textBetween(view.posAtDOM(target.startContainer, target.startOffset), view.posAtDOM(target.endContainer, target.endOffset), ' ', ' ');
          run(() => {
            // As one edit, so that a word that is all of a link stays one.
            if (PLAIN_WORD.test(was) && PLAIN_WORD.test(text)) return [{ op: 'replaceText', from, to, text }];
            const edits: Edit[] = [];
            if (to > from) edits.push({ op: 'deleteRange', from, to });
            if (text) edits.push({ op: 'insertText', at: from, text });
            return edits;
          });
          return true;
        },
        mousemove(view, e) {
          view.dom.classList.toggle('q-on-edge', e.buttons === 0 && edgeUnder(view, e) !== null);
          return false;
        },
        // The buttons on a picture or data card.
        mousedown: (view, e) => {
          // The box of an item to tick off is beside its words.
          const item = boxAt(view, e);
          if (item) {
            e.preventDefault();
            run(() => [{ op: 'setTick', block: item.attrs['index'] as number, done: item.attrs['marker'] === 'tick' }]);
            return true;
          }
          const corner = e.button === 0 && e.target instanceof Element ? e.target.closest<HTMLElement>('.q-picture-corner') : null;
          if (corner) {
            e.preventDefault();
            const from = corner.closest('.q-picture')?.querySelector<HTMLElement>('[data-from]')?.dataset['from'];
            const own = alike(view.state.doc, 'picture', 'shot');
            const nth = own.findIndex((pos) => String(view.state.doc.nodeAt(pos)!.attrs['from']) === from);
            if (nth < 0) return true;
            view.dispatch(view.state.tr.setSelection(NodeSelection.create(view.state.doc, own[nth]!)));
            view.focus();
            const { path, width: was, stands } = view.state.doc.nodeAt(own[nth]!)!.attrs as { path: string; width: string | null; stands: Stands };
            const size = async (width: string) => {
              let sent = false;
              const why = await run((_, { doc }) => {
                // Letters on their way may have moved the picture.
                const now = doc.nodeAt(alike(doc, 'picture', 'shot')[nth] ?? 0);
                if (now?.attrs['path'] !== path) return [];
                sent = true;
                return [{ op: 'setPicture', from: now.attrs['from'] as number, to: now.attrs['to'] as number, width }];
              });
              return sent && why === null;
            };
            dragCorner(corner.parentElement!, corner.dataset['side'] === 'left' ? 'left' : 'right', stands, was, e, size);
            return true;
          }
          const edge = e.button === 0 && !e.shiftKey ? edgeUnder(view, e) : null;
          if (edge) {
            e.preventDefault();
            const nth = alike(view.state.doc, 'table').indexOf(edge.pos);
            const widen = async (widths: string[]) => {
              let sent = false;
              const why = await run((_, { doc }) => {
                // Letters on their way may have moved the table.
                const table = doc.nodeAt(alike(doc, 'table')[nth] ?? 0);
                const now = columnsOf(widths);
                if (table?.type.name !== 'table' || table.attrs['columns'] !== widths.length || table.attrs['widths'] === now) return [];
                sent = true;
                return [{ op: 'setArg', from: table.attrs['from'] as number, to: table.attrs['to'] as number, name: 'columns', value: now }];
              });
              return sent && why === null;
            };
            // Only a click puts the cursor there, as it does elsewhere.
            dragEdge(view, edge, e, widen, () => {
              const at = view.posAtCoords({ left: e.clientX, top: e.clientY });
              if (at) view.dispatch(view.state.tr.setSelection(near(view.state.doc, at.pos)));
              view.focus();
            });
            return true;
          }
          clicking.current = true;
          pointedAt.current = performance.now();
          setTimeout(() => (clicking.current = false));
          // A drag begins a few pixels later, by when the selection may have
          // started to follow the pointer.
          pressedOn.current = selectedIn(built.current, view.state);
          if (!(e.target instanceof Element) || !e.target.closest('[data-action]')) return false;
          e.preventDefault();
          return true;
        },
        click: (view, e) => {
          // So does a click on the empty page below one.
          if (e.target === view.dom && view.dom.lastElementChild && e.clientY > view.dom.lastElementChild.getBoundingClientRect().bottom) {
            const last = lastFigure(view.state.doc);
            const { selection } = view.state;
            if (last === null || (selection instanceof TextSelection && !selection.empty)) return false;
            run(() => [{ op: 'startAfter', block: last }]);
            return true;
          }
          const button = e.target instanceof Element ? e.target.closest<HTMLElement>('[data-action]') : null;
          if (!button) return false;
          e.preventDefault();
          if (button.dataset['action'] === 'data') {
            const use = shownView.current.data?.find((u) => String(u.range.start) === button.dataset['from']);
            if (use) latest.current.onData?.(use);
            return true;
          }
          const does = button.dataset['action'];
          if (does === 'caption' || does === 'beside' || does === 'left' || does === 'out') {
            view.state.doc.descendants((card) => {
              const shown = card.type.name === 'figure' ? card.firstChild! : null;
              if (shown && String(shown.attrs['from']) === button.dataset['from'])
                run(() => {
                  const its = { from: shown.attrs['from'] as number, to: shown.attrs['to'] as number };
                  if (does === 'caption') return [{ op: 'addCaption', ...its }];
                  return [does === 'beside' ? { op: 'putBeside', block: card.attrs['index'] as number } : { op: 'changeRow', ...its, change: does }];
                });
              return card.type.name === 'pictures';
            });
            return true;
          }
          const slot = button.dataset['name'];
          if (button.dataset['action'] === 'fill' && slot) {
            void run(() => [{ op: 'openSlot', name: slot }]).then((refused) => refused === null && latest.current.onAddPicture?.());
            return true;
          }
          const p = built.current.pictures.find((x) => String(x.call.start) === button.dataset['from']);
          if (p && (does === 'size' || does === 'crop' || does === 'turn' || does === 'replace')) latest.current.onAlt?.(p, does);
          else if (p && does === 'words') latest.current.onAlt?.(p, 'caption');
          else if (p) latest.current.onAlt?.(p);
          return true;
        },
      },
      handleKeyDown(view, e) {
        // Keys pressed inside a composition belong to the input method:
        // Enter picks a word, Backspace edits the preview.
        if (e.isComposing || e.keyCode === 229 || view.composing || composing.current) return false;
        // WebKit on Linux does not name the key in Shift+Tab (#171).
        const key = e.key === 'Unidentified' && e.code === 'Tab' ? 'Tab' : e.key;
        pastePlain.current = isMod(e) && e.shiftKey && !e.altKey && key.toLowerCase() === 'v';
        const keys = latest.current.shortcuts;
        if (behind.current > 0 && !ownWork.current && actsOnCursor(e, key, keys)) {
          inTurn((now) => pressAgain(now, e));
          return true;
        }
        if (key !== 'Tab' && key !== 'Shift') escaped.current = key === 'Escape';
        homing.current = key === 'Home' || (isMac && e.metaKey && key === 'ArrowLeft') || (isMac && e.ctrlKey && key === 'a');
        const cells = view.state.selection;
        const leaves = cells instanceof CellsSelection && (key === 'Escape' || key === 'Enter' || (key.startsWith('Arrow') && !e.shiftKey));
        if (leaves && !isMod(e) && !e.altKey) {
          const back = key === 'ArrowLeft' || key === 'ArrowUp';
          view.dispatch(view.state.tr.setSelection(key.startsWith('Arrow') ? leaving(view.state.doc, cells, back) : Selection.near(cells.$to, -1)).scrollIntoView());
          return true;
        }
        if (key.startsWith('Arrow') && e.shiftKey && !e.altKey && !isMod(e)) {
          const wider = moreCells(view, isFromRight(latest.current.language) ? turned(key) : key, key);
          if (wider) {
            if (wider !== cells) view.dispatch(view.state.tr.setSelection(wider));
            return true;
          }
        }
        if (matches(e, keys.spelling)) {
          // A word that is spelt right has nothing to ask about but its grammar.
          const at = view.state.selection.head;
          if (!askSpelling(view.state.doc, at, true) && !askGrammar(view.state.doc, at)) askSpelling(view.state.doc, at, false);
          return true;
        }
        if (key === 'Enter' && isMod(e) && !e.shiftKey && !e.altKey) {
          run((bb, state) => {
            const r = chosen(bb, state.selection);
            if (!r) return [];
            const add: Edit = { op: 'insertPageBreak', at: r.from };
            // In a cell or a caption the page starts after all of it, so its words stay.
            const words = [state.selection.from, state.selection.to].every((pos) => blockAt(bb, pos)?.role === 'block');
            return words && r.to > r.from ? [{ op: 'deleteRange', from: r.from, to: r.to }, add] : [add];
          });
          return true;
        }
        // A cell is one paragraph, so Enter there is a new line in it, or the next item of a list (issue #441).
        const here = v.state.selection;
        const inCell = here instanceof TextSelection && (blockAt(built.current, here.head)?.role === 'cell' || lineIn(here).type !== 'paragraph');
        if (key === 'Enter' && (e.shiftKey || inCell) && !isMod(e) && !e.altKey) {
          void run((bb, state) => newLine(bb, state, e.shiftKey ? 'breakLine' : 'returnInCell'));
          return true;
        }
        if (key === 'Enter' && !e.shiftKey && !isMod(e)) {
          // Enter on a selected picture asks for its alt text.
          const sel = v.state.selection;
          // A line and the end of a box have nothing to open, so Enter goes on under it.
          if (sel instanceof NodeSelection && (['line', 'column'].includes(sel.node.attrs['name'] as string) || (sel.node.type.name === 'edge' && !sel.node.attrs['starts']))) {
            const block = sel.node.attrs['index'] as number;
            void run(() => [{ op: 'startAfter', block }]);
            return true;
          }
          if (sel instanceof NodeSelection && (openMath(sel.node) || openCode(sel.node) || openData(sel.node) || openChip(sel.node) || openPiece(sel.node))) return true;
          if (sel instanceof NodeSelection && (sel.node.type.name === 'picture' || sel.node.type.name === 'shot')) {
            const p = built.current.pictures.find((x) => x.call.start === sel.node.attrs['from']);
            if (p) latest.current.onAlt?.(p);
            return true;
          }
          // Enter on a selected locked piece opens it in the drawer.
          const locked = sel instanceof NodeSelection ? lockedOf(sel.node) : null;
          if (locked) {
            latest.current.onLocked?.(locked);
            return true;
          }
          // A caption, a cell or a part of a frame is one paragraph of text.
          const here = blockAt(built.current, sel.head);
          if (pastLine(v.state, built.current)) {
            // Letters on their way go in before it.
            void run((bb, state) => pastLine(state, bb) ?? []);
            return true;
          }
          // The empty line that ends a box is the way out of it, as with a list (issue #454).
          const under = here?.blank && !here.keep ? built.current.blocks[built.current.blocks.indexOf(here) + 1] : undefined;
          if (under?.box && !under.box.starts) {
            void run((bb, state) => {
              const line = blockAt(bb, state.selection.head);
              const edge = line && bb.blocks[bb.blocks.indexOf(line) + 1];
              return line?.blank && edge?.box ? [{ op: 'deleteRange', from: line.blank.start, to: line.blank.end }, { op: 'startAfter', block: edge.index }] : [];
            });
            return true;
          }
          // An empty paragraph is already the new line Enter would make.
          if (here?.blank) return true;
          // It makes an empty line of a prompt.
          if (onPrompt(sel)) {
            void run(takeSelection);
            return true;
          }
          const prompt = nextPrompt(v.state);
          if (prompt) {
            view.dispatch(view.state.tr.setSelection(prompt).scrollIntoView());
            return true;
          }
          // A frame on the page holds as many paragraphs as fit (issue #39).
          const onPage = here?.role === 'part' && here.frame?.callee === 'frame';
          // A quotation, or words in the middle, end where the words do; in the middle of them they get another paragraph.
          const quote = here?.role === 'part' && inText(here.frame);
          const next = here && built.current.blocks[built.current.blocks.indexOf(here) + 1];
          // In the middle Return goes on there, and on an empty line it ends it, as with a list (issue #438).
          const aside = here?.role === 'part' && here.frame?.side !== undefined && sel.empty;
          const alone = aside && built.current.blocks.filter((b) => b.index === here.index).length === 1;
          if (alone && here.runs.length === 0) {
            run((bb, state) => {
              const part = blockAt(bb, state.selection.head);
              return part?.frame?.side ? [{ op: 'setSide', first: part.index, last: part.index, side: null, at: part.empty }] : [];
            });
            return true;
          }
          const more = quote && next?.index === here.index && !next.source;
          if (quote && (here.source || (!more && sel.empty && sel.head === here.pmTo))) {
            run((bb, state) => {
              const part = blockAt(bb, state.selection.head);
              return part?.role === 'part' ? [{ op: part.frame?.side ? 'goOnSide' : 'startAfter', block: part.index }] : [];
            });
            return true;
          }
          if (here?.role === 'part' && !onPage && !quote) latest.current.onRefused('Each part of a frame is one paragraph here. Add more in the Typst view.');
          // The next paragraph goes after a caption's figure (issue #178).
          if (here?.role === 'caption') {
            run((bb, state) => {
              const caption = blockAt(bb, state.selection.head);
              return caption?.role === 'caption' ? [{ op: 'startAfter', block: caption.index }] : [];
            });
            return true;
          }
          if (here && here.role !== 'block' && !onPage && !quote) return true;
          // An empty paragraph there is already the new line, too.
          if ((onPage || quote) && here.runs.length === 0) return true;
          let ended: () => void = () => {};
          void run((bb, state) => {
            const r = toSourceRange(bb, state.selection.from, state.selection.to);
            if (!r) return [];
            const { from: at, to: end } = r;
            const address = addressBefore(state.doc, state.selection.from);
            const swap = end > at ? null : swapBefore(state.doc, state.selection.from, latest.current.swaps);
            ended = () => {
              linkAddress(bb, address);
              swapTyped(bb, swap);
            };
            if (end > at) return [{ op: 'deleteRange', from: at, to: end }, { op: 'splitBlock', at }];
            const fence = fenceAt(bb, state);
            if (fence && latest.current.onCode) {
              latest.current.onCode(fence);
              return [];
            }
            const drawn = lineAt(bb, state);
            if (drawn) return [{ op: 'deleteRange', from: drawn.from, to: drawn.to }, { op: 'insertLine', at: drawn.from }];
            // An empty item comes out a level, and then out of the list.
            const block = blockAt(bb, state.selection.from);
            if (block && block.pmFrom === block.pmTo && isItem(block.kind) && (block.depth ?? 0) > 0) return [{ op: 'outdentItem', block: block.index }];
            return [{ op: 'splitBlock', at }];
          }).then((refused) => refused === null && ended());
          return true;
        }
        if (!e.shiftKey && !e.altKey && !isMod(e)) {
          const over = pastSlot(view, key) ?? acrossCells(view, key);
          if (over) {
            view.dispatch(view.state.tr.setSelection(over).scrollIntoView());
            return true;
          }
        }
        if ((key === 'ArrowUp' || key === 'ArrowDown') && (isMac ? e.altKey && !isMod(e) : e.ctrlKey && !e.altKey && !e.metaKey)) {
          const to = byParagraph(view.state, key === 'ArrowUp', e.shiftKey);
          if (to) view.dispatch(view.state.tr.setSelection(to).scrollIntoView());
          return true;
        }
        // Down from a figure with nothing under it starts a paragraph there.
        if (key === 'ArrowDown' && !e.shiftKey && !e.altKey && !isMod(e)) {
          const sel = view.state.selection;
          const last = lastFigure(view.state.doc);
          if (last === null || !inLastLine(built.current, sel.from) || (sel instanceof TextSelection && !view.endOfTextblock('down'))) return false;
          run(() => [{ op: 'startAfter', block: last }]);
          return true;
        }
        if (key === 'Backspace' || key === 'Delete') {
          // Option on a Mac, Ctrl elsewhere (issue #235).
          const byWord = isMac ? e.altKey : e.ctrlKey;
          const held = e.repeat;
          const last = waiting.current;
          if (last && 'key' in last && last.key === key && !byWord) {
            last.times += 1;
            return true;
          }
          const pressed = { key, times: 1, together: 1 };
          void run((bb, state) => {
            if (waiting.current === pressed) waiting.current = null;
            pressed.times -= 1;
            pressed.together = 1;
            const sel = state.selection;
            // A key held down stops at a picture or a table, which it only selects.
            if (sel instanceof NodeSelection && held) return [];
            if (!sel.empty) return takeSelection(bb, state);
            const block = blockAt(bb, sel.head);
            if (!block) return [];
            // Paragraphs in a frame on the page join by losing the break between them.
            const joint = key === 'Backspace' && sel.head === block.pmFrom ? block : key === 'Delete' && sel.head === block.pmTo ? bb.blocks[bb.blocks.indexOf(block) + 1] : undefined;
            if (block.role === 'part' && joint?.breakBefore && joint.index === block.index) return [{ op: 'deleteRange', from: joint.breakBefore.start, to: joint.breakBefore.end }];
            // The start of a quotation's words, or of those in the middle: they are plain again.
            if (key === 'Backspace' && sel.head === block.pmFrom && block.frame?.side) return [{ op: 'setSide', first: block.index, last: block.index, side: null, at: block.runs[0]?.src.start ?? block.empty }];
            if (key === 'Backspace' && sel.head === block.pmFrom && block.frame?.callee === 'quote' && !block.source) return [{ op: 'setQuotation', first: block.index, last: block.index, on: false, at: block.runs[0]?.src.start ?? block.empty }];
            // A caption with no words left goes in one more press (issue #372).
            if (block.role === 'caption' && block.captions && key === 'Backspace' && !held && block.pmFrom === block.pmTo) return [{ op: 'takeCaption', from: block.captions.start, to: block.captions.end }];
            if (block.role !== 'block' && ((key === 'Backspace' && sel.head === block.pmFrom) || (key === 'Delete' && sel.head === block.pmTo))) return [];
            // A heading with no words prints its number over nothing. With no
            // paragraph before it to join, it becomes an empty paragraph.
            if ((block.kind.type === 'heading' || block.title) && block.pmFrom === block.pmTo && (key === 'Delete' || !bb.blocks[bb.blocks.indexOf(block) - 1]?.editable)) {
              return [{ op: 'setBlockKind', block: block.index, kind: { type: 'paragraph' } }];
            }
            // A page break or a line goes in one press, as it came. A table of contents
            // is selected first, and the next press takes it out.
            const beside = key === 'Backspace' && sel.head === block.pmFrom ? bb.blocks[bb.blocks.indexOf(block) - 1] : key === 'Delete' && sel.head === block.pmTo && !block.blank ? bb.blocks[bb.blocks.indexOf(block) + 1] : undefined;
            if (beside?.piece === 'pagebreak' || beside?.piece === 'line' || beside?.piece === 'column') return [{ op: 'removePiece', block: beside.index }];
            // So is a picture, a table or a chart.
            const card = beside && !block.blank ? state.doc.resolve(beside.pmFrom) : null;
            let figure = card?.nodeAfter?.type.name === 'figure' ? card.pos : null;
            for (let depth = card?.depth ?? 0; card && figure === null && depth > 0; depth -= 1) if (card.node(depth).type.name === 'figure') figure = card.before(depth);
            if (figure !== null && block.role === 'block') {
              v.dispatch(state.tr.setSelection(NodeSelection.create(state.doc, figure)).scrollIntoView());
              return [];
            }
            if (beside?.piece && !block.blank) {
              v.dispatch(state.tr.setSelection(NodeSelection.create(state.doc, beside.pmFrom)));
              return [];
            }
            // An empty paragraph goes as a whole, and so does one next to the cursor.
            // The one line of an empty slot stays, so there is somewhere to write.
            const takeBlank = (b: typeof block | undefined): Edit[] | null => (b?.keep ? [] : b?.blank ? [{ op: 'deleteRange', from: b.blank.start, to: b.blank.end }] : null);
            const blank = takeBlank(block);
            if (blank) return blank;
            if (key === 'Backspace' && sel.head === block.pmFrom) {
              // An item comes out a level, then out of the list (#174).
              if (isItem(block.kind) && (block.depth ?? 0) > 0) return [{ op: 'outdentItem', block: block.index }];
              if (['list_item', 'tick_item', 'enum_item'].includes(block.kind.type)) return [{ op: 'setBlockKind', block: block.index, kind: { type: 'paragraph' } }];
              const before = bb.blocks[bb.blocks.indexOf(block) - 1];
              return takeBlank(before) ?? (before && before.editable ? [{ op: 'joinWithNext', block: before.index }] : []);
            }
            if (key === 'Delete' && sel.head === block.pmTo) {
              const after = bb.blocks[bb.blocks.indexOf(block) + 1];
              return takeBlank(after) ?? (after ? [{ op: 'joinWithNext', block: block.index }] : []);
            }
            // At the start of an item in a cell it comes out of the list, as others do.
            if (key === 'Backspace' && signBeside(state.doc, sel.head)) {
              const at = toSource(bb, sel.head);
              return at === undefined ? [] : [{ op: 'leaveList', at }];
            }
            // One in a step or a cell is chosen first too (issue #420).
            const shot = shotBeside(state.doc, sel.head, key === 'Backspace');
            if (shot !== null) {
              v.dispatch(state.tr.setSelection(NodeSelection.create(state.doc, shot)).scrollIntoView());
              return [];
            }
            let other = reach(state.doc, sel.head, key === 'Backspace', byWord);
            // As many of the presses as there are letters for in this paragraph.
            for (let next = other; pressed.times > 0; other = next) {
              next = reach(state.doc, other, key === 'Backspace', false);
              if (next === other || signBeside(state.doc, other, key === 'Delete') || shotBeside(state.doc, other, key === 'Backspace') !== null) break;
              pressed.times -= 1;
              pressed.together += 1;
            }
            const gone = toSourceRange(bb, Math.min(other, sel.head), Math.max(other, sel.head));
            return gone && gone.to > gone.from ? [{ op: 'deleteRange', from: gone.from, to: gone.to, ...(pressed.together > 1 ? { pressed: true } : {}) }] : [];
          }, false, () => pressed.times > 0);
          if (!byWord) waiting.current = pressed;
          return true;
        }
        // AltGr types, so matches() never counts it.
        const ask = ASKS.find((a) => matches(e, keys[a]));
        if (ask && latest.current.onAsk) {
          latest.current.onAsk(ask);
          return true;
        }
        const way = moveOf(e);
        if (way) return moveBlocks(way === 'up'), true;
        if (matches(e, keys.bold)) return toggleMark('strong'), true;
        if (matches(e, keys.italic)) return toggleMark('emph'), true;
        if (matches(e, keys.underline)) return toggleMark('underline'), true;
        if (matches(e, keys.highlight)) return toggleMark('highlight'), true;
        if (matches(e, keys.strike)) return toggleMark('strike'), true;
        if (matches(e, keys.superscript)) return toggleMark('super'), true;
        if (matches(e, keys.subscript)) return toggleMark('sub'), true;
        if (matches(e, keys.capitals)) return changeCase('next'), true;
        if (matches(e, keys['copy-look'])) return copyLook(), true;
        if (matches(e, keys.larger)) return resize(true), true;
        if (matches(e, keys.smaller)) return resize(false), true;
        if (matches(e, keys['give-look'])) return giveLook(), true;
        // Word's keys for a space that keeps the words beside it together.
        if (e.ctrlKey && !e.metaKey && !e.altKey && e.shiftKey && key === ' ') return void run(replaceSelection('\u00a0')), true;
        // Word's keys for it, on a Mac too, where Cmd+Space is the system's.
        if (e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && key === ' ') return makePlain(), true;
        if (matches(e, keys.quotation)) return toggleQuotation(), true;
        const level = ([1, 2, 3] as const).find((n) => matches(e, keys[`heading-${n}`]));
        if (level) return setKind({ type: 'heading', level }), true;
        if (matches(e, keys.plain)) return setKind({ type: 'paragraph' }), true;
        if (isMod(e) && !e.altKey) {
          const k = key.toLowerCase();
          if (k === 'z' && !e.shiftKey) return run(() => [{ op: 'undo' }]), true;
          if ((k === 'z' && e.shiftKey) || k === 'y') return run(() => [{ op: 'redo' }]), true;
        }
        if (key === 'Tab' && !isMod(e) && !e.altKey) {
          const block = blockAt(built.current, v.state.selection.head);
          // Tab moves between cells. Past the last one it adds a row (issue
          // #236), and before the first it leaves the table.
          if (block?.role === 'cell') {
            const { table } = block.cell!;
            const inTable = () => built.current.blocks.filter((x) => x.role === 'cell' && x.cell!.table.start === table.start);
            const cells = inTable();
            const n = cells.indexOf(block) + (e.shiftKey ? -1 : 1);
            if (n < 0) {
              latest.current.onTabOut?.(e.shiftKey);
              return false;
            }
            const go = () => {
              const next = inTable()[n];
              if (next) v.dispatch(v.state.tr.setSelection(TextSelection.create(v.state.doc, next.pmFrom, next.pmTo)).scrollIntoView());
            };
            // After the letters typed before it, which go where the cursor is.
            void run((bb, state) => {
              const last = n === cells.length ? blockAt(bb, state.selection.head)?.cell : undefined;
              if (last) return [{ op: 'changeTable', from: last.table.start, to: last.table.end, row: last.row + last.deep - 1, column: 0, change: 'rowBelow' }];
              go();
              return [];
            }).then((refused) => n === cells.length && !refused && go());
            return true;
          }
          if (shiftItems(!e.shiftKey)) return true;
          const { from, to } = v.state.selection;
          const slot = besideSlot(view.state, e.shiftKey);
          if (typeof slot === 'string') {
            void run(() => [{ op: 'openSlot', name: slot }]);
            return true;
          }
          if (slot) {
            view.dispatch(view.state.tr.setSelection(slot).scrollIntoView());
            return true;
          }
          // After words it lines up what follows, as in Word (issue #437).
          // Escape before it has it move on, as in the box for the source.
          if (!e.shiftKey && !escaped.current && from === to && block && (block.role === 'block' || (block.role === 'part' && inText(block.frame))) && block.editable && block.kind.type === 'paragraph' && !block.title && from > block.pmFrom) {
            run((bb, state) => {
              const at = toSource(bb, state.selection.head);
              return at === undefined ? [] : [{ op: 'insertTab', at }];
            });
            return true;
          }
          latest.current.onTabOut?.(e.shiftKey);
        }
        return false;
      },
    });
    // A dialog that closes gives the keyboard back with a plain `focus()`, and
    // the page is taller than its window, so the browser goes to its top (#263).
    const focus = v.dom.focus;
    v.dom.focus = (options) => focus.call(v.dom, options ?? { preventScroll: true });
    pm.current = v;
    tellCaret(v.state);
    gone.current = false;
    // A picture has no height until it is read, after the cursor was put in sight.
    const risen = (e: Event) => {
      if (e.target instanceof HTMLImageElement && Date.now() < pushed.current && v.hasFocus()) v.dispatch(v.state.tr.scrollIntoView());
    };
    v.dom.addEventListener('load', risen, true);
    // Seen at once as well as whenever the page gets wider or narrower.
    const sized = new ResizeObserver(() => fitGaps(v.dom));
    sized.observe(v.dom);
    return () => {
      sized.disconnect();
      dropLine.hide();
      gone.current = true;
      const end = () => {
        v.destroy();
        if (pm.current === v) pm.current = null;
      };
      // What was typed just before the person went elsewhere still goes in.
      if (behind.current > 0) void settled().then(end);
      else end();
    };
    // The editor is made once per file; later views arrive through `show`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [file]);

  // A new list of misspelt words redraws the underlines only.
  useEffect(() => {
    const v = pm.current;
    if (!v) return;
    spelling.current.doc = null;
    v.updateState(v.state);
  }, [misspelt, grammar, commented]);

  // A picture that has been read is drawn where it stands.
  useEffect(() => [...shownPictures.current, ...papersViews.current].forEach((p) => p.draw()), [pictures]);

  // New bibliography entries change how citations read, and new drawings
  // what comes from data files and the equations, as new names do chapters
  // and new numbers the cross-references; the cursor stays.
  const drawn = useRef([citations, drawings, chapters, elsewhere, equations, printed]);
  useEffect(() => {
    const v = pm.current;
    const now = [citations, drawings, chapters, elsewhere, equations, printed];
    if (!v || drawn.current.every((d, i) => d === now[i])) return;
    drawn.current = now;
    // Drawing over what an input method composes would break it off. Its word is drawn with all this.
    if (v.composing || composing.current) return;
    // The cursor may have moved since the last edit, which says where it was then.
    const { caret: _caret, selection: _selection, ...still } = shownView.current;
    show(still, spotIn(built.current, v.state.selection));
  }, [citations, drawings, chapters, elsewhere, equations, printed, show]);

  // Undo and Redo from the Edit menu land here while this editor is on screen.
  useEffect(() => {
    setVisualEditCommands((command) => {
      if (command !== 'select-all') return void run(() => [{ op: command }]);
      const all = (v: PMView) => {
        v.dispatch(v.state.tr.setSelection(new AllSelection(v.state.doc)));
        v.focus();
      };
      if (behind.current > 0) inTurn(all);
      else if (pm.current) all(pm.current);
    });
    return () => setVisualEditCommands(null);
  }, [run, inTurn]);

  // A view from outside (a frame moved on the page, a change on disk)
  // replaces this one. The cursor stays with the words it was in, or the
  // next ones typed would go in at the top.
  useEffect(() => {
    const v = pm.current;
    const was = shownSource.current;
    if (!v || view.source === was) return;
    // One of this editor's own, from before the letters typed since. Drawing
    // it again would put the cursor back among them.
    if (handedOut.current.has(view)) return;
    handedOut.current = new WeakSet();
    const at = spotIn(built.current, v.state.selection);
    show(view, at ? { ...movedWith(was, view.source, at), whole: at.whole === true } : { from: 0, to: 0 });
  }, [view, show]);

  useImperativeHandle(
    ref,
    () => ({
      setKind,
      picture: (start) => {
        if (start !== undefined) return built.current.pictures.find((p) => p.call.start === start) ?? null;
        const { selection } = pm.current?.state ?? {};
        const node = selection instanceof NodeSelection ? selection.node : null;
        const block = selection && blockAt(built.current, selection.from);
        const at = node?.type.name === 'picture' || node?.type.name === 'shot' ? (node.attrs['from'] as number) : block?.picture?.call.start;
        return built.current.pictures.find((p) => p.call.start === at && p.look) ?? null;
      },
      reveal: (offset, how) => {
        const v = pm.current;
        if (!v) return;
        // A chapter or other fixed block is chosen itself, not what follows it.
        const at = wholeAt(built.current, offset) ?? toPm(built.current, offset);
        v.dispatch(v.state.tr.setSelection(pictureAt(v.state.doc, offset) ?? near(v.state.doc, at)));
        const { node } = v.domAtPos(v.state.selection.from);
        const line = node instanceof Element ? node : node.parentElement;
        if (how === 'quiet') return line?.scrollIntoView?.({ block: 'nearest' });
        // The page goes to the cursor only while it has the keyboard (#273).
        v.focus();
        if (how === 'top') line?.scrollIntoView?.({ block: 'start' });
        else v.dispatch(v.state.tr.scrollIntoView());
      },
      focus: () => pm.current?.focus(),
      settled,
      composing: () => composing.current !== null,
      source: () => shownSource.current,
      sections: () => shownView.current.sections ?? [],
      paragraphs: () => (pm.current ? paragraphsIn(pm.current.state.doc) : []),
      apply: (edit, quiet, over) => {
        if (over && 'at' in edit) return run(() => [{ op: 'deleteRange', ...over }, { ...edit, at: over.from }], quiet);
        // A dialog knows only the words of the cell that the block began in.
        const cells = (edit.op === 'colour' || edit.op === 'resize' || edit.op === 'sayLanguage') && pm.current ? blockIn(pm.current.state) : null;
        if (cells && edit.op === 'resize') return run(() => [{ op: 'markCells', ...cells, look: { type: 'size', size: edit.size } }], quiet);
        if (cells && edit.op === 'colour') return run(() => [{ op: 'markCells', ...cells, look: { type: 'colour', colour: edit.colour } }], quiet);
        if (cells && edit.op === 'sayLanguage') return run(() => [{ op: 'markCells', ...cells, look: { type: 'language', language: edit.language } }], quiet);
        if (edit.op !== 'assistant') return run(() => [edit], quiet);
        // An assistant's change never breaks into a word an input method is
        // composing, nor moves text a dialog is about. Asked in its turn: one
        // may have begun while the change waited.
        let held = false;
        return run(() => ((held = composing.current !== null || (latest.current.isHeld?.() ?? false)) ? [] : [edit]), quiet).then((why) => (held ? 'The person is busy there.' : why));
      },
      find: (query, matchCase, index) => {
        const v = pm.current;
        const found = v ? findIn(v.state.doc, query, matchCase) : [];
        // Redraw the decorations with the new matches.
        spelling.current.doc = null;
        finds.current = { all: found, current: -1 };
        if (!v) return { count: 0, index: 0 };
        if (found.length === 0) {
          v.dispatch(v.state.tr);
          return { count: 0, index: 0 };
        }
        let i = index === 'cursor' ? found.findIndex((f) => f.from >= v.state.selection.from) : index;
        if (i < 0) i = 0;
        i = ((i % found.length) + found.length) % found.length;
        const f = found[i]!;
        finds.current.current = i;
        v.dispatch(v.state.tr.setSelection(range(v.state.doc, f.from, f.to)));
        // ProseMirror scrolls only while it has the keyboard, and the find bar has it now.
        const box = host.current;
        const shown = box?.getBoundingClientRect();
        const word = v.dom.querySelector('.q-found-current')?.getBoundingClientRect();
        if (box && shown && word && (word.top < shown.top || word.bottom > shown.bottom)) box.scrollTop += word.top - shown.top - shown.height / 3;
        return { count: found.length, index: i };
      },
      endFind: () => {
        finds.current = { all: [], current: -1 };
        spelling.current.doc = null;
        const v = pm.current;
        if (v) v.dispatch(v.state.tr);
      },
      replaceMatch: async (query, text, matchCase) => {
        const v = pm.current;
        if (!v) return;
        const sel = v.state.selection;
        if (!findIn(v.state.doc, query, matchCase).some((f) => f.from === sel.from && f.to === sel.to)) return;
        await run((bb, state) => {
          const r = toSourceRange(bb, state.selection.from, state.selection.to);
          return r && r.to > r.from ? [{ op: 'replaceText', from: r.from, to: r.to, text }] : [];
        });
      },
      toggleMark: (mark) => {
        toggleMark(mark);
        pm.current?.focus();
      },
      changeCase: (how) => {
        changeCase(how);
        pm.current?.focus();
      },
      selectCells: (what) => {
        const view = pm.current;
        const cells = view && CellsSelection.whole(view.state.doc, view.state.selection, what);
        if (cells) view.dispatch(view.state.tr.setSelection(cells));
        view?.focus();
      },
      addUp: async (language, average = false) => {
        let made: Sum | null = null;
        const why = await run((bb, state) => {
          const { $from } = state.selection;
          const at = cellAround($from);
          if (at === null) return [];
          const { above, before } = saidBeside(state.doc, at);
          const up = sumOf(above, language, average);
          const sum = 'refused' in up && !up.unlike ? sumOf(before, language, average) : up;
          const cell = toSourceRange(bb, $from.start(), $from.end());
          if ('refused' in sum || !cell) {
            latest.current.onRefused('refused' in sum ? sum.refused : 'The sum cannot go in this cell.');
            return [];
          }
          made = sum;
          return [cell.to > cell.from ? { op: 'replaceText', ...cell, text: sum.text } : { op: 'insertText', at: cell.from, text: sum.text }];
        });
        pm.current?.focus();
        return why === null ? made : null;
      },
      multiply: async (language) => {
        let rows = 0;
        const why = await run((_, state) => {
          const at = cellAround(state.selection.$from);
          if (at === null) return [];
          const { table, column, rows: all } = columnOf(state.doc, at);
          const open = all.filter((r) => givesWay(r.said));
          const made = productsOf(
            open.map((r) => r.before),
            language,
          );
          const cells = open.flatMap(({ row }, n) => (made[n] == null ? [] : [{ row, column, text: made[n] }]));
          rows = cells.length;
          if (rows > 0) return [{ op: 'writeCells', from: table.attrs['from'] as number, to: table.attrs['to'] as number, cells }];
          latest.current.onRefused('Nothing to multiply: no row has a number in each of the two columns before this one, with room here for the answer.');
          return [];
        });
        pm.current?.focus();
        return why === null ? rows : 0;
      },
      tableData: () => {
        const state = pm.current?.state;
        const at = state ? cellAround(state.selection.$from) : null;
        if (!state || at === null) return null;
        const { rows, headed } = rowsOf(state.doc, at);
        return chartData(rows, headed);
      },
      carryOn: async (language, along) => {
        let filled = 0;
        const why = await run((_, state) => {
          const at = cellAround(state.selection.$from);
          if (at === null) return [];
          const { table, said, empty } = onwards(state.doc, at, along);
          const words = said.length > 0 ? carryOn(said, empty.length, language) : [];
          const cells = empty.slice(0, words?.length ?? 0).map((cell, n) => ({ ...cell, text: words![n]! }));
          filled = cells.length;
          if (filled > 0) return [{ op: 'writeCells', from: table.attrs['from'] as number, to: table.attrs['to'] as number, cells }];
          const [last] = said.slice(-1);
          if (last === undefined) latest.current.onRefused(`Type the first one ${along ? 'in this row' : 'in this column, under its heading'}, such as Monday, 4 January, 09:00 or 1.`);
          else if (empty.length === 0) latest.current.onRefused(`There are no empty cells ${along ? 'beside' : 'under'} “${last}” to fill. Add some ${along ? 'columns' : 'rows'} first.`);
          else latest.current.onRefused(`What comes after “${last}” is not clear. Type the next one as well, or for names that take turns, all of them and then the first again.`);
          return [];
        });
        pm.current?.focus();
        return why === null ? filled : 0;
      },
      breakLine: () => void run(newLine),
      makePlain: () => {
        makePlain();
        pm.current?.focus();
      },
      resize: (up) => {
        resize(up);
        pm.current?.focus();
      },
      copyLook: () => {
        copyLook();
        pm.current?.focus();
      },
      giveLook: () => {
        giveLook();
        pm.current?.focus();
      },
      shiftItems: (inwards) => {
        const done = shiftItems(inwards);
        pm.current?.focus();
        return done;
      },
      pointAt: (x, y) => {
        const v = pm.current;
        const at = v?.posAtCoords({ left: x, top: y });
        if (!v || !at) return;
        const { doc, selection } = v.state;
        const inside = at.inside >= 0 ? doc.nodeAt(at.inside) : null;
        const on = inside?.isAtom && NodeSelection.isSelectable(inside) ? at.inside : null;
        if (!selection.empty && selection.ranges.some((r) => r.$from.pos <= (on ?? at.pos) && at.pos <= r.$to.pos)) return;
        v.dispatch(v.state.tr.setSelection(on === null ? TextSelection.near(doc.resolve(at.pos)) : NodeSelection.create(doc, on)));
        v.focus();
      },
      caretPoint: () => {
        const v = pm.current;
        if (!v) return null;
        const { left, bottom } = v.coordsAtPos(v.state.selection.head);
        return [left, bottom];
      },
      type: (text) => {
        void run(replaceSelection(text));
        pm.current?.focus();
      },
      toggleQuotation: () => {
        toggleQuotation();
        pm.current?.focus();
      },
      setCounting: (form) => {
        setCounting(form);
        pm.current?.focus();
      },
      setStyle,
      keepTogether,
      putInColumns,
      makeCode,
      toggleSide: (side) => {
        const done = toggleSide(side);
        pm.current?.focus();
        return done;
      },
      move: (up) => {
        moveBlocks(up);
        pm.current?.focus();
      },
      arrange: (how) => {
        arrange(how);
        pm.current?.focus();
      },
      openSlot: (name) => {
        void run(() => [{ op: 'openSlot', name }]).then(() => {
          const v = pm.current;
          if (!v) return;
          v.dispatch(v.state.tr.scrollIntoView());
          v.focus();
        });
      },
      selected: () => (pm.current ? selectedIn(built.current, pm.current.state) : null),
      startWriting: () => {
        // A new document: the cursor goes to the first empty paragraph, or
        // the end of the writing, ready to type (#128).
        const v = pm.current;
        if (!v) return;
        const blocks = built.current.blocks.filter((b) => b.role === 'block' && b.editable);
        const empty = blocks.find((b) => b.blank || (b.kind.type === 'paragraph' && b.pmTo === b.pmFrom));
        const at = empty ? empty.pmFrom : (blocks.at(-1)?.pmTo ?? 0);
        v.dispatch(v.state.tr.setSelection(near(v.state.doc, at)).scrollIntoView());
        v.focus();
      },
      selection: () => {
        const v = pm.current;
        if (!v) return null;
        const b = built.current;
        const { from, to, head } = v.state.selection;
        const r = chosen(b, v.state.selection);
        if (!r) return null;
        const place = placeOf(blockOfHead(b, v.state.selection));
        if (place) [place.colour, place.size, place.language] = [colourAt(v.state), givenAt(v.state, 'size'), givenAt(v.state, 'lang')];
        if (place && v.state.selection instanceof CellsSelection) place.cells = v.state.selection.block;
        const { depth, parent } = v.state.selection.$head;
        const blank = depth === 1 && parent.type.name === 'paragraph' && parent.content.size === 0;
        const near = from === to ? (wordAt(v.state.doc, head) ?? wordAt(v.state.doc, head - 1)) : null;
        const word = near ? (toSourceRange(b, near.from, near.to) ?? null) : null;
        return { ...r, place, link: linkAt(v.state.doc, from, to), blank, word };
      },
    }),
    [run],
  );

  return <div ref={host} lang={language ?? undefined} dir={isFromRight(language) ? 'rtl' : undefined} style={sidesOf(headingSides)} className={`min-h-0 flex-1 overflow-y-auto px-10 py-8${indented ? ' q-indented' : ''}${indentedAll ? ' q-indented-all' : ''}${ruled ? ' q-ruled' : ''}${captionsAbove ? ' q-captions-above' : ''}${light ? ' q-light' : ''}${hideSettings ? ' q-plain' : ''}`} />;
});
