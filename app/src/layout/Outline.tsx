// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The outline panel: the headings of the file being edited, indented by
// level. Choosing one puts the cursor at its start.

import { useMemo } from 'react';

import { cx } from '../fairfold/cx.ts';

export interface Heading {
  level: number;
  text: string;
  /** Byte offset of the line, as the shell counts. */
  offset: number;
}

const encoder = new TextEncoder();

/** Typst headings (`= Title`, `== Section`) outside raw blocks. */
export function headings(text: string): Heading[] {
  const out: Heading[] = [];
  let offset = 0;
  let raw = false;
  for (const line of text.split('\n')) {
    if (/^\s*```/.test(line)) raw = !raw;
    const m = raw ? null : /^\s*(=+)\s+(.+?)\s*(<[\w:.-]+>)?\s*$/.exec(line);
    if (m) out.push({ level: m[1]!.length, text: m[2]!, offset });
    offset += encoder.encode(line).length + 1;
  }
  return out;
}

export function Outline({ text, onChoose }: { text: string; onChoose: (offset: number) => void }) {
  const list = useMemo(() => headings(text), [text]);
  return (
    <section aria-labelledby="outline-heading" className="flex min-h-0 flex-col">
      <h2 id="outline-heading" className="px-4 pt-3 pb-1.5 text-xs font-semibold tracking-wide text-muted uppercase">
        Outline
      </h2>
      {list.length === 0 ? (
        <p className="px-4 text-sm text-muted">No headings in this file yet. A line starting with = makes one.</p>
      ) : (
        <ul className="flex min-h-0 flex-col overflow-y-auto px-2 pb-3">
          {list.map((h) => (
            <li key={h.offset}>
              <button
                type="button"
                onClick={() => onChoose(h.offset)}
                style={{ paddingLeft: `${0.5 + (h.level - 1) * 0.875}rem` }}
                className={cx('flex min-h-control w-full items-center truncate rounded-md pr-2 text-left text-sm hover:bg-sunken', h.level === 1 ? 'font-semibold' : 'text-muted hover:text-ink')}
              >
                <span className="truncate">{h.text}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
