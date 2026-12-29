// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How many words there are and what they are in, with a limit to keep to
// (issue #490).

import { useEffect, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { onEnter } from '../ui/onEnter.ts';
import { sayEase } from './readingEase.ts';
import type { Ease } from './readingEase.ts';
import { apartFrom, sayReading } from './words.ts';
import type { Length, Limit } from './words.ts';

interface Props {
  open: boolean;
  /** The whole document's. */
  length: Length;
  limit: Limit | null;
  /** How easy the writing in this file is to read, where that can be said. */
  ease?: Ease | null | undefined;
  keep: (limit: Limit | null) => void;
  onClose: () => void;
}

export function WordsDialog({ open, length, limit, ease, keep, onClose }: Props) {
  const [most, setMost] = useState('');
  const [alone, setAlone] = useState(false);
  const [wrong, setWrong] = useState(false);
  useEffect(() => {
    if (!open) return;
    setMost(limit ? String(limit.most) : '');
    setAlone(limit?.alone ?? false);
    setWrong(false);
  }, [open, limit]);
  const save = () => {
    // People write 2,000 and 2 000 too.
    const number = most.replace(/[\s,.]/g, '');
    if (number === '') keep(null);
    else if (/^\d{1,7}$/.test(number) && Number(number) > 0) keep({ most: Number(number), alone });
    else return setWrong(true);
    onClose();
  };
  const { apart, words } = length;
  const lines: [string, number][] = apart
    ? [
        ['In the text itself', words - apartFrom(length)],
        ['In the title and headings', apart.headings],
        ['In footnotes', apart.notes],
        ['In tables and captions', apart.tables],
      ]
    : [];
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Words"
      description={`${sayReading(words)}. The list of references does not count.`}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={save}>
            Save
          </Button>
        </>
      }
    >
      <table className="w-full text-sm">
        <tbody>
          {lines.map(([what, n]) => (
            <tr key={what}>
              <th scope="row" className="py-0.5 text-left font-normal">
                {what}
              </th>
              <td className="text-right tabular-nums">{n.toLocaleString()}</td>
            </tr>
          ))}
          <tr className="border-t border-divider font-semibold">
            <th scope="row" className="py-1 text-left">
              In all
            </th>
            <td className="text-right tabular-nums">{words.toLocaleString()}</td>
          </tr>
        </tbody>
      </table>
      {ease && (
        <div className="flex flex-col gap-1 text-sm">
          <p>
            <span className="font-semibold">Reading ease:</span> {ease.score} of 100, {sayEase(ease.score)}
          </p>
          <p className="text-muted">
            Sentences have about {ease.each} words. {ease.longest.words > 30 && `The longest has ${ease.longest.words}: “${ease.longest.text.split(' ').slice(0, 8).join(' ')}…”`}
          </p>
        </div>
      )}
      <div className="flex flex-col gap-2 text-sm" onKeyDown={onEnter(save)}>
        <label className="flex flex-col gap-1.5 font-semibold">
          Word limit
          <input
            data-autofocus
            type="text"
            inputMode="numeric"
            value={most}
            placeholder="None"
            aria-invalid={wrong}
            onChange={(e) => {
              setMost(e.target.value);
              setWrong(false);
            }}
            className="w-28 rounded-md border border-divider bg-surface px-2.5 py-2 font-normal"
          />
        </label>
        <label className="flex min-h-control items-center gap-2">
          <input type="checkbox" checked={alone} onChange={(e) => setAlone(e.target.checked)} />
          Count only the text itself towards it
        </label>
        <p className="text-muted">The foot of the window then counts against it. It is kept on this computer and is no part of the document.</p>
        <p role="alert" className="text-danger empty:hidden">
          {wrong && 'Write the limit as a number, such as 2000, or leave it empty for none.'}
        </p>
      </div>
    </Dialog>
  );
}
