// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Find and replace in the visual editor (#125): Ctrl+F opens it under the
// Insert bar. Enter finds the next match, Shift+Enter the one before, and
// Escape closes it with the match left selected in the text.

import { useEffect, useRef, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const field = 'min-h-control w-52 rounded-md border border-divider bg-surface px-2 text-sm text-ink';

export function FindBar({ editor, onClose, say }: { editor: () => VisualEditorHandle | null; onClose: () => void; say: (text: string) => void }) {
  const [query, setQuery] = useState('');
  const [replacement, setReplacement] = useState('');
  const [matchCase, setMatchCase] = useState(false);
  const [at, setAt] = useState<{ count: number; index: number }>({ count: 0, index: 0 });
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);

  const go = (index: number | 'cursor', q = query, mc = matchCase) => setAt(editor()?.find(q, mc, index) ?? { count: 0, index: 0 });
  const close = () => {
    editor()?.endFind();
    onClose();
    requestAnimationFrame(() => editor()?.focus());
  };
  const status = !query ? '' : at.count === 0 ? 'No matches' : `${at.index + 1} of ${at.count}`;

  return (
    <div
      role="search"
      aria-label="Find and replace"
      className="flex flex-wrap items-center gap-2 border-b border-divider px-7 py-1.5"
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          close();
        }
      }}
    >
      <input
        ref={input}
        aria-label="Find"
        placeholder="Find"
        value={query}
        className={field}
        onChange={(e) => {
          setQuery(e.target.value);
          go('cursor', e.target.value);
        }}
        onKeyDown={(e) => {
          if (e.key !== 'Enter') return;
          e.preventDefault();
          go(e.shiftKey ? at.index - 1 : at.index + 1);
        }}
      />
      <span aria-live="polite" className="min-w-20 text-sm text-muted">
        {status}
      </span>
      <Button variant="quiet" onClick={() => go(at.index - 1)} aria-disabled={at.count === 0 || undefined} aria-keyshortcuts="Shift+Enter">
        Previous
      </Button>
      <Button variant="quiet" onClick={() => go(at.index + 1)} aria-disabled={at.count === 0 || undefined} aria-keyshortcuts="Enter">
        Next
      </Button>
      <label className="flex items-center gap-1.5 text-sm">
        <input
          type="checkbox"
          checked={matchCase}
          onChange={(e) => {
            setMatchCase(e.target.checked);
            go('cursor', query, e.target.checked);
          }}
        />
        Match case
      </label>
      <input aria-label="Replace with" placeholder="Replace with" value={replacement} className={field} onChange={(e) => setReplacement(e.target.value)} />
      <Button
        variant="quiet"
        aria-disabled={at.count === 0 || undefined}
        onClick={async () => {
          const ed = editor();
          if (!ed || at.count === 0) return;
          await ed.replaceMatch(query, replacement, matchCase);
          go(at.index);
        }}
      >
        Replace
      </Button>
      <Button
        variant="quiet"
        aria-disabled={at.count === 0 || undefined}
        onClick={async () => {
          const ed = editor();
          if (!ed || at.count === 0) return;
          const n = at.count;
          const refused = await ed.apply({ op: 'replaceAll', query, text: replacement, matchCase });
          if (!refused) say(n === 1 ? 'Replaced 1 match.' : `Replaced ${n} matches.`);
          go('cursor');
        }}
      >
        Replace all
      </Button>
      <Button variant="quiet" onClick={close} aria-keyshortcuts="Escape">
        Close
      </Button>
    </div>
  );
}
