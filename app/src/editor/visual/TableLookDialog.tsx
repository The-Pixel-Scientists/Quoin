// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The lines of the table that the cursor is in, which of its rows are shaded
// (issue #416) and in what colour (issue #564), and how high they are (issue
// #487), with a small table that shows what comes of it.

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { isDark } from '../../template/look.ts';
import { onEnter } from '../../ui/onEnter.ts';
import type { CellPlace, Edit, Lines, LinesNow, Room, Shades } from './model.ts';
import { shadeBehind } from './model.ts';
import { InkColour } from './SettingsDialog.tsx';

const LINES: readonly [Lines, string][] = [
  ['document', 'As in the rest of the document'],
  ['all', 'All of them'],
  ['across', 'Across the table only'],
  ['top', 'One under the top row'],
  ['none', 'None'],
];
const SHADES: readonly [Shades, string][] = [
  ['document', 'As in the rest of the document'],
  ['top', 'The top row'],
  ['rows', 'Every other row'],
  ['both', 'The top row and every other row'],
];
const ROOMS: readonly [Room, string][] = [
  ['document', 'As in the rest of the document'],
  ['more', 'Higher'],
  ['write', 'High enough to write in by hand'],
];
/** What it is called when it was written in Typst. */
const OWN = ['own', 'As it is now'] as const;
const SIGNING = ['signing', 'Where people sign'] as const;

/** `#1f3a5f` as Typst has it, and back. */
const asTypst = (hex: string | null) => (hex ? `rgb("${hex}")` : '');
const hexIn = (typst: string) => /#[\da-f]{6}/.exec(typst)?.[0] ?? null;
const parts = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as [number, number, number];

interface Props {
  /** The cell the cursor was in, or null while the dialog is closed. */
  cell: CellPlace | null;
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
  /** Whether it was asked for by the height of the rows, so that comes first to the keyboard. */
  height?: boolean;
}

export function TableLookDialog({ cell, apply, onClose, height = false }: Props) {
  const [lines, setLines] = useState<LinesNow>('document');
  const [shades, setShades] = useState<Shades | 'own'>('document');
  const [tint, setTint] = useState<string | null>(null);
  const [room, setRoom] = useState<Room | 'own'>('document');
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (!cell) return;
    setLines(cell.lines);
    setShades(cell.shades);
    setTint(cell.tint);
    setRoom(cell.room);
    setRefused(null);
  }, [cell]);

  // The colour is only for a table that has some of its rows shaded.
  const coloured = shades !== 'own' && shades !== 'document';
  const recoloured = coloured && tint !== (cell?.tint ?? null);
  const changes = {
    ...(lines !== 'own' && lines !== 'signing' && lines !== cell?.lines ? { lines } : {}),
    ...(shades !== 'own' && (shades !== cell?.shades || recoloured) ? { shades, ...(coloured && tint ? { colour: parts(tint) } : {}) } : {}),
    ...(room !== 'own' && room !== cell?.room ? { room } : {}),
  };
  const now = cell?.lines === 'own' ? [OWN] : cell?.lines === 'signing' ? [SIGNING] : [];
  const none = Object.keys(changes).length === 0;
  const save = async () => {
    if (!cell) return;
    if (none) return onClose();
    const why = await apply({ op: 'setTableLook', from: cell.table.start, to: cell.table.end, ...changes });
    if (why) setRefused(why);
    else onClose();
  };
  return (
    <Dialog
      open={cell !== null}
      onOpenChange={(o) => !o && onClose()}
      title="Lines, shading and row height"
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void save()} disabled={none}>
            Save
          </Button>
        </>
      }
    >
      <div className="grid items-start gap-x-8 gap-y-4 text-sm sm:grid-cols-2" onKeyDown={onEnter(() => void save())}>
        <Choice name="Lines" all={[...now, ...LINES]} now={lines} choose={setLines} first={!height} />
        <div className="flex flex-col gap-2">
          <Choice name="Shading" all={cell?.shades === 'own' ? [OWN, ...SHADES] : SHADES} now={shades} choose={setShades} />
          {coloured && <InkColour label="Colour of the shading" what="the shading" none="Grey" value={asTypst(tint)} onChange={(v) => setTint(hexIn(v))} />}
        </div>
        <Choice name="Row height" all={cell?.room === 'own' ? [OWN, ...ROOMS] : ROOMS} now={room} choose={setRoom} first={height} />
        <Sample lines={lines} shades={shades} tint={tint} room={room} />
      </div>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}

function Choice<T extends string>({ name, all, now, choose, first = false }: { name: string; all: readonly (readonly [T, string])[]; now: T; choose: (to: T) => void; first?: boolean }) {
  return (
    <fieldset className="flex flex-col">
      <legend className="font-semibold">{name}</legend>
      {all.map(([value, label]) => (
        <label key={value} className="flex min-h-control items-center gap-2">
          <input type="radio" name={`table-${name}`} data-autofocus={first && now === value ? true : undefined} checked={now === value} onChange={() => choose(value)} />
          {label}
        </label>
      ))}
    </fieldset>
  );
}

/** Four rows of three cells with those lines and shades, as they come out on paper. */
function Sample({ lines, shades, tint, room }: { lines: LinesNow; shades: Shades | 'own'; tint: string | null; room: Room | 'own' }) {
  const line = '1px solid #333';
  // What the document says is not known here, so its lines are only hinted at.
  const hint = lines === 'document' || lines === 'own' ? '1px dotted #999' : undefined;
  const across = lines === 'all' || lines === 'across' ? line : hint;
  const down = lines === 'all' ? line : hint;
  return (
    <div aria-hidden className="grid w-44 grid-cols-3 rounded-md border border-divider p-3 forced-color-adjust-none" style={{ background: '#fff' }}>
      {Array.from({ length: 12 }, (_, i) => {
        const [row, column] = [Math.floor(i / 3), i % 3];
        const under = (lines === 'top' && row === 0) || (lines === 'signing' && column === 1) ? line : across;
        return (
          <span key={i} className="flex items-center px-1.5" style={{ height: room === 'write' ? '2.75rem' : room === 'more' ? '2rem' : '1.5rem', background: shadeBehind(shades, tint, row) ?? undefined, borderBottom: under, borderTop: row === 0 ? across : undefined, borderRight: down, borderLeft: column === 0 ? down : undefined }}>
            <span className="h-1 w-full rounded-full" style={{ background: row > 0 ? '#bbb' : tint && (shades === 'top' || shades === 'both') && isDark(tint) ? '#fff' : '#555' }} />
          </span>
        );
      })}
    </div>
  );
}
