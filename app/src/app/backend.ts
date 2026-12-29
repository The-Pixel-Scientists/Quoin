// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What the interface asks of the shell: open, read, write and compile a
// document folder (src-tauri/src/document.rs). In a plain browser there is
// no shell and no compiler, so a sample document answers instead, with its
// page as recorded when the app was built.

import { NotSaved } from './notSaved.ts';
import type { WantedStyle } from '../editor/visual/StyleDialog.tsx';
import type { Trouble } from './notSaved.ts';
import sampleMain from '../sample/main.typ?raw';
import samplePages from '../sample/pages.json';
import type { ContentsLine, DataDrawing, DataItem, DocSettings, Edit, EditorView, EquationDrawing, Heading, RefTarget, Running, SourceRange, Unnamed } from '../editor/visual/model.ts';
import type { PresetFile } from '../shell/desktop.ts';
import { NotPublished } from '../versions/publishing.ts';
import type { Reviewed } from '../comments/reviewed.ts';
import type { PublishBackend, Why } from '../versions/publishing.ts';
import type { TallyBackend } from '../tally/tally.ts';
import type { UnsavedBackend } from './unsaved.ts';
import type { PagePicture } from './pagePictures.ts';
import type { CompareBackend } from '../versions/comparing.ts';
import type { VersionsBackend } from '../versions/versions.ts';
import type { Bibliography } from '../editor/visual/CitationDialog.tsx';

/** One coloured stretch of Typst; the class is Typst's own, such as `typ-func`. */
export interface Token {
  range: SourceRange;
  class: string;
}

export interface PageOut {
  /** Changes whenever anything on the page changes. */
  hash: string;
  /** Size in points. */
  width: number;
  height: number;
  /** Left out when the interface already holds this page. */
  svg?: string;
}

export interface Diagnostic {
  severity: 'error' | 'warning';
  message: string;
  /** Relative to the document folder. */
  file?: string;
  /** Byte range in that file. */
  range?: [number, number];
  hints?: string[];
  /** A package of Typst Universe that is not on this computer (issue #190). */
  package?: string;
  /**
   * What Quoin can do about it: let long tables go on over the pages (issue
   * #359), or put back the list of sources read from a file. A pointer at
   * nothing is for the person to point elsewhere (issue #400), and the font
   * Aptos for them to get from Microsoft (issue #558).
   */
  fix?: 'longTables' | 'pointer' | 'aptos' | { sources: string };
}

/** A frame on a page and its call in the source (issue #34). Lengths are points from the page's top left corner. */
export interface PlacedFrame {
  page: number;
  x: number;
  y: number;
  width: number;
  height: number;
  /** Degrees clockwise. */
  rotate: number;
  margins: { top: number; right: number; bottom: number; left: number };
  /** From one line of the text around it to the next. */
  line: number;
  file: string;
  /** A byte offset inside its words. */
  offset: number;
  /** The call's byte range. */
  from: number;
  to: number;
  /** False when code sets its place, so it cannot be dragged. */
  movable: boolean;
  /** The story it shares with other frames, whose text runs on from one to the next (issue #39). */
  link?: string;
  /** Its words are too many for it, or for the last frame of its story. */
  over: boolean;
  look?: FrameLook;
  /** It holds nothing, so a picture can go in. */
  empty?: boolean;
  picture?: FramePicture;
  /** False when changing its line, or its corners, would lose some of what the source says. */
  plainLine?: boolean;
  plainCorners?: boolean;
}

/** How a frame is drawn (issue #189). Colours are `#rrggbb`, or `other` for one only the source can say. */
export interface FrameLook {
  fill?: string;
  border?: string;
  /** Points, like the lengths of the frame. */
  borderWidth: number;
  radius: number;
  inset: number;
  ellipse: boolean;
}

/** A picture that fits its frame. */
export interface FramePicture {
  /** From the document's folder. */
  path: string;
  alt: string;
  /** It covers the whole frame, and loses what falls outside. */
  crop: boolean;
}

/** Something that would stop a person using the finished document (issue #188). */
export interface Finding {
  kind: 'noTitle' | 'noLanguage' | 'firstHeading' | 'skippedHeading' | 'emptyHeading' | 'pictureAlt' | 'chartAlt' | 'equationAlt' | 'tableHeader' | 'vagueLink';
  /** The heading's level, and the one before it. */
  level?: number;
  after?: number;
  /** What tells it apart: a heading's words, or a picture's file. */
  words: string;
  /** The page it is on, from 0. */
  page?: number;
  /** Where it is written, as a byte range. Missing when a package wrote it. */
  file?: string;
  range?: [number, number];
}

/** The numbers on the pages, for the writing to say the same. */
export interface PrintedNumbers {
  /** What each cross-reference prints, such as "Table 1", by how it is written: `days`, `days[Tab.]` with a word of its own, or `days(page)` for its page. */
  references: Record<string, string>;
  /** What stands beside the headings, captions and equations of each file, in the order of the view's `counted`. */
  beside: Record<string, { headings: string[]; figures: string[]; equations: string[] }>;
  /** What each table of contents of a file lists, by how many times `#outline(` is written before it. Missing where there are none. */
  contents?: Record<string, ContentsLine[][]>;
  /** The same for the sources a file lists, by its `#bibliography(`. */
  sources?: Record<string, ContentsLine[][]>;
}

export interface Compiled {
  /** Missing when the document has errors: keep showing the last good pages. */
  pages?: PageOut[];
  /** The pictures the drawings name, but for those said to be known. */
  pictures?: PagePicture[];
  /** The document changed while its pages were being set, so more are to come. */
  behind?: boolean;
  diagnostics: Diagnostic[];
  millis: number;
  /** Missing when the pages are, when they are behind, or when there is no compiler. */
  frames?: PlacedFrame[];
  /** What the accessibility check found on the pages. Missing in the same cases. */
  findings?: Finding[];
  /** The numbers they print. Missing in the same cases (issue #325). */
  printed?: PrintedNumbers;
}

/** A point on a page: the page from 0, and points from its top left. */
export interface PagePoint {
  page: number;
  x: number;
  y: number;
}

/** Where a click on a page leads. */
export type Target = { kind: 'source'; file: string; offset: number } | { kind: 'slot'; name: string } | { kind: 'url'; url: string } | ({ kind: 'page' } & PagePoint);

/** What to export as, as the shell's `ExportFormat` takes it. */
/** Something to look at again in one paragraph; `from` and `to` count its letters as JavaScript does. */
export interface GrammarFinding {
  from: number;
  to: number;
  why: string;
  instead: string[];
  rule: string;
}

export type ExportFormat = AnyFormat & { /** With no more dots in a picture than it needs at its size, to send by email (issue #411). */ smaller?: boolean };
type AnyFormat = { kind: 'pdf'; standard?: 'a-2b' | 'a-3b' | 'a-4' | 'ua-1'; /** One for each row of a data file, named by what the column `by` says, or all of them in one file. */ copies?: { by: string | null }; /** With the document's comments, which the store finds the words of. Not with a standard. */ comments?: boolean } | { kind: 'print' } | { kind: 'booklet' } | { kind: 'labels'; /** The label of the first sheet to start at, from 1. */ first: number; /** One for each row of a data file. */ copies?: { by: null } } | { kind: 'png'; ppi: number } | { kind: 'svg' } | { kind: 'html' } | { kind: 'docx'; comments?: boolean } | { kind: 'latex' } | { kind: 'epub' } | { kind: 'pptx' };

/** The table a document has a copy for each row of. */
export interface Copies {
  file: string;
  at: string[];
  columns: string[];
  count: number;
  /** The row whose copy the pages show, from 1. */
  shown: number;
  /** Why there can be no copies, when there cannot. */
  problem?: string;
}

/** A comment for a Word file, on the bytes `at` of `file`; null when its words have gone (issue #278). */
export interface Remark {
  file: string;
  at: [number, number] | null;
  quote: string;
  resolved: boolean;
  messages: { author: string; at: string; text: string }[];
}

/** An export the shell refused, with what Typst said. */
export class ExportFailed extends Error {
  constructor(
    message: string,
    readonly diagnostics: Diagnostic[],
  ) {
    super(message);
  }
}

/** A template made from a Word file, and sentences on what to check. */
export interface MadeTemplate {
  id: string;
  name: string;
  notes: string[];
}

/** Something a new document can start from (issue #42). */
export interface Starter {
  id: string;
  name: string;
  description: string;
  /** One of the person's own templates, so it can be removed. */
  own: boolean;
  /** Has slots, so a document that is written already can move to it (issue #368). */
  slots?: boolean;
}

/** A document that ships with Quoin to try things on (issue #38). */
export interface Sample {
  id: string;
  name: string;
  description: string;
}

export interface DocumentInfo {
  root: string;
  main: string;
  name: string;
  files: string[];
  /** Something to tell the person as it opens. */
  note?: string;
}

/** A version of Quoin newer than this one (issue #35). */
export interface NewVersion {
  version: string;
  notes: string | null;
  date: string | null;
}

export interface UpdateStatus {
  /** Quoin looks for a new version when it opens. */
  enabled: boolean;
  decided: 'on' | 'user' | 'policy' | 'unavailable';
  currentVersion: string;
  /** Quoin can put a new version in itself; a .deb or .rpm cannot. */
  installs: boolean;
}

/** Where new versions come from. */
export interface UpdateLink {
  status(): Promise<UpdateStatus>;
  setChecks(enabled: boolean): Promise<UpdateStatus>;
  /** The newest version, or null when this is it. */
  check(): Promise<NewVersion | null>;
  /** Puts it in and restarts Quoin. It answers only when it is in and Quoin stayed open, for writing that is not saved. */
  install(): Promise<void>;
  /** The look when Quoin opens found one. */
  onFound(then: (found: NewVersion) => void): Promise<() => void>;
}

/** The assistant connection as Preferences shows it (issue #50). */
export interface AssistantStatus {
  /** An assistant may connect. */
  enabled: boolean;
  /** It may change documents too; only while `enabled`. */
  changes: boolean;
  /** What to paste into an assistant app's settings. */
  config: unknown;
  /** What it has asked for since Quoin opened, newest first. `at` is in milliseconds since 1970. */
  calls: { at: number; tool: string; outcome: string }[];
}

export interface AssistantLink {
  status(): Promise<AssistantStatus>;
  set(change: { enabled?: boolean; changes?: boolean }): Promise<AssistantStatus>;
  /** Says whether the change asked for with `id` was kept in this window’s text, or could not be because the person is busy there. */
  kept(id: number, kept: boolean, busy?: boolean): Promise<void>;
  /** Follows changes asked of this window. Answers a function that stops. */
  onEdit(then: (asked: { id: number; file: string }) => void): Promise<() => void>;
  /** Follows calls as they are answered. Answers a function that stops. */
  onCalled(then: () => void): Promise<() => void>;
}

/** A table in a data file: its columns, and its first rows as text (issue #27). */
export interface DataTable {
  /** The way to it inside a JSON file; empty for the whole file. */
  at: string[];
  columns: { name: string; numeric: boolean }[];
  rows: string[][];
  /** How many rows there are in all. */
  count: number;
}

/** A CSV, TSV or JSON file in the document's folder. */
export interface DataFile {
  file: string;
  tables: DataTable[];
  /** Single numbers and words in a JSON file. */
  values: { at: string[]; text: string }[];
  problem?: string;
}

/** An item in Zotero to choose from. */
export interface ZoteroItem {
  /** Its library's address, such as `users/0`. */
  library: string;
  /** The group it is in, or empty for the person's own library. */
  group: string;
  item: string;
  title: string;
  authors: string;
  year: string;
}

export type ZoteroAnswer = { state: 'ready'; items: ZoteroItem[] } | { state: 'closed' } | { state: 'notAllowed' };

export type SourceKind = 'article' | 'book' | 'chapter' | 'report' | 'web' | 'other';

/** A person, or an organisation, which has no given names. */
export interface SourceName {
  family: string;
  given: string;
}

/** A source as its form shows it (issue #280). What it does not know is empty. */
export interface Source {
  kind: SourceKind;
  title: string;
  authors: SourceName[];
  editors: SourceName[];
  /** The journal, book or website it is in. */
  within: string;
  publisher: string;
  /** A year, or a date such as 3 May 2021. */
  date: string;
  volume: string;
  number: string;
  pages: string;
  edition: string;
  doi: string;
  url: string;
  /** When a web page was read. */
  read: string;
}

/** A Zotero item, or a source written here, now in the document's bibliography. */
export interface ZoteroAdded {
  key: string;
  file: string;
  /** Another file that holds the document's bibliography, and whether it reads `file` yet. */
  elsewhere: { file: string; reads: boolean } | null;
}

/** A font family and who else has it: everyone with Quoin, whoever has the document, or only this computer. */
export interface FontFamily {
  name: string;
  from: 'quoin' | 'document' | 'computer';
}

/** Something that only looks like what it is meant to be. */
export interface ByHand {
  /** Its place among all of them, by which it is chosen. */
  n: number;
  /** `numbers` are those typed before the headings. */
  what: 'title' | 'heading' | 'numbers' | 'bullets' | 'boxes' | 'list' | 'clauses' | 'mentions' | 'caption' | 'figures' | 'contents';
  /** Of a heading. */
  level: number | null;
  /** How it starts. */
  words: string;
  /** How many paragraphs a list has, or headings a number. */
  count: number;
}

/** One file's matches of the words looked for: how many, and those listed. */
export interface Chapter {
  file: string;
  title: string | null;
}

/** The document around one of its files (issue #212). */
export interface Rest {
  /** How many other files it is written in, and the words in them. */
  files: number;
  words: number;
  /** Which of those are no part of the text itself. */
  apart?: { headings: number; notes: number; tables: number };
  targets: RefTarget[];
  /** The headings in its other files, in the order of the document. */
  sections?: (Heading & { file: string })[];
  /** What a reference could point at, but for a name, in every file. */
  nameless?: Unnamed[];
  /** The other file that holds the list of references. */
  bibliography: string | null;
  /** The document's settings, when it is another file that holds them. */
  main: { settings: DocSettings; running: Running } | null;
  /** The file of its design that sets something for every page. */
  design?: Design | null;
}

export interface Design {
  file: string;
  header: boolean;
  footer: boolean;
  numbers: boolean;
}

export interface FoundIn {
  file: string;
  count: number;
  /** Source bytes, with the words around them. */
  matches: { from: number; to: number; before: string; words: string; after: string }[];
}

/** What there is to send of a document as one file (issue #279). */
export interface ParcelContents {
  /** How many files it is made of. */
  files: number;
  /** An error keeps Quoin from telling which it needs, so that is all of them. */
  unsure: boolean;
  /** The other files in its folder. */
  others: string[];
  versions: boolean;
  /** Fonts in it that are on this computer only. */
  fonts: string[];
  /** Packages it uses that are on this computer only. */
  packages: string[];
}

/** What the person chose to send with it. */
export interface ParcelWith {
  comments: boolean;
  others: boolean;
  versions: boolean;
}

export interface Backend {
  kind: 'desktop' | 'sample';
  open(path: string): Promise<DocumentInfo>;
  /** Makes a new document at `path` from a starter (issue #42); the plain one when left out. */
  create(path: string, starter?: string): Promise<DocumentInfo>;
  /** Makes a new document at `path` from one written elsewhere (issue #26), and says what did not come across. */
  importDocument?(path: string, source: string | File): Promise<{ document: DocumentInfo; notes: string[] }>;
  /** `held` is the text of the files the page has, which the copy is made of when the document's folder has gone. */
  saveAs(path: string, held: Record<string, string>): Promise<DocumentInfo>;
  /** Opens the document where it has been moved to. `seen` is the text its files had when they were last read, to know it by. */
  findAgain?(path: string, seen: Record<string, string>): Promise<DocumentInfo>;
  /** Gives the document's folder another name, and opens it there (issue #465). */
  rename?(name: string): Promise<DocumentInfo>;
  /** Shows the document's folder in the computer's own program for it. */
  showFolder?(): Promise<void>;
  files(): Promise<string[]>;
  read(file: string): Promise<string>;
  /** The same, or null when there is no such file. */
  readIfThere?(file: string): Promise<string | null>;
  /** Throws `NotSaved` rather than write over a file that is no longer `seen`, its text when it was last read or written. */
  write(file: string, text: string, seen?: string): Promise<void>;
  /** Text being edited, for the next compile, before it is saved. */
  setSource(file: string, text: string): Promise<void>;
  compile(known: string[]): Promise<Compiled>;
  /** Writes the document as `format` to `path`; answers the files written. A Word file and a PDF take `remarks` as their comments. */
  exportDocument(path: string, format: ExportFormat, remarks?: Remark[]): Promise<string[]>;
  /** How many bytes the pictures weigh that an export could have with fewer dots (issue #411). */
  heavyPictures?(): Promise<number>;
  /** Opens a file made since Quoin started, or the folder of one, in the computer's own program for it. */
  openMade?(path: string): Promise<void>;
  /** Opens Microsoft's page for the font Aptos in the browser. */
  openAptos?(): Promise<void>;
  /** A copy of the document for each row of a data file. */
  copies?: {
    /** What the document has copies for, or null when it is only itself. */
    find(): Promise<Copies | null>;
    /** Has the pages show the copy for a row, from 1, when they are next drawn. */
    show(row: number): Promise<void>;
    /** Writes a PDF for each row to a new folder with the name in `path`, each named by a column, or one PDF with them all, or several on a sheet from the label numbered `labels`. */
    export(path: string, by: string | null, labels?: number): Promise<string[]>;
  };
  /** Sending the document as one file (issue #279). */
  parcel?: { contents(): Promise<ParcelContents>; send(path: string, chosen: ParcelWith): Promise<void> };
  /** What a reviewed Word file changes in the open document, and its comments (issue #278). */
  readReviewed?(path: string): Promise<Reviewed>;
  /** Where a click at a point on a page (in points) leads. */
  jumpFromClick(page: number, x: number, y: number): Promise<Target | null>;
  /** Where the text at a byte offset of a file appears on the pages. */
  jumpFromCursor(file: string, offset: number): Promise<PagePoint[]>;
  /** Where the writing on a page (from 0) starts, or on the first after it that has any (issue #386). */
  pageStart?(page: number): Promise<{ file: string; offset: number } | null>;
  /** Whether the visual editor can run: it needs the shell's source mapper. */
  visual: boolean;
  /** The visual editor's view of a file, from its text as the interface holds it. */
  editorView(file: string, text: string): Promise<EditorView>;
  /** One visual edit; rejects with why when the mapper refuses it. */
  editorEdit(file: string, edit: Edit): Promise<EditorView>;
  /** Puts a frame on a page (issue #34): a new one, or the one whose call is `moved`. */
  putFrame?(file: string, spot: { page: number; x: number; y: number; width: number; height: number }, moved: [number, number] | null): Promise<EditorView>;
  /** Where some words are in every file a person writes in, the main one first (issue #204). */
  findInFiles?(query: string, matchCase: boolean): Promise<FoundIn[]>;
  /** The coloured stretches of a piece of Typst, as byte ranges. */
  highlight(text: string): Promise<Token[]>;
  /** Asks for a picture and copies it into the document; its path there, or null if cancelled. */
  addPicture?(): Promise<string | null>;
  /** The same for one or more, all of them or none (issue #514). */
  addPictures?(): Promise<string[]>;
  /** The picture `file` places from `path`, as it is written there (#169). */
  picture?(file: string, path: string): Promise<ArrayBuffer>;
  /** Asks for a PDF whose pages are to go in, and copies it into the document (issue #531). */
  addPapers?(): Promise<string | null>;
  /** How wide and high each page of a PDF is that `file` names as `path`, in points. */
  pdfPages?(file: string, path: string): Promise<[number, number][]>;
  /** A picture of one of those pages, counted from 1, as wide as the writing or `small`. */
  pdfPage?(file: string, path: string, page: number, small: boolean): Promise<ArrayBuffer>;
  /** Makes a file of part of that picture, its sides as shares from the top left; its path in the document's folder (issue #410). */
  cropPicture?(file: string, path: string, area: { left: number; top: number; right: number; bottom: number }, /** Only the circle in it (issue #508). */ round?: boolean): Promise<string>;
  /** Turns that picture to the right by `quarters` of a full turn, into a file of its own: its path, and how many times as wide it is (issue #496). */
  turnPicture?(file: string, path: string, quarters: 1 | 3): Promise<{ path: string; wider: number }>;
  /** The picture that one was cropped from and how many times as wide it is, or null when it is not there. */
  wholePicture?(file: string, path: string): Promise<{ path: string; wider: number } | null>;
  /** The files a person writes in, in the order they print, with the first heading of each (issue #207). */
  chapters?(): Promise<Chapter[]>;
  /** What a file has that was made by hand to look like a heading, a list and so on (issue #528). */
  madeByHand?(file: string): Promise<ByHand[]>;
  /** An equation, with its dollar signs, in English words, or null where Quoin has none for it (issue #570). */
  equationInWords?(math: string): Promise<string | null>;
  /** What the document's other files say, for the file at `path` (issue #212). */
  restOfDocument?(path: string): Promise<Rest>;
  /** Copies a file dropped on the window into the document; answers its path there. */
  addDropped?(kind: 'picture' | 'data' | 'bibliography', file: File): Promise<string>;
  /** Takes a file just added out of the folder again, unless something uses it (#219). */
  takeBack?(path: string): Promise<boolean>;
  /** The copied picture, where a paste does not bring it to the page; empty when there is none (#206). */
  pastedPicture?(): Promise<ArrayBuffer>;
  /** Entries of the document's bibliography files and Typst's citation styles (issue #21). */
  bibliography?(): Promise<Bibliography>;
  /** Asks for a bibliography file and copies it into the document; its path there, or null if cancelled. */
  addBibliography?(): Promise<string | null>;
  /** What a citation of an entry that is in each of `files` needs: a file for the bibliography to read, and the other part of the document that holds it. */
  citationNeeds?(writing: string, files: string[]): Promise<{ add: string | null; holder: string | null }>;
  /** Packages from Typst Universe (issue #190). `needed` lists those the document asks for that are not here, `first` among them; `fetch` answers all that came. */
  packages?: {
    needed(first: string): Promise<string[]>;
    fetch(names: string[]): Promise<string[]>;
  };
  /** Live data from files in the document's folder (issue #27). */
  data?: {
    files(): Promise<DataFile[]>;
    /** Draws each choice, or each call as the document has it, with tables and charts `width` points wide. */
    draw(items: (DataItem | string)[], width: number): Promise<DataDrawing[]>;
    /** Asks for a data file and copies it into the folder; its path there, or null if cancelled. */
    add(): Promise<string | null>;
  };
  /** Figures from projects saved in Tally (issue #286). */
  tally?: TallyBackend;
  /** Sources written in Quoin (issue #280). */
  sources?: {
    /** What a publisher says of the work with this DOI. Sends the DOI and nothing else. */
    lookUp(doi: string): Promise<Source>;
    /** Keeps a new one in the document, for citing in the file `writing`. */
    add(source: Source, writing: string): Promise<ZoteroAdded>;
    read(key: string): Promise<Source>;
    change(key: string, source: Source): Promise<void>;
  };
  /** Citing from Zotero on this computer. */
  zotero?: {
    /** Items matching the words, or the newest when there are none. */
    search(words: string): Promise<ZoteroAnswer>;
    /** Copies an item into the document's bibliography, for citing in the file `writing`. */
    add(item: ZoteroItem, writing: string): Promise<ZoteroAdded>;
    /** Reads the document's Zotero entries again; whether any changed. Asks Zotero nothing when there are none. */
    refresh(): Promise<boolean>;
  };
  /** The font families the document can use, for the template editor (issue #32). */
  fontFamilies?(): Promise<FontFamily[]>;
  /** Keeps a style the person makes, new or changed, and answers its name in the source (#305). */
  saveStyle?(style: WantedStyle): Promise<string>;
  /** Spelling with the bundled dictionaries (issue #22). */
  spelling?: {
    /** The words, of these, to underline. */
    check(language: 'en-GB' | 'en-US', words: string[]): Promise<string[]>;
    suggest(language: 'en-GB' | 'en-US', word: string): Promise<string[]>;
    /** Adds a word to the open document's own words. */
    addWord(word: string): Promise<void>;
  };
  /** How each equation of `file` looks, by its source with its dollars; null for one that will not draw on its own. */
  drawEquations?(file: string, equations: string[]): Promise<(EquationDrawing | null)[]>;
  /** Slips of grammar, found on this computer (issue #288). */
  grammar?: {
    /** What to look at again in each paragraph, by Quoin's own rules or by LanguageTool at `address`. */
    check(english: 'en-GB' | 'en-US', paragraphs: string[], address: string | null, /** The document's, when it is not English. */ language: string | null): Promise<GrammarFinding[][]>;
    /** Leaves one alone in this document from now on. */
    ignore(paragraph: string, finding: GrammarFinding): Promise<void>;
    /** Whether LanguageTool answers at `address`; throws why not. */
    find(address: string): Promise<void>;
  };
  /** Workspace presets the open document carries in `.quoin/presets/` (issue #42). */
  documentPresets?(): Promise<PresetFile[]>;
  /** What a new document can start from: shipped starters, then the person's own templates. */
  starters?(): Promise<Starter[]>;
  /** A starter's first page as SVG, for the gallery (issue #33). */
  starterPicture?(id: string): Promise<string>;
  /** Keeps the open document as one of the person's templates, without its writing when `blank`; answers its id. */
  saveAsTemplate?(name: string, description: string, replace: boolean, blank: boolean): Promise<string>;
  removeTemplate?(id: string): Promise<void>;
  /** Puts the open document in another template (issue #368), and the last such change back. */
  changeTemplate?(id: string, author: string): Promise<{ files: string[] }>;
  putTemplateBack?(): Promise<{ files: string[] }>;
  /** Makes one of the person's templates from the Word file at `source` (issue #312). */
  templateFromWord?(source: string): Promise<MadeTemplate>;
  samples?(): Promise<Sample[]>;
  /** Opens the person's own copy of a sample, made in Documents the first time. */
  openSample?(id: string): Promise<DocumentInfo>;
  /** New versions of Quoin (issue #35). */
  updates?: UpdateLink;
  /** The licences of Quoin and of everything in it. */
  licences?(): Promise<string>;
  /** The connection for an assistant the person brings, over MCP (issue #50). */
  assistant?: AssistantLink;
  /** Saved versions of the open document (issue #29). */
  versions?: VersionsBackend;
  /** Sending them to a git remote. */
  publishing?: PublishBackend;
  /** Copies of what is not saved yet, in case Quoin stops (#165). */
  unsaved?: UnsavedBackend;
  /** What changed between two of them (issue #40). */
  comparing?: CompareBackend;
  /** Deletes the other version of a file that "Keep both" left, and answers the files there are then (#266). */
  removeKept?(file: string): Promise<string[]>;
}

async function call<T>(command: string, args?: Record<string, unknown> | Uint8Array, headers?: Record<string, string>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  try {
    return await invoke<T>(command, args, headers && { headers });
  } catch (e) {
    // The shell answers errors as strings, or as { message, diagnostics } for exports,
    // { message, why } for publishing and { message, trouble } for a save.
    const message = typeof e === 'string' ? e : e && typeof e === 'object' && 'message' in e ? String(e.message) : String(e);
    if (e && typeof e === 'object' && 'diagnostics' in e && Array.isArray(e.diagnostics)) throw new ExportFailed(message, e.diagnostics as Diagnostic[]);
    if (e && typeof e === 'object' && 'why' in e) throw new NotPublished(message, e.why as Why);
    if (e && typeof e === 'object' && 'trouble' in e && e.trouble !== 'other') throw new NotSaved(message, e.trouble as Trouble);
    throw new Error(message);
  }
}

export const desktopBackend: Backend = {
  kind: 'desktop',
  open: (path) => call('open_document', { path }),
  create: (path, starter) => call('new_document', { path, starter: starter ?? null }),
  importDocument: async (path, source) =>
    typeof source === 'string'
      ? call('import_document', { path, source })
      : call('import_dropped', new Uint8Array(await source.arrayBuffer()), { 'x-quoin-path': encodeURIComponent(path), 'x-quoin-name': encodeURIComponent(source.name) }),
  saveAs: (path, held) => call('save_document_as', { path, held }),
  findAgain: (path, seen) => call('find_again', { path, seen }),
  rename: (name) => call('rename_document', { name }),
  showFolder: () => call('show_folder'),
  files: () => call('document_files'),
  removeKept: (file) => call('remove_kept', { file }),
  read: (file) => call('read_file', { path: file }),
  readIfThere: (file) => call('read_file_if_there', { path: file }),
  write: (file, text, seen) => call('write_file', { path: file, text, seen: seen ?? null }),
  setSource: (file, text) => call('set_source', { path: file, text }),
  compile: (known) => call('compile', { known }),
  copies: {
    find: () => call('copies'),
    show: (row) => call('show_copy', { row }),
    export: (path, by, labels) => call('export_copies', { path, by, labels: labels ?? null }),
  },
  exportDocument: (path, { smaller, ...format }, remarks) => call('export_document', { path, format, ...(remarks ? { remarks } : {}), ...(smaller ? { smaller } : {}) }),
  heavyPictures: () => call('heavy_pictures'),
  openMade: (path) => call('open_made', { path }),
  openAptos: () => call('open_aptos'),
  parcel: { contents: () => call('parcel_contents'), send: (path, chosen) => call('send_parcel', { path, with: chosen }) },
  readReviewed: (path) => call('read_reviewed', { path }),
  jumpFromClick: (page, x, y) => call('jump_from_click', { page, x, y }),
  jumpFromCursor: (file, offset) => call('jump_from_cursor', { path: file, offset }),
  pageStart: (page) => call('page_start', { page }),
  visual: true,
  editorView: (file, text) => call('editor_view', { path: file, text }),
  editorEdit: (file, edit) => call('editor_edit', { path: file, edit }),
  chapters: () => call('chapters'),
  madeByHand: (file) => call('made_by_hand', { path: file }),
  equationInWords: (math) => call('equation_in_words', { math }),
  restOfDocument: (path) => call('rest_of_document', { path }),
  findInFiles: (query, matchCase) => call('find_in_files', { query, matchCase }),
  putFrame: (file, spot, moved) => call('put_frame', { path: file, spot, moved }),
  highlight: (text) => call('highlight_typst', { text }),
  picture: (file, path) => call('picture', { file, path }),
  addPapers: () => call('add_file', { kind: 'papers' }),
  pdfPages: (file, path) => call('pdf_pages', { file, path }),
  pdfPage: (file, path, page, small) => call('pdf_page', { file, path, page, small }),
  cropPicture: (file, path, area, round = false) => call('crop_picture', { file, path, area, round }),
  turnPicture: (file, path, quarters) => call('turn_picture', { file, path, quarters }),
  wholePicture: (file, path) => call('whole_picture', { file, path }),
  addPicture: () => call('add_file', { kind: 'picture' }),
  addPictures: () => call('add_pictures'),
  takeBack: (path) => call('take_back_file', { path }),
  pastedPicture: () => call('pasted_picture'),
  addDropped: async (kind, file) => call('add_dropped_file', new Uint8Array(await file.arrayBuffer()), { 'x-quoin-kind': kind, 'x-quoin-name': encodeURIComponent(file.name) }),
  documentPresets: () => call('document_presets'),
  starters: () => call('starters'),
  starterPicture: (id) => call('starter_picture', { id }),
  saveAsTemplate: (name, description, replace, blank) => call('save_as_template', { name, description, replace, blank }),
  removeTemplate: (id) => call('remove_template_command', { id }),
  changeTemplate: (id, author) => call('change_template', { id, author }),
  putTemplateBack: () => call('put_template_back'),
  templateFromWord: (source) => call('template_from_word', { source }),
  samples: () => call('samples'),
  openSample: (id) => call('open_sample', { id }),
  updates: {
    status: () => call('update_status'),
    setChecks: (enabled) => call('set_update_checks', { enabled }),
    check: () => call('check_for_updates'),
    install: () => call('install_update'),
    onFound: async (then) => {
      const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
      return getCurrentWebviewWindow().listen<NewVersion>('update://available', (e) => then(e.payload));
    },
  },
  licences: () => call('licences'),
  assistant: {
    status: () => call('assistant_status'),
    set: (change) => call('set_assistant', { enabled: change.enabled ?? null, changes: change.changes ?? null }),
    kept: (id, kept, busy) => call('assistant_kept', { id, kept, busy }),
    onEdit: async (then) => {
      // Only this window's own: a plain `listen` hears every window's events.
      const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
      return getCurrentWebviewWindow().listen<{ id: number; file: string }>('assistant://edit', (e) => then(e.payload));
    },
    onCalled: async (then) => {
      const { listen } = await import('@tauri-apps/api/event');
      return listen('assistant://called', () => then());
    },
  },
  bibliography: () => call('bibliography'),
  addBibliography: () => call('add_file', { kind: 'bibliography' }),
  packages: {
    needed: (first) => call('packages_needed', { first }),
    fetch: (packages) => call('fetch_packages', { packages }),
  },
  citationNeeds: (writing, files) => call('citation_needs', { writing, files }),
  versions: {
    status: () => call('versions_status'),
    start: (note, author) => call('versions_start', { note, author }),
    save: (note, author) => call('versions_save', { note, author }),
    list: (after) => call('versions_list', { after }),
    restore: (id, author) => call('versions_restore', { id, author }),
    setOnSave: (on) => call('versions_on_save', { on }),
  },
  comparing: {
    compare: (from, to, marked) => call('compare_versions', { from, to, marked }),
    compareKept: (kept, file, marked) => call('compare_kept', { kept, file, marked }),
    exportPdf: (path) => call('export_comparison', { path }),
    close: () => call('close_comparison'),
  },
  publishing: {
    destination: () => call('publish_destination'),
    setDestination: (address, token) => call('publish_set_destination', { address, token }),
    forgetToken: () => call('publish_forget_token'),
    publish: () => call('publish_versions'),
    fetch: () => call('publish_fetch'),
    join: (root, author) => call('publish_join', { root, author }),
    clashes: () => call('publish_clashes'),
    settle: (yours, theirs, settled, author) => call('publish_settle', { yours, theirs, settled, author }),
    copy: (address, token, folder) => call('publish_copy', { address, token, folder }),
  },
  unsaved: {
    keep: (root, files, disk) => call('unsaved_keep', { root, files, disk }),
    left: () => call('unsaved_left'),
    done: (id) => call('unsaved_done', { id }),
  },
  data: {
    files: () => call('data_files'),
    draw: (items, width) => call('draw_data', { items, width }),
    add: () => call('add_file', { kind: 'data' }),
  },
  tally: {
    projects: () => call('tally_projects'),
    choose: (file) => call('tally_choose', { file: file ?? null }),
    result: (file, id) => call('tally_result', { file, id }),
    take: (file, id) => call('tally_take', { file, id }),
    news: () => call('tally_news'),
    accept: (chosen) => call('tally_accept', { chosen }),
    where: (figure) => call('tally_where', { figure }),
    putBack: () => call('tally_put_back'),
  },
  sources: {
    lookUp: (doi) => call('look_up_doi', { doi }),
    add: (source, writing) => call('add_source', { source, writing }),
    read: (key) => call('read_source', { key }),
    change: (key, source) => call('change_source', { key, source }),
  },
  zotero: {
    search: (words) => call('zotero_search', { words }),
    add: ({ library, item }, writing) => call('zotero_add', { library, item, writing }),
    refresh: () => call('zotero_refresh'),
  },
  fontFamilies: () => call('font_families'),
  saveStyle: (style) => call('save_style', { style }),
  spelling: {
    check: (language, words) => call('check_spelling', { language, words }),
    suggest: (language, word) => call('spelling_suggestions', { language, word }),
    addWord: (word) => call('add_document_word', { word }),
  },
  drawEquations: (file, equations) => call('draw_equations', { file, equations }),
  grammar: {
    check: (english, paragraphs, address, language) => call('check_grammar', { english, paragraphs, address, language }),
    ignore: (paragraph, finding) => call('ignore_grammar', { paragraph, finding }),
    find: (address) => call('find_languagetool', { address }),
  },
};

/** The sample document, kept in memory. Saving keeps text for this visit only. */
export function sampleBackend(): Backend {
  const texts = new Map<string, string>([['main.typ', sampleMain]]);
  const info = (): DocumentInfo => ({ root: 'sample', main: 'main.typ', name: 'Sample document', files: [...texts.keys()].sort() });
  const recorded = samplePages as Compiled;
  return {
    kind: 'sample',
    open: async () => info(),
    create: async () => info(),
    saveAs: async () => info(),
    files: async () => info().files,
    read: async (file) => {
      const text = texts.get(file);
      if (text === undefined) throw new Error(`${file} is not in the sample.`);
      return text;
    },
    write: async (file, text) => {
      texts.set(file, text);
    },
    setSource: async () => {},
    compile: async (known) => ({
      diagnostics: [],
      millis: 0,
      pages: recorded.pages?.map((p) => (known.includes(p.hash) ? { hash: p.hash, width: p.width, height: p.height } : p)),
    }),
    exportDocument: async () => {
      throw new Error('Exporting needs the desktop app.');
    },
    // The recorded page has no compiler behind it to ask.
    jumpFromClick: async () => null,
    jumpFromCursor: async () => [],
    // The source mapper runs in the shell, so the sample has the Typst view only.
    visual: false,
    editorView: async () => {
      throw new Error('The visual editor needs the desktop app.');
    },
    editorEdit: async () => {
      throw new Error('The visual editor needs the desktop app.');
    },
    highlight: async () => [],
  };
}
