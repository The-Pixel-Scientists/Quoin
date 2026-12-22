// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Typst view of the editing pane: the source as plain text in the person's
// reading font. The visual editor (src/editor/visual) is the other view; the
// switch between them sits in the document header.

import { forwardRef, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState } from 'react';

import type { Token } from '../app/backend.ts';
import { edited, fromBox, inBox, moved } from './lineEndings.ts';
import { colour } from './visual/LockedDrawer.tsx';

type Piece = { text: string; class?: string };

/** Coloured pieces split into lines, for numbering (#129). */
function lines(pieces: Piece[]): Piece[][] {
  const out: Piece[][] = [[]];
  for (const p of pieces) {
    const parts = inBox(p.text).split('\n');
    parts.forEach((t, i) => {
      if (i > 0) out.push([]);
      if (t) out[out.length - 1]!.push({ text: t, ...(p.class ? { class: p.class } : {}) });
    });
  }
  return out;
}

/**
 * The Typst view: the source in the reading font, coloured by the same
 * highlighter as the locked-Typst panel, with line numbers (#129). The
 * text box sits over the coloured copy, with its own text transparent, so
 * typing and selection are the browser's own.
 */
export const SourceEditor = forwardRef<HTMLTextAreaElement, { file: string; text: string; onChange: (text: string) => void; onCaret?: (offset: number) => void; colourise?: (text: string) => Promise<Token[]> }>(function SourceEditor({ file, text, onChange, onCaret, colourise }, ref) {
  const [tokens, setTokens] = useState<{ text: string; tokens: Token[] }>({ text: '', tokens: [] });
  const shown = useRef<HTMLDivElement>(null);
  // Colour after a short pause in typing; an older answer never replaces a newer one.
  useEffect(() => {
    if (!colourise) return;
    let live = true;
    const wait = setTimeout(() => {
      void colourise(text).then(
        (t) => live && setTokens({ text, tokens: t }),
        () => {},
      );
    }, 120);
    return () => {
      live = false;
      clearTimeout(wait);
    };
  }, [text, colourise]);
  // Until the colours for this text arrive, it shows plain.
  const rows = useMemo(() => lines(tokens.text === text ? colour(text, tokens.tokens) : [{ text }]), [text, tokens]);
  const box = useMemo(() => inBox(text), [text]);
  const area = useRef<HTMLTextAreaElement>(null);
  useImperativeHandle(ref, () => area.current!, []);
  // Text from anywhere but this box (an assistant's change, a change on
  // disk) moves the cursor to the end, since the browser puts it there when
  // a box is filled anew. It goes back to the words it was on.
  const shownFile = useRef(file);
  const el = area.current;
  const was = el && el.value !== box ? { value: el.value, from: el.selectionStart, to: el.selectionEnd, top: el.scrollTop, file: shownFile.current } : null;
  useLayoutEffect(() => {
    shownFile.current = file;
    if (!was || !area.current || was.file !== file) return;
    area.current.setSelectionRange(moved(was.value, box, was.from), moved(was.value, box, was.to));
    area.current.scrollTop = was.top;
  });
  return (
    <div className="quoin-source quoin-code relative min-h-0 w-full flex-1 overflow-hidden bg-surface">
      <div ref={shown} aria-hidden="true" className="q-source-lines pointer-events-none absolute inset-0 overflow-hidden py-5 pr-7 break-words whitespace-pre-wrap [scrollbar-gutter:stable]">
        {rows.map((row, i) => (
          <div key={i} className="q-source-line">
            {row.length === 0
              ? '\u200b'
              : row.map((p, j) =>
                  p.class ? (
                    <span key={j} className={p.class}>
                      {p.text}
                    </span>
                  ) : (
                    p.text
                  ),
                )}
          </div>
        ))}
      </div>
      <textarea
        ref={area}
        aria-label={`Text of ${file}`}
        value={box}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        onChange={(e) => onChange(edited(text, e.target.value))}
        onSelect={(e) => onCaret?.(fromBox(text, e.currentTarget.selectionStart))}
        onScroll={(e) => {
          if (shown.current) shown.current.scrollTop = e.currentTarget.scrollTop;
        }}
        onKeyDown={(e) => {
          if (e.key === 'Tab' && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey && e.currentTarget.dataset['tabbing'] !== 'out') {
            e.preventDefault();
            const el = e.currentTarget;
            const { selectionStart: start, selectionEnd: end } = el;
            onChange(edited(text, `${box.slice(0, start)}  ${box.slice(end)}`));
            requestAnimationFrame(() => el.setSelectionRange(start + 2, start + 2));
          } else if (e.key === 'Escape') {
            e.currentTarget.dataset['tabbing'] = 'out';
          } else {
            delete e.currentTarget.dataset['tabbing'];
          }
        }}
        className="q-source-text absolute inset-0 resize-none overflow-auto bg-transparent py-5 pr-7 break-words whitespace-pre-wrap text-transparent caret-ink outline-none [scrollbar-gutter:stable] selection:bg-accent-soft"
      />
    </div>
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
