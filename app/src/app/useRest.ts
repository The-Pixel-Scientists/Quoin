// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What the rest of the document says, for the file on screen (issue #212):
// the words in its other files, the names a cross-reference can point at,
// where the list of references is, and the settings the main file holds.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import type { RefTarget } from '../editor/visual/model.ts';
import type { Backend, Rest } from './backend.ts';

const ALONE: Rest = { files: 0, words: 0, targets: [], bibliography: null, main: null };

/** Long enough for a run of typing to end. */
const PAUSE_MS = 400;

/** Null until it is known for `file`. `now` asks again at once, and `drawn` changes at every drawing, one that fails too. */
export function useRest(backend: Backend, file: string | null, root: string | undefined, drawn: unknown): { rest: Rest | null; targets: RefTarget[]; now: () => Promise<void> } {
  const [held, setHeld] = useState<{ file: string; json: string } | null>(null);
  const asked = useRef(0);
  /** The newest question answered so far. */
  const landed = useRef(0);
  const now = useCallback(async () => {
    if (!file || !root) return;
    const n = ++asked.current;
    const rest = (await backend.restOfDocument?.(file).catch(() => undefined)) ?? ALONE;
    const json = JSON.stringify(rest);
    if (n < landed.current) return;
    landed.current = n;
    // The same answer again leaves what is made from it as it is.
    setHeld((old) => (old?.file === file && old.json === json ? old : { file, json }));
  }, [backend, file, root]);
  useEffect(() => void now(), [now]);
  useEffect(() => {
    const timer = setTimeout(() => void now(), PAUSE_MS);
    return () => clearTimeout(timer);
  }, [drawn, now]);
  const rest = useMemo(() => (held && held.file === file ? (JSON.parse(held.json) as Rest) : null), [held, file]);
  const names = JSON.stringify(rest?.targets ?? []);
  const targets = useMemo(() => JSON.parse(names) as RefTarget[], [names]);
  return { rest, targets, now };
}
