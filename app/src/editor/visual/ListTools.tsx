// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How a numbered list counts (issue #257): 1, 2, 3, or letters, or Roman
// numerals, or under the number of its heading (issue #414). In the source it
// is a `#set enum(numbering: ...)` before the list.

import { type FormEvent, useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { At } from './InsertTools.tsx';
import { CLAUSES, type Counted, type Edit, inPattern } from './model.ts';

/** What is chosen to be asked for a number. No list counts like that. */
const FROM = 'from';
const FORMS = ['1.', '1)', '(1)', 'a.', 'a)', '(a)', 'A.', 'i.', 'i)', '(i)', 'I.'];

/** The first three numbers of a list that counts as `form`. */
const three = (form: string) => [1, 2, 3].map((n) => inPattern(form, 0, n)).join(' ');

export function ListTools({ form, choose, startFrom }: { /** How it counts now, such as `(a)`. */ form: string; choose: (form: string) => void; /** Asks what number the item at the cursor should have. */ startFrom: () => void }) {
  return (
    <select aria-label="How the list counts" title="How the list counts. Brackets and full stops are the same at every level." className="w-28 rounded-md border border-divider bg-surface px-2 py-1 text-sm" value={form} onChange={(e) => (e.target.value === FROM ? startFrom() : choose(e.target.value))}>
      {/* Said where the choice is made (#268): Typst has one pair of brackets for all the levels. */}
      <optgroup label="Brackets go for every level of the list">
        {([CLAUSES, ...FORMS].includes(form) ? FORMS : [form, ...FORMS]).map((f) => (
          <option key={f} value={f}>
            {three(f)}
          </option>
        ))}
      </optgroup>
      <option value={CLAUSES}>1.1 1.2 1.3</option>
      <option value={FROM}>Count from another number…</option>
    </select>
  );
}

const MOST = 9999;

/** Has the numbered item at the cursor count as another number, for a list that carries on from one before. */
export function NumberDialog({ open, at, counted, apply, onClose }: { open: boolean; at: At | null; counted: Counted | null; apply: (edit: Edit) => Promise<string | null>; onClose: () => void }) {
  const [typed, setTyped] = useState('');
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (open) setTyped(String(counted?.number ?? 1));
    setRefused(null);
    // What it counts as is read when it opens, not while a number is typed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  const number = /^\s*\d+\s*$/.test(typed) ? Number(typed) : null;
  const ready = number !== null && number <= MOST;
  const go = async (e?: FormEvent) => {
    e?.preventDefault();
    if (!ready || !at || at.block === null) return;
    if (number === counted?.number) return onClose();
    const why = await apply({ op: 'setNumber', block: at.block, number, at: at.to });
    if (why) setRefused(why);
    else onClose();
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Count from another number"
      description="The items after this one count on from there."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void go()} disabled={!ready}>
            Set the number
          </Button>
        </>
      }
    >
      <form onSubmit={(e) => void go(e)} className="flex flex-col gap-1.5 text-sm">
        <label className="flex flex-col gap-1.5 font-semibold">
          Number of this item
          <input data-autofocus type="number" min={0} max={MOST} step={1} value={typed} onFocus={(e) => e.target.select()} onChange={(e) => setTyped(e.target.value)} className="w-28 rounded-md border border-divider bg-surface px-2.5 py-2 font-normal" />
        </label>
        <p className="text-muted">{ready ? `It shows as ${counted?.as(number) ?? number}` : `A whole number from 0 to ${MOST}.`}</p>
      </form>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
