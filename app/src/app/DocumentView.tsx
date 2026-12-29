// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The sheet for an open document: a header with the file and its actions,
// the editor and the page preview side by side, and a status line with the
// problems Typst found. Panels keep their places (principle 2): each has one
// registered spot on its side (src/layout/presets.ts), so hiding or showing
// one never moves another.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { CSSProperties, MouseEvent as ReactMouseEvent, RefObject } from 'react';
import { createPortal } from 'react-dom';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Notice } from '../fairfold/layout/Notice.tsx';
import { KeptNotice } from '../shell/KeptVersion.tsx';
import { byteOffset, charRange, SourceEditor } from '../editor/SourceEditor.tsx';
import { toBox } from '../editor/lineEndings.ts';
import { VisualEditor } from '../editor/visual/VisualEditor.tsx';
import { FindBar, type LastFind } from '../editor/visual/FindBar.tsx';
import { wordsIn } from '../layout/wordsIn.ts';
import { dropKind } from './drops.ts';
import { PackagesDialog } from './PackagesDialog.tsx';
import { SettingsDialog } from '../editor/visual/SettingsDialog.tsx';
import { CodeDialog } from '../editor/visual/CodeDialog.tsx';
import type { CodeTarget } from '../editor/visual/CodeDialog.tsx';
import { SizeDialog } from '../editor/visual/SizeDialog.tsx';
import { WordsLanguageDialog } from '../editor/visual/WordsLanguageDialog.tsx';
import type { ChipToChange, GrammarAsked, Place, VisualEditorHandle } from '../editor/visual/VisualEditor.tsx';
import { hold } from '../editor/visual/copied.ts';
import { CaptionDialog, ChangePictureDialog, FrameTools, QuoteTools, CellsTools, cellsChanges, TableTools, tableChanges, turnChanges, alone, ADD_UP, MULTIPLY, TO_LINES, TURN } from '../editor/visual/FigureTools.tsx';
import { LockedDrawer } from '../editor/visual/LockedDrawer.tsx';
import { InsertDialogs } from '../editor/visual/InsertTools.tsx';
import { MOST_PICTURES, PicturesDialog } from '../editor/visual/PicturesDialog.tsx';
import { BlanksDialog, MonthDialog, PictureDialog, SigningDialog, TableDialog } from '../editor/visual/AddFigure.tsx';
import { EntryDialog } from '../editor/visual/EntryDialog.tsx';
import { ChapterDialog, PieceDialog } from '../editor/visual/PageTools.tsx';
import { ListTools, NumberDialog } from '../editor/visual/ListTools.tsx';
import { StyleTools } from '../editor/visual/StyleTools.tsx';
import type { Asking, At } from '../editor/visual/InsertTools.tsx';
import { dayIn, isEnglish, isFromRight, languageOf } from '../editor/visual/language.ts';
import { hasNumbers, bibliographyCall, chapterFile, chaptersIn, CLAUSES, countingOf, fileFrom, allIndented, hasAppendices, isIndented, isItem, letteredAt, mathsIn, NO_TARGETS, picturesIn, pieceIn, quotationSource, WordReader, wordsInView, wordsOf } from '../editor/visual/model.ts';
import { GrammarDialog } from '../editor/visual/GrammarDialog.tsx';
import { SpellingDialog } from '../editor/visual/SpellingDialog.tsx';
import { GoToPage } from './GoToPage.tsx';
import { readingEase } from './readingEase.ts';
import { TidyDialog } from './TidyDialog.tsx';
import { WordsDialog } from './WordsDialog.tsx';
import { keepLimit, limitOf, sayReading, sayWords, together } from './words.ts';
import type { Limit } from './words.ts';
import { SymbolDialog } from '../editor/visual/SymbolDialog.tsx';
import { SaidProblems } from './SaidProblems.tsx';
import { ToolRow } from '../ui/ToolRow.tsx';
import type { Tool } from '../ui/ToolRow.tsx';
import { MathDialog } from '../editor/visual/MathDialog.tsx';
import type { MathTarget } from '../editor/visual/MathDialog.tsx';
import { DataDialog } from '../editor/visual/DataDialog.tsx';
import { useZotero } from '../editor/visual/useZotero.ts';
import { NewerDialog } from '../tally/NewerDialog.tsx';
import { TallyDialog } from '../tally/TallyDialog.tsx';
import { hasNewer, tallyUse } from '../tally/tally.ts';
import type { TallyChange } from '../tally/tally.ts';
import { useTally } from '../tally/useTally.ts';
import { CropDialog } from '../editor/visual/CropDialog.tsx';
import { canCrop, isPdf, usePictures, type PictureChange } from '../editor/visual/pictures.ts';
import { PapersDialog } from '../editor/visual/PapersDialog.tsx';
import { useDrawings } from '../editor/visual/useDrawings.ts';
import { useEquations } from '../editor/visual/useEquations.ts';
import { ColourDialog } from '../editor/visual/ColourDialog.tsx';
import { ColumnWidthsDialog } from '../editor/visual/ColumnWidthsDialog.tsx';
import { TableLookDialog } from '../editor/visual/TableLookDialog.tsx';
import { StyleDialog } from '../editor/visual/StyleDialog.tsx';
import type { WantedStyle } from '../editor/visual/StyleDialog.tsx';
import { bulletRule, HANGING, PLAIN_LOOK, styleSheet } from '../editor/visual/styleLook.ts';
import { CitationDialog } from '../editor/visual/CitationDialog.tsx';
import type { Bibliography } from '../editor/visual/CitationDialog.tsx';
import type { BlockKind, CellBlock, CellPlace, ChosenKind, Citation, DataUse, Edit, EditorView, EntryUse, Picture, Piece, SectionPlace, Side, SourceRange, Unnamed } from '../editor/visual/model.ts';
import { hereMenu } from './hereMenu.ts';
import { hintAfterClick } from './hints.ts';
import { usePictureFile } from './pictureFile.ts';
import { movedWith, setVisualTarget } from '../assistant/edits.ts';
import { AddComment } from '../comments/AddComment.tsx';
import type { Command } from '../shell/CommandPalette.tsx';
import { CommentsPanel } from '../comments/CommentsPanel.tsx';
import { ReviewedDialog } from '../comments/ReviewedDialog.tsx';
import { anchor } from '../comments/comments.ts';
import type { CommentThread } from '../comments/comments.ts';
import { useComments } from '../comments/useComments.ts';
import { VersionsPanel } from '../versions/VersionsView.tsx';
import type { VersionsState } from '../versions/useVersions.ts';
import { Headings, Outline, headingAt, useHeadingsPlace } from '../layout/Outline.tsx';
import type { Listed } from '../layout/Outline.tsx';
import { startOf, useOutline } from '../layout/useOutline.ts';
import { SnippetPicker } from '../layout/SnippetPicker.tsx';
import { panelsAt } from '../layout/presets.ts';
import { CheckPanel } from '../layout/CheckPanel.tsx';
import { SlotsPanel } from '../layout/SlotsPanel.tsx';
import type { SlotActions } from '../layout/SlotsPanel.tsx';
import type { Layout, PanelId } from '../layout/presets.ts';
import { ArrangeLayer } from '../frames/ArrangeLayer.tsx';
import { FrameBar } from '../frames/FrameBar.tsx';
import { FramePictureDialog } from '../frames/FramePictureDialog.tsx';
import { useArrange } from '../frames/useArrange.ts';
import { LOOK_FILE, readLook } from '../template/look.ts';
import type { LookValue } from '../template/look.ts';
import { TemplateEditor } from '../template/TemplateEditor.tsx';
import { CopyBar } from '../preview/CopyBar.tsx';
import { PagePreview } from '../preview/PagePreview.tsx';
import type { Zoom } from '../preview/PagePreview.tsx';
import { runEditCommand } from '../shell/editCommands.ts';
import { menuHere } from '../shell/desktop.ts';
import { FIRM_SPACE_KEYS, PLAIN_KEYS, chordKeys, keysOf, matches, moveKeys, pageBreakKeys } from '../shell/shortcuts.ts';
import type { ShortcutCommand } from '../shell/shortcuts.ts';
import type { Snippet } from '../shell/toolbar.ts';
import { Icon, isMac } from '../ui/icons.tsx';
import { useGrammar } from './grammar.ts';
import { fileNames, useStore } from './store.tsx';
import type { ByHand, Diagnostic, Finding, PagePoint, Target, FramePicture } from './backend.ts';
import { countFindings } from './findings.ts';
import { useCopies } from './useCopies.ts';
import { useRest } from './useRest.ts';

/** Said once each time Tally has newer figures than the document (issue #286). */
const NEWER_FIGURES = 'Tally has newer figures for this document.';

const NO_SNIPPETS: readonly Snippet[] = [];

/** A time for the status line: tenths below 10 ms, whole numbers above. */
const ms = (n: number) => `${n < 10 ? n.toFixed(1) : Math.round(n)} ms`;

/** Which editor the person last chose; the visual one unless they picked Typst. */
const EDITOR_KEY = 'quoin.editor';
type EditorMode = 'visual' | 'typst';
const storedMode = (): EditorMode => (localStorage.getItem(EDITOR_KEY) === 'typst' ? 'typst' : 'visual');

/** The kinds the block menu offers, in its order. */
const KINDS: { id: string; label: string; kind: ChosenKind }[] = [
  { id: 'title', label: 'Title', kind: { type: 'title' } },
  { id: 'paragraph', label: 'Paragraph', kind: { type: 'paragraph' } },
  { id: 'h1', label: 'Heading 1', kind: { type: 'heading', level: 1 } },
  { id: 'h2', label: 'Heading 2', kind: { type: 'heading', level: 2 } },
  { id: 'h3', label: 'Heading 3', kind: { type: 'heading', level: 3 } },
  { id: 'bullet', label: 'Bulleted item', kind: { type: 'listItem' } },
  { id: 'numbered', label: 'Numbered item', kind: { type: 'enumItem' } },
  { id: 'tick', label: 'Item to tick off', kind: { type: 'tickItem' } },
];

/** Those that a line in a cell of a table can be (issue #441). */
const IN_CELLS: readonly string[] = ['paragraph', 'h1', 'h2', 'h3', 'bullet', 'numbered'];

/** The style of a paragraph in a box. */
const BOXED = { name: 'boxed', label: 'Boxed', look: { fill: '#eef2f7' } };
/** The style of a paragraph with its lines after the first set in, as in a list of references (issue #435). */
const HUNG = { name: 'hanging-indent', label: 'Hanging indent', look: { hang: HANGING } };

/** What else people call them, for Find anything. */
const KIND_WORDS: Readonly<Record<string, string>> = {
  title: 'name of the document style',
  paragraph: 'plain normal text body style',
  h1: 'section chapter main style abstract introduction preface foreword acknowledgements dedication conclusion',
  h2: 'section subsection subheading style',
  h3: 'section subsection subheading style',
  bullet: 'bullets bullet points unordered list dots',
  numbered: 'numbering ordered list 1 2 3 steps outline continue restart',
  tick: 'tick list checklist check list to do todo task tasks checkbox check box tickbox action multiple choice options answers quiz test',
};

/** What naming the block at `place` would name, or null when it cannot take a name or has one. */
function namingFor(view: EditorView, place: Place | null): At['naming'] {
  if (!place) return null;
  const b = view.blocks[place.index];
  if (!b) return null;
  if (place.picture && place.picture.of > 1) return place.picture.label ? null : { kind: 'figure', text: place.picture.words, at: place.picture.figure };
  if ((view.targets ?? []).some((t) => t.range.start >= b.range.start && t.range.end <= b.range.end)) return null;
  if (place.role === 'block' && b.kind.type === 'heading') return { kind: 'heading', text: wordsOf(b.inlines.filter((i) => i.type !== 'label')) };
  if (place.role === 'cell') return { kind: 'table', text: '' };
  if (place.role === 'caption') {
    const call = b.inlines.find((i) => i.type === 'call');
    const args = call?.type === 'call' ? (call.args ?? []) : [];
    const table = args.some((a) => a.type === 'call' && (a.callee === 'table' || a.callee === 'data-table'));
    const caption = args.find((a) => a.type === 'content' && a.name === 'caption');
    return { kind: table ? 'table' : 'figure', text: caption?.type === 'content' ? wordsOf(caption.inlines) : '' };
  }
  return null;
}

/** Takes files dropped on the window, at a source byte offset when they fell in the writing. */
export type TakeFiles = (files: File[], at: number | null) => void;

const NO_CARETS: PagePoint[] = [];
const NO_FILES: string[] = [];
/** How long the next caret question waits for the letters still being typed, in milliseconds. */
const CARET_WAIT = 150;
/** In a narrow window the buttons with a picture are only that, so that the bar stays on one row (#218). */
const WORD = '@max-4xl:sr-only';
/** In one a little wider they are only words, so that there is room for the document's name. */
const PICTURE = '@min-4xl:@max-6xl:hidden';
const NO_CITATIONS: Citation[] = [];
const NO_WORDS: ReadonlySet<string> = new Set();
const NOT_COMMENTED: readonly { from: number; to: number }[] = [];

/** The menu entry for a block, or null when the block is not one the menu can change. */
function kindId(kind: BlockKind | null): string | null {
  if (!kind) return null;
  if (kind.type === 'paragraph') return 'paragraph';
  if (kind.type === 'heading') return kind.level <= 3 ? `h${kind.level}` : null;
  if (kind.type === 'list_item') return 'bullet';
  if (kind.type === 'tick_item') return 'tick';
  if (kind.type === 'enum_item') return 'numbered';
  return null;
}

/** Whether a person writes in this file: not a template's, nor one Quoin puts in the folder. */
const isWriting = (f: string) => f.endsWith('.typ') && !f.startsWith('template/') && !['quoin-data.typ', 'quoin-frames.typ', 'quoin-index.typ', 'quoin-styles.typ'].includes(f);

/** A header button that is on. */
const PRESSED = 'bg-accent-soft! font-semibold';

/** Below this width, in rem, the writing and the pages take turns (#132). */
const NARROW_REM = 56;

/** Whether the browser's own selection is in the writing, whatever has the keyboard. */
function selectionInWriting(): boolean {
  const at = document.getSelection()?.anchorNode;
  return !!(at instanceof Element ? at : at?.parentElement)?.closest('.ProseMirror');
}

/** How many levels of headings the side column shows. The panel shows all. */
const DEEP = 3;

/** Settings under the names people look for: what each is called, other words for it, and its label in the form. */
const SETTINGS = [
  ['Turn the pages on their side, or upright…', 'landscape portrait sideways orientation rotate wide horizontal which way up', 'Which way up'],
  ['Change the paper size or the margins…', 'a4 a5 a3 a6 b5 us letter legal margin book 6 x 9 paperback custom trim size page size width height 2.5 2.54 cm inch narrow narrower wide wider bigger larger smaller', 'Paper'],
  ['Make address labels, name badges or cards…', 'label sticker badge business card place card paper size small', 'Paper'],
  ['Make an envelope…', 'envelopes dl c5 c6 paper size letter post mail', 'Paper'],
  ['Number the pages…', 'page numbers numbering foot of the page 1 of 10 word page before surname last name roman numerals i ii iii no number on the first page without', 'Page numbers'],
  ['Put a header or a footer on the pages…', 'running head top bottom of every page x of y your name student number candidate skip leave off the first page', 'Header'],
  ['Put the chapter’s heading in the header…', 'chapter title running head section name top of every page odd and even pages', 'Put the main heading that each page is under in the header'],
  ['Start chapters on a new page…', 'chapter right hand odd page recto main heading book page break before each heading', 'Main headings'],
  ['Make the inside margin wider, for binding…', 'gutter inside outside margin facing odd and even pages mirror margins two sided bound book thesis', 'Margins'],
  ['Change the font or the size of the text…', 'default fonts typeface text size letters bigger larger smaller 11 12 pt points times new roman arial calibri large print', 'Text font'],
  ['Change the font of the headings…', 'heading titles typeface', 'Heading font'],
  ['Draw a line under each main heading…', 'underline headings rule lines border under below title section cv resume minutes', 'Line under each main heading'],
  ['Put the captions of tables above them…', 'caption above below over under table position top', 'Captions of tables above them'],
  ['Change the sign of bulleted lists…', 'bullet style sign symbol dash square tick arrow points marker list', 'Bulleted lists'],
  ['Change the colour of the headings…', 'color of headings heading colour titles brand', 'Colour of the headings'],
  ['Break long words at the ends of lines, or not…', 'hyphenation hyphens hyphenate split words', 'Break long words at the ends of lines'],
  ['Change the space between lines…', 'line spacing double spaced single one and a half 1.5 manuscript submission essay', 'Space between lines'],
  ['Put the writing in columns…', 'one two three newsletter', 'Columns'],
  ['Indent the first line of each paragraph…', 'first line indent manuscript novel story space gap between paragraphs before after paragraph', 'Between paragraphs'],
  ['Line up both edges of the text…', 'justify justified align left right margins straight', 'Line up both edges of the text'],
  ['Number the headings…', 'heading numbers numbering sections clauses legal', 'Heading numbers'],
] as const;

export function DocumentView({ tools: toolsFor, onPages, layout, shortcuts, toolbar, snippets = NO_SNIPPETS, showPanel, onTogglePreview, onToggleSlots, onToggleTemplate, onSaveTemplate, onChangeTemplate, onPutTemplateBack, onToggleCheck, onCloseComments, zoom, onFit, onExport, canExport, versions, onDropFiles, drops, reviewed = null, onReviewed, tidy = false, onTidy }: { /** The window for what was made by hand is to open (issue #528), and that it has. */ tidy?: boolean; onTidy?: () => void; /** Kept filled with what can be done to the writing on screen. */ tools?: RefObject<Command[]>; /** Told how to go back to the writing while the pages are in front of it, and null when they are not. */ onPages?: (leave: () => (() => void) | null) => void; /** A reviewed Word file to bring back (#278). */ reviewed?: string | null; onReviewed?: () => void; onToggleCheck?: () => void; onCloseComments?: () => void; layout: Layout; shortcuts?: Record<ShortcutCommand, string>; toolbar?: readonly string[]; snippets?: readonly Snippet[]; showPanel?: (panel: PanelId) => void; onTogglePreview?: () => void; onToggleSlots?: () => void; onToggleTemplate?: () => void; onSaveTemplate?: () => void; onChangeTemplate?: () => void; onPutTemplateBack?: (() => void) | undefined; zoom: Zoom; onFit: (zoom: number) => void; onExport: () => void; canExport: boolean; versions?: { state: VersionsState; asked: number; shown: boolean; onToggle: () => void } | undefined; onDropFiles?: (data: DataTransfer, at: number | null) => void; drops?: RefObject<TakeFiles | null> }) {
  const { doc, file, text, edit, editIn, save, followTyping, followWrites, redraw, drawnPages, unsaved, pages, frames, findings, printed, diagnostics, millis, slow, latency, stale, prefs, openFile, followVisits, backend, textOf, search, say, diskChanges, changedOnDisk, chapters: titles, readReviewed } = useStore();
  const editor = useRef<HTMLTextAreaElement>(null);
  const [carets, setCarets] = useState<PagePoint[]>([]);
  const [chosenWords, setChosenWords] = useState(0);
  const [askingPage, setAskingPage] = useState(false);
  const [askingWords, setAskingWords] = useState(false);
  const [byHand, setByHand] = useState<readonly ByHand[] | null>(null);
  const [tidyRefused, setTidyRefused] = useState<string | null>(null);
  const limitKey = doc ? `${doc.root}/${doc.main}` : '';
  const [limit, setLimit] = useState<Limit | null>(null);
  useEffect(() => setLimit(limitOf(limitKey)), [limitKey]);
  /** Where the caret last was, as source bytes. */
  const caretWas = useRef<{ file: string; offset: number } | null>(null);
  /** Where the cursor was last in each file, and the text it is a place in. */
  const places = useRef(new Map<string, { offset: number; text: string }>());
  /** Only the newest caret question counts; older answers are dropped. */
  const asked = useRef(0);
  /** When it was last sent to the shell. */
  const caretSent = useRef(-Infinity);
  const expert = prefs.mode === 'expert';

  // Comments on this file, kept beside the document (issue #28).
  // Signed as the versions are, so that nobody is "Someone" in one and not the other (#274).
  const [gitAuthor, setGitAuthor] = useState<string | null>(null);
  useEffect(() => {
    if (!doc?.root || prefs.author.trim()) return;
    let live = true;
    backend.versions?.status().then((s) => live && setGitAuthor(s.gitAuthor), () => {});
    return () => {
      live = false;
    };
  }, [backend, doc?.root, prefs.author]);
  const warnComments = useCallback((m: string) => say(m, 'neutral'), [say]);
  const comments = useComments({ backend, root: doc?.root ?? null, file, text, diskChanges, author: prefs.author.trim() || (gitAuthor ?? ''), warn: warnComments });
  const { keepPlaces } = comments;
  const copyFailed = useCallback((e: unknown) => say(e instanceof Error ? e.message : String(e), 'danger'), [say]);
  const copy = useCopies({ backend, doc, text, diskChanges, drawn: drawnPages, redraw, failed: copyFailed });
  useEffect(() => {
    followWrites(keepPlaces);
    return () => followWrites(null);
  }, [followWrites, keepPlaces]);
  const commented = useMemo(() => {
    const open = comments.placed.filter((p) => p.at && !p.thread.resolved);
    return open.length === 0 ? NOT_COMMENTED : open.map((p) => ({ from: byteOffset(text, p.at!.from), to: byteOffset(text, p.at!.to) }));
  }, [comments.placed, text]);
  /** Whether the preset shows this Insert bar button; all show when it names none. */
  const onBar = (id: string) => !toolbar || toolbar.includes(id);
  const [choosingSnippet, setChoosingSnippet] = useState(false);
  /** The words being commented on, in UTF-16, while the dialog is open. */
  const [commentOn, setCommentOn] = useState<{ from: number; to: number } | null>(null);

  const [mode, setMode] = useState<EditorMode>(storedMode);
  const visual = backend.visual && mode === 'visual';
  /** The visual editor's view and the file it belongs to. */
  const [shown, setShown] = useState<{ file: string; view: EditorView } | null>(null);
  const [place, setPlace] = useState<Place | null>(null);
  /** What the cursor is on when the kind menu has no entry for it. */
  const [thing, setThing] = useState('Other');
  const block: BlockKind | null = place?.role === 'block' || place?.frame?.side ? place.kind : (place?.line ?? null);
  /** What the kind menu shows. */
  const kind = place?.role === 'block' && place.title ? 'title' : kindId(place?.promptLevel ? { type: 'heading', level: place.promptLevel } : block);
  /** A cell holds lines, headings and lists, and no title. */
  const inCell = place?.line !== undefined;
  // A template puts the title where it goes, and a chapter has a heading.
  const titled = kind === 'title' || (file === doc?.main && !shown?.view.slots?.length);
  /** The picture that is being changed, and what of it. */
  const [altFor, setAlt] = useState<{ picture: Picture; at: Exclude<PictureChange, 'turn' | 'replace'> } | null>(null);
  const setAltFor = useCallback((picture: Picture, at: Exclude<PictureChange, 'turn' | 'replace'> = 'alt') => {
    // The dialog gives the focus back to the writing: the picture's own buttons are new ones once it has changed.
    pane.current?.reveal(picture.call.start);
    setAlt({ picture, at });
  }, []);
  /** The locked Typst open in the drawer, as source bytes. */
  const [lockedAt, setLockedAt] = useState<SourceRange | null>(null);
  const lockedText = useMemo(() => {
    if (!lockedAt || !shown) return null;
    return new TextDecoder().decode(new TextEncoder().encode(shown.view.source).slice(lockedAt.start, lockedAt.end));
    // Only the range picks the text: the drawer keeps what it opened with.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lockedAt]);
  /** Whether that is a heading written as a call (#387). */
  const lockedHeading = lockedText !== null && shown?.view.blocks.some((b) => b.calledHeading && b.range.start === lockedAt?.start);
  /** Pictures with no alt text, for the status line (issue #18). */
  const bare = useMemo(() => (visual && shown?.file === file ? picturesIn(shown.view).filter((p) => !p.alt && !p.altFrom) : []), [visual, shown, file]);
  const pane = useRef<VisualEditorHandle>(null);
  // A dialog that took the place of another gives the keyboard back to no one,
  // a moment after it closes, so this comes after that. By then another may
  // be open, such as Find anything, and what is typed belongs there.
  const focusWriting = useCallback(
    () =>
      requestAnimationFrame(() =>
        setTimeout(() => {
          if (!document.activeElement?.closest('[role="dialog"]')) pane.current?.focus();
        }),
      ),
    [],
  );
  /**
   * Too narrow for the writing and the pages side by side (#132): Expert
   * then shows one at a time, as Basic always does. Measured in rem, so
   * larger reading text switches sooner. Follows the window, never use.
   */
  const box = useRef<HTMLDivElement>(null);
  const [narrow, setNarrow] = useState(false);
  /** In a narrow Expert window, whether the pages are the view shown. */
  const [narrowPages, setNarrowPages] = useState(false);
  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const check = () => {
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
      // Nothing laid out yet (or no layout at all, as in tests): not narrow.
      setNarrow(el.clientWidth > 0 && el.clientWidth / rem < NARROW_REM);
    };
    const watch = new ResizeObserver(check);
    watch.observe(el);
    check();
    return () => watch.disconnect();
  }, [doc, file]);
  /** Find and replace, under the Insert bar (#125). */
  const [finding, setFinding] = useState(false);
  /** What was last looked for, for the next time. */
  const lastFind = useRef<LastFind>({ query: '', matchCase: false, everywhere: false });
  const findPane = useCallback(() => pane.current, []);
  /** The document settings form (#124). */
  const [settingsOpen, setSettingsOpen] = useState<boolean | string>(false);
  const findKey = useRef('Mod+F');
  findKey.current = shortcuts?.['find-text'] ?? 'Mod+F';
  // Replace has these keys in most word processors. On a Mac they hide the
  // window, and a preset may give them to something else.
  const replaceKey = useRef<string | null>(null);
  replaceKey.current = isMac || Object.values(shortcuts ?? {}).includes('Mod+H') ? null : 'Mod+H';
  // A document just made: once its writing is on screen, the cursor goes in (#128).
  const { made, toasts, dismiss } = useStore();
  const readyNew = useRef(made !== null && made === doc?.root);
  // It is there to be written in, so Basic opens it on the writing even when
  // the last document was left on its pages or in the template editor.
  const turnBack = useRef(readyNew.current && !expert);
  useEffect(() => {
    if (!turnBack.current) return;
    turnBack.current = false;
    if (layout.preview !== 'hidden') onTogglePreview?.();
    if (layout.template !== 'hidden') onToggleTemplate?.();
  }, [layout, onTogglePreview, onToggleTemplate]);
  useEffect(() => {
    // The first view drawn after the document was made is the new one.
    if (!readyNew.current || !shown) return;
    readyNew.current = false;
    requestAnimationFrame(() => pane.current?.startWriting());
  }, [shown]);
  /** The equation open in the maths editor (issue #20). */
  const [mathAt, setMathAt] = useState<MathTarget | null>(null);
  const [codeAt, setCodeAt] = useState<CodeTarget | null>(null);
  const doneMath = useCallback(() => {
    setMathAt(null);
    focusWriting();
  }, [focusWriting]);
  const doneCode = useCallback(() => {
    setCodeAt(null);
    focusWriting();
  }, [focusWriting]);
  const root = doc?.root;
  /** What the document's other files say (#212). */
  const { rest, targets: elsewhere, now: askRest } = useRest(backend, file, root, diagnostics);
  /** Words to underline, and the one being asked about (issue #22). */
  const [misspelt, setMisspelt] = useState<ReadonlySet<string>>(NO_WORDS);
  const wordReader = useRef(new WordReader());
  const [spellingAt, setSpellingAt] = useState<{ word: string; from: number; to: number } | null>(null);
  const [wordsAdded, setWordsAdded] = useState(0);
  /** The document's language, which a chapter leaves to the main file. */
  const headingSides = useMemo(() => ({ ...rest?.main?.settings?.headingSides, ...shown?.view.settings?.headingSides }), [rest?.main?.settings?.headingSides, shown?.view.settings?.headingSides]);
  // Drawn as the pages are where it is a plain colour, as Settings writes it (#458).
  const paper = /^rgb\("(#[\da-f]{6})"\)$/i.exec(shown?.view.settings?.fill ?? rest?.main?.settings?.fill ?? '')?.[1];
  const written = languageOf(shown?.view.settings) ?? languageOf(rest?.main?.settings);
  /** Quoin says equations in English, so only a document in English gets the words. */
  const inEnglish = isEnglish(written);
  /** The side that lines do not start on. */
  const far = isFromRight(written) ? 'left' : 'right';
  const spellingOn = visual && prefs.spelling !== 'off' && backend.spelling !== undefined && inEnglish;
  useEffect(() => {
    if (!spellingOn || !shown || !backend.spelling) {
      setMisspelt(NO_WORDS);
      return;
    }
    const language = prefs.spelling === 'en-US' ? 'en-US' : 'en-GB';
    let live = true;
    // Wait for a pause in typing, so each keystroke does not ask.
    const timer = setTimeout(() => {
      // Each word once: a long report has tens of thousands, and most of them again and again.
      const words = [...new Set(wordsInView(shown.view, wordReader.current, written))];
      backend.spelling!.check(language, words).then(
        // The same words as before are the same set, so that nothing is drawn again for them.
        (bad) => live && setMisspelt((had) => (had.size === new Set(bad).size && bad.every((w) => had.has(w)) ? had : new Set(bad))),
        () => live && setMisspelt(NO_WORDS),
      );
    }, 300);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [spellingOn, shown, prefs.spelling, backend, wordsAdded, written]);
  const language = prefs.spelling === 'en-US' ? 'en-US' : 'en-GB';
  const suggest = useCallback((word: string) => backend.spelling?.suggest(language, word) ?? Promise.resolve([]), [backend, language]);
  const addWord = useCallback(
    async (word: string) => {
      await backend.spelling?.addWord(word);
      setWordsAdded((n) => n + 1);
    },
    [backend],
  );
  const doneSpelling = useCallback(() => {
    setSpellingAt(null);
    focusWriting();
  }, [focusWriting]);
  /** What the grammar check found, and the one being asked about (issue #288). */
  const grammar = useGrammar({ backend, prefs, on: visual, page: shown?.view ?? null, root: doc?.root, paragraphs: () => pane.current?.paragraphs() ?? [], language: isEnglish(written) ? null : written, say });
  const [grammarAt, setGrammarAt] = useState<GrammarAsked | null>(null);
  const ignoreGrammar = useCallback((asked: GrammarAsked) => grammar.ignore(asked.paragraph, asked.finding), [grammar.ignore]);
  const doneGrammar = useCallback(() => {
    setGrammarAt(null);
    focusWriting();
  }, [focusWriting]);
  /** The document's bibliography entries (issue #21), read again when a file changes outside Quoin. */
  const [bibliography, setBibliography] = useState<Bibliography | null>(null);
  const readBibliography = useCallback(() => {
    if (!backend.bibliography) return setBibliography({ entries: [], styles: [], problems: [] });
    backend.bibliography().then(setBibliography, (e: unknown) => setBibliography({ entries: [], styles: [], problems: [e instanceof Error ? e.message : String(e)] }));
  }, [backend]);
  useEffect(() => {
    if (root) readBibliography();
  }, [root, diskChanges, readBibliography]);
  useZotero(backend, root);
  /** What is being looked at (issue #286): the newer figures Tally has, or the places the last ones changed. */
  const [figures, setFigures] = useState<'newer' | 'changed' | null>(null);
  /** What the last ones taken changed, until the writer has read it all. */
  const [figuresIn, setFiguresIn] = useState<TallyChange[] | null>(null);
  useEffect(() => setFiguresIn(null), [root]);
  // Pictures copied in one document are not in the folder of the next.
  useEffect(() => () => hold(null), [root]);
  const { news, check: checkTally } = useTally(backend, root, () => say(NEWER_FIGURES, 'neutral', false, { label: 'See them', run: () => setFigures('newer') }));
  // Once they are being looked at, the message has nothing left to say.
  const newerToast = figures === 'newer' ? toasts.find((t) => t.text === NEWER_FIGURES)?.id : undefined;
  useEffect(() => {
    if (newerToast !== undefined) dismiss(newerToast);
  }, [newerToast, dismiss]);
  /** What each number, table and chart from a data file looks like now (issue #27). */
  const equations = useEquations(visual ? backend : null, file, shown?.view, diskChanges);
  const drawings = useDrawings(visual ? backend : null, file, shown?.view.data, diskChanges);
  const pictures = usePictures(visual ? backend : null, file, shown?.file === file ? shown.view : undefined, diskChanges);
  const cropped = altFor ? pictures.get(altFor.picture.path) : undefined;
  const changePicture = async (e: Edit) => (pane.current ? pane.current.apply(e, true) : null);
  /** The form reads the settings as it opens, and from a chapter they are in another file. */
  const openSettings = async (/** The label of the setting to go to. */ at?: string) => {
    if (file !== doc?.main) await askRest();
    setSettingsOpen(at ?? true);
  };
  /** Sends an edit to the writing on screen. */
  /** One from a file stands in place of the words that were selected, such as NAME, as a word typed does. */
  const putData = (e: Edit) => {
    const over = e.op === 'insertData' && ['cell', 'value', 'each'].includes(e.item.type) && askedAt && askedAt.from < askedAt.to ? { from: askedAt.from, to: askedAt.to } : undefined;
    return pane.current?.apply(e, true, over) ?? Promise.resolve('The visual editor is not open.');
  };
  const applyHere = (e: Edit) => pane.current?.apply(e, true) ?? Promise.resolve('The visual editor is not open.');
  const rowEdit = (e: Edit) => void pane.current?.apply(e);
  /** The same, with what Typst needs to print a reference to a heading or an equation that has no number (#215). */
  const applyReference = async (asked: Edit, names?: Unnamed) => {
    let e = asked;
    if (names && (e.op === 'insertReference' || e.op === 'pointReference')) {
      if (names.file === file) e = { ...e, names: names.block, ...(names.at === undefined ? {} : { namesAt: names.at }) };
      else {
        const why = await editIn(names.file, { op: 'addLabel', block: names.block, name: e.label, ...(names.at === undefined ? {} : { at: names.at }) });
        if (why !== null) return why;
      }
    }
    const to = (e.op === 'insertReference' || e.op === 'pointReference') && e.page ? 'page' : e.op === 'insertReference' || e.op === 'pointReference' ? (names?.kind ?? targets.find((t) => t.name === e.label)?.kind) : undefined;
    if (to !== 'heading' && to !== 'equation' && to !== 'item' && to !== 'page') return applyHere(e);
    if (!rest?.main || !doc) return applyHere({ ...e, ready: to } as Edit);
    return (await editIn(doc.main, { op: 'readyReferences', kind: to })) ?? applyHere(e);
  };
  /** Changes a setting of the whole document, which another file may hold. */
  const applySetting = async (e: Edit) => {
    const send = (x: Edit) => (rest?.main && doc ? editIn(doc.main, x) : applyHere(x));
    const why = await send(e);
    // References to headings that lose their numbers go on as words.
    const bare = why === null && e.op === 'setDocSetting' && e.rule === 'heading' && e.value === null && targets.some((t) => t.kind === 'heading');
    return bare ? send({ op: 'readyReferences', kind: 'heading' }) : why;
  };
  /** Has the list at the cursor count another way. Under the headings' numbers, they need some (#414). */
  const countAs = (form: string) => {
    pane.current?.setCounting(form);
    const numbered = Object.values(printed.beside).some((b) => b.headings?.some(Boolean));
    if (form === CLAUSES && !numbered) void applySetting({ op: 'setDocSetting', rule: 'heading', name: 'numbering', value: '"1.1"' }).then((why) => say(why ?? 'The headings have numbers now, for the clauses to count under.'));
  };
  /** The same for a paragraph, which is then the first of them. */
  const countClauses = () => {
    if (counting === null && (kind !== 'paragraph' || inCell)) return say('Put the cursor in the words of a clause first, under its heading.');
    if (counting === null) pane.current?.setKind({ type: 'enumItem' });
    countAs(CLAUSES);
  };
  /** Takes the number off a heading, or gives it back (#387). A reference to it from another file needs its rule in the main one. */
  const setNumbered = async (h: Listed, on: boolean) => {
    const named = !on && shown?.view.targets?.some((t) => t.kind === 'heading' && t.nth === h.nth);
    const why = named && rest?.main && doc ? await editIn(doc.main, { op: 'readyReferences', kind: 'heading' }) : null;
    if (why !== null) say(why);
    else rowEdit({ op: 'setNumbered', block: h.block, on });
  };
  /** Lets long tables go on over the pages, which the main file says for every chapter (#359). */
  const letTablesGoOn = async () => {
    const asked: Edit = { op: 'longTables' };
    const why = await (visual || !doc ? applySetting(asked) : editIn(doc.main, asked));
    say(why ?? 'Long tables now go on over the pages.');
  };
  /** Looks for what was made by hand, and shows it (issue #528). */
  const tidyUp = async () => {
    if (!file) return;
    await pane.current?.settled();
    const found = await backend.madeByHand!(file).catch(() => []);
    setTidyRefused(null);
    if (found.length > 0) setByHand(found);
    else say('There is nothing to tidy up. No line here looks like a heading, a list or a caption made by hand.');
  };
  const makeReal = async (chosen: readonly ByHand[]) => {
    const [all, target] = [byHand, file];
    if (!all || !target) return;
    const why = await applyHere({ op: 'makeReal', chosen: chosen.map((c) => c.n), of: all.length });
    if (why !== null) return setTidyRefused(why);
    setByHand(null);
    focusWriting();
    const still = ((await backend.madeByHand!(target).catch(() => [])).length ?? 0) - (all.length - chosen.length);
    say(still > 0 ? `Tidied up, but for ${still === 1 ? 'one that stays' : `${still} that stay`} as before. Undo takes it back.` : 'Tidied up. Undo takes it back.', 'success');
  };
  /** Puts the equations in words that have none, in every file that has some (issue #570). */
  const sayEquations = async () => {
    const files = new Set(findings?.flatMap((f) => (f.kind === 'equationAlt' && f.file ? [f.file] : [])));
    let done = 0;
    let why: string | null = null;
    for (const f of files) {
      const asked: Edit = { op: 'sayEquations' };
      const refused = await (visual && f === file ? applyHere(asked) : editIn(f, asked));
      if (refused === null) done++;
      else why = refused;
    }
    if (done === 0) return say(why ?? 'Every equation has its words already.', why ? 'danger' : 'neutral');
    say('The equations are in words now. Click one to read or change them.', 'success');
  };
  const tidyNow = useRef(tidyUp);
  tidyNow.current = tidyUp;
  /** Puts back the list of sources that citations need, read from `file` (#400). */
  const listSources = async (from: string) => {
    const asked: Edit = { op: 'listBibliography', file: from };
    const why = await (visual || !doc ? applySetting(asked) : editIn(doc.main, asked));
    say(why ?? 'The list of sources is back, at the end of the document.');
  };
  const inOrder = useMemo(() => titles.map((t) => t.file), [titles]);
  const targets = useMemo(() => [...(shown?.view.targets ?? NO_TARGETS), ...elsewhere], [shown, elsewhere]);
  /** The chapters in the file on screen: the file of each by its block, and what each is called by its path as written there. */
  const [chapterFiles, chapterNames] = useMemo(() => {
    const files = new Map<number, string | null>();
    const names: [string, string][] = [];
    for (const [block, path] of shown ? chaptersIn(shown.view) : []) {
      const target = fileFrom(shown!.file, path);
      files.set(block, target);
      const title = titles.find((t) => t.file === target)?.title;
      if (title) names.push([path, title]);
    }
    return [files, JSON.stringify(names)];
  }, [shown, titles]);
  // The writing is drawn anew when this changes, which is not at every letter.
  const chapters = useMemo(() => new Map(JSON.parse(chapterNames) as [string, string][]), [chapterNames]);
  /** The numbers on the pages, for the file on screen. */
  const numbers = useMemo(() => ({ references: new Map(Object.entries(printed.references)), ...(file === null ? {} : printed.beside[file]), ...(file !== null && printed.contents?.[file] ? { contents: printed.contents[file] } : {}), ...(file !== null && printed.sources?.[file] ? { sources: printed.sources[file] } : {}) }), [printed, file]);
  const view = visual && shown?.file === file ? shown.view : null;
  const outline = useOutline({ file, view, text, rest, printed, order: inOrder });
  const outlined = useRef({ file, view, text, rest });
  outlined.current = { file, view, text, rest };
  /** The use of live data open in its dialog, for changing. */
  const [dataUse, setDataUse] = useState<DataUse | null>(null);
  const changeData = useCallback(
    (use: DataUse) => {
      if (use.item) setDataUse(use);
      else say('This one is written by hand in Typst. Change it in the Typst view.');
    },
    [say],
  );
  /** The footnote, cross-reference, link or name being asked for, and where. */
  const [asking, setAsking] = useState<Asking | null>(null);
  /** The data file the Data dialog opens on, when one was dropped. */
  const [dataFile, setDataFile] = useState<string | null>(null);
  /** That file was made from a table here, to have a chart of it. */
  const [fromTable, setFromTable] = useState(false);
  const [askedAt, setAskedAt] = useState<At | null>(null);
  /** The colour the selected words have, and those of the template (issue #281). */
  const [colourNow, setColourNow] = useState<string | null>(null);
  const [lookColours, setLookColours] = useState<Record<string, LookValue>>({});
  /** The table whose lines are being chosen, or cells whose colour is (issue #416). */
  const [tableAt, setTableAt] = useState<{ cell: CellPlace; block: CellBlock } | null>(null);
  /** The mark for the index or the glossary being made or changed (issue #307). */
  const [entryAt, setEntryAt] = useState<{ use: EntryUse | null; at: number; words: string } | null>(null);
  const naming = useMemo(() => (shown ? namingFor(shown.view, place) : null), [shown, place]);
  const numberedAt = block?.type === 'enum_item' ? place!.index : -1;
  const counting = useMemo(() => (shown && numberedAt >= 0 ? countingOf(shown.view, numberedAt, numbers.headings) : null), [shown, numberedAt, numbers]);
  /** Where the cursor is, or nothing when it is on something that takes no writing, which is said. */
  const cursor = useCallback(() => {
    const sel = pane.current?.selection() ?? null;
    if (!sel && pane.current) say('Click in the writing first, where it should go.', 'neutral');
    return sel;
  }, [say]);
  const readColours = useCallback(() => {
    setLookColours({});
    if (doc?.files.includes(LOOK_FILE))
      void textOf(LOOK_FILE).then(
        (toml) => setLookColours(readLook(toml)?.['colours'] ?? {}),
        () => {},
      );
  }, [doc?.files, textOf]);
  const ask = useCallback(
    (what: Asking) => {
      const sel = cursor();
      if (!sel || !shown) return;
      // A dialog gives the focus back to whatever had it. That has to be the
      // writing, not the button that was clicked, or the next words typed go
      // nowhere.
      pane.current?.focus();
      setAskedAt({ from: sel.from, to: sel.to, block: sel.place?.index ?? null, naming: namingFor(shown.view, sel.place) });
      if (what === 'code') {
        // Words that are selected are the code, and need no window.
        const made = pane.current?.makeCode();
        if (made) void made.then((why) => why && say(why, 'neutral'));
        else setCodeAt({ at: sel.to, lines: sel.blank });
        return;
      }
      if (what === 'math') {
        setMathAt({ at: sel.to, alone: sel.blank });
        return;
      }
      if (what === 'link' && sel.link) {
        if (sel.link === 'mixed') return say('Some of those words are a link already. Select only words that are not, or put the cursor in the link to change it.', 'neutral');
        const { from, to, url, bare } = sel.link;
        setAskedAt({ from: sel.from, to: sel.to, block: null, change: { from, to, now: url, bare } });
      }
      if (what === 'comment') {
        // With nothing selected it is on the word the cursor is in, as in Word.
        const on = sel.word ?? sel;
        if (on.to <= on.from) say('Select the words to comment on first.', 'neutral');
        else {
          const [from, to] = charRange(text, [on.from, on.to]);
          setCommentOn({ from, to });
        }
        return;
      }
      if (what === 'size') {
        const on = sel.word ?? sel;
        if (on.to <= on.from) return say('Select the words to make larger or smaller first.', 'neutral');
        setAskedAt({ from: on.from, to: on.to, block: null });
        return setAsking(what);
      }
      if (what === 'language') {
        const on = sel.word ?? sel;
        if (on.to <= on.from) return say('Select the words that are in another language first.', 'neutral');
        setAskedAt({ from: on.from, to: on.to, block: null });
        return setAsking(what);
      }
      if (what === 'colour') {
        const on = sel.word ?? sel;
        if (on.to <= on.from) return say('Select the words to colour first.', 'neutral');
        setAskedAt({ from: on.from, to: on.to, block: null });
        setColourNow(sel.place?.colour ?? null);
        readColours();
        return setAsking(what);
      }
      if (what === 'lines' || what === 'heights' || what === 'widths' || what === 'behind') {
        const cell = sel.place?.cell;
        if (!cell) return say('Put the cursor in the table first.', 'neutral');
        const { row, column, span, deep } = cell;
        setAskedAt({ from: cell.table.start, to: cell.table.end, block: null });
        setTableAt({ cell, block: sel.place?.cells ?? { rows: [row, row + deep - 1], columns: [column, column + span - 1] } });
        setColourNow(cell.behind);
        readColours();
        return setAsking(what);
      }
      if (what === 'entry') {
        const [from, to] = charRange(text, [sel.from, sel.to]);
        const words = text.slice(from, to).replace(/[*_\\]/g, '').replace(/\s+/g, ' ').replace(/^[\s.,;:]+|[\s.,;:]+$/g, '');
        // Words with something else in them, or a sentence, are not what a list calls them.
        setEntryAt({ use: null, at: sel.to, words: /[#$@<]/.test(words) || words.length > 80 ? '' : words });
        return setAsking(what);
      }
      // A reference manager may have written the file a moment ago.
      if (what === 'citation') readBibliography();
      void askRest();
      setAsking(what);
    },
    [shown, readBibliography, say, text, readColours, cursor],
  );
  /** Asks for a change to a footnote, reference, citation or address in the writing (#186). */
  const changeChip = useCallback(
    ({ kind, from, to, target, words, page }: ChipToChange) => {
      const note = kind === 'footnote' ? shown?.view.notes?.find((n) => n.range.start === (target ? Number(target) : from)) : undefined;
      if (kind === 'footnote' && !note) return say('This footnote is written by hand in Typst. Change it in the Typst view.', 'neutral');
      if (kind === 'entry') {
        const use = shown?.view.entries?.find((u) => u.range.start === from);
        if (!use?.entry) return say('This mark is written by hand in Typst. Change it in the Typst view.', 'neutral');
        pane.current?.focus();
        setEntryAt({ use, at: to, words: '' });
        return setAsking('entry');
      }
      pane.current?.focus();
      if (kind === 'cite') readBibliography();
      setAskedAt({ from, to, block: null, change: { from, to, now: note ? note.words : target, ...(kind === 'link' ? { bare: true } : {}), ...(words ? { words } : {}), ...(page ? { page } : {}), ...(note && target ? { written: { from: note.range.start, to: note.range.end } } : {}) } });
      setAsking(kind === 'ref' ? 'reference' : kind === 'cite' ? 'citation' : kind);
    },
    [shown, readBibliography, say],
  );
  /** A picture or table being added (#121): where, and the picture's path in the folder. */
  const [adding, setAdding] = useState<{ kind: 'picture' | 'papers' | 'table' | 'signing' | 'month' | 'blanks' | 'box'; at: number; path: string | null; /** Several pictures that go in at once. */ paths?: string[] } | null>(null);
  /** A table of contents to add at `at`, or one to change, or a page break (#199). */
  const [pieceAt, setPieceAt] = useState<{ piece: Piece | null; first?: 'index' | 'space' | 'pages'; onSide?: boolean; at: number } | null>(null);
  /** Where a chapter is to go (#207). */
  const [chapterAt, setChapterAt] = useState<number | null>(null);
  const addChapter = useCallback(() => {
    const sel = cursor();
    if (!sel) return;
    setAddRefused(null);
    pane.current?.focus();
    setChapterAt(sel.to);
  }, [cursor]);
  const addList = useCallback(
    (first?: 'index' | 'space' | 'pages') => {
      const sel = cursor();
      if (!sel) return;
      setAddRefused(null);
      pane.current?.focus();
      setPieceAt({ piece: null, ...(first ? { first } : {}), at: sel.to });
    },
    [cursor],
  );
  const addContents = useCallback(() => addList(), [addList]);
  const addPageBreak = useCallback(() => {
    const sel = cursor();
    if (sel) void pane.current?.apply({ op: 'insertPageBreak', at: sel.to });
    pane.current?.focus();
  }, [cursor]);
  const addColumnBreak = useCallback(() => {
    const sel = cursor();
    if (sel) void pane.current?.apply({ op: 'insertColumnBreak', at: sel.to });
    pane.current?.focus();
  }, [cursor]);
  const addLine = useCallback(() => {
    const sel = cursor();
    if (sel) void pane.current?.apply({ op: 'insertLine', at: sel.to });
    pane.current?.focus();
  }, [cursor]);
  const addStars = useCallback(() => {
    const sel = cursor();
    if (sel) void pane.current?.apply({ op: 'insertLine', at: sel.to, stars: true });
    pane.current?.focus();
  }, [cursor]);
  /** The sum of a column in the cell the cursor is in (issue #426). */
  const numbersIn = written === null || written === 'en' ? language : written;
  const addUp = async (average = false) => {
    const sum = await pane.current?.addUp(numbersIn, average);
    if (!sum) return;
    const [first, ...more] = sum.left;
    const left = first === undefined ? '' : ` Not in it: “${first}”${more.length > 0 ? ` and ${more.length} more` : ''}, which ${more.length > 0 ? 'are' : 'is'} no number.`;
    say(`${sum.text} is the ${average ? 'average' : 'sum'} of ${sum.count === 1 ? 'one number' : `${sum.count} numbers`}.${left}`);
  };
  const multiply = async () => {
    const rows = await pane.current?.multiply(numbersIn);
    if (rows) say(`Worked out ${rows === 1 ? 'one row' : `${rows} rows`}. When a number changes, do it again.`);
  };
  /** Has the numbers of a table drawn: they go into a data file, and the window for charts opens on it (issue #492). */
  const chartOf = (cell: CellPlace) => {
    const data = pane.current?.tableData();
    if (!data) return say('There are no numbers in this table to draw.');
    const files = (): string[] => pane.current?.source().match(/data\/table[^"\n]*\.csv/g) ?? [];
    const before = files();
    setFromTable(true);
    takeFiles([new File([data], 'table.csv', { type: 'text/csv' })], cell.table.end);
    void taking.current.then(() => {
      setFromTable(false);
      const path = files().find((p) => !before.includes(p));
      if (path) say(`The chart has its numbers from ${path}. When the table changes, make it again or change that file.`);
    });
  };
  /** The next days, dates or numbers in the empty cells after them (issue #489). */
  const carryOn = async (along: boolean) => {
    const cells = await pane.current?.carryOn(numbersIn, along);
    if (cells) say(`Filled ${cells === 1 ? 'one cell' : `${cells} cells`}.`);
  };
  const putSide = (side: Side) => {
    void pane.current?.toggleSide(side).then((stays) => stays && say('Lists, tables and pictures stay where they are.'));
    const like = block?.type === 'heading' && !inCell ? (shown?.view.blocks.filter((b) => b.kind.type === 'heading' && b.kind.level === block.level).length ?? 0) : 0;
    if (like > 1) say(`All ${like} headings of this level go there, so that they look alike.`);
  };
  const putAtRight = useCallback(() => {
    const sel = cursor();
    // Selected words are the ones to go there.
    if (sel) void pane.current?.apply({ op: 'insertToRight', at: sel.from });
    pane.current?.focus();
  }, [cursor]);
  const putDots = useCallback(() => {
    const sel = cursor();
    if (sel) void pane.current?.apply({ op: 'dots', from: sel.from, to: sel.to });
    pane.current?.focus();
  }, [cursor]);
  const putTab = useCallback(() => {
    const sel = cursor();
    // Selected words are the ones to line up.
    if (sel) void pane.current?.apply({ op: 'insertTab', at: sel.from });
    pane.current?.focus();
  }, [cursor]);
  /** Letters the headings from here on (issue #491). In a chapter that is for the whole file, and those after it. */
  const startAppendices = useCallback(() => {
    const sel = cursor();
    if (!sel) return;
    if (file !== doc?.main) return addChapter();
    void pane.current?.apply({ op: 'startAppendices', at: sel.from, title: 'Name of the appendix' }).then((why) => why === null && say('Headings have letters from here on: A for this one and A.1 for the first one under it.'));
    pane.current?.focus();
  }, [cursor, file, doc?.main, addChapter, say]);
  const putInMiddle = useCallback(() => {
    const sel = cursor();
    if (sel) void pane.current?.apply({ op: 'pageMiddle', at: sel.from });
    pane.current?.focus();
  }, [cursor]);
  const putAtFoot = useCallback(() => {
    const sel = cursor();
    // Selected words are the ones to go there.
    if (sel) void pane.current?.apply({ op: 'insertSpace', at: sel.from, high: '1fr' });
    pane.current?.focus();
  }, [cursor]);
  const today = dayIn(written === null || written === 'en' ? language : written);
  const addDate = () => {
    const sel = cursor();
    if (!sel) return;
    void pane.current?.apply(sel.to > sel.from ? { op: 'replaceText', from: sel.from, to: sel.to, text: today } : { op: 'insertText', at: sel.to, text: today });
  };
  const [addRefused, setAddRefused] = useState<string | null>(null);
  /** The picture is being chosen, in a window that is not Quoin's. */
  const choosing = useRef(false);
  const sizesOf = useCallback(async (path: string) => (file && backend.pdfPages ? backend.pdfPages(file, `/${path.replace(/^\//, '')}`) : []), [backend, file]);
  /** A PDF of several pages is asked about page by page (issue #531). */
  const asPicture = useCallback(async (paths: readonly string[]) => (paths.length === 1 && isPdf(paths[0]!) && (await sizesOf(paths[0]!)).length > 1 ? 'papers' : 'picture'), [sizesOf]);
  /** Someone who thinks better of a picture does not find it in the folder later (#219). */
  const takeBack = useCallback((path: string | null | undefined) => void (path && backend.takeBack?.(path).catch(() => {})), [backend]);
  const add = useCallback(
    async (kind: 'picture' | 'papers' | 'table' | 'signing' | 'month' | 'blanks' | 'box') => {
      const sel = cursor();
      if (!sel) return;
      setAddRefused(null);
      if (kind !== 'picture' && kind !== 'papers') {
        pane.current?.focus();
        setAdding({ kind, at: sel.to, path: null });
        return;
      }
      choosing.current = true;
      let taken: string | null = null;
      try {
        const paths = kind === 'papers' ? [await backend.addPapers!()] : backend.addPictures ? await backend.addPictures() : [(await backend.addPicture?.()) ?? null];
        const [path] = paths;
        if (!path) return;
        taken = path;
        const as = kind === 'papers' ? kind : await asPicture(paths as string[]);
        taken = null;
        // Held here until the dialog is drawn and holds it.
        holding.current = true;
        pane.current?.focus();
        setAdding({ kind: as, at: sel.to, path, ...(paths.length > 1 ? { paths: paths as string[] } : {}) });
      } catch (e) {
        const why = e instanceof Error ? e.message : String(e);
        say(taken ? why : `The ${kind === 'papers' ? 'PDF' : 'picture'} could not be copied into the folder: ${why}`, 'danger');
        takeBack(taken);
      } finally {
        choosing.current = false;
      }
    },
    [backend, say, cursor, asPicture, takeBack],
  );
  const addPicture = useCallback(() => void add('picture'), [add]);
  /** A package Typst stopped at, while Quoin asks whether to fetch it (#190). */
  const [packageWanted, setPackageWanted] = useState<string | null>(null);
  /** The picture going into the chosen frame, while Quoin asks about it (#189). */
  const [framePicture, setFramePicture] = useState<FramePicture | null>(null);
  const chooseForFrame = useCallback(
    async (now?: FramePicture) => {
      choosing.current = true;
      try {
        const path = await backend.addPicture?.();
        // Words about the old picture may not be true of a new one.
        if (!path) return;
        if (now && now.path !== path) takeBack(now.path);
        setFramePicture({ path, alt: '', crop: now?.crop ?? false });
      } catch (e) {
        say(`The picture could not be copied into the folder: ${e instanceof Error ? e.message : String(e)}`, 'danger');
      } finally {
        choosing.current = false;
      }
    },
    [backend, say, takeBack],
  );
  /** Asks for a picture and copies it into the folder. */
  const pickPicture = useCallback(async () => {
    choosing.current = true;
    try {
      return (await backend.addPicture?.()) ?? null;
    } catch (e) {
      say(`The picture could not be copied into the folder: ${e instanceof Error ? e.message : String(e)}`, 'danger');
      return null;
    } finally {
      choosing.current = false;
    }
  }, [backend, say]);
  const { turn: turnPicture, replace: replacePicture } = usePictureFile({ pane, file, backend, pick: pickPicture, takeBack, say });
  const alterPicture = useCallback(
    (picture: Picture, what: PictureChange = 'alt') => (what === 'turn' ? turnPicture(picture) : what === 'replace' ? void replacePicture(picture) : setAltFor(picture, what)),
    [turnPicture, replacePicture, setAltFor],
  );
  /** What waits for the open dialog to close: the next of several dropped files. */
  const afterDialog = useRef<(() => void) | null>(null);
  const dialogClosed = useCallback(() => {
    afterDialog.current?.();
    afterDialog.current = null;
  }, []);
  const doneAdding = useCallback(() => {
    setAdding(null);
    setPieceAt(null);
    setChapterAt(null);
    dialogClosed();
    focusWriting();
  }, [dialogClosed, focusWriting]);
  /** One of these is being put in: a second press of the same button is not a second one. */
  const sendingAdd = useRef(false);
  const sendAdd = useCallback(
    async (e: Edit) => {
      if (sendingAdd.current) return false;
      sendingAdd.current = true;
      const applying = pane.current?.apply(e, true);
      const why = await (applying ?? Promise.resolve('The visual editor is not open.')).finally(() => (sendingAdd.current = false));
      if (why) {
        setAddRefused(why);
        return false;
      }
      doneAdding();
      // A new file is in the list at once, and its name is read.
      if (e.op === 'addChapter') await changedOnDisk([]);
      return true;
    },
    [doneAdding, changedOnDisk],
  );
  /** A piece, and what the whole document needs for it. */
  const sendPiece = async (e: Edit, also?: Edit) => {
    const why = (await sendAdd(e)) && also ? await applySetting(also) : null;
    if (why !== null) say(why);
  };
  /** Data files brought in for the dialog that is open. */
  const addedData = useRef<string[]>([]);
  const dataFiles = useMemo(
    () =>
      backend.data && {
        ...backend.data,
        add: async () => {
          const path = await backend.data!.add();
          if (path) addedData.current.push(path);
          return path;
        },
      },
    [backend],
  );
  /** The style the cursor is in when the window for styles opens (#305). */
  const styleNow = place?.wordStyle ?? place?.style ?? null;
  const styleable = place?.role === 'block' && !place.title && place.kind.type === 'paragraph' && place.index >= 0;
  const points = Number.parseFloat((rest?.main ?? shown?.view)?.settings?.size ?? '') || undefined;
  const bullet = (rest?.main ?? shown?.view)?.settings?.bullet;
  const ownLooks = useMemo(() => [bulletRule(bullet), shown?.view.styles ? styleSheet(shown.view.styles, points) : ''].filter(Boolean).join('\n'), [bullet, shown?.view.styles, points]);
  /** Keeps a style, and puts a new one on what the person had when they asked. */
  const saveStyle = async (style: WantedStyle): Promise<string | null> => {
    if (!file || !askedAt) return null;
    let name: string;
    try {
      name = await backend.saveStyle!(style);
    } catch (e) {
      return e instanceof Error ? e.message : String(e);
    }
    const { from, to, block } = askedAt;
    const onto =
      style.name !== null ? null
      : !style.paragraph && to > from ? () => applyHere({ op: 'setCharacterStyle', from, to, style: name })
      : style.paragraph && block !== null && styleable ? () => pane.current?.setStyle(name, Boolean(style.look.fill || style.look.bar)) ?? null
      : null;
    const why = onto && (await onto());
    if (!onto || why) {
      // The same writing, which may look different now or have one more style to choose.
      const view = await backend.editorView(file, text);
      setShown((s) => (s?.file === file && s.view.source === text ? { file, view } : s));
    }
    // The file may be open in the Typst view, and is in the list from now on.
    void changedOnDisk(['quoin-styles.typ']);
    // It is made, so the window has done its work, wherever the style can go.
    if (why) say(`Made ${style.label}, but it could not go on what was selected. ${why}`, 'danger', true);
    else if (style.name === null && !onto) say(`Made ${style.label}. Put the cursor in a paragraph or select words to use it.`, 'success');
    return null;
  };
  /** Gives the chosen paragraphs a style, or takes theirs away, and says so where they can't have it. */
  const putStyle = async (style: string | null, round?: boolean) => {
    const why = await pane.current?.setStyle(style, round);
    if (why) say(why, 'danger');
  };
  /** Gives them a style that the first use of it makes. */
  const putReady = async (ready: typeof BOXED | typeof HUNG) => {
    let style = shown?.view.styles?.paragraph.find((s) => s.name === ready.name)?.name;
    let why: string | null = null;
    if (!style)
      try {
        style = await backend.saveStyle!({ name: null, label: ready.label, paragraph: true, look: { ...PLAIN_LOOK, ...ready.look } });
        void changedOnDisk(['quoin-styles.typ']);
      } catch (e) {
        why = e instanceof Error ? e.message : String(e);
      }
    if (style) await putStyle(style, ready === BOXED);
    else if (why) say(why, 'danger');
  };
  const doneAsking = useCallback(() => {
    setAsking(null);
    setDataUse(null);
    setDataFile(null);
    // One that is drawn in the document stays (#219).
    addedData.current.forEach(takeBack);
    addedData.current = [];
    dialogClosed();
    focusWriting();
  }, [dialogClosed, takeBack, focusWriting]);
  /** A source offset to put the visual cursor at once its view arrives. */
  const pending = useRef<{ at: number; how: 'top' | undefined } | null>(null);

  const choose = useCallback((next: EditorMode) => {
    localStorage.setItem(EDITOR_KEY, next);
    // The Typst is of all that was typed, so it waits for the last letters.
    void (pane.current?.settled() ?? Promise.resolve()).then(() => setMode(next));
  }, []);
  // Saving, exporting and closing wait for them too (issue #323).
  const typed = useRef<(() => Promise<void>) | null>(null);
  useEffect(() => {
    // With the pages in its place, the last of its letters may still be on their way.
    if (pane.current) typed.current = pane.current.settled;
  });
  useEffect(() => {
    followTyping(async () => typed.current?.());
    return () => followTyping(null);
  }, [followTyping]);

  // The visual editor draws from the shell's view of the text. A view that
  // no longer matches (a file switch, a Typst edit, a change on disk) is
  // asked for again; the shell rebuilds its mapper from the text sent.
  useEffect(() => {
    if (!visual || !file) return;
    if (shown?.file === file && shown.view.source === text) return;
    let live = true;
    backend.editorView(file, text).then(
      (view) => live && setShown({ file, view }),
      (e: unknown) => {
        if (!live) return;
        say(`The visual editor could not read ${nameOf(file)}, so it is open as Typst: ${e instanceof Error ? e.message : String(e)}`, 'danger');
        setMode('typst');
      },
    );
    return () => {
      live = false;
    };
  }, [visual, file, text, shown, backend, say]);

  // A jump asked for before the view arrived lands once it has.
  useEffect(() => {
    if (pending.current === null || !pane.current) return;
    const { at, how } = pending.current;
    pending.current = null;
    requestAnimationFrame(() => pane.current?.reveal(at, how));
  }, [shown]);

  /** Opens `target` in the editor and selects from `from` to `to`, both byte offsets. */
  const select = useCallback(
    async (target: string, from: number, to: number, how?: 'top') => {
      // One that cannot be opened leaves the cursor where it is.
      if (target !== file && !(await openFile(target))) return;
      if (visual) {
        pending.current = { at: from, how };
        if (target === file && shown?.file === file) {
          pending.current = null;
          requestAnimationFrame(() => pane.current?.reveal(from, how));
        }
        return;
      }
      requestAnimationFrame(() => {
        const el = editor.current;
        if (!el) return;
        void textOf(target).then((source) => {
          const [a, b] = charRange(source, [from, to]);
          el.focus();
          el.setSelectionRange(toBox(source, a), toBox(source, b));
        });
      });
    },
    [file, openFile, visual, shown, textOf],
  );

  const headingActs = useRef({ go: (_: Listed) => {}, move: async (_: Listed, _to: SectionPlace) => false });
  const movingSection = useRef(false);
  // The list is drawn again when it changes, and not when these do.
  const goToHeading = useCallback((h: Listed) => headingActs.current.go(h), []);
  const moveHeading = useCallback((h: Listed, to: SectionPlace) => headingActs.current.move(h, to), []);
  /** Moves a section of the file on screen, once what was typed before is in, and says whether it did. */
  headingActs.current.move = async (h, to) => {
    const editor = pane.current;
    // A key held down asks again before the list shows the last move.
    if (!editor || movingSection.current) return false;
    movingSection.current = true;
    try {
      await editor.settled();
      const now = editor.sections();
      const still = (was: Listed | undefined) => was !== undefined && now.some((s) => s.block === was.block && s.level === was.level && s.text === was.text);
      const beside = typeof to === 'object' ? outline.find((o) => o.file === file && o.block === to.before) : h;
      const why = still(h) && still(beside) ? await editor.apply({ op: 'moveSection', block: h.block, place: to }, true) : 'The headings have just changed. Try again.';
      if (why) say(why);
      return why === null;
    } finally {
      movingSection.current = false;
    }
  };
  /** The headings of this file go under its name in the side column, unless the panel has them. */
  const headingsPlace = useHeadingsPlace();
  const own = useMemo(() => {
    const here = outline.filter((h) => h.file === file);
    // A chapter goes by its first heading there already.
    const under = file !== doc?.main && here[0]?.text === titles.find((t) => t.file === file)?.title ? here.slice(1) : here;
    const least = Math.min(...under.map((h) => h.level));
    return under.filter((h) => h.level < least + DEEP);
  }, [outline, file, doc, titles]);

  // The button for the other way of writing leaves the keyboard in it, with
  // the cursor where it was (#273).
  const turning = useRef<number | null>(null);
  const turnTo = (next: EditorMode) => {
    // Both are the writing, so either leaves the pages, which put the cursor back themselves.
    if (pagesOnly) toWriting();
    if (pagesOnly && next === mode) return;
    turning.current = caretWas.current?.file === file ? caretWas.current.offset : 0;
    if (next === mode) return landed();
    choose(next);
  };
  const landed = useCallback(() => {
    const at = turning.current;
    turning.current = null;
    if (at !== null && file) void select(file, at, at);
  }, [file, select]);
  useEffect(landed, [visual, landed]);

  /** Goes to the words of a comment in another file. */
  const openThread = useCallback(
    async (thread: CommentThread) => {
      const source = await textOf(thread.file).catch(() => '');
      const at = anchor(source, thread);
      const [from, to] = at ? [byteOffset(source, at.from), byteOffset(source, at.to)] : [0, 0];
      await select(thread.file, from, to);
    },
    [select, textOf],
  );
  /** Opens a chapter with the cursor at its start, or under its heading while that is all there is. */
  const openChapter = useCallback(
    async (target: string) => {
      const source = await textOf(target).catch(() => '');
      const words = source.trimEnd();
      const at = /^=+ [^\n]*$/.test(words) ? byteOffset(source, Math.min(words.length + 2, source.length)) : 0;
      await select(target, at, at);
    },
    [select, textOf],
  );
  const changePiece = useCallback(
    (block: number) => {
      const chapter = chapterFiles.get(block);
      if (chapter === null) return say('That file is outside this document’s folder, so Quoin cannot open it.', 'neutral');
      if (chapter !== undefined) return void openChapter(chapter);
      const found = shown && pieceIn(shown.view, block, (shown.view.settings?.flipped ?? rest?.main?.settings?.flipped) === 'true');
      if (!found) return;
      setAddRefused(null);
      pane.current?.focus();
      setPieceAt({ piece: found.piece, onSide: found.before, at: 0 });
    },
    [shown, rest, chapterFiles, openChapter, say],
  );
  /** Goes back to the main file, to just after this chapter where it is in there (#207). */
  const back = useCallback(async () => {
    if (!doc) return;
    const source = await textOf(doc.main).catch(() => '');
    const here = [...source.matchAll(/^#include[^\r\n]*/gm)].find((m) => fileFrom(doc.main, chapterFile(m[0]) ?? '') === file);
    const at = here ? byteOffset(source, here.index) : 0;
    await select(doc.main, at, at);
  }, [doc, file, select, textOf]);

  /** Shows where a source byte offset lands on the pages. */
  const caretAt = useCallback(
    (offset: number) => {
      if (!file) return;
      caretWas.current = { file, offset };
      const n = ++asked.current;
      const ask = () => {
        if (n !== asked.current) return;
        caretSent.current = performance.now();
        void backend.jumpFromCursor(file, offset).then(
          (points) => n === asked.current && setCarets(points),
          () => n === asked.current && setCarets([]),
        );
      };
      // In a long document each answer takes the shell as long as a letter,
      // and the next letter would wait for it. While typing, only the last counts.
      if (performance.now() - caretSent.current > CARET_WAIT) ask();
      else setTimeout(ask, CARET_WAIT);
    },
    [backend, file],
  );
  // The answer after a keystroke is about the pages before it, so ask again
  // once they are drawn.
  useEffect(() => {
    if (caretWas.current?.file === file) caretAt(caretWas.current.offset);
  }, [pages, file, caretAt]);
  // A file just opened, such as a chapter, has no cursor in it yet: the pages
  // go to its first words (#213).
  const opened = shown?.file === file ? shown.view : null;
  useEffect(() => {
    if (!opened || caretWas.current?.file === file) return;
    const words = opened.blocks.flatMap((b) => b.inlines).find((i) => i.type === 'text');
    if (words) caretAt(words.range.start);
  }, [opened, file, caretAt]);
  const onCaret = useCallback(
    (index: number) => {
      const offset = byteOffset(text, index);
      if (file) places.current.set(file, { offset, text });
      caretAt(offset);
    },
    [caretAt, file, text],
  );
  const onVisualCaret = useCallback(
    (offset: number) => {
      if (file) places.current.set(file, { offset, text: pane.current?.source() ?? '' });
      caretAt(offset);
    },
    [caretAt, file],
  );

  const onScreen = useRef<string | null>(file);
  useEffect(() => {
    onScreen.current = file;
    return () => void (onScreen.current = null);
  }, [file]);
  const onView = useCallback(
    (view: EditorView) => {
      // Another document may have taken this one's place.
      if (!file || onScreen.current === null) return;
      // The last letters typed may come in once another file is on screen.
      if (onScreen.current === file) setShown({ file, view });
      edit(view.source, true);
      if (view.assistant) say('That step was your assistant’s change.');
    },
    [file, edit, say],
  );
  // While this file is in the visual editor, an assistant's change to it goes
  // through the editor's own queue, between the person's keystrokes (issue #50).
  const inEditor = visual && shown?.file === file;
  /** A dialog is open that remembers where in the text it was asked for. */
  const holding = useRef(false);
  holding.current = asking !== null || mathAt !== null || spellingAt !== null || grammarAt !== null || adding !== null || pieceAt !== null || chapterAt !== null || lockedAt !== null || commentOn !== null || altFor !== null || dataUse !== null || framePicture !== null || packageWanted !== null || figures !== null;
  const isHeld = useCallback(() => holding.current || choosing.current, []);
  useEffect(() => {
    if (!inEditor || !file) return;
    setVisualTarget({
      file,
      ready: () => pane.current !== null,
      busy: () => pane.current !== null && (pane.current.composing() || isHeld()),
      apply: (e) => pane.current?.apply(e, true) ?? Promise.resolve('The visual editor is not open.'),
    });
    return () => setVisualTarget(null);
  }, [inEditor, file, isHeld]);
  const onRefused = useCallback((why: string) => say(why), [say]);
  const send = useCallback((e: Parameters<typeof backend.editorEdit>[1]) => backend.editorEdit(file ?? '', e), [backend, file]);

  /** One view at a time: the writing takes the place of the pages. */
  const toWriting = useCallback(() => {
    if (expert && narrow) setNarrowPages(false);
    else if (!expert && layout.preview !== 'hidden') onTogglePreview?.();
  }, [expert, narrow, layout.preview, onTogglePreview]);

  // Comments are beside the writing, so asking for them leaves the pages.
  const commentsAsked = layout.comments !== 'hidden';
  useEffect(() => {
    if (commentsAsked) setNarrowPages(false);
  }, [commentsAsked]);

  /** A slot to put the cursor in once the main file is open for writing (issue #31). */
  const slotWanted = useRef<string | null>(null);
  const openSlot = useCallback(
    (name: string) => {
      if (!doc) return;
      slotWanted.current = name;
      if (file !== doc.main) void openFile(doc.main);
      if (!visual) choose('visual');
      toWriting();
      setSlotAsked((n) => n + 1);
    },
    [doc, file, openFile, visual, choose, toWriting],
  );
  const [, setSlotAsked] = useState(0);
  useEffect(() => {
    if (slotWanted.current === null || !pane.current || !visual || file !== doc?.main || shown?.file !== file || shown?.view.source !== text) return;
    pane.current.openSlot(slotWanted.current);
    slotWanted.current = null;
  });

  /** What the accessibility check found and the person wants to put right, once its file is open for writing (issue #188). */
  const [fixing, setFixing] = useState<Finding | null>(null);
  const fix = useCallback(
    (f: Finding) => {
      if (!doc) return;
      const target = f.kind === 'noTitle' || f.kind === 'noLanguage' ? doc.main : f.file;
      if (!target) return;
      // A template takes the title from the words in its slot.
      if (f.kind === 'noTitle' && doc.files.includes(LOOK_FILE)) return openSlot('title');
      toWriting();
      const dialog = ['noTitle', 'noLanguage', 'pictureAlt', 'chartAlt', 'equationAlt'].includes(f.kind);
      if (!dialog && f.range) return void select(target, f.range[0], f.range[1]);
      if (file !== target) void openFile(target);
      if (!visual) choose('visual');
      setFixing(f);
    },
    [doc, file, visual, openFile, choose, select, toWriting, openSlot],
  );
  useEffect(() => {
    const target = fixing?.file ?? doc?.main;
    if (!fixing || !target || !pane.current || !visual || file !== target || shown?.file !== file || shown.view.source !== text) return;
    setFixing(null);
    if (!fixing.range) return setSettingsOpen(true);
    const [from, to] = fixing.range;
    const holds = (r: SourceRange) => r.start <= from && to <= r.end;
    // The dialog gives the focus back to the writing, where the thing is.
    pane.current.reveal(from);
    if (fixing.kind === 'equationAlt') {
      const math = mathsIn(shown.view).find((m) => holds(m.range));
      if (math) return setMathAt({ range: math.range, source: math.source, alt: math.alt ?? '', describe: true });
    } else {
      const picture = picturesIn(shown.view).find((p) => holds(p.call));
      if (picture) return setAltFor(picture);
    }
    say('That one is made by code, so it has no box to fill in. Its words go in the Typst view.', 'neutral');
  }, [fixing, doc, file, visual, shown, text, say]);

  /** What is being dragged out of the writing. */
  const dragged = useRef<{ from: number; to: number } | null>(null);
  /** A picture just put in a slot, to ask for its alt text once it is drawn. */
  const altWanted = useRef<string | null>(null);
  useEffect(() => {
    if (altWanted.current === null || !shown) return;
    const path = `/${altWanted.current}`;
    const added = [...bare].reverse().find((p) => p.path === path);
    if (!added) return;
    altWanted.current = null;
    setAltFor(added);
  }, [shown, bare]);
  const slotActions = useMemo<SlotActions>(() => {
    const labelOf = (name: string) => shown?.view.slots?.find((s) => s.name === name)?.label ?? name;
    const put = async (e: Edit, done: string) => {
      const refused = pane.current ? await pane.current.apply(e, true) : 'Nothing was added: the writing was not on screen. Choose Visual, then try again.';
      say(refused ?? done, refused ? 'danger' : 'success');
      return !refused;
    };
    const move = (name: string, range: { from: number; to: number } | null | undefined) => {
      if (!range) return say('Select the writing to move first.', 'neutral');
      void put({ op: 'moveToSlot', ...range, name }, `Moved to ${labelOf(name)}.`);
    };
    const place = async (name: string, file: string) => {
      altWanted.current = file;
      if (!(await put({ op: 'pictureToSlot', name, file }, `Added ${file.split('/').pop()} to ${labelOf(name)}.`))) {
        altWanted.current = null;
        takeBack(file);
      }
    };
    const failed = (e: unknown) => say(e instanceof Error ? e.message : String(e), 'danger');
    return {
      open: openSlot,
      move: (name) => move(name, pane.current?.selected()),
      ...(backend.addPicture ? { picture: (name: string) => void backend.addPicture!().then((f) => (f ? place(name, f) : undefined)).catch(failed) } : {}),
      drop: (name, data) => {
        if (dragged.current) {
          move(name, dragged.current);
          dragged.current = null;
          return;
        }
        // What was dropped can be read only now, not after the first wait.
        const files = [...data.files];
        const words = data.getData('text/plain');
        void (async () => {
          for (const f of files) {
            if (/\.(txt|text)$/i.test(f.name)) await put({ op: 'textToSlot', name, text: await wordsIn(f) }, `Added the text of ${f.name} to ${labelOf(name)}.`);
            else if (backend.addDropped) await place(name, await backend.addDropped('picture', f));
          }
          if (files.length === 0 && words.trim()) await put({ op: 'textToSlot', name, text: words }, `Added to ${labelOf(name)}.`);
        })().catch(failed);
      },
    };
  }, [shown, say, openSlot, backend, takeBack]);
  /** The pictures in what was copied from Word or a web page (issue #555). */
  const onPastedFiles = useCallback(
    async (files: File[]) => {
      const paths: (string | null)[] = [];
      for (const f of files) paths.push((await backend.addDropped?.('picture', f).catch(() => null)) ?? null);
      return { paths, done: () => new Set(paths).forEach(takeBack) };
    },
    [backend, takeBack],
  );
  /** Files dropped on the window go in one after another, each after the dialog of the one before (#187). */
  const taking = useRef<Promise<void>>(Promise.resolve());
  const takeFiles = useCallback<TakeFiles>(
    (files, at) => {
      if (!pane.current || !backend.addDropped) return say('Files go into the writing. Choose Visual, then drop it again.', 'neutral');
      const closed = () => new Promise<void>((done) => (afterDialog.current = done));
      let spot = at === null ? null : { at, source: pane.current.source() };
      taking.current = taking.current.then(async () => {
        const pictures = files.filter((f) => dropKind(f.name) === 'picture');
        for (const f of files) {
          // Several pictures go in together, with the first of them (#514).
          const together = pictures.length > 1 && pictures.includes(f);
          if (together && f !== pictures[0]) continue;
          // Where it fell, on the same words if someone wrote meanwhile.
          const here = () => (spot && pane.current ? movedWith(spot.source, pane.current.source(), { from: spot.at, to: spot.at }).from : pane.current?.selection()?.to);
          let start: string | undefined;
          if (here() === undefined) return say('Put the cursor in some text first, then drop it again.', 'neutral');
          try {
            const kind = dropKind(f.name);
            // Until its dialog is drawn, an assistant leaves the text alone.
            choosing.current = true;
            if (kind === 'picture') {
              if (pictures.length > MOST_PICTURES) say(`Quoin adds ${MOST_PICTURES} pictures at a time, so it left out the last ${pictures.length - MOST_PICTURES}.`, 'neutral');
              const paths: string[] = [];
              try {
                for (const p of together ? pictures.slice(0, MOST_PICTURES) : [f]) paths.push(await backend.addDropped!(kind, p));
              } catch (e) {
                paths.forEach(takeBack);
                throw e;
              }
              // The same picture twice is one file.
              const each = [...new Set(paths)];
              const as = await asPicture(each).catch((e: unknown) => {
                each.forEach(takeBack);
                throw e;
              });
              setAddRefused(null);
              holding.current = true;
              setAdding({ kind: as, at: here() ?? 0, path: each[0]!, ...(each.length > 1 ? { paths: each } : {}) });
              start = pane.current?.source();
              await closed();
            } else if (kind === 'data') {
              const path = await backend.addDropped!(kind, f);
              addedData.current.push(path);
              setDataFile(path);
              const from = here() ?? 0;
              holding.current = true;
              setAskedAt({ from, to: from, block: null });
              setAsking('data');
              start = pane.current?.source();
              await closed();
            } else if (kind === 'bibliography') {
              const path = await backend.addDropped!(kind, f);
              readBibliography();
              say(`Added ${path}. Choose Citation to cite from it.`, 'success');
            } else if (kind === 'text') {
              const words = await wordsIn(f);
              start = pane.current?.source();
              const why = await pane.current?.apply({ op: 'pasteText', at: here() ?? 0, text: words }, true);
              if (why) say(why, 'danger');
            }
            // The next goes after what this one put in, if it put anything.
            if (start !== undefined && pane.current?.source() !== start) spot = null;
          } catch (e) {
            say(e instanceof Error ? e.message : String(e), 'danger');
          } finally {
            choosing.current = false;
          }
        }
      });
    },
    [backend, say, readBibliography, takeBack],
  );
  useEffect(() => {
    if (!drops) return;
    drops.current = takeFiles;
    return () => {
      drops.current = null;
    };
  }, [drops, takeFiles]);
  const onDrag = useCallback((range: { from: number; to: number } | null) => {
    dragged.current = range;
  }, []);

  // Basic shows one view at any window size: Pages swaps the writing for
  // the pages exactly as they print, and back. Expert keeps them side by side.
  const turns = expert && narrow;
  const pagesOnly = turns ? narrowPages : !expert && layout.preview !== 'hidden';
  const leave = useRef(toWriting);
  leave.current = toWriting;
  useEffect(() => {
    onPages?.(() => (pagesOnly ? () => leave.current() : null));
    return () => onPages?.(() => null);
  }, [onPages, pagesOnly]);
  // Asked for from the message after an import. It is done in the writing.
  const inWriting = visual && !pagesOnly;
  const writingHere = inWriting && shown?.file === file;
  const toVisual = useRef(turnTo);
  toVisual.current = turnTo;
  useEffect(() => {
    if (!tidy) return;
    if (!inWriting) return toVisual.current('visual');
    if (!writingHere) return;
    onTidy?.();
    void tidyNow.current();
  }, [tidy, inWriting, writingHere, onTidy]);
  /** The place on the pages last pointed at or gone to, while they are in front of the writing. */
  const [pagesAt, setPagesAt] = useState<{ file: string; offset: number } | null>(null);
  useEffect(() => setPagesAt(null), [pagesOnly]);
  /** Where the cursor goes when the writing comes back in place of the pages. */
  const leftAt = useRef<{ file: string; offset: number; /** The text it is a place in. */ text?: string } | null>(null);

  const follow = useCallback(
    (target: Target | null) => {
      if (!target) return;
      // The writing is behind the pages, so the cursor waits there.
      if (target.kind === 'source' && pagesOnly) {
        leftAt.current = { ...target, ...(target.file === file ? { text } : {}) };
        setPagesAt(target);
        if (target.file === file) caretAt(target.offset);
        else void openFile(target.file);
        return;
      }
      if (target.kind === 'slot') openSlot(target.name);
      else if (target.kind === 'source') void select(target.file, target.offset, target.offset);
      else if (target.kind === 'page') document.querySelector(`[data-page="${target.page}"]`)?.scrollIntoView({ block: 'start' });
      else say(`That is a link to ${target.url}.`);
    },
    [select, say, openSlot, pagesOnly, file, text, caretAt, openFile],
  );

  /** Goes to the first words on a page, from 1 (issue #386). */
  const goToPage = async (page: number) => {
    const start = await backend.pageStart?.(page - 1).catch(() => null);
    if (!start) return say(`Page ${page} has no writing to go to.`);
    if (pagesOnly) return follow({ kind: 'source', ...start });
    await select(start.file, start.offset, start.offset, 'top');
    // The box of Typst says nothing of a cursor it is given.
    if (!visual && start.file === file) caretAt(start.offset);
  };
  const canGoToPage = pages.length > 0;

  headingActs.current.go = (h) => {
    const at = startOf(h, outlined.current);
    if (pagesOnly) follow({ kind: 'source', file: h.file, offset: at });
    else void select(h.file, at, at, 'top');
  };
  /** The heading in `list` that the cursor is under, in the writing or on the pages. */
  const headingIn = (list: readonly Listed[]) =>
    pagesOnly && pagesAt?.file === file ? list.findLastIndex((h) => h.file === file && startOf(h, outlined.current) <= pagesAt.offset) : headingAt(list, file, place?.after ?? place?.index ?? null);

  const onPoint = useCallback(
    (p: PagePoint) => void backend.jumpFromClick(p.page, p.x, p.y).then(follow, () => {}),
    [backend, follow],
  );

  const writeAt = useCallback(
    (f: string, at: number) => {
      // In a narrow window the pages are in front of the writing (#132).
      setNarrowPages(false);
      leftAt.current = { file: f, offset: at };
      void select(f, at, at);
    },
    [select],
  );
  const sayPlain = useCallback((words: string) => say(words), [say]);
  const arrange = useArrange({ backend, textOf, file, text, pages, frames, stale, expert, docRoot: doc?.root ?? null, files: doc?.files ?? NO_FILES, diskChanges, onView, onWrite: writeAt, say: sayPlain });

  const pageKey = useRef('');
  pageKey.current = canGoToPage ? (shortcuts?.['go-to-page'] ?? 'Mod+G') : '';
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!matches(e, pageKey.current) || document.querySelector('[role=dialog]')) return;
      e.preventDefault();
      setAskingPage(true);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(matches(e, findKey.current) || (replaceKey.current && matches(e, replaceKey.current))) || !pane.current) return;
      e.preventDefault();
      setFinding(true);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  /** What Find anything offers in the writing now, for a right-click (issue #460). */
  const commandsNow = useRef<() => Command[]>(() => []);

  // The view that had the keyboard goes when they swap, so the one that
  // takes its place gets it, the writing with its cursor where it was (#168).
  const swapped = useRef(pagesOnly);
  useEffect(() => {
    if (swapped.current === pagesOnly) return;
    swapped.current = pagesOnly;
    const now = document.activeElement;
    const loose = !now || now === document.body || now.closest('[data-palette]') !== null;
    if (pagesOnly) {
      leftAt.current = caretWas.current && { ...caretWas.current, text };
      if (loose) box.current?.querySelector<HTMLElement>('[data-pages]')?.focus({ preventScroll: true });
      return;
    }
    const was = leftAt.current?.file === file ? leftAt.current : null;
    // An assistant, or a change on disk, may have moved the words meanwhile.
    const at = was && (was.text === undefined ? was.offset : movedWith(was.text, text, { from: was.offset, to: was.offset }).from);
    if (visual) {
      if (at !== null) pane.current?.reveal(at, loose ? undefined : 'quiet');
      else if (loose) pane.current?.focus();
    } else if (loose) {
      if (at !== null && file) void select(file, at, at);
      else editor.current?.focus();
    }
  }, [pagesOnly, file, visual, select, text]);

  /** What was chosen in Find anything over the pages. It is for the writing, which comes back first with its cursor (issue #481). */
  const awaited = useRef<string | null>(null);
  useEffect(() => {
    const title = awaited.current;
    if (pagesOnly || !title || !pane.current) return;
    awaited.current = null;
    commandsNow.current().find((c) => c.title === title)?.run();
  }, [pagesOnly, shown]);

  // A document opens ready to be typed in, unless someone is already busy
  // with something else in the window.
  const greeted = useRef(false);
  const ready = !pagesOnly && file !== null && (!visual || shown?.file === file);
  useEffect(() => {
    if (greeted.current || !ready) return;
    const wait = setTimeout(() => {
      greeted.current = true;
      if (document.activeElement !== document.body || document.querySelector('[role="dialog"], [role="alertdialog"]')) return;
      if (pane.current) pane.current.focus();
      else editor.current?.focus({ preventScroll: true });
    });
    return () => clearTimeout(wait);
  }, [ready]);

  useEffect(() => places.current.clear(), [root]);
  // A file chosen by its name opens where it was left, ready to go on in.
  useEffect(() => {
    followVisits((target) => {
      if (target === file) return pagesOnly ? undefined : pane.current ? pane.current.focus() : editor.current?.focus();
      const was = places.current.get(target);
      // The writing is behind the pages, and opens without them being left.
      if (pagesOnly) return void openFile(target);
      if (!was) return void openChapter(target);
      void textOf(target)
        .then((source) => movedWith(was.text, source, { from: was.offset, to: was.offset }).from, () => 0)
        .then((at) => select(target, at, at));
    });
    return () => followVisits(null);
  }, [followVisits, file, pagesOnly, openFile, openChapter, textOf, select]);

  // Tab leaves the writing, as it leaves any box, so nobody is stuck in it.
  // Someone who pressed it out of habit and types on finds the words go
  // where they were going, not nowhere (#172). So does someone who types with
  // a button pressed last: left to itself, WebKit on Linux puts the letter
  // where it last drew the cursor, which may be another paragraph (#213).
  // With the keyboard nowhere at all, as a dialog can leave it, the writing
  // is the only place the words can be meant for.
  const tabbedOut = useRef(false);
  const toldOfTab = useRef(false);
  const onTabOut = useCallback(
    (back: boolean) => {
      tabbedOut.current = true;
      if (toldOfTab.current) return;
      toldOfTab.current = true;
      say(`${back ? 'Shift+Tab' : 'Tab'} moved on from the writing. Type, or press ${back ? 'Tab' : 'Shift+Tab'}, to go back to it.`);
    },
    [say],
  );
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const pressed = document.activeElement?.matches('button') && selectionInWriting();
      const nowhere = document.activeElement === document.body;
      if (!(tabbedOut.current || pressed || nowhere) || !pane.current || e.defaultPrevented || e.isComposing) return;
      // A space presses a button or turns a page, so it is not typing here.
      if (e.key.length !== 1 || e.key === ' ' || e.ctrlKey || e.metaKey || e.altKey) return;
      const on = e.target instanceof Element ? e.target : null;
      if (on?.closest('input, textarea, select, [role="dialog"], [role="menu"], [role="listbox"]')) return;
      // A picture's own button is inside the writing and takes no words.
      if (on?.closest('[contenteditable]')?.getAttribute('contenteditable') === 'true') return;
      // Given the keyboard now, the writing takes this very letter.
      pane.current.focus();
    };
    const onFocus = (e: FocusEvent) => {
      if (e.target instanceof Element && e.target.matches('.ProseMirror')) tabbedOut.current = false;
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('focusin', onFocus);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('focusin', onFocus);
    };
  }, []);

  /** What was pressed last. On Linux the event itself says the same of the Menu key as of the mouse. */
  const lastPressed = useRef({ byKey: false });

  /** Whether the lines to write on go after words such as "Name:", where one is meant (issue #484). */
  const asksOne = useMemo(
    () => adding?.kind === 'blanks' && !!shown && new TextDecoder().decode(new TextEncoder().encode(shown.view.source).slice(0, adding.at)).trimEnd().endsWith(':'),
    [adding, shown],
  );

  if (!doc || !file) return null;
  const hasLook = doc.files.includes(LOOK_FILE);
  const writing = visual && !pagesOnly;
  // Versions need the shell, and the template editor a template, so without
  // them their panels have no place.
  const has = (p: PanelId) => (p !== 'versions' || versions !== undefined) && (p !== 'template' || hasLook);
  const beside = (side: 'start' | 'end') => panelsAt(layout, side).filter((p) => has(p) && (!turns || p !== 'preview'));
  // The template editor changes the pages, so it stays beside them, and
  // the accessibility check is about them.
  const beyond = (side: 'start' | 'end') => panelsAt(layout, side).filter((p) => (p === 'template' && hasLook) || p === 'check');
  const all: (PanelId | 'source')[] = pagesOnly ? [...beyond('start'), 'preview', ...(expert && versions?.shown ? (['versions'] as const) : []), ...beyond('end')] : [...beside('start'), 'source', ...beside('end')];
  // Beside the writing there is no room for them in a narrow window (#298).
  const under = narrow && all.includes('comments');
  const columns = under ? all.filter((c) => c !== 'comments') : all;
  const openComments = comments.placed.filter((p) => !p.thread.resolved).length + comments.elsewhere.length;
  const commentsPanel = () => (
    <CommentsPanel
      comments={comments}
      onShow={(from, to) => void select(file, byteOffset(text, from), byteOffset(text, to))}
      nameOf={nameOf}
      onOpen={(t) => void openThread(t)}
      onClose={
        onCloseComments &&
        (() => {
          onCloseComments();
          focusWriting();
        })
      }
    />
  );
  const pagesShown = turns ? narrowPages : layout.preview !== 'hidden';
  const showPages = () => (turns ? setNarrowPages(true) : onTogglePreview?.());
  const toggleTemplate = () => {
    // Its changes can only be seen on the pages, so opening it shows them.
    if (layout.template === 'hidden' && !pagesShown) showPages();
    onToggleTemplate?.();
  };
  // Basic calls the document by its name, and a chapter by its heading, or
  // its file's name where it has none (#173, #212).
  const first = shown?.file === file ? shown.view.blocks.find((b) => b.kind.type === 'heading') : undefined;
  const heading = first && wordsOf(first.inlines.filter((i) => i.type !== 'label')).trim();
  const named = fileNames(doc, titles);
  const nameOf = (f: string) => (expert ? f : f === file && f !== doc.main && heading ? heading : named(f));
  const title = nameOf(file);
  const errors = diagnostics.filter((d) => d.severity === 'error');
  /** The page the cursor is on, from 1. */
  const pageNow = (carets[0]?.page ?? -1) + 1;
  const warnings = diagnostics.filter((d) => d.severity === 'warning');

  /** What can be done to the table or frame the cursor is in. */
  const tools = !writing ? null : place?.role === 'part' && place.frame?.callee === 'quote' && shown ? (
    <QuoteTools from={quotationSource(shown.view, place.index)} block={place.index} apply={(e) => pane.current?.apply(e, true) ?? Promise.resolve('The visual editor is not open.')} />
  ) : place?.role === 'part' && place.frame && !place.frame.side ? (
    <FrameTools frame={place.frame} apply={(e) => pane.current?.apply(e, true) ?? Promise.resolve('The visual editor is not open.')} />
  ) : place?.role === 'cell' && place.cell && place.cells ? (
    <CellsTools cell={place.cell} block={place.cells} apply={(e) => pane.current?.apply(e)} ask={ask} />
  ) : place?.role === 'cell' && place.cell ? (
    <TableTools cell={place.cell} fromRight={isFromRight(written)} apply={(e) => pane.current?.apply(e)} addUp={() => void addUp()} multiply={() => void multiply()} ask={ask} />
  ) : null;

  const styles = shown?.view.styles;
  const tip = (name: string, command: ShortcutCommand) => `${name} (${keysOf(command).join('+')})`;
  /** Bold and Italic come first, showing whether the cursor is in them (#123). The tools with the highest numbers go under More first. */
  const writingTools: (Tool | false | undefined)[] = [
    { id: 'bold', node: (
        <Button variant="quiet" aria-pressed={place?.marks?.includes('strong') ?? false} onClick={() => pane.current?.toggleMark('strong')} aria-keyshortcuts="Control+B Meta+B" title={tip('Bold', 'bold')}>
          <span className="font-bold">Bold</span>
        </Button>
      ) },
    { id: 'italic', node: (
        <Button variant="quiet" aria-pressed={place?.marks?.includes('emph') ?? false} onClick={() => pane.current?.toggleMark('emph')} aria-keyshortcuts="Control+I Meta+I" title={tip('Italic', 'italic')}>
          <span className="italic">Italic</span>
        </Button>
      ) },
    onBar('underline') && { id: 'underline', group: 'Words', fold: 1, node: (
        <Button variant="quiet" aria-pressed={place?.marks?.includes('underline') ?? false} onClick={() => pane.current?.toggleMark('underline')} aria-keyshortcuts="Control+U Meta+U" title={tip('Underline', 'underline')}>
          <span className="underline">Underline</span>
        </Button>
      ) },
    onBar('highlight') && { id: 'highlight', group: 'Words', fold: 11, node: (
        <Button variant="quiet" aria-pressed={place?.marks?.includes('highlight') ?? false} onClick={() => pane.current?.toggleMark('highlight')} aria-keyshortcuts="Control+Shift+H Meta+Shift+H" title={tip('Highlight', 'highlight')}>
          <mark className="px-0.5">Highlight</mark>
        </Button>
      ) },
    onBar('strike') && { id: 'strike', group: 'Words', fold: 11, node: (
        <Button variant="quiet" aria-pressed={place?.marks?.includes('strike') ?? false} onClick={() => pane.current?.toggleMark('strike')} aria-keyshortcuts="Control+Shift+X Meta+Shift+X" title={tip('Strikethrough', 'strike')}>
          <s>Strikethrough</s>
        </Button>
      ) },
    onBar('superscript') && { id: 'superscript', group: 'Words', fold: 17, node: (
        <Button variant="quiet" aria-label="Superscript" aria-pressed={place?.marks?.includes('super') ?? false} onClick={() => pane.current?.toggleMark('super')} aria-keyshortcuts="Control+Shift+P Meta+Shift+P" title={tip('Superscript', 'superscript')}>
          <span aria-hidden>
            x<sup>2</sup>
          </span>
        </Button>
      ) },
    onBar('subscript') && { id: 'subscript', group: 'Words', fold: 18, node: (
        <Button variant="quiet" aria-label="Subscript" aria-pressed={place?.marks?.includes('sub') ?? false} onClick={() => pane.current?.toggleMark('sub')} aria-keyshortcuts="Control+Shift+B Meta+Shift+B" title={tip('Subscript', 'subscript')}>
          <span aria-hidden>
            x<sub>2</sub>
          </span>
        </Button>
      ) },
    onBar('size') && { id: 'size', group: 'Words', fold: Infinity, node: (
        <Button variant="quiet" onClick={() => ask('size')}>
          Size
        </Button>
      ) },
    expert && onBar('colour') && { id: 'colour', group: 'Words', fold: Infinity, node: (
        <Button variant="quiet" onClick={() => ask('colour')}>
          Text colour
        </Button>
      ) },
    expert && backend.saveStyle && onBar('styles') && { id: 'own-styles', group: 'Words', fold: Infinity, node: (
        <Button variant="quiet" onClick={() => ask('style')}>
          Styles
        </Button>
      ) },
    onBar('quotation') && { id: 'quotation', group: 'Paragraph', fold: 10, node: (
        <Button variant="quiet" aria-pressed={place?.frame?.callee === 'quote'} onClick={() => pane.current?.toggleQuotation()} aria-keyshortcuts="Control+Shift+9 Meta+Shift+9" title={tip('Quotation', 'quotation')}>
          Quotation
        </Button>
      ) },
    ...(['center', far] as const).map(
      (side) =>
        onBar(side === 'center' ? side : 'right') && { id: side, group: 'Paragraph', fold: 12, node: (
            <Button variant="quiet" aria-pressed={place?.side === side} onClick={() => putSide(side)} title={side === 'center' ? 'Set the paragraph in the middle, or back' : `Set the paragraph on the ${side}, or back`}>
              {side === 'center' ? 'Centre' : side === 'left' ? 'Left' : 'Right'}
            </Button>
          ) },
    ),
    { id: 'rule', node: <span aria-hidden="true" className="mx-1 h-5 w-px bg-divider" /> },
    onBar('picture') && backend.addPicture && { id: 'picture', group: 'Add', fold: 2, node: (
        <Button variant="quiet" onClick={() => void add('picture')}>
          Picture
        </Button>
      ) },
    onBar('table') && { id: 'table', group: 'Add', fold: 3, node: (
        <Button variant="quiet" onClick={() => void add('table')}>
          Table
        </Button>
      ) },
    onBar('contents') && { id: 'contents', group: 'Add', fold: 14, node: (
        <Button variant="quiet" onClick={addContents}>
          Contents
        </Button>
      ) },
    expert && onBar('index') && { id: 'index', group: 'Add', fold: Infinity, node: (
        <Button variant="quiet" onClick={() => ask('entry')} title="Mark a word for the index or the glossary">
          Index
        </Button>
      ) },
    onBar('pagebreak') && { id: 'pagebreak', group: 'Add', fold: 9, node: (
        <Button variant="quiet" onClick={addPageBreak} aria-keyshortcuts="Control+Enter Meta+Enter" title={`Page break (${pageBreakKeys().join('+')})`}>
          Page break
        </Button>
      ) },
    onBar('chapter') && backend.chapters && { id: 'chapter', group: 'Add', fold: 15, node: (
        <Button variant="quiet" onClick={addChapter}>
          Chapter
        </Button>
      ) },
    onBar('move') && { id: 'move', group: 'Arrange', fold: 20, node: (
        <>
          {[true, false].map((up) => (
            <Button key={String(up)} variant="quiet" onClick={() => pane.current?.move(up)} title={`Move the paragraph, picture or chapter ${up ? 'up' : 'down'} (${moveKeys(up).join('+')})`}>
              {up ? 'Move up' : 'Move down'}
            </Button>
          ))}
        </>
      ) },
    onBar('footnote') && { id: 'footnote', group: 'Add', fold: 6, node: (
        <Button variant="quiet" onClick={() => ask('footnote')} aria-keyshortcuts="Control+Alt+F Meta+Alt+F" title={tip('Footnote', 'footnote')}>
          Footnote
        </Button>
      ) },
    onBar('reference') && { id: 'reference', group: 'Add', fold: 12, node: (
        <Button variant="quiet" onClick={() => ask('reference')} aria-keyshortcuts="Control+Alt+R Meta+Alt+R" title={tip('Cross-reference', 'reference')}>
          Cross-reference
        </Button>
      ) },
    onBar('citation') && { id: 'citation', group: 'Add', fold: 7, node: (
        <Button variant="quiet" onClick={() => ask('citation')} aria-keyshortcuts="Control+Alt+C Meta+Alt+C" title={tip('Citation', 'citation')}>
          Citation
        </Button>
      ) },
    onBar('math') && { id: 'math', group: 'Add', fold: 13, node: (
        <Button variant="quiet" onClick={() => ask('math')} aria-keyshortcuts="Control+Alt+M Meta+Alt+M" title={tip('Equation', 'math')}>
          Equation
        </Button>
      ) },
    backend.data && onBar('data') && { id: 'data', group: 'Add', fold: 16, node: (
        <Button variant="quiet" onClick={() => ask('data')}>
          Data
        </Button>
      ) },
    onBar('link') && { id: 'link', group: 'Add', fold: 4, node: (
        <Button variant="quiet" onClick={() => ask('link')} aria-keyshortcuts="Control+Alt+L Meta+Alt+L" title={tip('Link', 'link')}>
          {place?.link ? 'Change link' : 'Link'}
        </Button>
      ) },
    onBar('symbol') && { id: 'symbol', group: 'Add', fold: 17, node: (
        <Button variant="quiet" onClick={() => ask('symbol')} title="A character that has no key, such as ° or é">
          Special character
        </Button>
      ) },
    onBar('comment') && { id: 'comment', group: 'Add', fold: 5, node: (
        <Button variant="quiet" onClick={() => ask('comment')} aria-keyshortcuts="Control+Alt+K Meta+Alt+K" title={tip('Comment', 'comment')}>
          Comment
        </Button>
      ) },
    onBar('name') && { id: 'name', group: 'Add', fold: 19, node: (
        <Button variant="quiet" onClick={() => ask('name')} disabled={!naming} title={naming ? undefined : 'Put the cursor in a heading, caption or table that has no name yet.'}>
          Name it
        </Button>
      ) },
    onBar('snippet') && snippets.some((sn) => sn.text) && { id: 'snippet', group: 'Add', fold: 11, node: (
        <Button
          variant="quiet"
          onClick={() => {
            pane.current?.focus();
            setChoosingSnippet(true);
          }}
        >
          Snippet
        </Button>
      ) },
    counting !== null && { id: 'counting', node: <ListTools form={counting.form} choose={countAs} startFrom={() => ask('number')} /> },
    onBar('styles') && styles && (styles.paragraph.length > 0 || styles.character.length > 0) && { id: 'styles', group: 'Words', fold: 8, node: (
        <>
          <span aria-hidden className="mx-1 h-5 w-px bg-divider" />
          <StyleTools
            styles={styles}
            place={place}
            selection={() => pane.current?.selection() ?? null}
            setStyle={(style) => {
              void putStyle(style);
              focusWriting();
            }}
            apply={(e) => {
              void pane.current?.apply(e);
              focusWriting();
            }}
          />
        </>
      ) },
  ];

  // The same tools for Find anything (#299), also those a preset leaves off
  // the bar. Each waits for the palette to close and the writing to have the
  // keyboard, as after a click.
  const asCommands = (): Command[] => {
    const mark = (name: 'strong' | 'emph' | 'underline' | 'highlight' | 'strike' | 'super' | 'sub') => () => pane.current?.toggleMark(name);
    const under = pagesOnly ? undefined : outline[headingIn(outline)];
    const section = under && under.file === file && under.block >= 0 && under;
    const unnumbered = section && view?.blocks.find((b) => b.index === section.block)?.unnumbered;
    /** Its name, the words it answers to, what it does, its keys, and a line beside its name. */
    type Entry = [title: string, words: string, run: () => unknown, keys?: ShortcutCommand | string[], detail?: string];
    const cell = place?.role === 'cell' ? place.cell : undefined;
    const line = place && place.index >= 0 && !place.title && (place.role === 'block' || (place.role === 'part' && !!place.side)) ? place.kind.type : undefined;
    const inLines = line === 'paragraph' && (place?.several || place?.tabbed);
    const inOrder = line === 'paragraph' ? place?.several && 'paragraphs' : line?.endsWith('_item') && 'list';
    const onPicture = thing === 'Picture' || (place?.picture !== undefined && thing === 'Caption');
    /** Does `run` with the picture that is selected, or whose caption the cursor is in. */
    const withPicture = (run: (picture: Picture) => void) => () => {
      const picture = pane.current?.picture();
      if (picture) run(picture);
      else say('Click a picture first.');
    };
    // A box goes round all that is selected, or the whole list or table (issue #454).
    const whole =
      !place || place.index < 0 || place.title || place.promptLevel ? null
      : place.several ? 'what is selected'
      : place.role === 'part' ? (place.side ? 'the paragraph' : null)
      : place.role === 'cell' ? 'the table'
      : place.role === 'caption' ? (place.picture ? 'the picture' : 'the table')
      : place.kind.type === 'heading' ? 'the heading'
      : place.kind.type === 'paragraph' ? 'the paragraph'
      : place.kind.type.endsWith('_item') ? 'the list'
      : null;
    const boxable = place?.box !== undefined || place?.style === BOXED.name ? null : whole;
    // Typst never parts a heading from what is under it, nor breaks a picture (issue #455).
    const gathered = place?.role === 'caption' || place?.role === 'part' || (!place?.several && place?.kind.type === 'heading') ? null : whole;
    const keepable = place?.kept ? null : gathered;
    const pageColumns = Number(shown?.view.settings?.columns ?? rest?.main?.settings?.columns ?? 1);
    // A page that is all in columns has them already.
    const splittable = pageColumns > 1 || place?.columns ? null : gathered;
    const split = (count: number) => () => void pane.current?.putInColumns(count).then((why) => why && say(why, 'danger'));
    const keep = (on: boolean) => () => void pane.current?.keepTogether(on).then((why) => why && say(why, 'danger'));
    const counted = shown?.view.counts && sayWords(shown.view.counts, rest, file === doc.main, chosenWords, limit);
    const inItem = place !== null && isItem((place.cell && place.line) || place.kind);
    const lettered = shown !== null && hasAppendices(shown.view);
    const list: (Entry | false | undefined)[] = [
      ['Bold', 'strong heavy', mark('strong'), 'bold'],
      ['Italic', 'emphasis slanted', mark('emph'), 'italic'],
      ['Underline', 'line under', mark('underline'), 'underline'],
      ['Highlight', 'marker yellow colour color behind words background', mark('highlight'), 'highlight'],
      ['Strikethrough', 'cross out', mark('strike'), 'strike'],
      ['Superscript', 'raised power', mark('super'), 'superscript'],
      ['Subscript', 'lowered chemical chemistry h2o co2', mark('sub'), 'subscript'],
      ['Change capitals', 'case upper lower small letters shift f3', () => pane.current?.changeCase('next'), 'capitals'],
      ['All in capitals', 'change upper case uppercase block letters', () => pane.current?.changeCase('upper')],
      ['All in small letters', 'change lower case lowercase', () => pane.current?.changeCase('lower')],
      ['A capital for each word', 'change title case capitalise', () => pane.current?.changeCase('words')],
      ['A capital for each sentence', 'change sentence case', () => pane.current?.changeCase('sentences')],
      ['Take the formatting off', 'clear remove plain text normal no bold italic colour color', () => pane.current?.makePlain(), PLAIN_KEYS],
      ['Copy the look of these words', 'format painter copy formatting style paintbrush brush same', () => pane.current?.copyLook(), 'copy-look'],
      ['Give these words the look you copied', 'format painter paste formatting style apply match same', () => pane.current?.giveLook(), 'give-look'],
      ['Text colour…', 'color font red color of the words', () => ask('colour')],
      ['Size of the words…', 'font size bigger larger smaller text size grow shrink big small', () => ask('size')],
      ['Language of the words…', 'foreign other another language proofing spelling check ignore skip no welsh french latin german spanish italian greek', () => ask('language')],
      ['Make the words larger', 'font size bigger grow increase text size big', () => pane.current?.resize(true), 'larger'],
      ['Make the words smaller', 'font size shrink decrease text size small', () => pane.current?.resize(false), 'smaller'],
      backend.saveStyle && boxable !== null && [`Put ${boxable} in a box`, 'text box callout panel frame border shading shaded background colour color key message note tip warning sidebar side bar aside', () => putReady(BOXED)],
      place?.box !== undefined && !place.style && ['Take the box off', 'text box callout remove plain shading background', () => putStyle(null)],
      keepable !== null && [`Keep ${keepable} on one page`, 'together keep with next keep lines together page break inside split across pages avoid widow orphan', keep(true)],
      place?.kept && ['Let it run over two pages', 'keep together on one page remove split break', keep(false)],
      splittable !== null && [`Put ${splittable} in two columns`, 'columns part of the page newsletter newspaper side by side text beside next to ingredients split halves', split(2)],
      splittable !== null && [`Put ${splittable} in three columns`, 'columns part of the page newsletter newspaper side by side text split thirds', split(3)],
      place?.columns === 2 && ['Make these columns three', 'in three columns part of the page change number of more', split(3)],
      place?.columns === 3 && ['Make these columns two', 'in two columns part of the page change number of fewer', split(2)],
      Boolean(place?.columns) && ['Take this out of its columns', 'columns remove part of the page one column back plain full width', split(0)],
      place?.style === BOXED.name && ['Take the paragraph out of its box', 'text box callout remove plain shading background', () => putStyle(null)],
      backend.saveStyle && styleable && place.style !== HUNG.name && ['Set in the lines after the first', 'hanging indent paragraph references', () => putReady(HUNG)],
      place?.style === HUNG.name && ['Take the hanging indent off', 'lines after the first remove plain', () => putStyle(null)],
      backend.saveStyle && ['Styles of your own…', 'make new style change font size colour color box shading callout named modify change', () => ask('style')],
      ...(styleable ? (shown?.view.styles?.paragraph ?? []) : [])
        .filter((s) => s.name !== place?.style && s.name !== BOXED.name && s.name !== HUNG.name)
        .map((s): Entry => [`Style: ${s.label}`, 'give the paragraph this style use apply', () => putStyle(s.name)]),
      ...KINDS.filter((k) => (inCell ? IN_CELLS.includes(k.id) : titled || k.id !== 'title')).map((k): Entry => [k.label, KIND_WORDS[k.id] ?? '', () => pane.current?.setKind(k.kind), k.id === 'paragraph' ? 'plain' : k.id === 'h1' ? 'heading-1' : k.id === 'h2' ? 'heading-2' : k.id === 'h3' ? 'heading-3' : undefined]),
      ['Quotation', 'quote block indent pull quote epigraph', () => pane.current?.toggleQuotation(), 'quotation'],
      ['Centre the paragraph', 'center middle align heading headings', () => putSide('center')],
      [`Set the paragraph on the ${far}`, 'align', () => putSide(far)],
      place?.side && ['Put the paragraph back where it was', `align ${far === 'left' ? 'right' : 'left'} normal`, () => putSide(place.side!)],
      backend.addPicture && ['Add a picture…', 'image photo figure caption logo insert screenshot scan drawing from the web several pictures photos at once album gallery grid collage', () => add('picture')],
      place?.picture?.joins && ['Put the picture beside the one above', 'side by side next to row together images', () => rowEdit({ op: 'putBeside', block: place.picture!.block })],
      place?.picture && place.picture.nth > 0 && [`Move the picture ${far === 'left' ? 'right' : 'left'} in its row`, 'side by side swap order before images', () => rowEdit({ op: 'changeRow', from: place.picture!.call.start, to: place.picture!.call.end, change: 'left' })],
      place?.picture && place.picture.of > 1 && ['Take the picture out of its row', 'side by side apart alone separate images', () => rowEdit({ op: 'changeRow', from: place.picture!.call.start, to: place.picture!.call.end, change: 'out' })],
      place?.picture && place.picture.of > 1 && ['Give the row of pictures one caption', 'share together subfigures parts letters a b under', () => rowEdit({ op: 'oneCaption', block: place.picture!.block, on: true })],
      place?.shared && ['Give each picture its own caption', 'separate apart subfigures parts letters number', () => rowEdit({ op: 'oneCaption', block: place.index, on: false })],
      place?.cell?.bare && ['Add a caption to the table', 'words number figure title under', () => rowEdit({ op: 'addCaption', from: place.cell!.table.start, to: place.cell!.table.end })],
      ...(cell && place?.cells ? cellsChanges(cell, place.cells).filter((c) => !c.not) : []).map((c): Entry => [c.name, `table selected ${c.words}`, () => rowEdit({ op: 'changeCells', from: cell!.table.start, to: cell!.table.end, block: place!.cells!, change: c.id })]),
      ...(cell && !place?.cells ? tableChanges(cell, isFromRight(written)).filter((c) => !c.not) : []).map((c): Entry => [c.name, `table ${c.words}`, () => rowEdit({ op: 'changeTable', from: cell!.table.start, to: cell!.table.end, row: cell!.row, column: cell!.column, change: c.id })]),
      cell && [`Select the whole ${place?.cells && place.cells.rows[1] > place.cells.rows[0] ? 'rows' : 'row'}`, 'table choose mark all cells in', () => pane.current?.selectCells('rows')],
      cell && [`Select the whole ${place?.cells && place.cells.columns[1] > place.cells.columns[0] ? 'columns' : 'column'}`, 'table choose mark all cells in', () => pane.current?.selectCells('columns')],
      cell && ['Select the whole table', 'table choose mark all cells rows columns', () => pane.current?.selectCells('table')],
      cell && !place?.cells && [ADD_UP, 'table sum total calculate formula column row amount invoice budget subtotal =sum(above) autosum plus', () => void addUp()],
      cell && !place?.cells && ['Average of the numbers above', 'table mean middle calculate formula column marks scores', () => void addUp(true)],
      cell && backend.data && backend.addDropped && ['Make a chart of this table…', 'graph plot diagram draw numbers bar chart columns histogram lines pie', () => chartOf(cell)],
      cell && !place?.cells && ['Fill the cells below with what comes next', 'table carry on continue series down column days week dates months times numbers 1 2 3 autofill fill down rota timetable names turns', () => void carryOn(false)],
      cell && !place?.cells && ['Fill the cells beside with what comes next', 'table carry on continue series along row across right days week dates months times numbers 1 2 3 autofill fill right timetable', () => void carryOn(true)],
      cell && !place?.cells && cell.column > 1 && [MULTIPLY, 'table times product quantity by price rate hours vat percentage percent tax calculate formula amount invoice', () => void multiply()],
      cell && ['Row height…', 'rows higher taller cells table room space padding write in by hand rota timetable form', () => ask('heights')],
      cell && ['Lines and shading of the table…', 'table borders gridlines grid rules outline banded striped alternate rows style design none', () => ask('lines')],
      cell && ['Column widths…', 'table size resize wider narrower cm centimetres percent share fit autofit', () => ask('widths')],
      ...(cell ? turnChanges(cell) : []).map((c): Entry => [c.name, `table cell ${c.words}`, () => rowEdit({ op: 'changeCells', from: cell!.table.start, to: cell!.table.end, block: place?.cells ?? alone(cell!), change: c.id })]),
      cell && [`Colour behind the ${place?.cells ? 'cells' : 'cell'}…`, 'table shading shade background fill highlight color traffic light red amber green', () => ask('behind')],
      cell && ['Delete table', 'table remove whole', () => rowEdit({ op: 'removePiece', block: cell.block })],
      onPicture && ['Crop the picture…', 'image photo cut trim edges part of zoom to a circle round square shape profile portrait headshot', withPicture((p) => (canCrop(p.path) ? setAltFor(p, 'crop') : say('Quoin can crop PNG, JPEG, GIF and WebP pictures. This one is of another kind.')))],
      onPicture && ['Turn the picture to the right', 'image photo rotate quarter 90 degrees clockwise sideways upside down', withPicture((p) => turnPicture(p))],
      backend.addPapers && ['Add the pages of a PDF…', 'insert attach attachment append appendix paper papers board pack scan scanned document file merge combine enclose enclosure embed bundle', () => add('papers')],
      onPicture && ['Turn the picture to the left', 'image photo rotate quarter 90 degrees anticlockwise counterclockwise sideways', withPicture((p) => turnPicture(p, 3))],
      onPicture && backend.addPicture && ['Replace the picture…', 'image photo change swap switch another file newer update', withPicture((p) => void replacePicture(p))],
      onPicture && ['Size of the picture…', 'image photo resize bigger smaller width scale left right side', withPicture((p) => (p.look?.beside ? say('Pictures side by side share the width of the text. Take this one out of the row to give it a size.') : setAltFor(p, 'size')))],
      onPicture && ['Alt text of the picture…', 'image photo describe description accessibility screen reader', withPicture((p) => setAltFor(p))],
      !onPicture && ['Change a picture', 'image photo figure caption alt text size resize bigger smaller crop cut trim circle round square profile portrait headshot turn rotate replace another wrap side by side', () => say('Click the picture first. What you can do to it is then under it and above the page.'), undefined, 'With a picture selected'],
      cell && !place?.cells && [TURN, 'table transpose flip turn round the other way switch exchange rotate wide', () => rowEdit({ op: 'turnTable', from: cell.table.start, to: cell.table.end, row: cell.row, column: cell.column })],
      cell && !place?.cells && [TO_LINES, 'convert table to text remove the table keep its words tabs paragraphs', () => rowEdit({ op: 'tableToLines', from: cell.table.start, to: cell.table.end })],
      ['Add a table…', 'grid rows columns insert spreadsheet budget price list', () => add('table')],
      inLines ? ['Turn the lines into a table', 'convert text to table make tabs columns rows selected', () => pane.current?.arrange('table')] : !cell && ['Turn lines into a table', 'convert text to table make tabs columns rows', () => say('Select the lines first, with a Tab between the words that go in different columns.'), undefined, 'With the lines selected'],
      ...(inOrder ? (['up', 'down'] as const).map((how): Entry => [`Sort the ${inOrder}, ${how === 'up' ? 'A to Z' : 'Z to A'}`, `order alphabetical alphabetically arrange ${how === 'up' ? 'ascending' : 'descending reverse'} numbers dates`, () => pane.current?.arrange(how)]) : []),
      !cell && !inOrder && ['Sort a list or paragraphs', 'order alphabetical alphabetically arrange ascending descending', () => say('Put the cursor in the list first, or select the paragraphs.'), undefined, 'With the cursor in a list'],
      ['Lines to write on…', 'answer blank fill in form questionnaire survey exam test worksheet space handwriting underscore dotted lined add insert', () => add('blanks')],
      ['An empty box to draw or write in…', 'answer blank space for a drawing sketch picture frame rectangle form office use only comments worksheet exam test add insert', () => add('box')],
      ['Add a tab', 'tab stop line up words align space between column times programme agenda list names gap', putTab],
      ['Put the rest of the line at the right', 'dates marks price tab stop both sides split line left and right space between push far edge same line cv resume exam on align aligned right hand side', putAtRight],
      ['Fill the line with dots', 'up to the right of the line dot leader leaders dotted line price prices list menu programme row of full stops fill between words and page number', putDots],
      ['Add a calendar of a month…', 'planner diary rota schedule month week days dates table events timetable insert', () => add('month')],
      ['Places to sign…', 'signature signature line block signatory sign here name date agreement contract witness initials sign off approval add insert', () => add('signing')],
      ['Add a table of contents…', 'toc page list of figures tables insert', addContents],
      ['Bring the contents up to date', 'update refresh table of contents page numbers toc fields', () => say('That happens by itself: the contents, page numbers and references follow what you write.')],
      !cell && backend.data && backend.addDropped && ['Make a chart of a table', 'graph plot diagram draw numbers bar chart column histogram line pie', () => say('Put the cursor in the table that has the numbers first.'), undefined, 'With the cursor in a table'],
      !cell && ['Change a table’s rows, columns or cells', 'add insert delete remove copy duplicate repeat merge split join row column cell above below before after sort order header repeat heading at the top of each page move height higher taller borders lines gridlines shading banded colour color table style design sum total add up formula multiply times quantity by price vat percentage average mean freeze fill down series carry on days dates width fit autofit distribute evenly same equal stripes striped traffic light red amber green', () => say('Put the cursor in the table first. What you can do to its rows, columns and cells is then above the page, and here.'), undefined, 'With the cursor in a table'],
      ['Mark a word for the index or glossary…', 'index and glossary entry term abbreviation definition back matter', () => ask('entry')],
      ['Add an index or a glossary…', 'index and glossary list of marked words back matter acronyms abbreviations acronym abbreviation', () => addList('index')],
      ['Add a page break', 'insert page start new blank page', addPageBreak],
      ['Put this page in the middle, top to bottom', 'vertical align alignment vertically middle centre center of the page certificate title page half title dedication cover notice', putInMiddle],
      ['Add a column break', 'insert start go to the next column newsletter', pageColumns > 1 || place?.columns ? addColumnBreak : () => say('The writing is in one column, so there is no next one to go to.', 'neutral', false, { label: 'Put it in columns', run: () => openSettings('Columns') })],
      ['Start counting the pages again…', 'restart start page numbers again numbering from 1 first page number roman numerals i ii iii front matter preface contents section different insert', () => addList('pages')],
      ['Make a copy of a page', 'duplicate a page repeat again', () => say('Select what is on it and copy it. Then add a page break where the copy is to go, and paste.')],
      ['Curly or straight quotation marks', 'smart quotes speech marks apostrophe inverted commas quote marks', () => say('Type them straight: the pages have them curly, as the document’s language does. Each kind is among the special characters too.')],
      ['Delete a page', 'remove empty blank page take out page break', () => say('Pages come and go with the writing. To lose an empty one, click the page break before it and press Delete, or take out what is written on it.')],
      ['Add empty space…', 'blank lines gap room between paragraphs above below spacing vertical push down lower insert', () => addList('space')],
      ['Put what comes next at the foot of the page', 'bottom end down lower push space vertical date address copyright page imprint colophon isbn', putAtFoot],
      ['Add a line across the page', 'rule horizontal divider separator border insert', addLine],
      ['Add a scene break', 'three stars asterisks ornament section break novel story fiction insert', addStars],
      lettered && ['Take the letters off the appendices', 'appendix annex remove stop lettered headings', () => void pane.current?.apply({ op: 'stopAppendices' })],
      !lettered && ['Start the appendices here', 'appendix annex annexes lettered letters headings a b supplement end matter', startAppendices],
      backend.chapters && ['Add a chapter…', 'file part section insert appendix annex split the document into files combine join merge documents together', addChapter],
      section && ['Move the section up', 'heading chapter part reorder arrange before', () => void moveHeading(section, 'up')],
      section && ['Move the section down', 'heading chapter part reorder arrange after', () => void moveHeading(section, 'down')],
      section && ['Put the section inside the one above', 'heading level demote lower smaller indent subsection', () => void moveHeading(section, 'in')],
      section && section.level > 1 && ['Bring the section out a level', 'heading level promote higher larger outdent chapter', () => void moveHeading(section, 'out')],
      section && section.number !== '' && !unnumbered && ['Take the number off the heading', 'remove unnumbered without no numbering acknowledgements references', () => setNumbered(section, false)],
      section && unnumbered && ['Give the heading its number back', 'unnumbered numbering with', () => setNumbered(section, true)],
      block?.type === 'tick_item' && [block.done ? 'Take the tick off the item' : 'Tick the item off', 'check uncheck box checkbox mark as done complete to do', () => rowEdit({ op: 'setTick', block: place!.index, done: !block.done })],
      ['Move up', 'move paragraph section picture line reorder arrange', () => pane.current?.move(true)],
      ['Move down', 'move paragraph section picture line reorder arrange', () => pane.current?.move(false)],
      ['Add a footnote…', 'note insert endnote foot of the page', () => ask('footnote'), 'footnote'],
      ['Add a cross-reference…', 'link see refer to heading figure table clause numbered item insert bookmark jump to', () => ask('reference'), 'reference'],
      ['Add a citation…', 'source reference bibliography cite doi zotero insert reference list of references works cited apa harvard vancouver chicago mla ieee style', () => ask('citation'), 'citation'],
      [chosenWords > 0 ? 'Make the selected words code' : 'Add code…', 'program script command terminal snippet listing source monospace fixed width typewriter courier verbatim console output programming', () => ask('code')],
      ['Add an equation…', 'maths math formula insert', () => ask('math'), 'math'],
      backend.data && ['Add data from a file…', 'figures numbers csv json excel xlsx xls spreadsheet make chart graph table insert', () => ask('data')],
      backend.data && ['A copy for each person, from a list…', 'mail merge letters certificates invitations each row names addresses csv excel spreadsheet column insert', () => ask('copies')],
      backend.tally && ['Add figures from Tally…', 'data statistics results chart insert', () => ask('tally')],
      ['Add a link…', 'hyperlink web address url insert email address mailto', () => ask('link'), 'link'],
      inItem && ['Put the item under the one above', 'increase indent sub bullet sublist nested multilevel list level demote tab in', () => pane.current?.shiftItems(true), ['Tab']],
      inItem && ['Bring the item back out', 'decrease indent outdent list level promote shift tab', () => pane.current?.shiftItems(false), ['Shift', 'Tab']],
      !inItem && ['Make a list with more than one level', 'increase decrease indent sub bullet sublist nested multilevel', () => say('Start a list, then press Tab in an item to put it under the one above, and Shift+Tab to bring it back out.')],
      counting?.form !== CLAUSES && ['Count the clauses under their heading', 'legal contract agreement policy rules multilevel 1.1 1.2 numbered numbering paragraphs section', countClauses],
      counting !== null && ['Count the list from another number…', 'start restart continue numbering numbered item value', () => ask('number')],
      ...(counting === null
        ? [['Count in letters or Roman numerals', 'list a b c i ii iii 1 2 3 brackets style of numbers alphabetical roman list', () => say('Start a numbered list first. How it counts is then chosen above the page, and here.'), undefined, 'With the cursor in the list'] as Entry]
        : ([['1.', 'numbers, 1, 2, 3'], ['a.', 'letters, a, b, c'], ['i.', 'Roman numerals, i, ii, iii']] as const).filter(([form]) => form !== counting.form).map(([form, how]): Entry => [`Count the list with ${how}`, 'numbered style of numbers alphabetical roman list numbering', () => countAs(form)])),
      ['Add a special character…', 'symbol sign accent letter degree arrow dash greek currency insert euro pound yen em dash en dash hyphen ellipsis copyright registered trademark fraction half quarter tick cross section sign paragraph sign pilcrow', () => ask('symbol')],
      ['A space that keeps two words on one line', 'non breaking nonbreaking space hard nbsp insert add', () => pane.current?.type('\u00a0'), FIRM_SPACE_KEYS],
      [`Add today’s date, ${today}`, 'insert date day month year now', addDate],
      ['Paste without the formatting', 'only words plain text unformatted match paste special values', () => say(`Press ${chordKeys('Mod+Shift+V').join('+')} to paste only the words.`), chordKeys('Mod+Shift+V')],
      ['Start a new line in the same paragraph', 'line break soft return shift enter poem verse hymn song lyrics address responses keep lines together', () => pane.current?.breakLine(), chordKeys('Shift+Enter')],
      ['Comment on the words here…', 'selected remark note review reviewer', () => ask('comment'), 'comment'],
      naming !== null && ['Name it…', 'label heading table figure', () => ask('name')],
      ['Find and replace…', 'search look for a word in the writing swap all', () => setFinding(true), 'find-text'],
      ['Undo', 'take back step before', () => runEditCommand('undo'), chordKeys('Mod+Z')],
      ['Redo', 'again step after', () => runEditCommand('redo'), chordKeys('Mod+Shift+Z')],
      ['Select everything', 'select all', () => runEditCommand('select-all'), chordKeys('Mod+A')],
      counted !== undefined && ['How many words…', 'word count number limit goal target most maximum reading time minutes ease level readability score flesch kincaid grade plain english easy to read hard speech talk length characters without footnotes headings references excluding', () => setAskingWords(true), undefined, counted],
      backend.madeByHand !== undefined && ['Tidy up the document…', 'clean up messy fake headings bold lines typed bullets numbers convert real headings lists captions title imported word file format automatically autoformat', () => void tidyUp()],
      ['Put a line round the page…', 'page border frame box edge certificate menu invitation decorative outline', () => openSettings('Line round the page')],
      ['Put a picture behind the page…', 'letterhead background image photo stationery certificate invitation wallpaper full page cover watermark logo', () => openSettings('Picture behind the page')],
      ['Colour of the page…', 'paper background colour color cream yellow tint shade dyslexia', () => openSettings('Colour of the page')],
      ['Put DRAFT or other words across the pages…', 'watermark confidential sample stamp background', () => openSettings('Words across the page')],
      // Under the names people look for, each at its own place in the settings. A template has most of them itself.
      ...(hasLook ? [] : SETTINGS).map(([title, words, at]): Entry => [title, words, () => openSettings(at)]),
      ['Turn only some of the pages on their side', 'landscape sideways rotate one page wide table or figure', () => say('Add a page break before them and click it. It can turn the pages after it on their side, and the next page break can turn them back.')],
      ['Change the document’s language…', 'english welsh french german american british us uk spelling spelling dictionary proofing', () => openSettings('Language')],
      ['Document settings…', `page setup properties number lines line numbers first page cover title author authors name date justify indent first line language${hasLook ? ' paper size margins font fonts text size header footer page numbers columns' : ''}`, () => openSettings()],
    ];
    return list
      .filter((t) => t !== false && t !== undefined)
      .map(([title, words, run, keys, detail]) => ({
        id: `write-${title}`,
        group: 'Writing',
        title,
        icon: 'text',
        words,
        ...(keys ? { keys: typeof keys === 'string' ? keysOf(keys) : keys } : {}),
        ...(detail ? { detail, later: true } : {}),
        run: () =>
          requestAnimationFrame(() =>
            setTimeout(() => {
              pane.current?.focus();
              void run();
            }),
          ),
      }));
  };
  const asPlaces = (): Command[] => [
    ...(canGoToPage ? [{ id: 'go-to-page', group: 'Actions', title: 'Go to a page…', words: 'number jump', icon: 'page' as const, keys: keysOf('go-to-page'), run: () => setAskingPage(true) }] : []),
    ...outline.map((h, n) => ({ id: `heading-${n}`, group: 'Headings', title: h.number ? `${h.number} ${h.text}` : h.text, words: 'heading section', icon: 'text', run: () => requestAnimationFrame(() => setTimeout(() => goToHeading(h))) }) as Command),
  ];
  // A right-click in the writing, or the Menu key (issue #460). Its menu is
  // made once the cursor is where the pointer is.
  commandsNow.current = asCommands;
  const onHere = (e: ReactMouseEvent) => {
    if (backend.kind !== 'desktop' || e.isDefaultPrevented() || !(e.target instanceof Element) || !e.target.closest('.ProseMirror')) return;
    e.preventDefault();
    const { byKey } = lastPressed.current;
    if (!byKey) pane.current?.pointAt(e.clientX, e.clientY);
    requestAnimationFrame(() =>
      setTimeout(() => {
        const sel = pane.current?.selection();
        const selected = !document.getSelection()?.isCollapsed || (sel ? sel.to > sel.from : true);
        const { lines, run } = hereMenu(commandsNow.current(), { selected, words: !!sel && (sel.word !== null || sel.to > sel.from), link: !!sel?.link, table: !!sel?.place?.cell });
        menuHere(lines, byKey ? (pane.current?.caretPoint() ?? null) : null, run).catch(copyFailed);
      }),
    );
  };
  const fromPages = (c: Command): Command => ({
    ...c,
    run: () => {
      awaited.current = c.title;
      toWriting();
    },
  });
  if (toolsFor) toolsFor.current = [...(visual && shown?.file === file ? (pagesOnly ? asCommands().map(fromPages) : asCommands()) : []), ...asPlaces()];

  const goTo = (d: Diagnostic) => {
    if (d.file && d.range) void select(d.file, d.range[0], d.range[1]);
  };

  return (
    <div ref={box} className="flex min-h-0 flex-1 flex-col">
      {headingsPlace && layout.outline === 'hidden' && own.length > 1 && createPortal(<Headings list={own} file={file} current={headingIn(own)} onChoose={goToHeading} onMove={view && !pagesOnly ? moveHeading : undefined} />, headingsPlace)}
      <header data-part="document" className="@container border-b border-divider px-7 py-3">
        <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 @max-4xl:gap-x-3">
          <div className="flex min-w-0 flex-1 basis-20 flex-col">
            {/* The mark keeps its place while there is nothing to say, so the
                first letter typed cannot push the buttons onto another line. */}
            <p className="flex items-baseline gap-2 text-xs text-muted">
              {file !== doc.main ? (
                // Short enough to be read whole beside "Not saved".
                <button type="button" aria-label={`Back to ${doc.name}`} title={`Back to ${doc.name}`} onClick={() => void back()} className="truncate rounded-sm underline underline-offset-2 hover:text-ink">
                  ← {doc.name}
                </button>
              ) : (
                title !== doc.name && <span data-part="of" className="truncate font-semibold tracking-wide uppercase">{doc.name}</span>
              )}
              {unsaved.includes(file) ? <span className="shrink-0">Not saved</span> : prefs.bySelf ? <span className="shrink-0">Saved</span> : <span aria-hidden className="invisible shrink-0 after:content-['Not_saved']" />}
            </p>
            <h1 title={title} className="truncate text-xl font-semibold tracking-tight">{title}</h1>
          </div>
          <div className="flex flex-wrap items-center gap-2 @max-4xl:gap-1">
            {backend.visual && (
              <div role="group" aria-label="Editor" className="flex rounded-md border border-divider p-0.5">
                {(['visual', 'typst'] as const).map((m) => (
                  <button
                    key={m}
                    type="button"
                    aria-pressed={mode === m && !pagesOnly}
                    onClick={() => turnTo(m)}
                    className={cx('rounded-sm px-2.5 py-1 text-sm', mode === m && !pagesOnly ? 'bg-accent-soft font-semibold text-ink' : 'text-muted hover:text-ink')}
                  >
                    {m === 'visual' ? 'Visual' : 'Typst'}
                  </button>
                ))}
              </div>
            )}
            {writing && (
              <select
                aria-label="Kind of block"
                value={kind ?? ''}
                disabled={kind === null}
                onChange={(e) => {
                  const k = KINDS.find((x) => x.id === e.target.value);
                  if (k) pane.current?.setKind(k.kind);
                  focusWriting();
                }}
                className="rounded-md border border-divider bg-surface px-2 py-1 text-sm disabled:opacity-60 @max-3xl:w-28"
              >
                {kind === null && <option value="">{thing}</option>}
                {KINDS.filter((k) => (inCell ? IN_CELLS.includes(k.id) : titled || k.id !== 'title')).map((k) => (
                  <option key={k.id} value={k.id}>
                    {k.label}
                  </option>
                ))}
              </select>
            )}
            {writing && shown?.file === file && (
              <Button onClick={() => void openSettings()} title="Title, paper, margins, language and text size">
                Settings
              </Button>
            )}
            {onToggleSlots && !pagesOnly && (shown?.view.slots?.length ?? 0) > 0 && (
              <Button aria-pressed={layout.slots !== 'hidden'} className={layout.slots !== 'hidden' ? PRESSED : undefined} onClick={onToggleSlots} title="The places this document’s template has for writing and pictures">
                Slots
              </Button>
            )}
            {onToggleTemplate && hasLook && (
              <Button aria-pressed={layout.template !== 'hidden'} className={layout.template !== 'hidden' ? PRESSED : undefined} onClick={toggleTemplate} title="Colours, fonts, margins and grid">
                Template
              </Button>
            )}
            {onTogglePreview && (
              <Button
                aria-pressed={pagesShown}
                className={pagesShown ? PRESSED : undefined}
                onClick={(e) => {
                  hintAfterClick('preview', e);
                  // Clicked, not pressed: the keyboard goes with the view.
                  if (e.detail > 0) e.currentTarget.blur();
                  if (turns) setNarrowPages((p) => !p);
                  else onTogglePreview();
                }}
                aria-keyshortcuts="Control+Backslash Meta+Backslash"
                title={
                  expert && !narrow
                    ? !pagesShown
                      ? 'Show the pages exactly as they print, beside what you write'
                      : 'Hide the pages and write on one page'
                    : !pagesShown
                      ? 'Show the pages exactly as they print'
                      : 'Back to writing'
                }
              >
                <Icon name="page" className={PICTURE} />
                <span className={WORD}>Pages</span>
              </Button>
            )}
            <Button
              onClick={(e) => {
                hintAfterClick('save', e);
                void save();
              }}
              aria-keyshortcuts="Control+S Meta+S"
              title={tip('Save', 'save')}
            >
              <Icon name="save" className={PICTURE} />
              <span className={WORD}>Save</span>
            </Button>
            {versions && (
              <Button onClick={versions.onToggle} aria-pressed={expert ? versions.shown : undefined} title="Versions you have saved, to compare or go back to">
                <Icon name="history" className={PICTURE} />
                <span className={WORD}>Versions</span>
              </Button>
            )}
            {canExport && (
              <Button
                onClick={(e) => {
                  hintAfterClick('export', e);
                  onExport();
                }}
                aria-keyshortcuts="Control+E Meta+E"
                title={tip('Export', 'export')}
              >
                <Icon name="export" className={PICTURE} />
                <span className={WORD}>Export</span>
              </Button>
            )}
          </div>
        </div>
      </header>

      {writing && shown?.file === file && (
        <ToolRow label="Writing tools" tools={writingTools.filter((t) => t !== false && t !== undefined)} />
      )}
      <MathDialog expert={expert} inWords={inEnglish ? backend.equationInWords : undefined} target={mathAt} apply={(e) => pane.current?.apply(e, true) ?? Promise.resolve('The visual editor is not open.')} onClose={doneMath} />
      <SpellingDialog
        word={spellingAt}
        known={spellingAt !== null && !misspelt.has(spellingAt.word)}
        suggest={suggest}
        replace={(from, to, text) => pane.current?.apply({ op: 'replaceText', from, to, text }, true) ?? Promise.resolve('The visual editor is not open.')}
        addWord={addWord}
        another={(from, to) => {
          setSpellingAt(null);
          setAskedAt({ from, to, block: null });
          setAsking('language');
        }}
        onClose={doneSpelling}
      />
      <GrammarDialog
        asked={grammarAt}
        replace={(from, to, text) => pane.current?.apply({ op: 'replaceText', from, to, text }, true) ?? Promise.resolve('The visual editor is not open.')}
        ignore={ignoreGrammar}
        onClose={doneGrammar}
      />
      {asking === 'style' && shown?.view.styles && askedAt && (
        <StyleDialog
          styles={shown.view.styles}
          now={styleNow}
          use={{ paragraph: styleable, words: askedAt.to > askedAt.from }}
          points={points}
          families={backend.fontFamilies}
          save={saveStyle}
          onClose={doneAsking}
        />
      )}
      {asking === 'entry' && entryAt && (
        <EntryDialog
          {...entryAt}
          there={shown?.view.entries ?? []}
          apply={applyHere}
          onMade={(type) => {
            // Said once in a file: the list is somewhere else.
            if (!shown?.view.entries?.some((u) => u.entry?.type === type)) say(`Marked for the ${type}. To print the ${type}, put the cursor where it goes and choose Contents.`, 'success');
          }}
          onClose={doneAsking}
        />
      )}
      <CodeDialog target={codeAt} apply={(e, over) => pane.current?.apply(e, true, over) ?? Promise.resolve('The visual editor is not open.')} onClose={doneCode} />
      <SizeDialog open={asking === 'size'} at={askedAt} now={place?.size ?? null} apply={applyReference} onClose={doneAsking} />
      <WordsLanguageDialog open={asking === 'language'} at={askedAt} now={place?.language ?? null} apply={applyReference} onClose={doneAsking} />
      <ColourDialog open={asking === 'colour' || asking === 'behind'} at={askedAt} behind={asking === 'behind' ? (tableAt?.block ?? null) : null} now={colourNow} template={lookColours} apply={applyReference} onClose={doneAsking} />
      <ColumnWidthsDialog cell={asking === 'widths' ? (tableAt?.cell ?? null) : null} apply={applyHere} onClose={doneAsking} />
      <TableLookDialog height={asking === 'heights'} cell={asking === 'lines' || asking === 'heights' ? (tableAt?.cell ?? null) : null} apply={applyHere} onClose={doneAsking} />
      <CitationDialog
        expert={expert}
        open={asking === 'citation'}
        at={askedAt?.to ?? null}
        change={askedAt?.change ?? null}
        bibliography={bibliography}
        call={shown ? bibliographyCall(shown.view) : null}
        addFile={backend.addBibliography && (() => backend.addBibliography!().then((path) => (path && readBibliography(), path !== null)))}
        needs={backend.citationNeeds}
        zotero={backend.zotero}
        sources={backend.sources}
        onSources={readBibliography}
        file={file}
        listIn={rest?.bibliography ?? null}
        list={(holder, add) => editIn(holder, { op: 'listBibliography', file: add })}
        say={say}
        apply={(e) => pane.current?.apply(e, true) ?? Promise.resolve('The visual editor is not open.')}
        onClose={doneAsking}
      />
      {dataFiles && (
        <DataDialog
          open={asking === 'data' || asking === 'copies' || (dataUse !== null && !(backend.tally && tallyUse(dataUse.item)))}
          at={askedAt?.to ?? null}
          use={dataUse}
          start={dataFile}
          fromTable={fromTable && dataUse === null}
          copies={copy?.copies.file ?? null}
          forEachRow={asking === 'copies'}
          data={dataFiles}
          onTally={backend.tally && (() => setAsking('tally'))}
          apply={putData}
          onClose={doneAsking}
        />
      )}
      {backend.tally && (
        <>
          <TallyDialog
            open={asking === 'tally' || (dataUse !== null && tallyUse(dataUse.item) !== null)}
            at={askedAt?.to ?? null}
            use={dataUse}
            tally={backend.tally}
            apply={applyHere}
            onNewer={() => {
              doneAsking();
              setFigures('newer');
            }}
            onClose={doneAsking}
          />
          <NewerDialog
            open={figures !== null}
            done={figures === 'newer' ? null : figuresIn}
            onDone={(changes) => {
              setFiguresIn(changes);
              if (changes) setFigures('changed');
            }}
            tally={backend.tally}
            check={checkTally}
            onBack={() => say('The old figures are back.', 'success')}
            onGo={(at) => {
              setFigures(null);
              void select(at.file, at.from, at.to);
            }}
            onClose={() => {
              setFigures(null);
              focusWriting();
            }}
          />
        </>
      )}
      <SnippetPicker
        open={choosingSnippet}
        snippets={snippets.filter((sn) => sn.text)}
        onChoose={(sn) => {
          const sel = cursor();
          if (sel) void pane.current?.apply({ op: 'pasteText', at: sel.to, text: sn.text });
        }}
        onClose={() => {
          setChoosingSnippet(false);
          focusWriting();
        }}
      />
      <ReviewedDialog
        path={reviewed}
        read={readReviewed}
        editIn={editIn}
        threads={comments.threads}
        change={comments.change}
        onClose={() => {
          onReviewed?.();
          focusWriting();
        }}
        onDone={(said, more, wrong) => {
          say(said, wrong ? 'danger' : 'success', wrong);
          if (more) showPanel?.('comments');
        }}
      />
      <AddComment
        quote={commentOn ? text.slice(commentOn.from, commentOn.to) : null}
        known={gitAuthor}
        onAdd={async (body, by) => {
          if (!commentOn || !(await comments.add(commentOn.from, commentOn.to, body, by))) return false;
          showPanel?.('comments');
          return true;
        }}
        onClose={() => {
          setCommentOn(null);
          focusWriting();
        }}
      />
      {chapterAt !== null && <ChapterDialog at={chapterAt} here={titles.filter((t) => t.file !== file && t.file !== doc.main && ![...chapterFiles.values()].includes(t.file))} lettered={shown !== null && letteredAt(shown.view, chapterAt)} main={file === doc.main} refused={addRefused} send={sendAdd} onClose={doneAdding} />}
      {(adding?.kind === 'papers' || pieceAt?.piece?.name === 'papers') && (
        <PapersDialog
          key={adding?.path ?? pieceAt?.piece?.block}
          path={adding?.path ?? null}
          at={adding?.at ?? 0}
          {...(pieceAt?.piece?.name === 'papers' ? { now: pieceAt.piece } : {})}
          contents={Object.values(printed.contents ?? {}).some((all) => all.length > 0)}
          taken={targets.map((t) => t.name)}
          english={isEnglish(written)}
          sizesOf={sizesOf}
          refused={addRefused}
          send={sendAdd}
          onClose={() => {
            takeBack(adding?.path);
            doneAdding();
          }}
        />
      )}
      {pieceAt && pieceAt.piece?.name !== 'papers' && <PieceDialog {...pieceAt} expert={expert} running={(rest?.main ?? shown?.view)?.running} refused={addRefused} send={sendPiece} onClose={doneAdding} />}
      <PicturesDialog
        paths={adding?.paths ?? null}
        at={adding?.at ?? null}
        file={file}
        backend={backend}
        refused={addRefused}
        send={sendAdd}
        onClose={() => {
          adding?.paths?.forEach(takeBack);
          doneAdding();
        }}
      />
      <PictureDialog open={adding?.kind === 'picture' && !adding.paths} at={adding?.at ?? null} path={adding?.path ?? null} refused={addRefused} send={sendAdd} onClose={() => {
        takeBack(adding?.path);
        doneAdding();
      }} />
      {backend.packages && (
        <PackagesDialog
          first={packageWanted}
          packages={backend.packages}
          onCame={(names) => {
            if (names.length > 0) say(`Added ${new Intl.ListFormat('en-GB').format(names)}.`, 'success');
            // The pages are drawn again with them.
            void changedOnDisk([]);
          }}
          onSome={() => void changedOnDisk([])}
          onFailed={(why) => say(why, 'danger')}
          onClose={() => setPackageWanted(null)}
        />
      )}
      <FramePictureDialog
        picture={framePicture}
        had={arrange.chosen?.frame.picture !== undefined}
        onChoose={() => void chooseForFrame(framePicture ?? undefined)}
        onSave={(picture) => {
          setFramePicture(null);
          arrange.fill(picture);
        }}
        onClose={() => {
          takeBack(framePicture?.path);
          setFramePicture(null);
        }}
      />
      <TableDialog open={adding?.kind === 'table'} at={adding?.at ?? null} refused={addRefused} send={sendAdd} onClose={doneAdding} />
      <BlanksDialog open={adding?.kind === 'blanks' || adding?.kind === 'box'} box={adding?.kind === 'box'} few={asksOne} at={adding?.at ?? null} refused={addRefused} send={sendAdd} onClose={doneAdding} />
      <SigningDialog open={adding?.kind === 'signing'} at={adding?.at ?? null} refused={addRefused} send={sendAdd} onClose={doneAdding} />
      <MonthDialog open={adding?.kind === 'month'} at={adding?.at ?? null} language={numbersIn} refused={addRefused} send={sendAdd} onClose={doneAdding} />
      <NumberDialog open={asking === 'number'} at={askedAt} counted={counting} apply={applyHere} onClose={doneAsking} />
      {shown?.view.counts && (
        <WordsDialog
          open={askingWords}
          length={together(shown.view.counts, rest)}
          limit={limit}
          ease={askingWords && isEnglish(written) ? readingEase(pane.current?.paragraphs() ?? []) : null}
          keep={(to) => {
            keepLimit(limitKey, to);
            setLimit(to);
          }}
          onClose={() => setAskingWords(false)}
        />
      )}
      <TidyDialog
        found={byHand}
        refused={tidyRefused}
        onTidy={(chosen) => void makeReal(chosen)}
        onClose={() => {
          setByHand(null);
          focusWriting();
        }}
      />
      <GoToPage open={askingPage} pages={pages.length} now={Math.max(pageNow, 1)} go={(page) => void goToPage(page)} onClose={() => setAskingPage(false)} />
      <SymbolDialog open={asking === 'symbol'} at={askedAt} apply={applyHere} onClose={doneAsking} />
      <InsertDialogs asking={asking} at={askedAt} targets={targets} nameless={rest?.nameless} beside={printed.beside} expert={expert} files={inOrder} file={file} equations={equations} numbered={hasNumbers((rest?.main ?? shown?.view)?.running)} apply={applyReference} onClose={doneAsking} />
      {writing && finding && (
        <FindBar
          editor={findPane}
          file={file}
          ready={shown?.file === file}
          text={text}
          search={search && doc.files.filter(isWriting).length > 1 ? search : undefined}
          nameOf={nameOf}
          onOpen={openFile}
          onClose={() => setFinding(false)}
          say={(t) => say(t, 'success')}
          last={lastFind}
        />
      )}
      {shown?.file === file && rest && (
        <SettingsDialog
          open={settingsOpen !== false}
          at={typeof settingsOpen === 'string' ? settingsOpen : null}
          settings={(rest.main ?? shown.view).settings ?? {}}
          running={(rest.main ?? shown.view).running}
          design={rest.design ?? null}
          families={backend.fontFamilies}
          expert={expert}
          templated={hasLook}
          pickPicture={backend.addPicture && pickPicture}
          takeBack={takeBack}
          onClose={() => setSettingsOpen(false)}
          // From a chapter, they are still the whole document's.
          apply={applySetting}
        />
      )}
      <ChangePictureDialog picture={altFor?.at === 'alt' || altFor?.at === 'size' ? altFor.picture : null} at={altFor?.at === 'size' ? 'size' : 'alt'} apply={changePicture} onClose={() => setAlt(null)} />
      <CaptionDialog picture={altFor?.at === 'caption' ? altFor.picture : null} apply={changePicture} onClose={() => setAlt(null)} />
      <CropDialog picture={altFor?.at === 'crop' ? altFor.picture : null} url={cropped && 'url' in cropped ? cropped.url : undefined} file={file} backend={backend} apply={changePicture} onClose={() => setAlt(null)} />
      <LockedDrawer
        source={lockedText}
        colourise={backend.highlight}
        onSave={async (t) => (lockedAt && pane.current ? pane.current.apply({ op: 'replaceLocked', from: lockedAt.start, to: lockedAt.end, text: t }, true) : 'The visual editor is not open.')}
        onHeading={lockedHeading ? async () => (lockedAt && pane.current ? pane.current.apply({ op: 'signHeading', at: lockedAt.start }, true) : 'The visual editor is not open.') : undefined}
        onClose={() => {
          setLockedAt(null);
          focusWriting();
        }}
      />

      <KeptNotice />
      {backend.kind === 'sample' && (
        <Notice tone="info" title="This is a sample" className="mx-7 mt-3">
          In a browser there is no compiler, so the page stays as it was recorded. Open Quoin on your computer to see every change drawn at once.
        </Notice>
      )}

      <div className="grid min-h-0 flex-1" style={{ gridTemplateColumns: columns.map((c) => (c === 'outline' ? 'minmax(10rem,15rem)' : c === 'comments' || c === 'versions' || c === 'slots' || c === 'template' || c === 'check' ? 'minmax(14rem,20rem)' : 'minmax(0,1fr)')).join(' ') }}>
        {columns.map((c, i) => {
          const edge = cx('flex min-h-0 flex-col', i < columns.length - 1 && 'border-r border-divider');
          if (c === 'source')
            return (
              <div key={c} data-panel="source" className={edge}>
                {tools && (
                  // Floats over the top of the writing, so opening it never
                  // moves the text under the pointer (#144), and over nothing
                  // beside it.
                  <div className="relative z-10 h-0">
                    <div data-part="here" className="absolute inset-x-0 top-0 border-b border-divider bg-surface px-7 py-2 shadow-sm">{tools}</div>
                  </div>
                )}
                <div onKeyDownCapture={() => (lastPressed.current = { byKey: true })} onMouseDownCapture={() => (lastPressed.current = { byKey: false })} onContextMenu={onHere} data-page-mode={expert ? undefined : ''} style={{ '--q-paper': paper } as CSSProperties} className={cx('quoin-writing flex min-h-0 flex-1 flex-col text-ink', expert ? 'bg-surface' : 'bg-canvas')}>
                  {!visual ? (
                    <SourceEditor ref={editor} file={file} text={text} onChange={edit} onCaret={onCaret} colourise={backend.highlight} />
                  ) : shown?.file === file ? (
                    <>
                    {ownLooks && <style>{ownLooks}</style>}
                    <VisualEditor key={file} ref={pane} file={file} view={shown.view} hideSettings={!expert} indented={isIndented(shown.view.settings?.indent ?? rest?.main?.settings?.indent)} indentedAll={allIndented(shown.view.settings?.indent ?? rest?.main?.settings?.indent)} ruled={(shown.view.settings?.ruled ?? rest?.main?.settings?.ruled) === true} captionsAbove={(shown.view.settings?.captionsAbove ?? rest?.main?.settings?.captionsAbove) === true} light={shown.view.settings?.light === true || rest?.main?.settings?.light === true} headingSides={headingSides} swaps={prefs.swaps} language={written} send={send} onView={onView} onRefused={onRefused} onCaret={onVisualCaret} onChosen={setChosenWords} onPlace={setPlace} onThing={setThing} onAlt={alterPicture} onAddPicture={addPicture} onLocked={setLockedAt} onAsk={ask} onChip={changeChip} onPiece={changePiece} citations={bibliography?.entries ?? NO_CITATIONS} drawings={drawings} equations={equations} chapters={chapters} elsewhere={elsewhere} printed={numbers} pictures={pictures} onData={changeData} misspelt={misspelt} onSpelling={spellingOn ? setSpellingAt : undefined} grammar={grammar.found} onGrammar={grammar.on ? setGrammarAt : undefined} onMath={setMathAt} onCode={setCodeAt} commented={commented} shortcuts={shortcuts} onDrag={onDrag} onDropSlot={slotActions.drop} onDropFiles={onDropFiles} pastedPicture={backend.pastedPicture} onPastedFiles={onPastedFiles} isHeld={isHeld} onTabOut={onTabOut} />
                    </>
                  ) : (
                    <p className="px-10 py-8 text-muted">Opening {file}…</p>
                  )}
                </div>
              </div>
            );
          if (c === 'comments')
            return (
              <div key={c} data-panel="comments" className={cx(edge, 'bg-canvas/40')}>
                {commentsPanel()}
              </div>
            );
          if (c === 'versions')
            return (
              <div key={c} data-panel="versions" className={cx(edge, 'bg-canvas/40')}>
                {versions && <VersionsPanel state={versions.state} asked={versions.asked} />}
              </div>
            );
          if (c === 'slots')
            return (
              <div key={c} data-panel="slots" className={cx(edge, 'bg-canvas/40')}>
                <SlotsPanel
                  slots={shown?.file === file ? (shown.view.slots ?? []) : []}
                  actions={slotActions}
                  elsewhere={
                    file !== doc.main && doc.files.includes('template/typst.toml')
                      ? { why: `The template’s slots are in ${nameOf(doc.main)}.`, label: `Open ${nameOf(doc.main)}`, go: () => void openFile(doc.main) }
                      : !visual && backend.visual
                        ? { why: 'Slots are filled in the visual editor.', label: 'Switch to Visual', go: () => choose('visual') }
                        : undefined
                  }
                />
              </div>
            );
          if (c === 'template')
            return (
              <div key={c} data-panel="template" className={cx(edge, 'bg-canvas/40')}>
                <TemplateEditor expert={expert} onSaveTemplate={onSaveTemplate} onChangeTemplate={onChangeTemplate} onPutBack={onPutTemplateBack} />
              </div>
            );
          if (c === 'check')
            return (
              <div key={c} data-panel="check" className={cx(edge, 'bg-canvas/40')}>
                <CheckPanel findings={findings} onFix={fix} onSayEquations={inEnglish ? () => void sayEquations() : undefined} onClose={onToggleCheck} />
              </div>
            );
          if (c === 'outline')
            return (
              <div key={c} data-panel="outline" className={cx(edge, 'bg-canvas/40')}>
                <Outline list={outline} file={file} current={headingIn(outline)} onChoose={goToHeading} onMove={view && !pagesOnly ? moveHeading : undefined} />
              </div>
            );
          return (
            <div key={c} data-panel="preview" className={edge}>
              <PagePreview
                pages={pages}
                zoom={zoom}
                stale={stale}
                onFit={onFit}
                onPoint={arrange.on ? undefined : onPoint}
                carets={arrange.on ? NO_CARETS : carets}
                bar={<>
                  {copy && <CopyBar {...copy} />}
                  {arrange.available && (
                    <FrameBar
                      on={arrange.on}
                      setOn={arrange.setOn}
                      snap={arrange.snap}
                      setSnap={arrange.setSnap}
                      chosen={arrange.chosen}
                      layers={arrange.layers}
                      next={arrange.next}
                      nexts={arrange.nexts}
                      overs={arrange.overs}
                      busy={arrange.busy || stale}
                      onAdd={arrange.add}
                      onPlace={(box) => arrange.chosen && arrange.actions.place(arrange.chosen.index, box)}
                      onLayer={arrange.layer}
                      onDress={arrange.dress}
                      onPicture={
                        backend.addPicture &&
                        (() => {
                          const now = arrange.chosen?.frame.picture;
                          if (now) setFramePicture(now);
                          else void chooseForFrame();
                        })
                      }
                      onRunOn={arrange.runOn}
                      onUnlink={arrange.unlink}
                      onRemove={() => arrange.chosen && arrange.actions.remove(arrange.chosen.index)}
                      onWrite={() => arrange.chosen && arrange.actions.write(arrange.chosen.index)}
                    />
                  )}
                </>}
                layer={
                  arrange.on
                    ? (page, scale) => (
                        <ArrangeLayer
                          page={page}
                          frames={arrange.items.filter((i) => i.page === page).map((i) => i.item)}
                          chosen={arrange.chosen?.index ?? null}
                          grid={arrange.gridOf(page)}
                          snap={arrange.snap}
                          scale={scale}
                          busy={arrange.busy || stale}
                          actions={arrange.actions}
                        />
                      )
                    : undefined
                }
              />
            </div>
          );
        })}
      </div>
      {under && (
        <div data-panel="comments" className="flex max-h-[40%] min-h-32 shrink-0 flex-col border-t border-divider bg-canvas/40">
          {commentsPanel()}
        </div>
      )}

      <footer data-part="status" className="flex max-h-40 min-h-9 flex-col gap-1 overflow-y-auto border-t border-divider px-7 py-2 text-sm">
        <SaidProblems problems={errors} />
        <p className="flex flex-wrap items-center gap-x-4 text-muted">
          <span>
            {pages.length > 1 && errors.length === 0 ? (
              <button type="button" onClick={() => setAskingPage(true)} title={tip('Go to a page', 'go-to-page')} className="rounded-sm underline-offset-2 hover:underline">
                {pageNow > 0 ? `Page ${pageNow} of ${pages.length}` : `${pages.length} pages`}
              </button>
            ) : errors.length === 0 ? (pages.length === 1 ? '1 page' : `${pages.length} pages`) : errors.length === 1 ? '1 error' : `${errors.length} errors`}
            {warnings.length > 0 && `, ${warnings.length === 1 ? '1 warning' : `${warnings.length} warnings`}`}
          </span>
          {visual && shown?.file === file && shown.view.counts && (
            <button type="button" onClick={() => setAskingWords(true)} title={`${sayReading(chosenWords || shown.view.counts.words + (rest?.words ?? 0))}. Click for more, or to set a limit`} className="rounded-sm underline-offset-2 hover:underline">
              {sayWords(shown.view.counts, rest, file === doc.main, chosenWords, limit)}
            </button>
          )}
          {/* There from the start, so that a screen reader says it as it comes. */}
          <span role="status">{slow && (expert ? 'Still drawing the pages. If this goes on, look for a loop with no end' : 'Still drawing the pages')}</span>
          {expert && !slow && millis !== null && <span>Drawn in {ms(millis)}</span>}
          {expert && latency !== null && <span title="From a keystroke to its page being ready. The budget is 100 ms.">Typing to page {ms(latency)}</span>}
          {findings !== null && findings.length > 0 && layout.check === 'hidden' && onToggleCheck && (
            <button type="button" onClick={onToggleCheck} className="rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
              Accessibility: {countFindings(findings.length)} to put right
            </button>
          )}
          {openComments > 0 && !all.includes('comments') && showPanel && (
            <button
              type="button"
              onClick={() => {
                toWriting();
                showPanel('comments');
              }}
              className="rounded-sm px-1.5 text-accent underline-offset-2 hover:underline"
            >
              {openComments === 1 ? '1 comment' : `${openComments} comments`}
            </button>
          )}
          {figuresIn !== null && figuresIn.length > 0 && (
            <button type="button" onClick={() => setFigures('changed')} className="rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
              Places to read again: {figuresIn.length}
            </button>
          )}
          {hasNewer(news) && (
            <button type="button" onClick={() => setFigures('newer')} className="rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
              Newer figures from Tally
            </button>
          )}
          {bare.length > 0 && (findings === null || findings.length === 0) && (
            <span className="flex items-center gap-2">
              <Icon name="alert" className="text-warning" />
              {bare.length === 1 ? '1 picture has no alt text' : `${bare.length} pictures have no alt text`}
              <button type="button" onClick={() => setAltFor(bare[0]!)} className="rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
                Add alt text
              </button>
            </span>
          )}
        </p>
        {diagnostics.length > 0 && (
          <ul aria-label="Problems" className="flex flex-col gap-0.5">
            {diagnostics.map((d, i) => {
              const sources = typeof d.fix === 'object' ? d.fix.sources : null;
              return (
                <li key={i} className="flex items-start gap-2">
                  <Icon name="alert" className={cx('mt-0.5', d.severity === 'error' ? 'text-danger' : 'text-warning')} />
                  <span className="flex-1">
                    <span className="sr-only">{d.severity === 'error' ? 'Error: ' : 'Warning: '}</span>
                    {d.message}
                    {d.hints?.map((h, j) => (
                      <span key={j} className="block text-muted">
                        {h}
                      </span>
                    ))}
                  </span>
                  {d.package && backend.packages && (
                    <button type="button" onClick={() => setPackageWanted(d.package!)} className="shrink-0 rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
                      Get the package
                    </button>
                  )}
                  {sources !== null && (
                    <button type="button" onClick={() => void listSources(sources)} className="shrink-0 rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
                      Put the list back
                    </button>
                  )}
                  {d.fix === 'aptos' && backend.openAptos && (
                    <button type="button" onClick={() => void backend.openAptos!().catch((e: unknown) => say(`The page could not be opened: ${e instanceof Error ? e.message : String(e)}`, 'danger'))} className="shrink-0 rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
                      Get Aptos from Microsoft
                    </button>
                  )}
                  {d.fix === 'longTables' && (
                    <button type="button" onClick={() => void letTablesGoOn()} className="shrink-0 rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
                      Let it go on over the pages
                    </button>
                  )}
                  {d.file && d.range && (
                    <button type="button" onClick={() => goTo(d)} className="shrink-0 rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
                      {expert ? `Go to ${d.file}` : 'Show me'}
                    </button>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </footer>
    </div>
  );
}
