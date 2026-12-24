// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The open document's comments (issue #28): read from the sidecar when the
// document opens or its files change on disk, written back after each
// change, with every thread in the file being edited moved to where its
// text is now.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import type { Backend } from '../app/backend.ts';
import { COMMENTS_FILE, anchor, changeBetween, newThreadId, readComments, reanchor, selectorFor, writeComments } from './comments.ts';
import type { CommentThread, Selector } from './comments.ts';

/** A thread in the file being edited, with where its text is now (UTF-16), or null when that text has gone. */
export interface PlacedThread {
  thread: CommentThread;
  at: { from: number; to: number } | null;
  /** The words it is on now, or those it was on. */
  words: string;
}

export interface Comments {
  /** Every thread, in any file. */
  threads: CommentThread[];
  /** The threads in `file`, in the order their text comes; detached ones last. */
  placed: PlacedThread[];
  /** The open threads in the document's other files (#212). */
  elsewhere: CommentThread[];
  /** Answers whether it was saved. `by` is a name only just given. */
  add: (from: number, to: number, text: string, by?: string) => Promise<boolean>;
  reply: (id: string, text: string) => Promise<boolean>;
  setResolved: (id: string, resolved: boolean) => void;
  remove: (id: string) => void;
  /** Saves the threads as `how` makes them, and answers whether they were saved. */
  change: (how: (all: CommentThread[]) => CommentThread[]) => Promise<boolean>;
  /** Saves where the threads stand whose words have changed. It is part of saving the document, or closing it would lose them. */
  keepPlaces: () => Promise<void>;
}

/** What the comments file holds; nothing when there is none yet. */
export const sidecar = async (backend: Backend): Promise<string> => (backend.readIfThere ? ((await backend.readIfThere(COMMENTS_FILE)) ?? '') : backend.read(COMMENTS_FILE).catch(() => ''));

export function useComments({
  backend,
  root,
  file,
  text,
  diskChanges,
  author,
  warn,
}: {
  backend: Backend;
  /** Changes when another document opens. */
  root: string | null;
  file: string | null;
  text: string;
  diskChanges: number;
  author: string;
  warn: (message: string) => void;
}): Comments {
  const [threads, setThreadsState] = useState<CommentThread[]>([]);
  const current = useRef(threads);
  const setThreads = useCallback((next: CommentThread[]) => {
    current.current = next;
    setThreadsState(next);
  }, []);
  const warned = useRef(warn);
  warned.current = warn;
  /** The text as of the last change, for writing the anchors. */
  const latest = useRef({ file, text });
  latest.current = { file, text };

  useEffect(() => {
    if (root === null) return;
    let live = true;
    sidecar(backend).then(
      (json) => {
        if (!live) return;
        const got = readComments(json);
        for (const w of got.warnings) warned.current(w);
        setThreads(got.threads);
      },
      (e: unknown) => {
        if (!live) return;
        setThreads([]);
        warned.current(`The comments could not be read: ${e instanceof Error ? e.message : String(e)}`);
      },
    );
    return () => {
      live = false;
    };
  }, [backend, root, diskChanges, setThreads]);

  /**
   * Where the threads stand that a change in the writing has moved or
   * altered since the comments were last written. Each is followed through
   * every change, so that its place is not lost when its words are changed
   * and then those around them.
   */
  const moved = useRef(new Map<string, { to: Selector; altered: boolean }>());
  useEffect(() => moved.current.clear(), [root]);
  const follow = useCallback((all: CommentThread[]) => {
    const now = latest.current;
    return all.map((t) => {
      const to = moved.current.get(t.id)?.to;
      // Not when those changes were not kept.
      return to && (t.file !== now.file || anchor(now.text, to)) ? { ...t, ...to } : t;
    });
  }, []);
  const last = useRef({ file, text });
  useEffect(() => {
    const was = last.current;
    last.current = { file, text };
    if (!file || was.file !== file || was.text === text) return;
    const through = changeBetween(was.text, text);
    let altered = false;
    for (const t of current.current) {
      if (t.file !== file) continue;
      const before = anchor(was.text, { ...t, ...moved.current.get(t.id)?.to });
      const words = before ? was.text.slice(before.from, before.to) : '';
      // Until the sentence ends, more of the new words may be on their way.
      const at = before && through(before, words !== t.quote && !/[.!?]$/.test(words));
      if (!at) continue;
      const to = { ...selectorFor(text, at.from, at.to), quote: t.quote };
      if (to.prefix === t.prefix && to.suffix === t.suffix && text.startsWith(t.quote, at.from)) continue;
      const isAltered = text.slice(at.from, at.to) !== t.quote;
      moved.current.set(t.id, { to, altered: isAltered });
      altered ||= isAltered;
    }
    if (altered) setThreads(follow(current.current));
  }, [file, text, follow, setThreads]);

  /** One change at a time, each made to what the file holds then. */
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const change = useCallback(
    (how: (all: CommentThread[]) => CommentThread[]): Promise<boolean> => {
      const t = latest.current;
      let before = current.current;
      const made = (all: CommentThread[]) => (t.file ? reanchor(how(follow(all)), t.file, t.text) : how(follow(all)));
      setThreads(made(current.current));
      const saved = queue.current.then(async () => {
        // The file is hidden, so nothing says when a synced folder or a git
        // pull brings in someone else's comments: read it again, or this
        // change would be written over theirs.
        const got = readComments(await sidecar(backend));
        before = got.threads;
        if (got.warnings.length > 0) {
          throw new Error(`${COMMENTS_FILE} has something in it that Quoin cannot read, and saving would lose that. Put it right or move it away first.`);
        }
        const next = made(got.threads);
        setThreads(next);
        await backend.write(COMMENTS_FILE, writeComments(next));
        moved.current.clear();
        return true;
      }).catch((e: unknown) => {
        // Shown as the file has them, so that nothing looks saved that is not.
        setThreads(before);
        warned.current(`The comment was not saved: ${e instanceof Error ? e.message : String(e)}`);
        return false;
      });
      queue.current = saved;
      return saved;
    },
    [backend, follow, setThreads],
  );

  const keepPlaces = useCallback(async () => {
    if ([...moved.current.values()].some((m) => m.altered)) await change((all) => all);
  }, [change]);

  const message = useCallback((body: string, by = '') => ({ author: by || author.trim() || 'Someone', text: body.trim(), at: new Date().toISOString() }), [author]);

  const add = useCallback(
    async (from: number, to: number, body: string, by?: string) => {
      const t = latest.current;
      if (!body.trim() || to <= from || !t.file) return false;
      const at = t.file;
      return change((all) => [...all, { id: newThreadId(), file: at, ...selectorFor(t.text, from, to), messages: [message(body, by)] }]);
    },
    [change, message],
  );
  const reply = useCallback(
    async (id: string, body: string) => {
      if (!body.trim()) return false;
      return change((all) => all.map((t) => (t.id === id ? { ...t, messages: [...t.messages, message(body)] } : t)));
    },
    [change, message],
  );
  const setResolved = useCallback(
    (id: string, resolved: boolean) =>
      change((all) =>
        all.map((t) => {
          if (t.id !== id) return t;
          const { resolved: _old, ...rest } = t;
          return resolved ? { ...rest, resolved: true } : rest;
        }),
      ),
    [change],
  );
  const remove = useCallback((id: string) => change((all) => all.filter((t) => t.id !== id)), [change]);

  const placed = useMemo(() => {
    const mine = threads.filter((t) => t.file === file).map((thread) => {
      const at = anchor(text, thread);
      return { thread, at, words: at ? text.slice(at.from, at.to) : thread.quote };
    });
    return mine.sort((a, b) => (a.at?.from ?? Infinity) - (b.at?.from ?? Infinity));
  }, [threads, file, text]);

  const elsewhere = useMemo(() => threads.filter((t) => t.file !== file && !t.resolved).sort((a, b) => a.file.localeCompare(b.file)), [threads, file]);

  return { threads, placed, elsewhere, add, reply, setResolved, remove, change, keepPlaces };
}
