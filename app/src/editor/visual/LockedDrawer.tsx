// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The locked-block drawer (issue #15). Typst the visual editor leaves alone,
// such as a `#set` rule or a call it does not know, opens here with its
// syntax coloured. The person edits it as Typst; saving replaces that one
// piece through the shell, which refuses a change that would break the
// file. Nowhere else changes locked Typst.

import { Dialog as Primitive } from 'radix-ui';
import { useEffect, useMemo, useRef, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import type { Token } from '../../app/backend.ts';

/** Splits `text` into plain and coloured pieces from tokens in UTF-8 bytes. */
export function colour(text: string, tokens: Token[]): { text: string; class?: string }[] {
  // Byte offset of each UTF-16 index, so byte ranges become string slices.
  const at: number[] = [];
  let b = 0;
  for (let i = 0; i < text.length; i++) {
    at.push(b);
    const c = text.codePointAt(i)!;
    if (c > 0xffff) {
      at.push(b);
      i++;
      b += 4;
    } else b += c < 0x80 ? 1 : c < 0x800 ? 2 : 3;
  }
  at.push(b);
  const index = (byte: number) => {
    let lo = 0;
    let hi = at.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (at[mid]! < byte) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  };
  const out: { text: string; class?: string }[] = [];
  let i = 0;
  for (const t of tokens) {
    const s = index(t.range.start);
    const e = index(t.range.end);
    if (s < i || e > text.length) continue;
    if (s > i) out.push({ text: text.slice(i, s) });
    out.push({ text: text.slice(s, e), class: t.class });
    i = e;
  }
  if (i < text.length) out.push({ text: text.slice(i) });
  return out;
}

export function LockedDrawer({
  source,
  colourise,
  onSave,
  onHeading,
  onClose,
}: {
  /** The locked Typst being edited, or null when the drawer is shut. */
  source: string | null;
  colourise: (text: string) => Promise<Token[]>;
  /** Saves the new text; answers why it was refused, or null. */
  onSave: (text: string) => Promise<string | null>;
  /** For a heading written as a call: makes it one like any other, to write in. */
  onHeading?: (() => Promise<string | null>) | undefined;
  onClose: () => void;
}) {
  const [text, setText] = useState('');
  const [tokens, setTokens] = useState<Token[]>([]);
  const [refused, setRefused] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const shown = useRef<HTMLPreElement>(null);

  useEffect(() => {
    setText(source ?? '');
    setRefused(null);
  }, [source]);

  // Colour the text as it changes; an older answer never replaces a newer one.
  useEffect(() => {
    if (source === null) return;
    let live = true;
    void colourise(text).then(
      (t) => live && setTokens(t),
      () => live && setTokens([]),
    );
    return () => {
      live = false;
    };
  }, [text, source, colourise]);

  const saveText = () => (changed ? save(() => onSave(text)) : undefined);

  const pieces = useMemo(() => colour(text, tokens), [text, tokens]);
  const changed = source !== null && text !== source;

  const save = async (send: () => Promise<string | null>) => {
    if (saving) return;
    setSaving(true);
    const why = await send();
    setSaving(false);
    if (why) setRefused(why);
    else onClose();
  };

  return (
    <Primitive.Root open={source !== null} onOpenChange={(open) => !open && onClose()}>
      <Primitive.Portal>
        <Primitive.Overlay className="fixed inset-0 z-50 bg-[rgb(10_11_13/0.3)]" />
        <Primitive.Content
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            area.current?.focus();
          }}
          className="fixed inset-y-0 right-0 z-50 flex w-[min(40rem,100%)] flex-col gap-4 border-l border-divider bg-surface p-gutter shadow-(--shadow-overlay) sm:p-7"
        >
          <Primitive.Title className="text-lg font-semibold tracking-tight text-ink">Edit locked Typst</Primitive.Title>
          <Primitive.Description className="text-body text-muted">
            The visual editor leaves this Typst alone. Change it here; a change that would break the document is refused.
          </Primitive.Description>
          <div className="quoin-code relative min-h-40 flex-1 overflow-hidden rounded-md border border-divider bg-canvas">
            <pre ref={shown} aria-hidden="true" className="pointer-events-none absolute inset-0 m-0 overflow-hidden p-3 break-words whitespace-pre-wrap [scrollbar-gutter:stable]">
              {pieces.map((p, i) =>
                p.class ? (
                  <span key={i} className={p.class}>
                    {p.text}
                  </span>
                ) : (
                  p.text
                ),
              )}
              {/* Keeps a last empty line as tall as the text area's. */}
              {'\n'}
            </pre>
            <textarea
              ref={area}
              aria-label="Typst"
              value={text}
              spellCheck={false}
              autoCapitalize="off"
              autoCorrect="off"
              onChange={(e) => {
                setText(e.target.value);
                setRefused(null);
              }}
              onScroll={(e) => {
                if (shown.current) shown.current.scrollTop = e.currentTarget.scrollTop;
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
                  e.preventDefault();
                  void saveText();
                }
              }}
              className="absolute inset-0 resize-none overflow-auto bg-transparent p-3 break-words whitespace-pre-wrap text-transparent caret-ink outline-none [scrollbar-gutter:stable] focus-visible:ring-2 focus-visible:ring-focus"
            />
          </div>
          {refused && (
            <p role="alert" className="text-sm text-danger">
              {refused}
            </p>
          )}
          <div className="flex flex-wrap justify-end gap-2">
            {onHeading && (
              <Button onClick={() => void save(onHeading)} disabled={changed || saving} className="mr-auto">
                Write in this heading
              </Button>
            )}
            <Button onClick={onClose}>Cancel</Button>
            <Button variant="primary" onClick={() => void saveText()} disabled={!changed || saving} aria-keyshortcuts="Control+Enter Meta+Enter">
              Save Typst
            </Button>
          </div>
        </Primitive.Content>
      </Primitive.Portal>
    </Primitive.Root>
  );
}
