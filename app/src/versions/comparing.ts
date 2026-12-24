// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Two versions side by side as one marked copy (issue #40), as the shell
// answers it (src-tauri/src/compare.rs).

import type { PagePoint } from '../app/backend.ts';
import type { Change as FileChange } from './versions.ts';

type Did = 'added' | 'removed' | 'changed' | 'kept';

export interface Part {
  did: Did;
  text: string;
}

export interface TextChange {
  file: string;
  did: Did;
  what: 'paragraph' | 'heading' | 'listItem' | 'figure' | 'table' | 'picture' | 'call' | 'code';
  /** The words in order: kept, removed and added. */
  parts: Part[];
  /** Whether the pages show it. */
  drawn: boolean;
  at?: PagePoint;
}

export interface Comparison {
  /** Null when the later version has mistakes and cannot be drawn. */
  pages: { hash: string; width: number; height: number; svg?: string }[] | null;
  changes: TextChange[];
  /** Files that came or went, or are not Typst. */
  files: FileChange[];
}

export interface CompareBackend {
  /** From version `from` to version `to`, or to the document as it is now. */
  compare(from: string, to: string | null, marked: boolean): Promise<Comparison>;
  /** From the other version `kept` of `file` to `file` as it is now (#266). */
  compareKept?(kept: string, file: string, marked: boolean): Promise<Comparison>;
  /** Saves the pages last compared as a PDF. */
  exportPdf(path: string): Promise<void>;
  close(): Promise<void>;
}

export const WHAT: Record<TextChange['what'], string> = {
  paragraph: 'Paragraph',
  heading: 'Heading',
  listItem: 'List item',
  figure: 'Figure',
  table: 'Table',
  picture: 'Picture',
  call: 'Other content',
  code: 'Settings or code',
};

/** How much of the words that stayed is shown on each side of a change. */
const AROUND = 40;

/** Shortens long stretches that stayed, so a change in a long paragraph is easy to see. */
export function shorten(parts: Part[]): Part[] {
  return parts.map((p, i) => {
    if (p.did !== 'kept') return p.text.length > 600 ? { ...p, text: `${p.text.slice(0, 600)}…` } : p;
    const [first, last] = [i === 0, i === parts.length - 1];
    if (p.text.length <= AROUND * (first || last ? 1 : 2) + 10) return p;
    const start = first ? '' : p.text.slice(0, AROUND).replace(/\S*$/, '');
    const end = last ? '' : p.text.slice(-AROUND).replace(/^\S*/, '');
    return { ...p, text: `${start}…${end}` };
  });
}
