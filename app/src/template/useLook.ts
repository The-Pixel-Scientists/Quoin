// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The open document's look file and the changes made to it here, each of
// which can be undone (issue #32). The text lives in the store like any
// other file's, so it is drawn at once and saved with the document.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { useStore } from '../app/store.tsx';
import { LOOK_FILE, readLook, setLook } from './look.ts';
import type { Look, LookValue } from './look.ts';

/** Changes to one value this close together, such as dragging in a colour picker, undo as one. */
const ONE_CHANGE_MS = 800;

export interface LookEditor {
  /** Null while loading, and when the file cannot be read. */
  look: Look | null;
  /** Why there is no look to change. */
  problem: string | null;
  set: (table: string, key: string, value: LookValue) => void;
  undo: () => void;
  redo: () => void;
  canUndo: boolean;
  canRedo: boolean;
}

export function useLook(): LookEditor {
  const { doc, file, text, textOf, amend, diskChanges, say } = useStore();
  const [now, setNow] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [past, setPast] = useState<string[]>([]);
  const [future, setFuture] = useState<string[]>([]);
  const latest = useRef<string | null>(null);
  /** The document the text above is from. */
  const from = useRef<string | undefined>(undefined);
  const last = useRef<{ what: string; at: number } | null>(null);

  // The file as the store has it. A change made anywhere else starts afresh.
  const root = doc?.root;
  const open = file === LOOK_FILE ? text : null;
  useEffect(() => {
    let live = true;
    textOf(LOOK_FILE).then(
      (t) => {
        if (!live) return;
        setFailure(null);
        if (t === latest.current && from.current === root) return;
        from.current = root;
        latest.current = t;
        last.current = null;
        setNow(t);
        setPast([]);
        setFuture([]);
      },
      (e: unknown) => live && setFailure(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      live = false;
    };
  }, [root, open, diskChanges, textOf]);

  const put = useCallback(
    (next: string) => {
      latest.current = next;
      setNow(next);
      amend(LOOK_FILE, next);
    },
    [amend],
  );

  const set = useCallback(
    (table: string, key: string, value: LookValue) => {
      const was = latest.current;
      if (was === null) return;
      const next = setLook(was, table, key, value);
      if (next === null) return say(`${LOOK_FILE} is written in a way this cannot change. Edit it as text instead.`, 'danger');
      if (next === was) return;
      const what = `${table}.${key}`;
      const at = performance.now();
      const more = last.current?.what === what && at - last.current.at < ONE_CHANGE_MS;
      last.current = { what, at };
      if (!more) setPast((p) => [...p.slice(-199), was]);
      setFuture([]);
      put(next);
    },
    [put, say],
  );

  const undo = useCallback(() => {
    const was = latest.current;
    const back = past.at(-1);
    if (was === null || back === undefined) return;
    last.current = null;
    setPast(past.slice(0, -1));
    setFuture([...future, was]);
    put(back);
  }, [past, future, put]);
  const redo = useCallback(() => {
    const was = latest.current;
    const on = future.at(-1);
    if (was === null || on === undefined) return;
    last.current = null;
    setFuture(future.slice(0, -1));
    setPast([...past, was]);
    put(on);
  }, [past, future, put]);

  const look = useMemo(() => (now === null ? null : readLook(now)), [now]);
  const problem = failure ?? (now !== null && look === null ? `${LOOK_FILE} has a mistake in it, so it cannot be changed here. Open it as text to put it right.` : null);
  return { look, problem, set, undo, redo, canUndo: past.length > 0, canRedo: future.length > 0 };
}
