// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What each number, table and chart from a data file looks like now
// (issue #27), by the source of its call. Typst draws them in the shell
// with the document's own functions. Everything is drawn again when a file
// changes; the last drawings stay up until the new ones arrive, so nothing
// blinks. An edit elsewhere in the text asks for nothing.

import { useEffect, useRef, useState } from 'react';

import type { Backend } from '../../app/backend.ts';
import type { DataDrawing, DataUse } from './model.ts';

/** The width to draw at, in points: about an A4 page's text. */
export const DRAWING_WIDTH = 440;

const NONE: ReadonlyMap<string, DataDrawing> = new Map();

export function useDrawings(backend: Backend | null, file: string | null, uses: readonly DataUse[] | undefined, diskChanges: number): ReadonlyMap<string, DataDrawing> {
  const [drawings, setDrawings] = useState(NONE);
  const sources = [...new Set((uses ?? []).map((u) => u.source))];
  const key = JSON.stringify(sources);
  /** What the drawings held were drawn from; a change to it makes them old. */
  const drawnFor = useRef('');
  const data = backend?.data;
  useEffect(() => {
    const wanted = JSON.parse(key) as string[];
    if (!data || wanted.length === 0) return;
    const now = JSON.stringify([file, diskChanges]);
    const fresh = drawnFor.current === now;
    const missing = fresh ? wanted.filter((s) => !drawings.has(s)) : wanted;
    if (missing.length === 0) return;
    let live = true;
    data.draw(missing, DRAWING_WIDTH).then(
      (out) => {
        if (!live) return;
        drawnFor.current = now;
        setDrawings((old) => {
          const next = new Map(fresh ? old : []);
          missing.forEach((s, i) => out[i] && next.set(s, out[i]));
          return next;
        });
      },
      // The page itself says what is wrong; the chips just stay as they were.
      () => {},
    );
    return () => {
      live = false;
    };
    // Only new calls or changed files ask again, not the answer to the last ask.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [data, file, key, diskChanges]);
  return drawings;
}
