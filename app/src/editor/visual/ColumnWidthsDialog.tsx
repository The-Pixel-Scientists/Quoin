// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The widths of a table's columns in numbers (issue #431), for when dragging
// their edges is not exact enough, or a mouse is not to hand.

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { onEnter } from '../../ui/onEnter.ts';
import { amountOf, sharesAsPart, wholeAsShares, widthsOf, written } from './columns.ts';
import type { CellPlace, Edit } from './model.ts';

/** What is left goes to those that say so, in equal shares. */
const REST = '1fr';
const KINDS = [
  ['%', '% of the text'],
  ['cm', 'cm'],
  ['auto', 'as its words need'],
  [REST, 'what the others leave'],
] as const;
/** What a column has when that is chosen for it. */
const FIRST: Record<string, string> = { '%': '25', cm: '3' };
const IN_CM: Record<string, number> = { cm: 1, mm: 0.1, in: 2.54, pt: 2.54 / 72 };
const field = 'rounded-md border border-divider bg-surface px-2 py-1';

interface Wide {
  much: string;
  /** One of `KINDS`, or the width as written when it is none of them. */
  kind: string;
}

function read(width: string): Wide {
  const { n = 0, unit = '' } = amountOf(width) ?? {};
  if (unit in IN_CM) return { much: String(Number((n * IN_CM[unit]!).toFixed(2))), kind: 'cm' };
  return unit === '%' ? { much: String(n), kind: unit } : { much: '', kind: width };
}

/** The width as Typst has it, or null when it is no number that will do. */
function say({ much, kind }: Wide): string | null {
  if (!(kind in FIRST)) return kind;
  const n = Number(much.trim().replace(',', '.'));
  return much.trim() !== '' && n > 0 && n <= 100 ? `${n}${kind}` : null;
}

interface Props {
  /** The cell the cursor was in, or null while the dialog is closed. */
  cell: CellPlace | null;
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
}

export function ColumnWidthsDialog({ cell, apply, onClose }: Props) {
  const [columns, setColumns] = useState<Wide[]>([]);
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (!cell) return;
    setColumns(sharesAsPart(widthsOf(cell)).map(read));
    setRefused(null);
  }, [cell]);
  const set = (at: number, to: Partial<Wide>) => setColumns(columns.map((c, i) => (i === at ? { ...c, ...to } : c)));
  const widths = columns.map(say);
  const part = widths.reduce((all, w) => all + (w?.endsWith('%') ? parseFloat(w) : 0), 0);
  // Rounded, a third each comes to a little less than all of it, or more.
  const wrong = !widths.every((w) => w !== null) ? 'Each width is a number from 0 to 100, such as 2.5.' : part > 101 ? `Together they are ${Math.round(part)}% of the text, which is wider than it is.` : null;
  const save = async () => {
    if (!cell || wrong) return;
    const why = await apply({ op: 'setArg', from: cell.table.start, to: cell.table.end, name: 'columns', value: written(wholeAsShares(widths as string[])) });
    if (why) setRefused(why);
    else onClose();
  };
  return (
    <Dialog
      open={cell !== null}
      onOpenChange={(o) => !o && onClose()}
      title="Column widths"
      description="You can also drag the edge of a column in the table."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void save()} disabled={wrong !== null}>
            Set widths
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm" onKeyDown={onEnter(() => void save())}>
        {columns.map(({ much, kind }, i) => (
          <div key={i} className="flex items-center gap-2">
            <span className="w-20 font-semibold">Column {i + 1}</span>
            {kind in FIRST ? <input data-autofocus={i === 0 ? true : undefined} aria-label={`Width of column ${i + 1}`} inputMode="decimal" value={much} onFocus={(e) => e.target.select()} onChange={(e) => set(i, { much: e.target.value })} className={`${field} w-20`} /> : <span className="w-20" />}
            <select aria-label={`How column ${i + 1} gets its width`} value={kind} onChange={(e) => set(i, { kind: e.target.value, much: FIRST[e.target.value] ?? '' })} className={field}>
              {!KINDS.some(([k]) => k === kind) && <option value={kind}>as written: {kind}</option>}
              {KINDS.map(([k, label]) => (
                <option key={k} value={k}>
                  {label}
                </option>
              ))}
            </select>
          </div>
        ))}
        {wrong && <p className="text-muted">{wrong}</p>}
        {refused && (
          <p role="alert" className="text-danger">
            {refused}
          </p>
        )}
      </div>
    </Dialog>
  );
}
