// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A colour for the selected words (issue #281), or behind the selected cells
// of a table (#416): the template's own first, then any other, with a
// warning when it would be hard to read.

import { useEffect, useId, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { cx } from '../../fairfold/cx.ts';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { LOOK_COLOURS, READABLE, cleanColour, contrast, hardToRead, isDark } from '../../template/look.ts';
import type { LookValue } from '../../template/look.ts';
import type { At } from './InsertTools.tsx';
import type { CellBlock, Edit } from './model.ts';

/** Light enough for black words in any print, and then dark enough for white ones. */
const BEHIND = [
  ['Grey', '#e8e8e8'],
  ['Yellow', '#fff2b8'],
  ['Orange', '#ffd8a8'],
  ['Red', '#f7b9b4'],
  ['Pink', '#fbdfe2'],
  ['Green', '#d9f0dd'],
  ['Blue', '#dbe9fb'],
  ['Dark grey', '#3d4148'],
  ['Dark red', '#8f1d18'],
  ['Dark green', '#1b5e3a'],
  ['Dark blue', '#1f3864'],
] as const;

/** Dark enough to be read on white. */
const WORDS = [
  ['Red', '#b3261e'],
  ['Orange', '#a04a00'],
  ['Green', '#1b6e3c'],
  ['Blue', '#0b57a4'],
  ['Purple', '#6b3fa0'],
  ['Grey', '#5c5c5c'],
] as const;

interface Props {
  open: boolean;
  /** The selected words, in source bytes. */
  at: At | null;
  /** The cells of the table at `at`, when the colour goes behind them. */
  behind?: CellBlock | null;
  /** The colour they all have now, or `mixed` when only some have one or they differ. */
  now: string | null;
  /** The colours of the template, by their names in its look file. */
  template: Record<string, LookValue>;
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
}

export function ColourDialog({ open, at, behind = null, now, template, apply, onClose }: Props) {
  const id = useId();
  const [typed, setTyped] = useState('');
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (!open) return;
    setTyped(cleanColour(now ?? '') ?? '');
    setRefused(null);
  }, [open, now]);

  const colour = cleanColour(typed);
  const wrong = typed.trim() !== '' && colour === null;
  const words = colour !== null && isDark(colour) ? '#ffffff' : '#000000';
  const poor = colour !== null && contrast(words, colour) < READABLE;
  const warning = behind ? (poor ? 'Neither black nor white words are easy to read on this one.' : null) : colour && hardToRead({ text: colour }, 'text');
  // Two of a template's colours are often the same.
  const own = LOOK_COLOURS.flatMap(([key, name]): { name: string; value: string }[] => {
    const value = cleanColour(String(template[key] ?? ''));
    return value ? [{ name, value }] : [];
  })
    .concat((behind ? BEHIND : WORDS).map(([name, value]) => ({ name, value })))
    .filter((c, i, all) => all.findIndex((o) => o.value === c.value) === i);

  const send = async (set: string | null) => {
    if (!at) return;
    const numbers = set === null ? null : ([1, 3, 5].map((i) => parseInt(set.slice(i, i + 2), 16)) as [number, number, number]);
    const range = { from: at.from, to: at.to, colour: numbers };
    const why = await apply(behind ? { op: 'fillCells', ...range, block: behind } : { op: 'colour', ...range });
    if (why) setRefused(why);
    else onClose();
  };
  const go = () => {
    if (colour) void send(colour);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={behind ? 'Colour behind the cells' : 'Text colour'}
      description="Say it in words too: some readers cannot tell colours apart, and a black and white print has none."
      actions={
        <>
          {now !== null && (
            <Button className="mr-auto" onClick={() => void send(null)}>
              Take the colour off
            </Button>
          )}
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!colour}>
            Use this colour
          </Button>
        </>
      }
    >
      <div role="group" aria-label="Colours" className="flex flex-wrap gap-1.5">
        {own.map((c) => (
          <button
            key={c.value}
            type="button"
            aria-pressed={colour === c.value}
            onClick={() => setTyped(c.value)}
            className={cx('flex min-h-control items-center gap-2 rounded-md border px-2.5 text-sm', colour === c.value ? 'border-accent bg-accent-soft' : 'border-divider hover:bg-sunken')}
          >
            <span aria-hidden className="size-4 rounded-sm border border-edge forced-color-adjust-none" style={{ background: c.value }} />
            {c.name}
          </button>
        ))}
      </div>
      <div className="flex items-center gap-2">
        <label htmlFor={id} className="text-sm font-semibold whitespace-nowrap">
          Another colour
        </label>
        <input type="color" aria-label="Pick a colour" value={colour ?? '#000000'} onChange={(e) => setTyped(e.target.value)} className="size-9 cursor-pointer rounded-md border border-edge bg-surface p-0.5" />
        <input
          id={id}
          data-autofocus
          value={typed}
          placeholder="#12263a"
          spellCheck={false}
          autoComplete="off"
          aria-invalid={wrong || undefined}
          aria-describedby={wrong || warning ? `${id}-note` : undefined}
          onChange={(e) => setTyped(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== 'Enter') return;
            e.preventDefault();
            go();
          }}
          className="min-h-control w-28 rounded-md border border-divider bg-surface px-2 font-mono text-sm"
        />
        {colour && (
          <span aria-hidden className="rounded-md border border-divider px-2.5 py-1.5 text-sm whitespace-nowrap" style={behind ? { color: words, background: colour } : { color: colour, background: '#fff' }}>
            Like this
          </span>
        )}
      </div>
      {(wrong || warning) && (
        <p id={`${id}-note`} role={wrong ? 'alert' : undefined} className={cx('text-sm', wrong ? 'text-danger' : 'text-warning')}>
          {wrong ? 'Use six digits or letters a to f, such as #12263a.' : warning}
        </p>
      )}
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
