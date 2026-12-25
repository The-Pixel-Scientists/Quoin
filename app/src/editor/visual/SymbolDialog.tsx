// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Special characters: those with no key, found by name or picked from the
// groups. One click puts it in the writing, and it is only text there.

import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { At } from './InsertTools.tsx';
import type { Edit } from './model.ts';
import { matching, recentSymbols, type Sign, usedSymbol } from './symbols.ts';

export function SymbolDialog({ open, at, apply, onClose }: { open: boolean; at: At | null; apply: (edit: Edit) => Promise<string | null>; onClose: () => void }) {
  const [find, setFind] = useState('');
  const [refused, setRefused] = useState<string | null>(null);
  const [recent, setRecent] = useState(recentSymbols);
  /** The one the pointer or the keyboard is on, which is too small to be sure of by its look. */
  const [on, setOn] = useState<Sign | null>(null);
  const grid = useRef<HTMLDivElement>(null);
  useEffect(() => {
    setFind('');
    setRefused(null);
    setOn(null);
    if (open) setRecent(recentSymbols());
  }, [open]);
  const groups = useMemo(() => {
    const found = matching(find);
    return find.trim() || recent.length === 0 ? found : [{ title: 'Used last', symbols: recent }, ...found];
  }, [find, recent]);
  const add = async (char: string) => {
    if (!at) return;
    const why = await apply(at.to > at.from ? { op: 'replaceText', from: at.from, to: at.to, text: char } : { op: 'insertText', at: at.to, text: char });
    if (why) return setRefused(why);
    usedSymbol(char);
    onClose();
  };
  /** One stop for the Tab key, and arrows from there. */
  const move = (e: KeyboardEvent) => {
    const all = [...(grid.current?.querySelectorAll('button') ?? [])];
    const now = all.indexOf(e.target as HTMLButtonElement);
    if (now < 0) return;
    const top = (b: HTMLElement) => b.getBoundingClientRect().top;
    const left = (b: HTMLElement) => b.getBoundingClientRect().left;
    const here = all[now]!;
    /** The one nearest to straight above or below, on the next line of them. */
    const beside = (line: HTMLButtonElement[]) => line.filter((b) => top(b) === top(line[0]!)).sort((a, b) => Math.abs(left(a) - left(here)) - Math.abs(left(b) - left(here)))[0];
    const to =
      e.key === 'ArrowRight' ? all[now + 1]
      : e.key === 'ArrowLeft' ? all[now - 1]
      : e.key === 'ArrowDown' ? beside(all.filter((b) => top(b) > top(here)))
      : e.key === 'ArrowUp' ? beside(all.filter((b) => top(b) < top(here)).reverse())
      : e.key === 'Home' ? all[0]
      : e.key === 'End' ? all.at(-1)
      : null;
    if (to === null) return;
    e.preventDefault();
    to?.focus();
  };
  const first = groups[0]?.symbols[0];
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Add a special character" wide actions={<Button onClick={onClose}>Cancel</Button>}>
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Find by name
        <input
          data-autofocus
          type="search"
          value={find}
          placeholder="degree, arrow, e acute"
          onChange={(e) => {
            setFind(e.target.value);
            setOn(null);
          }}
          onKeyDown={(e) => {
            if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
            e.preventDefault();
            if (find.trim() && first) void add(first.char);
          }}
          className="rounded-md border border-divider bg-surface px-2.5 py-2 font-normal"
        />
      </label>
      <div ref={grid} onKeyDown={move} className="-m-1 flex h-72 flex-col gap-3 overflow-y-auto p-1">
        {groups.length === 0 && <p className="text-sm text-muted">Nothing has that name. You can also paste a character from somewhere else.</p>}
        {groups.map((g, n) => (
          <section key={g.title} aria-label={g.title}>
            <h3 className="mb-1 text-sm font-semibold text-muted">{g.title}</h3>
            <div className="flex flex-wrap gap-1">
              {g.symbols.map((s, i) => (
                <button
                  key={s.char}
                  type="button"
                  tabIndex={n === 0 && i === 0 ? 0 : -1}
                  title={s.name}
                  aria-label={s.name}
                  onClick={() => void add(s.char)}
                  onFocus={() => setOn(s)}
                  onPointerEnter={() => setOn(s)}
                  className="size-9 rounded-md border border-divider bg-surface text-lg leading-none hover:bg-accent-soft focus-visible:bg-accent-soft"
                >
                  {s.shown ?? s.char}
                </button>
              ))}
            </div>
          </section>
        ))}
      </div>
      {/* Read out already, as the name of each. */}
      <p aria-hidden className="min-h-5 text-sm text-muted">
        {on?.name ?? (find.trim() && first ? `Enter adds ${first.name}` : '')}
      </p>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
