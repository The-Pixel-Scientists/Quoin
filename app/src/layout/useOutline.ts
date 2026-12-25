// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The headings of the whole document, in the order they print, with the
// numbers the pages give them (issue #351).

import { useMemo } from 'react';

import type { PrintedNumbers, Rest } from '../app/backend.ts';
import type { EditorView } from '../editor/visual/model.ts';
import { headings } from './Outline.tsx';
import type { Listed } from './Outline.tsx';

interface From {
  file: string | null;
  /** The visual editor's view of that file, or null while its source is open. */
  view: EditorView | null;
  text: string;
  rest: Rest | null;
  printed: PrintedNumbers;
  /** The document's files, in the order they print. */
  order: readonly string[];
}

/** The list stays the same one until a heading, its number or its place among the blocks changes. */
export function useOutline({ file, view, text, rest, printed, order }: From): readonly Listed[] {
  const json = useMemo(() => {
    if (file === null) return '[]';
    const number = (f: string, nth: number) => (printed.beside[f]?.headings[nth] ?? '').trim();
    const here = hereNow({ view, text }).map((h) => ({ ...h, file, number: number(file, h.nth) }));
    const others = (rest?.sections ?? []).map((h) => ({ ...h, number: number(h.file, h.nth) }));
    // A file the document does not use stands on its own.
    const all = order.includes(file) ? order.flatMap((f) => (f === file ? here : others.filter((h) => h.file === f))) : here;
    // Where each begins changes with every letter, so it is asked for when it is needed.
    return JSON.stringify(all.map(({ level, text: words, block, nth, file: f, number: n }) => ({ level, text: words, block, nth, file: f, number: n, start: 0 })));
  }, [file, view, text, rest, printed, order]);
  return useMemo(() => JSON.parse(json) as Listed[], [json]);
}

/** The headings of the file on screen, as they are now. */
const hereNow = ({ view, text }: Pick<From, 'view' | 'text'>) => (view ? (view.sections ?? []) : headings(text));

/** Where `heading` begins now, in source bytes. */
export function startOf(heading: Listed, from: Pick<From, 'file' | 'view' | 'text' | 'rest'>): number {
  const all = heading.file === from.file ? hereNow(from) : (from.rest?.sections ?? []).filter((h) => h.file === heading.file);
  return all.find((h) => h.nth === heading.nth)?.start ?? 0;
}
