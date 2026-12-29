// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The window's state: the open document, the file being edited, its pages
// and problems, preferences and messages. Each edit goes to the shell at
// once and the pages are drawn again; there is no wait timer, so the page
// follows the typing as fast as Typst can draw it (principle 5).

import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ExportFailed } from './backend.ts';
import { useSearch } from './useSearch.ts';
import type { Search } from './useSearch.ts';
import type { Backend, Chapter, Diagnostic, DocumentInfo, ExportFormat, Finding, PlacedFrame, ParcelContents, ParcelWith, PrintedNumbers, Remark } from './backend.ts';
import { readComments, remarksOf } from '../comments/comments.ts';
import type { Reviewed } from '../comments/reviewed.ts';
import { sidecar } from '../comments/useComments.ts';
import type { Edit } from '../editor/visual/model.ts';
import { useAssistantEdits, useEditIn } from '../assistant/edits.ts';
import { applyPrefs, readPrefs, writePrefs } from './prefs.ts';
import type { Prefs } from './prefs.ts';
import { NotSaved, besideName, otherOf, useStopped } from './notSaved.ts';
import type { Answer, Stopped } from './notSaved.ts';
import { useSavingByItself } from './bySelf.ts';
import { useUnsavedCopy } from './unsaved.ts';
import type { Left } from './unsaved.ts';
import { LONG_MS, unlessOvertaken } from './overtaken.ts';
import { PagePictures } from './pagePictures.ts';

export interface Page {
  hash: string;
  width: number;
  height: number;
  svg: string;
}

/** What a drawing left: its pages, and the error that kept them older than the text, if one did. */
export interface Drawn {
  pages: Page[];
  stopped: string | null;
  /** They say ?? somewhere (issue #400). */
  unknown?: boolean;
}

export interface Toast {
  id: number;
  text: string;
  tone: 'neutral' | 'success' | 'danger';
  /**
   * Shown at once, even mid-sentence or in focus view, because work is at
   * risk or something the person asked for failed: every failure, and a
   * file changed on disk while it has unsaved edits. Typst's own errors
   * are in the status line, not here, so what typing causes never jumps in.
   */
  urgent: boolean;
  /** A button on the message, such as Undo. */
  action?: { label: string; run: () => void };
}

/** Typst that Quoin puts in a document for its frames and live data, not for writing in. */
export const OWN_FILE = /^quoin-(data|frames)\.typ$/;
const NO_CHAPTERS: readonly Chapter[] = [];
const NOTHING_PRINTED: PrintedNumbers = { references: {}, beside: {} };

/** What Basic calls each file: the document by its name, and a chapter by its heading, or its file's name where it has none (#173, #212). */
export function fileNames(doc: DocumentInfo, chapters: readonly Chapter[]): (file: string) => string {
  const plain = (f: string) => f.replace(/\.typ$/, '');
  const titles = new Map(chapters.map((c) => [c.file, c.title]));
  const name = (f: string): string => {
    // Kept beside the file it is another version of (#266), whose heading it has too.
    const other = otherOf(f);
    if (other && f !== doc.main && doc.files.includes(other.of)) return `${name(other.of)} ${other.which}`;
    if (f === doc.main) return doc.name;
    const title = titles.get(f);
    if (!title) return plain(f);
    return chapters.some((c) => c.file !== f && c.file !== doc.main && !otherOf(c.file) && c.title === title) ? `${title} (${plain(f)})` : title;
  };
  return name;
}
/** The files Basic lists: those to write in. */
export function basicFiles(doc: DocumentInfo, chapters: readonly Chapter[]): string[] {
  const here = chapters.map((c) => c.file).filter((f) => doc.files.includes(f));
  return here.length > 0 ? here : doc.files.filter((f) => f.endsWith('.typ') && !OWN_FILE.test(f));
}
/** Files the editor can show as text. Anything else (pictures, fonts) is listed but not opened. */
export const TEXT_FILE = /\.(typ|bib|ya?ml|toml|txt|md|csv|tsv|json|xml|svg)$/i;

interface Store {
  backend: Backend;
  prefs: Prefs;
  setPrefs: (change: Partial<Prefs>) => void;
  doc: DocumentInfo | null;
  /** The files a person writes in, in the order they print, read again on going from one to another. None where nothing tells them apart. */
  chapters: readonly Chapter[];
  loading: boolean;
  /** Another document is about to take this one's place, so nothing can be typed into it. */
  changing: boolean;
  file: string | null;
  text: string;
  unsaved: string[];
  pages: Page[];
  /** Frames on those pages (issue #34). */
  frames: PlacedFrame[];
  /** What the accessibility check found, or null before the first pages and where there is no compiler. */
  findings: Finding[] | null;
  /** The numbers on the pages. The same object until one changes. */
  printed: PrintedNumbers;
  diagnostics: Diagnostic[];
  millis: number | null;
  /** The pages are taking long to draw. */
  slow: boolean;
  /** From the oldest keystroke not yet on the page to its pages arriving, in ms (issue #47). */
  latency: number | null;
  /** True while the pages shown are older than the text, because of an error. */
  stale: boolean;
  /** The pages once every change made so far is on them. */
  drawnPages: () => Promise<Drawn>;
  /** Draws the pages again, when something other than the writing has changed. */
  redraw: () => Promise<void>;
  /** The pages of every copy for a row of a list, to print (issue #476). `drawn` hears how many are there and answers whether to go on; null when it did not, or one could not be drawn, which is said. `free` lets go of their pictures. */
  everyCopy: (count: number, drawn: (ready: number) => boolean) => Promise<{ pages: Page[]; free: () => void } | null>;
  openPath: (path: string) => Promise<void>;
  createAt: (path: string, starter?: string) => Promise<void>;
  /** Imports `source` as a new document at `path`; answers what did not come across, or null if it failed. */
  importAt: (path: string, source: string | File) => Promise<{ notes: string[]; /** It has headings or lists that were made by hand (issue #528). */ byHand: boolean } | null>;
  /** The folder of the document just made in this window, so it can be made ready to type in. */
  made: string | null;
  /** Opens the person's own copy of a sample (issue #38). */
  openSample: (id: string) => Promise<void>;
  /**
   * What asks before another document replaces one with unsaved changes
   * (#160): answers whether to go on. Without it nothing is replaced while
   * changes are unsaved.
   */
  askBeforeReplacing: (ask: (() => Promise<boolean>) | null) => void;
  /** Writing left behind for this document when Quoin last stopped, until it is answered for (#165). */
  left: Left | null;
  /** Brings that writing back unsaved, deletes it, or leaves it for the next time the document is opened. */
  answerLeft: (answer: 'back' | 'drop' | 'later') => void;
  /** A save that did not happen and is being asked about. */
  stopped: Stopped | null;
  answerStopped: (answer: Answer) => void;
  saveAsAt: (path: string) => Promise<void>;
  /** Gives the document another name, once all of it is saved. Answers why it did not, or null. */
  rename: (name: string) => Promise<string | null>;
  /** Answers whether it could be opened. */
  openFile: (file: string) => Promise<boolean>;
  /** New text for the open file. `sent` when the shell already has it, as after a visual edit. */
  edit: (text: string, sent?: boolean) => void;
  /** A file's text as it stands here, unsaved changes included. */
  textOf: (file: string) => Promise<string>;
  /** New text for any of the document's files, open or not, saved with the rest. */
  amend: (file: string, text: string) => void;
  /** Makes an edit in any file of the document; answers why it could not, or null. */
  editIn: (file: string, edit: Edit) => Promise<string | null>;
  /** Finding and replacing words in every file (issue #204); null without the desktop app. */
  search: Search | null;
  /** Writes every unsaved file. True when nothing is left unsaved. `quiet` for a save that is part of something else: no message, and no version of its own. */
  save: (quiet?: boolean) => Promise<boolean>;
  /** Saves without asking anything, for a person who has Quoin save by itself. True when nothing is left unsaved. */
  saveQuietly: () => Promise<boolean>;
  /** Something was saved by itself and has no version yet. */
  owed: boolean;
  /** Sets what follows a save, which is a version for those who asked for one of each (issue #29). */
  followSaves: (then: (() => Promise<void>) | null) => void;
  /** Keeps what to wait for so that all that was typed is in the text. */
  followTyping: (wait: (() => Promise<void>) | null) => void;
  /** Has `then` run as part of each write of the document, by hand or not. It must not throw. */
  followWrites: (then: (() => Promise<void>) | null) => void;
  /** Opens a file someone chose by its name, ready to go on writing in. */
  visit: (file: string) => void;
  /** Has `go` open the files chosen by name, while the writing is on screen. */
  followVisits: (go: ((file: string) => void) | null) => void;
  exportAs: (path: string, format: ExportFormat) => Promise<void>;
  /** The document's comments, as a Word file takes them (#278). */
  remarks: () => Promise<Remark[]>;
  /** What there is to send of the document as one file. */
  parcelContents: () => Promise<ParcelContents>;
  sendAs: (path: string, chosen: ParcelWith) => Promise<void>;
  /** What a reviewed Word file brings, against the text as it is now (#278). */
  readReviewed: (path: string) => Promise<Reviewed>;
  /** Files changed outside Quoin: load the new text, keeping unsaved edits. */
  changedOnDisk: (files: string[]) => Promise<void>;
  /**
   * For work that replaces files on disk with other versions of them. Saves
   * the text, holds the writing still until the new files are on screen, and
   * loads them whether or not the work went well. Null when the text could
   * not be saved, which has been said, and then the work is not started.
   */
  replaceOnDisk: <T extends { files: string[] }>(work: () => Promise<T>) => Promise<T | null>;
  /** Counts changes made outside Quoin, so views of other files can read them again. */
  diskChanges: number;
  /** The other version of a file whose differences are on screen (#266). */
  differing: string | null;
  setDiffering: (file: string | null) => void;
  /** Deletes the other version of `of`, and shows `of` where that was on screen. */
  removeKept: (file: string, of: string) => Promise<void>;
  toasts: Toast[];
  say: (text: string, tone?: Toast['tone'], urgent?: boolean, action?: Toast['action']) => void;
  /** What the person knows a file as, for a message that names it. */
  nameOf: (file: string) => string;
  dismiss: (id: number) => void;
}

const Context = createContext<Store | null>(null);

export function useStore(): Store {
  const store = useContext(Context);
  if (!store) throw new Error('useStore needs a StoreProvider');
  return store;
}

interface Held {
  text: string;
  saved: boolean;
  disk?: string;
  /** Another version on disk that the person has been told of. */
  told?: string;
}

/** The first few of these names, and how many more. */
const someOf = (names: string[]) => new Intl.ListFormat('en-GB').format(names.length > 3 ? [...names.slice(0, 2), `${names.length - 2} more files`] : names);

/** A file's text just as it is on disk. */
const fromDisk = (text: string): Held => ({ text, saved: true, disk: text });

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function StoreProvider({ backend, children }: { backend: Backend; children: ReactNode }) {
  const [prefs, setPrefsState] = useState<Prefs>(readPrefs);
  const [doc, setDoc] = useState<DocumentInfo | null>(null);
  const [loading, setLoading] = useState(false);
  const [changing, setChanging] = useState(false);
  const [file, setFile] = useState<string | null>(null);
  const [text, setText] = useState('');
  const [unsaved, setUnsaved] = useState<string[]>([]);
  const [pages, setPages] = useState<Page[]>([]);
  const [frames, setFrames] = useState<PlacedFrame[]>([]);
  const [findings, setFindings] = useState<Finding[] | null>(null);
  const [printed, setPrinted] = useState(NOTHING_PRINTED);
  const [diagnostics, setDiagnostics] = useState<Diagnostic[]>([]);
  const [millis, setMillis] = useState<number | null>(null);
  const [slow, setSlow] = useState(false);
  const [latency, setLatency] = useState<number | null>(null);
  /** When the oldest edit not yet drawn was made. */
  const typedAt = useRef<number | null>(null);
  const [stale, setStale] = useState(false);
  const [chapters, setChapters] = useState<readonly Chapter[]>(NO_CHAPTERS);
  const [toasts, setToasts] = useState<Toast[]>([]);

  /** Text of every file opened in this document, whether it is saved, and what the file last held on disk where that is known. */
  const texts = useRef(new Map<string, Held>());
  /** Page drawings by hash, so unchanged pages never cross from the shell again. */
  const drawn = useRef(new Map<string, Page>());
  /** The pictures on them, which cross once too. */
  const pictures = useRef(new PagePictures());
  /** Edits and compiles run one after another, in the order they were made. */
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const compiling = useRef(false);
  /** The drawing under way, or the one that finished last. */
  const drawing = useRef<Promise<void>>(Promise.resolve());
  /** The pages it left, and what stopped it where they are older than the text. */
  const last = useRef<Drawn>({ pages: [], stopped: null });
  const again = useRef(false);
  const nextToast = useRef(1);
  /** The file on screen, for work that outlives a render. */
  const shownFile = useRef<string | null>(null);
  /** Puts a file and its text on screen, always together: one file's text under another's name would be saved over it. */
  const present = useCallback((name: string, words: string) => {
    shownFile.current = name;
    setFile(name);
    setText(words);
  }, []);
  /** A file's text as it stands here, read from disk the first time. */
  const load = useCallback(
    async (target: string): Promise<Held> => {
      const held = texts.current;
      const had = held.get(target);
      if (had) return had;
      const read = fromDisk(await backend.read(target));
      // It may have been given new text while the disk was read.
      const now = held.get(target) ?? read;
      held.set(target, now);
      return now;
    },
    [backend],
  );

  useLayoutEffect(() => applyPrefs(prefs), [prefs]);

  const setPrefs = useCallback((change: Partial<Prefs>) => {
    setPrefsState((old) => {
      const next = { ...old, ...change };
      writePrefs(next);
      return next;
    });
  }, []);

  /** What the person knows a file as: its path in Expert, and its name in the list of files in Basic. */
  const calls = useRef<(file: string) => string>((f) => f);
  const named = doc && prefs.mode !== 'expert' ? fileNames(doc, chapters) : null;
  // One that is not there has no name but the one the document gives it.
  calls.current = (f) => (named && doc?.files.includes(f) ? named(f) : f);
  const nameOf = useCallback((f: string) => calls.current(f), []);
  const say = useCallback((words: string, tone: Toast['tone'] = 'neutral', urgent = tone === 'danger', action?: Toast['action']) => {
    const id = nextToast.current++;
    // Only the newest message keeps a button: an older Undo would undo the wrong step.
    // One said again, such as by a key held down, takes the place of the last.
    setToasts((all) => [...all.filter((t) => t.text !== words && !(action && t.action)).slice(-3), { id, text: words, tone, urgent, ...(action ? { action } : {}) }]);
  }, []);
  const dismiss = useCallback((id: number) => setToasts((all) => all.filter((t) => t.id !== id)), []);

  const draw = useCallback(async () => {
    compiling.current = true;
    try {
      do {
        again.current = false;
        // Only edits made before this compile starts are on its pages.
        const since = typedAt.current;
        typedAt.current = null;
        const of = texts.current;
        const out = await unlessOvertaken(backend.compile([...drawn.current.keys(), ...pictures.current.names()]), () => again.current, setSlow);
        // Another document was opened meanwhile, and these are not its pages.
        if (of !== texts.current) again.current = true;
        if (!out || of !== texts.current) continue;
        if (since !== null) setLatency(performance.now() - since);
        setDiagnostics(out.diagnostics);
        setMillis(out.millis);
        if (out.pages) {
          const next: Page[] = [];
          const keep = new Map<string, Page>();
          pictures.current.add(out.pictures ?? []);
          for (const p of out.pages) {
            // The same page as before stays the same object, so it is not looked at again.
            const page = keep.get(p.hash) ?? drawn.current.get(p.hash) ?? { hash: p.hash, width: p.width, height: p.height, svg: pictures.current.drawn(p.hash, p.svg ?? '') };
            keep.set(p.hash, page);
            next.push(page);
          }
          drawn.current = keep;
          pictures.current.keepOnly(keep);
          last.current = { pages: next, stopped: null, unknown: out.diagnostics.some((d) => d.fix === 'pointer' || typeof d.fix === 'object') };
          setPages(next);
          // It was written in meanwhile. What lies where is said with the next pages.
          if (out.behind) again.current = true;
          else {
            // The same empty list each time, so a document without frames draws no more than before.
            setFrames((old) => (old.length === 0 && !out.frames?.length ? old : (out.frames ?? [])));
            setFindings(out.findings ?? null);
            const numbers = out.printed ?? NOTHING_PRINTED;
            // Most letters change none, and then nothing is drawn anew for them.
            setPrinted((old) => (JSON.stringify(old) === JSON.stringify(numbers) ? old : numbers));
          }
          setStale(false);
        } else {
          last.current = { ...last.current, stopped: out.diagnostics.find((d) => d.severity === 'error')?.message ?? 'Typst could not draw them' };
          setStale(true);
        }
      } while (again.current);
    } catch (e) {
      last.current = { ...last.current, stopped: message(e) };
      say(`The pages could not be drawn: ${message(e)}`, 'danger');
    } finally {
      compiling.current = false;
    }
  }, [backend, say]);
  const compile = useCallback(async () => {
    if (compiling.current) again.current = true;
    else await (drawing.current = draw());
  }, [draw]);
  const drawnPages = useCallback(async () => {
    await queue.current;
    await drawing.current;
    return last.current;
  }, []);

  const everyCopy = useCallback(
    async (count: number, drawn: (ready: number) => boolean) => {
      const copies = backend.copies!;
      const before = (await copies.find())?.shown ?? 1;
      // Theirs alone: the preview lets go of a picture that its pages no longer show.
      const shows = new PagePictures();
      const free = () => shows.keepOnly(new Set());
      const all: Page[] = [];
      try {
        for (let row = 1; row <= count; row++) {
          await copies.show(row);
          const out = await backend.compile(shows.names());
          if (!out.pages) throw new Error(`The copy for row ${row} has an error: ${out.diagnostics.find((d) => d.severity === 'error')?.message ?? 'Typst could not draw it'}`);
          shows.add(out.pictures ?? []);
          for (const p of out.pages) all.push({ hash: p.hash, width: p.width, height: p.height, svg: shows.drawn(`${row} ${p.hash}`, p.svg ?? '') });
          if (!drawn(row)) return free(), null;
        }
        return { pages: all, free };
      } catch (e) {
        free();
        say(`Nothing was printed. ${message(e)}`, 'danger');
        return null;
      } finally {
        await copies.show(before);
        void compile();
      }
    },
    [backend, compile, say],
  );

  /** Waits for the letters that are not in the text yet (issue #323). */
  const typed = useRef<(() => Promise<void>) | null>(null);
  /**
   * Every file as it was typed, and Typst at rest. The shell sets the pages
   * again for a file that goes out, and nothing can be written meanwhile: with
   * a loop that never ends, not even saved.
   */
  const settled = useCallback(async () => {
    await typed.current?.();
    await queue.current;
    const done = await Promise.race([drawing.current.then(() => true), new Promise<false>((r) => setTimeout(() => r(false), LONG_MS))]);
    if (!done) throw new Error('The pages are still being drawn. Try again once they are there.');
  }, []);

  const { left, setLeft, keep, look } = useUnsavedCopy({ backend: backend.unsaved, root: doc?.root, unsaved, texts, say });
  const markUnsaved = () => setUnsaved([...texts.current].filter(([, t]) => !t.saved).map(([f]) => f));

  const show = useCallback(
    // `mine` is writing to go on with that is not saved yet.
    async (info: DocumentInfo, mine: [string, Held][] = []) => {
      const before = texts.current;
      texts.current = new Map(mine);
      drawn.current = new Map();
      pictures.current.keepOnly(drawn.current);
      let main: string;
      try {
        main = (await load(info.main)).text;
      } catch (e) {
        if (mine.length > 0) {
          texts.current = before;
          throw e;
        }
        // The shell has left the old document, so the window does too: its
        // text must never be saved into this one's folder.
        setDoc(null);
        setFile(null);
        shownFile.current = null;
        setUnsaved([]);
        throw e;
      }
      // All at once, so nothing is ever drawn from two documents.
      setDoc(info);
      present(info.main, main);
      setChanging(false);
      last.current = { pages: [], stopped: null };
      setPages([]);
      setFindings(null);
      setPrinted(NOTHING_PRINTED);
      setFrames([]);
      setDiagnostics([]);
      markUnsaved();
      setStale(false);
      look();
      // As it stands now: it can be typed in again already.
      for (const [f] of mine) await backend.setSource(f, texts.current.get(f)!.text);
      if (info.note) say(info.note, 'neutral', true);
      await compile();
    },
    [backend, load, present, compile, look, say],
  );

  const quietly = useRef(() => Promise.resolve(true));
  const replaceAsk = useRef<(() => Promise<boolean>) | null>(null);
  const askBeforeReplacing = useCallback((ask: (() => Promise<boolean>) | null) => {
    replaceAsk.current = ask;
  }, []);
  const run = useCallback(
    async (task: () => Promise<DocumentInfo>, failure: string) => {
      // Every way of opening another document comes through here, so this
      // is where unsaved writing is kept from being thrown away (#160).
      if (!(await quietly.current())) {
        const ask = replaceAsk.current;
        if (!ask || !(await ask())) return;
      }
      setLoading(true);
      setChanging(true);
      try {
        // Edits still on their way belong to the document that is open now.
        await queue.current;
        await show(await task());
      } catch (e) {
        say(`${failure}: ${message(e)}`, 'danger');
      } finally {
        setChanging(false);
        setLoading(false);
      }
    },
    [show, say],
  );

  /** The second click of a double-click asks for nothing new (#182). */
  const opening = useRef(new Set<string>());
  const once = useCallback(async (what: string, go: () => Promise<void>) => {
    if (opening.current.has(what)) return;
    opening.current.add(what);
    try {
      await go();
    } finally {
      opening.current.delete(what);
    }
  }, []);
  const openPath = useCallback((path: string) => once(path, () => run(() => backend.open(path), 'That could not be opened')), [backend, once, run]);
  const [made, setMade] = useState<string | null>(null);
  const createAt = useCallback(
    (path: string, starter?: string) =>
      run(async () => {
        const info = await backend.create(path, starter);
        setMade(info.root);
        return info;
      }, 'The new document could not be made'),
    [backend, run],
  );
  const openSample = useCallback((id: string) => once(`sample ${id}`, () => run(() => backend.openSample!(id), 'The sample could not be opened')), [backend, once, run]);

  const importAt = useCallback(
    async (path: string, source: string | File) => {
      let came: { notes: string[]; main: string } | null = null;
      await run(async () => {
        const imported = await backend.importDocument!(path, source);
        came = { notes: imported.notes, main: imported.document.main };
        return imported.document;
      }, 'That could not be imported');
      if (!came) return null;
      const { notes, main } = came as { notes: string[]; main: string };
      const found = await backend.madeByHand?.(main).catch(() => []);
      return { notes, byHand: (found?.length ?? 0) > 0 };
    },
    [backend, run],
  );

  const openFile = useCallback(
    async (next: string) => {
      try {
        present(next, (await load(next)).text);
        return true;
      } catch (e) {
        say(`${nameOf(next)} could not be opened: ${message(e)}`, 'danger');
        return false;
      }
    },
    [load, present, say, nameOf],
  );

  /** Keeps new, unsaved text for a file, and shows it if the file is on screen. */
  const hold = (target: string, next: string) => {
    texts.current.set(target, { ...texts.current.get(target), text: next, saved: false });
    if (target === shownFile.current) setText(next);
  };

  const change = useCallback(
    (target: string, next: string, sent: boolean) => {
      hold(target, next);
      typedAt.current ??= performance.now();
      markUnsaved();
      queue.current = queue.current
        .then(() => (sent ? undefined : backend.setSource(target, next)))
        // Not waited for: with a loop that never ends, what comes next, such as
        // taking it out or saving, would wait for good.
        .then(() => void compile())
        .catch((e: unknown) => say(message(e), 'danger'));
    },
    [backend, compile, say],
  );
  const edit = useCallback(
    (next: string, sent = false) => {
      if (file) change(file, next, sent);
    },
    [file, change],
  );
  const amend = useCallback((target: string, next: string) => change(target, next, false), [change]);

  /** Takes new text for any file of the document that the shell already has. */
  const adopt = useCallback(
    (target: string, next: string) => {
      if (texts.current.get(target)?.text === next) return;
      hold(target, next);
      markUnsaved();
      // Not waited for, so that files changed one after another are drawn together.
      void compile();
    },
    [compile],
  );
  const textOf = useCallback(async (target: string) => (await load(target)).text, [load]);
  const make = useEditIn({ backend, queue, textOf, adopt });
  const editIn = useCallback(
    (target: string, e: Edit) =>
      make(target, e).then(
        (made) => (made ? null : `${nameOf(target)} changed meanwhile. Try again.`),
        (why: unknown) => message(why),
      ),
    [make],
  );
  useAssistantEdits({ backend, textOf, make, say, nameOf });
  const search = useSearch({ backend, queue, textOf, make, say, nameOf });

  const answerLeft = useCallback(
    (answer: 'back' | 'drop' | 'later') => {
      setLeft(null);
      if (!left || answer === 'later') return;
      const { id, files } = left;
      void (async () => {
        try {
          if (answer === 'back') {
            for (const { file: f, text: words } of files) {
              // Read first, so that a change made outside Quoin can still be told.
              await load(f).catch(() => undefined);
              amend(f, words);
            }
            if (!files.some((f) => f.file === shownFile.current)) await openFile(files[0]!.file);
            say('Your writing is back. It is not saved yet.');
            // The old copy goes only when there is a new one.
            if (!(await keep())) return;
          }
          await backend.unsaved!.done(id);
        } catch (e) {
          say(`The copy could not be deleted: ${message(e)}`, 'danger');
        }
      })();
    },
    [left, setLeft, load, amend, openFile, keep, backend, say],
  );

  const follow = useRef<(() => Promise<void>) | null>(null);
  const beside = useRef<(() => Promise<void>) | null>(null);
  const followTyping = useCallback((wait: (() => Promise<void>) | null) => void (typed.current = wait), []);
  const visitor = useRef<((file: string) => void) | null>(null);
  const followVisits = useCallback((go: ((file: string) => void) | null) => void (visitor.current = go), []);
  const visit = useCallback((f: string) => (visitor.current ?? openFile)(f), [openFile]);
  const followWrites = useCallback((then: (() => Promise<void>) | null) => void (beside.current = then), []);
  const followSaves = useCallback((then: (() => Promise<void>) | null) => {
    follow.current = then;
  }, []);
  /**
   * Writes every unsaved file, in turn with the edits, and answers how many
   * it wrote. Someone may type while a file is being written: what they
   * typed is not on disk, so it stays unsaved and is written in its turn.
   * `over` writes a file whatever is there now.
   */
  const writeAll = useCallback(async (over = false) => {
    const held = texts.current;
    const written = new Set<string>();
    // Each turn is one more pass over what was typed during the last. Nobody types through this many.
    for (let turn = 0; turn < 20; turn++) {
      const pending = [...held].filter(([, t]) => !t.saved);
      if (pending.length === 0) break;
      const writing = queue.current.then(async () => {
        for (const [f] of pending) {
          const text = held.get(f)?.text;
          if (text === undefined) continue;
          try {
            await backend.write(f, text, over ? undefined : held.get(f)?.disk);
          } catch (e) {
            if (e instanceof NotSaved) e.file = f;
            throw e;
          }
          written.add(f);
          const now = held.get(f);
          if (now) held.set(f, { text: now.text, saved: now.text === text, disk: text });
        }
      });
      queue.current = writing.catch(() => undefined);
      await writing;
    }
    if (written.size > 0) await beside.current?.();
    return [...written];
  }, [backend]);

  const { stopped, ask, answerStopped } = useStopped();

  const { saveQuietly: saveNow, settle, owed } = useSavingByItself({
    prefs,
    root: doc?.root,
    unsaved,
    texts,
    busy: loading || changing || stopped !== null || left !== null,
    write: () => writeAll().finally(markUnsaved),
    version: async () => follow.current?.(),
    say,
  });
  const saveQuietly = useCallback(async () => {
    await typed.current?.();
    return saveNow();
  }, [saveNow]);
  quietly.current = saveQuietly;

  const saveAsAt = useCallback(
    async (path: string) => {
      const current = file;
      setLoading(true);
      setChanging(true);
      try {
        await queue.current;
        const info = await backend.saveAs(path, Object.fromEntries([...texts.current].map(([f, t]) => [f, t.text])));
        // The copy has what was last saved, and is the document open from
        // here on; the unsaved text goes into it.
        try {
          await writeAll(true);
        } catch (e) {
          setDoc(info);
          markUnsaved();
          say(`${info.name} was made and is open, but your latest changes are not saved in it yet: ${message(e)}`, 'danger');
          return;
        }
        // A folder that has gone takes with it what was never opened here.
        const lost = (doc?.files ?? []).filter((f) => !info.files.includes(f));
        await show(info);
        if (current && current !== info.main) await openFile(current);
        if (lost.length === 0) say(`Saved a copy as ${info.name}.`, 'success');
        else say(`Saved your writing as ${info.name}. ${someOf(lost)} went with the old folder and ${lost.length === 1 ? 'is' : 'are'} not in it.`, 'neutral', true);
      } catch (e) {
        say(`The copy could not be saved: ${message(e)}`, 'danger');
      } finally {
        setChanging(false);
        setLoading(false);
      }
    },
    [backend, doc, file, show, openFile, writeAll, say],
  );

  /** Goes on with the same document where `there` says it is now, with what is not saved yet. */
  const goOn = useCallback(
    async (there: (held: [string, Held][]) => Promise<DocumentInfo>) => {
      setChanging(true);
      try {
        await queue.current;
        const held = [...texts.current];
        const shown = shownFile.current;
        const info = await there(held);
        await show(info, held.filter(([, t]) => !t.saved));
        if (shown && shown !== info.main && (texts.current.has(shown) || info.files.includes(shown))) await openFile(shown);
      } finally {
        setChanging(false);
      }
    },
    [show, openFile],
  );
  const goOnAt = useCallback((path: string) => goOn((held) => backend.findAgain!(path, Object.fromEntries(held.flatMap(([f, t]) => (t.disk === undefined ? [] : [[f, t.disk]]))))), [backend, goOn]);

  const [differing, setDiffering] = useState<string | null>(null);
  const save = useCallback(async (quiet = false) => {
    await typed.current?.();
    const isSaved = () => ![...texts.current.values()].some((t) => !t.saved);
    if (isSaved()) {
      if (!quiet) {
        say('Everything is saved.');
        await settle();
      }
      return true;
    }
    /** Other versions put beside the person's own. */
    const beside: string[] = [];
    // Until it is saved, or the person has had enough.
    for (;;) {
      try {
        const written = await writeAll();
        markUnsaved();
        const names = beside.map(!doc || prefs.mode === 'expert' ? (f) => f : fileNames({ ...doc, files: [...doc.files, ...beside] }, chapters));
        const kept = beside.length > 0 ? ` The other version is kept as ${names.join(' and ')}.` : '';
        if (!quiet || kept) say((written.length === 1 ? `Saved ${nameOf(written[0]!)}.` : `Saved ${written.length} files.`) + kept, 'success', false, beside.length > 0 && backend.comparing?.compareKept ? { label: 'See what differs', run: () => setDiffering(beside[0]!) } : undefined);
        if (!quiet) await settle(true);
        return isSaved();
      } catch (e) {
        markUnsaved();
        if (!(e instanceof NotSaved)) {
          say(`Not saved: ${message(e)}`, 'danger');
          return false;
        }
        const f = e.file;
        const answer = await ask(e);
        if (answer.do === 'cancel') return false;
        if (answer.do === 'elsewhere') {
          await saveAsAt(answer.path);
          return isSaved();
        }
        try {
          if (answer.do === 'found') await goOnAt(answer.path);
          if (answer.do === 'both' || answer.do === 'replace') {
            // What is there now is what the person has answered about: if it changes again, they are asked again.
            const theirs = await backend.read(f).catch((why: unknown) => {
              if (answer.do === 'both') throw why;
              return undefined;
            });
            if (answer.do === 'both') {
              const name = besideName(f, await backend.files());
              await backend.write(name, theirs!);
              beside.push(name);
              const files = await backend.files();
              setDoc((d) => (d ? { ...d, files } : d));
            }
            const now = texts.current.get(f);
            if (now) texts.current.set(f, { text: now.text, saved: now.saved, disk: theirs });
          }
        } catch (why) {
          say(`Not saved: ${message(why)}`, 'danger');
          return false;
        }
      }
    }
  }, [backend, chapters, doc, prefs.mode, writeAll, ask, saveAsAt, goOnAt, say, settle]);

  const rename = useCallback(
    async (name: string) => {
      if (!(await save(true))) return 'It has changes that are not saved yet. Save it first.';
      try {
        await goOn(() => backend.rename!(name));
        say(`The document is called ${name} now.`, 'success');
        return null;
      } catch (e) {
        return message(e);
      }
    },
    [backend, goOn, save, say],
  );

  const remarks = useCallback(async () => remarksOf(readComments(await sidecar(backend)).threads, textOf), [backend, textOf]);
  const readReviewed = useCallback(async (path: string) => {
    await queue.current;
    return backend.readReviewed!(path);
  }, [backend]);
  /** The button that opens a file just made or, where it is not `one` to look at, its folder. */
  const lookAt = useCallback(
    (path: string, one: boolean): Toast['action'] => {
      if (!backend.openMade) return undefined;
      const to = one ? path : path.replace(/[^\\/]*$/, '');
      return { label: one ? 'Open' : 'Open the folder', run: () => void backend.openMade!(to).catch((e: unknown) => say(`It could not be opened: ${message(e)}`, 'danger')) };
    },
    [backend, say],
  );
  const exportAs = useCallback(
    async (path: string, format: ExportFormat) => {
      try {
        await settled();
        const copies = format.kind === 'pdf' || format.kind === 'labels' ? format.copies : undefined;
        if (copies) say(format.kind === 'labels' ? 'Making one for each row. You can go on writing.' : 'Making the copies. You can go on writing.');
        const written = await (copies ? (format.kind === 'labels' ? backend.copies!.export(path, null, format.first) : backend.copies!.export(path, copies.by)) : (format.kind === 'docx' || format.kind === 'pdf') && format.comments ? backend.exportDocument(path, { kind: format.kind, ...(format.smaller ? { smaller: true } : {}) }, await remarks()) : backend.exportDocument(path, format));
        const name = (p: string) => p.split(/[\\/]/).pop();
        const one = written.length === 1 && !copies?.by;
        say(copies?.by ? `Exported ${written.length === 1 ? 'a PDF' : `${written.length} PDFs`} to the folder ${written[0]!.split(/[\\/]/).at(-2)}.` : written.length > 1 ? `Exported ${written.length} pictures, ${name(written[0]!)} to ${name(written.at(-1)!)}.` : `Exported ${name(written[0] ?? path)}.${last.current.unknown ? ' It says ?? where it points at something that is not in the document.' : ''}${format.kind === 'booklet' ? ' Print it on both sides, turned over the short edge, and fold the sheets together.' : format.kind === 'labels' ? ' Print it at 100% or “actual size”, not to fit the page.' : ''}`, 'success', false, lookAt(written[0] ?? path, one));
      } catch (e) {
        // Say what Typst found, which for a standard is what to change.
        const first = e instanceof ExportFailed ? e.diagnostics.find((d) => d.severity === 'error') : undefined;
        const detail = first ? ` ${first.message}${first.hints?.length ? ` (${first.hints.join('; ')})` : ''}.` : '';
        say(`Nothing was written: ${message(e)}${detail}`, 'danger', true);
      }
    },
    [backend, remarks, say, settled, lookAt],
  );

  const parcelContents = useCallback(async () => {
    await settled();
    return backend.parcel!.contents();
  }, [backend, settled]);
  const sendAs = useCallback(
    async (path: string, chosen: ParcelWith) => {
      try {
        await settled();
        await backend.parcel!.send(path, chosen);
        say(`Made ${path.split(/[\\/]/).pop()}. It is ready to send.`, 'success', false, lookAt(path, false));
      } catch (e) {
        say(`Nothing was written: ${message(e)}`, 'danger', true);
      }
    },
    [backend, say, settled, lookAt],
  );

  const removeKept = useCallback(
    async (kept: string, of: string) => {
      const name = fileNames(doc!, chapters)(kept);
      try {
        await queue.current;
        if (shownFile.current === kept && !(await openFile(of))) return;
        const files = await backend.removeKept!(kept);
        texts.current.delete(kept);
        markUnsaved();
        setDoc((d) => (d ? { ...d, files } : d));
        say(`Removed ${name}.`, 'success');
      } catch (e) {
        say(`${name} was not removed: ${message(e)}`, 'danger');
      }
    },
    [backend, chapters, doc, openFile, say],
  );

  const [diskChanges, setDiskChanges] = useState(0);
  const changedOnDisk = useCallback(
    async (changed: string[]) => {
      if (!doc) return;
      try {
        // Fails when the folder itself has gone, and then what is held of its files is all there is.
        await backend.files();
        const kept: string[] = [];
        for (const f of changed) {
          if (!texts.current.has(f)) continue;
          let fresh: string;
          try {
            // In turn with the saves, so that what was there before one is not taken for a change.
            const reading = queue.current.then(() => backend.read(f));
            queue.current = reading.then(() => undefined, () => undefined);
            fresh = await reading;
          } catch {
            // Deleted or renamed: drop it; the file list below says so. Unsaved text is kept, so it can be saved again.
            if (texts.current.get(f)?.saved) texts.current.delete(f);
            continue;
          }
          // Looked up after the read: someone may have typed meanwhile.
          const entry = texts.current.get(f);
          if (!entry) continue;
          if (entry.saved || entry.text === fresh) {
            texts.current.set(f, fromDisk(fresh));
            if (f === shownFile.current) setText(fresh);
            // The shell may hold text of its own for it, from before a save.
            queue.current = queue.current.then(() => backend.setSource(f, fresh)).catch(() => undefined);
          } else if (fresh !== entry.disk && fresh !== entry.told) {
            // `disk` stays as it was, so that saving asks which to keep.
            texts.current.set(f, { ...entry, told: fresh });
            kept.push(f);
          }
        }
        markUnsaved();
        const files = await backend.files();
        setDoc((d) => (d ? { ...d, files } : d));
        setDiskChanges((n) => n + 1);
        if (kept.length > 0) say(`${kept.map(nameOf).join(', ')} changed outside Quoin. Your unsaved edits are kept, and Quoin will ask what to do with the other version when you save.`, 'neutral', true);
        await queue.current;
        await compile();
      } catch (e) {
        say(`Changes made outside Quoin could not be loaded: ${message(e)}`, 'danger');
      }
    },
    [backend, doc, compile, say],
  );

  /**
   * Reads the open files again when the window is come back to: a shared
   * folder or a drive may change without a word to the shell.
   */
  const catchUp = useCallback(async () => {
    await queue.current;
    const changed: string[] = [];
    for (const [f, t] of [...texts.current]) {
      if (t.disk === undefined) continue;
      const now = await backend.read(f).catch(() => null);
      if (now !== null && now !== t.disk && now !== t.told && texts.current.get(f) === t) changed.push(f);
    }
    if (changed.length > 0) await changedOnDisk(changed);
  }, [backend, changedOnDisk]);
  useEffect(() => {
    const look = () => void catchUp();
    window.addEventListener('focus', look);
    return () => window.removeEventListener('focus', look);
  }, [catchUp]);

  const replaceOnDisk = useCallback(
    async <T extends { files: string[] }>(work: () => Promise<T>): Promise<T | null> => {
      setChanging(true);
      try {
        if (!(await save(true))) return null;
        const working = queue.current.then(work);
        queue.current = working.then(
          () => undefined,
          () => undefined,
        );
        // Work that fails may still have reached some of the files.
        let files = [...texts.current.keys()];
        try {
          const done = await working;
          files = done.files;
          return done;
        } finally {
          if (files.length > 0) await changedOnDisk(files);
        }
      } finally {
        setChanging(false);
      }
    },
    [save, changedOnDisk],
  );

  const root = doc?.root;
  const files = doc?.files;
  useEffect(() => {
    let live = true;
    const read = root === undefined ? undefined : backend.chapters?.();
    if (!read) setChapters(NO_CHAPTERS);
    else read.then((all) => live && setChapters(all), () => {});
    return () => {
      live = false;
    };
  }, [backend, root, files, file, diskChanges]);

  const value = useMemo<Store>(
    () => ({ backend, prefs, setPrefs, doc, chapters, loading, changing, file, text, unsaved, pages, frames, findings, printed, diagnostics, millis, slow, latency, stale, drawnPages, redraw: compile, everyCopy, openPath, createAt, importAt, openSample, askBeforeReplacing, left, answerLeft, made, stopped, answerStopped, saveAsAt, rename, openFile, edit, textOf, amend, editIn, search, save, saveQuietly, owed, followSaves, followTyping, followWrites, followVisits, visit, exportAs, remarks, parcelContents, sendAs, readReviewed, changedOnDisk, replaceOnDisk, diskChanges, differing, setDiffering, removeKept, toasts, say, nameOf, dismiss }),
    [backend, prefs, setPrefs, doc, chapters, loading, changing, file, text, unsaved, pages, frames, findings, printed, diagnostics, millis, slow, latency, stale, drawnPages, compile, openPath, createAt, importAt, openSample, askBeforeReplacing, left, answerLeft, made, stopped, answerStopped, saveAsAt, rename, openFile, edit, textOf, amend, editIn, search, save, saveQuietly, owed, followSaves, followTyping, followWrites, followVisits, visit, exportAs, remarks, parcelContents, sendAs, readReviewed, changedOnDisk, replaceOnDisk, diskChanges, differing, setDiffering, removeKept, toasts, say, nameOf, dismiss],
  );
  return <Context.Provider value={value}>{children}</Context.Provider>;
}
