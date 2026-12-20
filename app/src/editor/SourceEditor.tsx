// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The editing pane, for now the Typst source as plain text in the person's
// reading font. The visual editor over the house subset (issue #12) takes
// this place; the source stays a click away in Expert mode (issue #15).

import { forwardRef } from 'react';

export const SourceEditor = forwardRef<HTMLTextAreaElement, { file: string; text: string; onChange: (text: string) => void; onCaret?: (offset: number) => void }>(function SourceEditor({ file, text, onChange, onCaret }, ref) {
  return (
    <textarea
      ref={ref}
      aria-label={`Text of ${file}`}
      value={text}
      spellCheck={false}
      autoCapitalize="off"
      autoCorrect="off"
      onChange={(e) => onChange(e.target.value)}
      onSelect={(e) => onCaret?.(e.currentTarget.selectionStart)}
      onKeyDown={(e) => {
        // Tab indents. To move on with the keyboard, press Escape, then Tab.
        if (e.key === 'Tab' && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey && e.currentTarget.dataset['tabbing'] !== 'out') {
          e.preventDefault();
          const el = e.currentTarget;
          const { selectionStart: start, selectionEnd: end } = el;
          onChange(`${text.slice(0, start)}  ${text.slice(end)}`);
          requestAnimationFrame(() => el.setSelectionRange(start + 2, start + 2));
        } else if (e.key === 'Escape') {
          e.currentTarget.dataset['tabbing'] = 'out';
        } else {
          delete e.currentTarget.dataset['tabbing'];
        }
      }}
      className="quoin-source min-h-0 w-full flex-1 resize-none bg-surface px-7 py-5 text-ink outline-none"
    />
  );
});

/** Turns a byte range in UTF-8 into a range of UTF-16 indices in `text`. */
export function charRange(text: string, [from, to]: [number, number]): [number, number] {
  const bytes = new TextEncoder().encode(text);
  const decode = (n: number) => new TextDecoder().decode(bytes.slice(0, Math.min(n, bytes.length))).length;
  return [decode(from), decode(to)];
}

/** Turns a UTF-16 index in `text` into a UTF-8 byte offset, as Typst counts. */
export function byteOffset(text: string, index: number): number {
  return new TextEncoder().encode(text.slice(0, index)).length;
}
