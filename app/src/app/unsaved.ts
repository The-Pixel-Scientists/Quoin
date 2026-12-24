// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A copy of what is not saved yet, kept by the shell away from the document
// so that a crash or a power cut does not take it (#165). It goes when the
// writing is saved. One still there when a document is opened was left by a
// window that never closed properly, and `left` offers it back.

import { useCallback, useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';

export interface LeftFile {
  file: string;
  text: string;
  /** The saved file is not the one that was being written over. */
  changed: boolean;
}

export interface Left {
  id: string;
  /** When it was kept, in seconds. */
  at: number;
  files: LeftFile[];
}

export interface UnsavedBackend {
  /**
   * Keeps these files of the document at `root` in place of the last copy, or
   * clears it when there are none. `disk` is the text of those not kept
   * before as they were last read, by which to know the document again.
   */
  keep(root: string, files: Record<string, string>, disk: Record<string, string>): Promise<void>;
  /** What was left behind for the open document. */
  left(): Promise<Left | null>;
  /** Clears what was left behind. */
  done(id: string): Promise<void>;
}

/** How long a copy may lag behind the typing. */
export const LAG = 2000;

export function useUnsavedCopy({ backend, root, unsaved, texts, say }: {
  backend: UnsavedBackend | undefined;
  root: string | undefined;
  /** A new list each time something unsaved changes. */
  unsaved: string[];
  texts: RefObject<Map<string, { text: string; saved: boolean; disk?: string }>>;
  say: (text: string, tone?: 'neutral', urgent?: boolean) => void;
}) {
  const [left, setLeft] = useState<Left | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const turn = useRef<Promise<unknown>>(Promise.resolve());
  /** The files in the last copy. */
  const kept = useRef(new Set<string>());
  const failed = useRef(false);
  const here = useRef(root);
  here.current = root;

  /** Copies what is unsaved now. True when the copy is on the disk. */
  const keep = useCallback((): Promise<boolean> => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    const files = [...texts.current].filter(([, t]) => !t.saved).map(([f, t]) => [f, t.text] as const);
    if (!backend || !here.current || (files.length === 0 && kept.current.size === 0)) return Promise.resolve(false);
    const disk = files.flatMap(([f]) => {
      const was = texts.current.get(f)?.disk;
      return was === undefined || kept.current.has(f) ? [] : [[f, was]];
    });
    kept.current = new Set(files.map(([f]) => f));
    const to = here.current;
    const keeping = turn.current.then(async () => {
      try {
        await backend.keep(to, Object.fromEntries(files), Object.fromEntries(disk));
        return true;
      } catch (e) {
        kept.current = new Set();
        // Once is enough: it is about the computer, and saving still works.
        if (!failed.current) say(`Quoin cannot keep a copy of unsaved writing in case it stops: ${e instanceof Error ? e.message : String(e)}. Save often.`, 'neutral', true);
        failed.current = true;
        return false;
      }
    });
    turn.current = keeping;
    return keeping;
  }, [backend, texts, say]);

  useEffect(() => {
    // Not put off by more typing, so the copy never falls further behind.
    if (unsaved.length > 0) timer.current ??= setTimeout(() => void keep(), LAG);
    else void keep();
  }, [unsaved, keep]);
  useEffect(() => () => void (timer.current && clearTimeout(timer.current)), []);

  const looks = useRef(0);
  /** Looks for writing left behind for the document that has just been opened. */
  const look = useCallback(() => {
    const mine = ++looks.current;
    setLeft(null);
    // One that cannot be read must not stand in the way of the document.
    backend?.left().then((found) => void (mine === looks.current && setLeft(found)), () => undefined);
  }, [backend]);

  return { left, setLeft, keep, look };
}
