// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What each equation of the page looks like (issue #291), by its source.
// Typst draws them in the shell with what the file defines, so they are all
// drawn again when a definition or a file changes. The last drawings stay up
// until the new ones come.

import { useEffect, useRef, useState } from 'react';

import type { Backend } from '../../app/backend.ts';
import { NO_EQUATIONS, mathsIn } from './model.ts';
import type { EditorView, EquationDrawing } from './model.ts';

/** What sets up what an equation can use, each up to the next empty line. */
const definitions = (source: string) => {
  const parts = source.split(/\n[ \t]*\n/).map((part) => /^#(?:let|import|show math)\b[^]*/m.exec(part)?.[0]);
  return parts.filter(Boolean).join('\n');
};

export function useEquations(backend: Backend | null, file: string | null, view: EditorView | undefined, diskChanges: number): ReadonlyMap<string, EquationDrawing | null> {
  const [held, setHeld] = useState({ for: '', drawn: NO_EQUATIONS });
  const live = useRef('');
  const draw = backend?.drawEquations;
  const now = JSON.stringify([file, diskChanges, view ? definitions(view.source) : '']);
  const key = JSON.stringify(view ? [...new Set(mathsIn(view).map((m) => m.source))] : []);
  useEffect(() => {
    const ask = `${now}${key}`;
    live.current = ask;
    const wanted = JSON.parse(key) as string[];
    const fresh = held.for === now;
    const missing = fresh ? wanted.filter((s) => !held.drawn.has(s)) : wanted;
    if (!draw || !file || missing.length === 0) return;
    draw(file, missing).then(
      (out) => {
        if (live.current !== ask) return;
        setHeld((old) => {
          // Those no longer in the page are let go of when many have gone by.
          const kept = old.for !== now ? [] : old.drawn.size > wanted.length + 500 ? [...old.drawn].filter(([s]) => wanted.includes(s)) : old.drawn;
          return { for: now, drawn: new Map([...kept, ...missing.map((s, n) => [s, out[n] ?? null] as const)]) };
        });
      },
      // The source is shown, as for one that will not draw.
      () => {},
    );
    // Only a new equation, definition or file asks again, not the answer to the last ask.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draw, file, key, now]);
  return held.drawn;
}
