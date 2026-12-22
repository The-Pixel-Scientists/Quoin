// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The window's state: the open document, the file being edited, its pages
// and problems, preferences and messages. Each edit goes to the shell at
// once and the pages are drawn again; there is no wait timer, so the page
// follows the typing as fast as Typst can draw it (principle 5).

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ExportFailed } from './backend.ts';
import type { Backend, Diagnostic, DocumentInfo, ExportFormat, PlacedFrame } from './backend.ts';
import { useAssistantEdits } from '../assistant/edits.ts';
import { applyPrefs, readPrefs, writePrefs } from './prefs.ts';
import type { Prefs } from './prefs.ts';

export interface Page {
  hash: string;
  width: number;
  height: number;
  svg: string;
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

/** Files the editor can show as text. Anything else (pictures, fonts) is listed but not opened. */
export const TEXT_FILE = /\.(typ|bib|ya?ml|toml|txt|md|csv|tsv|json|xml|svg)$/i;

interface Store {
  backend: Backend;
  prefs: Prefs;
  setPrefs: (change: Partial<Prefs>) => void;
  doc: DocumentInfo | null;
  loading: boolean;
  file: string | null;
  text: string;
  unsaved: string[];
  pages: Page[];
  /** Frames on those pages (issue #34). */
  frames: PlacedFrame[];
  diagnostics: Diagnostic[];
  millis: number | null;
  /** From the oldest keystroke not yet on the page to its pages arriving, in ms (issue #47). */
  latency: number | null;
  /** True while the pages shown are older than the text, because of an error. */
  stale: boolean;
  openPath: (path: string) => Promise<void>;
  createAt: (path: string, starter?: string) => Promise<void>;
  /** Imports `source` as a new document at `path`; answers what did not come across, or null if it failed. */
  importAt: (path: string, source: string) => Promise<string[] | null>;
  /** Counts documents made in this window, so the newest can be made ready to type in. */
  made: number;
  /** Opens the person's own copy of a sample (issue #38). */
  openSample: (id: string) => Promise<void>;
  /**
   * What asks before another document replaces one with unsaved changes
   * (#160): answers whether to go on. Without it nothing is replaced while
   * changes are unsaved.
   */
  askBeforeReplacing: (ask: (() => Promise<boolean>) | null) => void;
  saveAsAt: (path: string) => Promise<void>;
  openFile: (file: string) => Promise<void>;
  /** New text for the open file. `sent` when the shell already has it, as after a visual edit. */
  edit: (text: string, sent?: boolean) => void;
  /** A file's text as it stands here, unsaved changes included. */
  textOf: (file: string) => Promise<string>;
  /** New text for any of the document's files, open or not, saved with the rest. */
  amend: (file: string, text: string) => void;
  /** Writes every unsaved file. True when nothing is left unsaved. `quiet` for a save that is part of something else: no message, and no version of its own. */
  save: (quiet?: boolean) => Promise<boolean>;
  /** Counts the person's own saves, so a version can follow each (issue #29). */
  saves: number;
  exportAs: (path: string, format: ExportFormat) => Promise<void>;
  /** Files changed outside Quoin: load the new text, keeping unsaved edits. */
  changedOnDisk: (files: string[]) => Promise<void>;
  /** Counts changes made outside Quoin, so views of other files can read them again. */
  diskChanges: number;
  toasts: Toast[];
  say: (text: string, tone?: Toast['tone'], urgent?: boolean, action?: Toast['action']) => void;
  dismiss: (id: number) => void;
}

const Context = createContext<Store | null>(null);

export function useStore(): Store {
  const store = useContext(Context);
  if (!store) throw new Error('useStore needs a StoreProvider');
  return store;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function StoreProvider({ backend, children }: { backend: Backend; children: ReactNode }) {
  const [prefs, setPrefsState] = useState<Prefs>(readPrefs);
  const [doc, setDoc] = useState<DocumentInfo | null>(null);
  const [loading, setLoading] = useState(false);
  const [file, setFile] = useState<string | null>(null);
  const [text, setText] = useState('');
  const [unsaved, setUnsaved] = useState<string[]>([]);
  const [pages, setPages] = useState<Page[]>([]);
  const [frames, setFrames] = useState<PlacedFrame[]>([]);
  const [diagnostics, setDiagnostics] = useState<Diagnostic[]>([]);
  const [millis, setMillis] = useState<number | null>(null);
  const [latency, setLatency] = useState<number | null>(null);
  /** When the oldest edit not yet drawn was made. */
  const typedAt = useRef<number | null>(null);
  const [stale, setStale] = useState(false);
  const [toasts, setToasts] = useState<Toast[]>([]);

  /** Text of every file opened in this document, and whether it differs from disk. */
  const texts = useRef(new Map<string, { text: string; saved: boolean }>());
  /** Page drawings by hash, so unchanged pages never cross from the shell again. */
  const drawn = useRef(new Map<string, string>());
  /** Edits and compiles run one after another, in the order they were made. */
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const compiling = useRef(false);
  const again = useRef(false);
  const nextToast = useRef(1);
  /** The file on screen, for work that outlives a render. */
  const shownFile = useRef<string | null>(null);
  shownFile.current = file;

  useEffect(() => applyPrefs(prefs), [prefs]);

  const setPrefs = useCallback((change: Partial<Prefs>) => {
    setPrefsState((old) => {
      const next = { ...old, ...change };
      writePrefs(next);
      return next;
    });
  }, []);

  const say = useCallback((words: string, tone: Toast['tone'] = 'neutral', urgent = tone === 'danger', action?: Toast['action']) => {
    const id = nextToast.current++;
    // Only the newest message keeps a button: an older Undo would undo the wrong step.
    setToasts((all) => [...(action ? all.filter((t) => !t.action) : all).slice(-3), { id, text: words, tone, urgent, ...(action ? { action } : {}) }]);
  }, []);
  const dismiss = useCallback((id: number) => setToasts((all) => all.filter((t) => t.id !== id)), []);

  const compile = useCallback(async () => {
    if (compiling.current) {
      again.current = true;
      return;
    }
    compiling.current = true;
    try {
      do {
        again.current = false;
        // Only edits made before this compile starts are on its pages.
        const since = typedAt.current;
        typedAt.current = null;
        const out = await backend.compile([...drawn.current.keys()]);
        if (since !== null) setLatency(performance.now() - since);
        setDiagnostics(out.diagnostics);
        setMillis(out.millis);
        if (out.pages) {
          const next: Page[] = [];
          const keep = new Map<string, string>();
          for (const p of out.pages) {
            const svg = p.svg ?? drawn.current.get(p.hash) ?? '';
            keep.set(p.hash, svg);
            next.push({ hash: p.hash, width: p.width, height: p.height, svg });
          }
          drawn.current = keep;
          setPages(next);
          // The same empty list each time, so a document without frames draws no more than before.
          setFrames((old) => (old.length === 0 && !out.frames?.length ? old : (out.frames ?? [])));
          setStale(false);
        } else {
          setStale(true);
        }
      } while (again.current);
    } catch (e) {
      say(`The pages could not be drawn: ${message(e)}`, 'danger');
    } finally {
      compiling.current = false;
    }
  }, [backend, say]);

  const markUnsaved = () => setUnsaved([...texts.current].filter(([, t]) => !t.saved).map(([f]) => f));

  const show = useCallback(
    async (info: DocumentInfo) => {
      texts.current = new Map();
      drawn.current = new Map();
      setDoc(info);
      setPages([]);
      setFrames([]);
      setDiagnostics([]);
      setUnsaved([]);
      setStale(false);
      const main = await backend.read(info.main);
      texts.current.set(info.main, { text: main, saved: true });
      setFile(info.main);
      setText(main);
      await compile();
    },
    [backend, compile],
  );

  const replaceAsk = useRef<(() => Promise<boolean>) | null>(null);
  const askBeforeReplacing = useCallback((ask: (() => Promise<boolean>) | null) => {
    replaceAsk.current = ask;
  }, []);
  const run = useCallback(
    async (task: () => Promise<DocumentInfo>, failure: string) => {
      // Every way of opening another document comes through here, so this
      // is where unsaved writing is kept from being thrown away (#160).
      if ([...texts.current.values()].some((t) => !t.saved)) {
        const ask = replaceAsk.current;
        if (!ask || !(await ask())) return;
      }
      setLoading(true);
      try {
        await show(await task());
      } catch (e) {
        say(`${failure}: ${message(e)}`, 'danger');
      } finally {
        setLoading(false);
      }
    },
    [show, say],
  );

  const openPath = useCallback((path: string) => run(() => backend.open(path), 'That could not be opened'), [backend, run]);
  const [made, setMade] = useState(0);
  const createAt = useCallback(
    (path: string, starter?: string) =>
      run(async () => {
        const info = await backend.create(path, starter);
        setMade((n) => n + 1);
        return info;
      }, 'The new document could not be made'),
    [backend, run],
  );
  const openSample = useCallback((id: string) => run(() => backend.openSample!(id), 'The sample could not be opened'), [backend, run]);

  const importAt = useCallback(
    async (path: string, source: string) => {
      let notes: string[] | null = null;
      await run(async () => {
        const imported = await backend.importDocument!(path, source);
        notes = imported.notes;
        return imported.document;
      }, 'That could not be imported');
      return notes;
    },
    [backend, run],
  );

  const saveAsAt = useCallback(
    async (path: string) => {
      const pending = [...texts.current].filter(([, t]) => !t.saved);
      const current = file;
      setLoading(true);
      try {
        const info = await backend.saveAs(path);
        // The copy has what was last saved; write the unsaved text into it.
        for (const [f, t] of pending) await backend.write(f, t.text);
        await show(info);
        if (current && current !== info.main) {
          const t = await backend.read(current);
          texts.current.set(current, { text: t, saved: true });
          setFile(current);
          setText(t);
        }
        say(`Saved a copy as ${info.name}.`, 'success');
      } catch (e) {
        say(`The copy could not be saved: ${message(e)}`, 'danger');
      } finally {
        setLoading(false);
      }
    },
    [backend, file, show, say],
  );

  const openFile = useCallback(
    async (next: string) => {
      try {
        let entry = texts.current.get(next);
        if (!entry) {
          entry = { text: await backend.read(next), saved: true };
          texts.current.set(next, entry);
        }
        setFile(next);
        setText(entry.text);
      } catch (e) {
        say(`${next} could not be opened: ${message(e)}`, 'danger');
      }
    },
    [backend, say],
  );

  const change = useCallback(
    (target: string, next: string, sent: boolean) => {
      texts.current.set(target, { text: next, saved: false });
      typedAt.current ??= performance.now();
      if (target === file) setText(next);
      markUnsaved();
      queue.current = queue.current
        .then(() => (sent ? undefined : backend.setSource(target, next)))
        .then(compile)
        .catch((e: unknown) => say(message(e), 'danger'));
    },
    [backend, file, compile, say],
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
      texts.current.set(target, { text: next, saved: false });
      if (target === shownFile.current) setText(next);
      markUnsaved();
      return compile();
    },
    [compile],
  );
  const textOf = useCallback(
    async (target: string) => {
      const entry = texts.current.get(target) ?? { text: await backend.read(target), saved: true };
      if (!texts.current.has(target)) texts.current.set(target, entry);
      return entry.text;
    },
    [backend],
  );
  useAssistantEdits({ backend, queue, textOf, adopt, say });

  const [saves, setSaves] = useState(0);
  const save = useCallback(async (quiet = false) => {
    const pending = [...texts.current].filter(([, t]) => !t.saved);
    if (pending.length === 0) {
      if (!quiet) say('Everything is saved.');
      return true;
    }
    try {
      await queue.current;
      for (const [f, t] of pending) {
        await backend.write(f, t.text);
        texts.current.set(f, { text: t.text, saved: true });
      }
      markUnsaved();
      if (!quiet) {
        setSaves((n) => n + 1);
        say(pending.length === 1 ? `Saved ${pending[0]![0]}.` : `Saved ${pending.length} files.`, 'success');
      }
      return true;
    } catch (e) {
      markUnsaved();
      say(`Not saved: ${message(e)}`, 'danger');
      return false;
    }
  }, [backend, say]);

  const exportAs = useCallback(
    async (path: string, format: ExportFormat) => {
      try {
        await queue.current;
        const written = await backend.exportDocument(path, format);
        const name = (p: string) => p.split(/[\\/]/).pop();
        say(written.length > 1 ? `Exported ${written.length} pictures, ${name(written[0]!)} to ${name(written.at(-1)!)}.` : `Exported ${name(written[0] ?? path)}.`, 'success');
      } catch (e) {
        // Say what Typst found, which for a standard is what to change.
        const first = e instanceof ExportFailed ? e.diagnostics.find((d) => d.severity === 'error') : undefined;
        const detail = first ? ` ${first.message}${first.hints?.length ? ` (${first.hints.join('; ')})` : ''}.` : '';
        say(`Nothing was written: ${message(e)}${detail}`, 'danger', true);
      }
    },
    [backend, say],
  );

  const [diskChanges, setDiskChanges] = useState(0);
  const changedOnDisk = useCallback(
    async (changed: string[]) => {
      if (!doc) return;
      try {
        const kept: string[] = [];
        for (const f of changed) {
          const entry = texts.current.get(f);
          if (!entry) continue;
          if (!entry.saved) {
            kept.push(f);
            continue;
          }
          let fresh: string;
          try {
            fresh = await backend.read(f);
          } catch {
            // Deleted or renamed: drop it; the file list below says so.
            texts.current.delete(f);
            continue;
          }
          texts.current.set(f, { text: fresh, saved: true });
          if (f === file) setText(fresh);
        }
        const files = await backend.files();
        setDoc((d) => (d ? { ...d, files } : d));
        setDiskChanges((n) => n + 1);
        if (kept.length > 0) say(`${kept.join(', ')} changed outside Quoin. Your unsaved edits are kept; saving will replace the other version.`, 'neutral', true);
        await compile();
      } catch (e) {
        say(`Changes made outside Quoin could not be loaded: ${message(e)}`, 'danger');
      }
    },
    [backend, doc, file, compile, say],
  );

  const value = useMemo<Store>(
    () => ({ backend, prefs, setPrefs, doc, loading, file, text, unsaved, pages, frames, diagnostics, millis, latency, stale, openPath, createAt, importAt, openSample, askBeforeReplacing, made, saveAsAt, openFile, edit, textOf, amend, save, saves, exportAs, changedOnDisk, diskChanges, toasts, say, dismiss }),
    [backend, prefs, setPrefs, doc, loading, file, text, unsaved, pages, frames, diagnostics, millis, latency, stale, openPath, createAt, importAt, openSample, askBeforeReplacing, made, saveAsAt, openFile, edit, textOf, amend, save, saves, exportAs, changedOnDisk, diskChanges, toasts, say, dismiss],
  );
  return <Context.Provider value={value}>{children}</Context.Provider>;
}
