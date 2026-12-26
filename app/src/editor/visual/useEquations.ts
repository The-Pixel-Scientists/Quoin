// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What each equation of the page looks like (issue #291), by its source.
// Typst draws them in the shell with what the file defines, so they are all
// drawn again when a definition or a file changes. The last drawings stay up
// until the new ones come.

import { useEffect, useMemo, useRef, useState } from 'react';

import type { Backend } from '../../app/backend.ts';
import { NO_EQUATIONS, mathsIn, piecesIn } from './model.ts';
import type { EditorView, EquationDrawing, SourceRange } from './model.ts';

/** What sets up what an equation can use. */
function definitions(view: EditorView): string {
  const bytes = new TextEncoder().encode(view.source);
  const text = (range: SourceRange) => new TextDecoder().decode(bytes.subarray(range.start, range.end));
  // One that stands alone is a block, whole however many lines it has. Others are taken by their line.
  const whole = view.blocks.filter((b) => b.kind.type === 'locked').map((b) => text(b.range));
  const lines = view.source.match(/^#(let|import|set|show)\b.*$/gm) ?? [];
  return [...whole.filter((t) => /^#?(let|import|set|show)\b/.test(t)), ...lines].join('\n');
}

export function useEquations(backend: Backend | null, file: string | null, view: EditorView | undefined, diskChanges: number): ReadonlyMap<string, EquationDrawing | null> {
  const [held, setHeld] = useState({ for: '', drawn: NO_EQUATIONS });
  const live = useRef('');
  const draw = backend?.drawEquations;
  // Another file may have been changed meanwhile, and this one may import it.
  const visit = useRef({ file, count: 0 });
  if (visit.current.file !== file) visit.current = { file, count: visit.current.count + 1 };
  const defined = useMemo(() => (view ? definitions(view) : ''), [view]);
  const now = JSON.stringify([file, visit.current.count, diskChanges, defined]);
  const key = useMemo(() => JSON.stringify(view ? [...new Set([...mathsIn(view).map((m) => m.source), ...piecesIn(view)])] : []), [view]);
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
