// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What was made by hand in the file on screen, such as bold lines that stand
// for headings, to make real headings, lists and captions of (issue #528).

import { useEffect, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import type { ByHand } from './backend.ts';

const box = 'mt-0.5 size-4 shrink-0 accent-(--color-accent)';

/** What it becomes. */
function becomes(one: ByHand): string {
  if (one.what === 'heading') return `Heading ${one.level}`;
  return { title: 'Title', numbers: '', bullets: 'Bulleted list', boxes: 'List to tick off', list: 'Numbered list', clauses: 'Numbered clauses', mentions: '', figures: '', caption: 'Caption', contents: 'Table of contents' }[one.what];
}

interface Props {
  /** None while the window is closed. */
  found: readonly ByHand[] | null;
  refused: string | null;
  onTidy: (chosen: readonly ByHand[]) => void;
  onClose: () => void;
}

export function TidyDialog({ found, refused, onTidy, onClose }: Props) {
  const [left, setLeft] = useState<ReadonlySet<number>>(new Set());
  useEffect(() => setLeft(new Set()), [found]);
  const all = found ?? [];
  const chosen = all.filter((f) => !left.has(f.n));
  const tick = (n: number, on: boolean) => {
    const next = new Set(left);
    if (on) next.delete(n);
    else next.add(n);
    // Clauses count under the numbers of the headings, and places that name
    // one follow what it counts as.
    const chain = (['numbers', 'clauses', 'mentions'] as const).flatMap((w) => all.find((f) => f.what === w)?.n ?? []);
    const at = chain.indexOf(n);
    if (at >= 0 && on) chain.slice(0, at).forEach((before) => next.delete(before));
    if (at >= 0 && !on) chain.slice(at).forEach((after) => next.add(after));
    // So do places that name a table, once a caption has its number.
    const captions = all.filter((f) => f.what === 'caption');
    const figures = all.find((f) => f.what === 'figures')?.n;
    if (figures !== undefined && captions.every((f) => next.has(f.n))) next.add(figures);
    setLeft(next);
  };
  return (
    <Dialog
      open={found !== null}
      onOpenChange={(o) => !o && onClose()}
      title="Tidy up the document"
      description="These were made by hand, with bold words, larger letters or typed signs. Real ones go in the table of contents, and change their look together."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={chosen.length === 0} onClick={() => onTidy(chosen)} data-autofocus>
            Make them real
          </Button>
        </>
      }
    >
      {all.length > 3 && (
        <button type="button" onClick={() => setLeft(new Set(chosen.length === 0 ? [] : all.map((f) => f.n)))} className="self-start rounded-sm text-sm font-medium text-accent underline-offset-2 hover:underline">
          {chosen.length === 0 ? 'Tick all' : 'Tick none'}
        </button>
      )}
      <ul className="flex max-h-[45vh] flex-col gap-2 overflow-y-auto text-sm">
        {all.map((f) => (
          <li key={f.n}>
            <label className="flex items-start gap-2">
              <input type="checkbox" checked={!left.has(f.n)} onChange={(e) => tick(f.n, e.target.checked)} className={box} />
              {f.what === 'numbers' ? (
                <span className="flex-1">
                  Let Quoin number the headings
                  <span className="block text-muted">{f.count} have a number typed in front. Quoin’s stay right when a heading moves.</span>
                </span>
              ) : f.what === 'mentions' ? (
                <span className="flex-1">
                  Have the words follow the clauses
                  <span className="block text-muted">
                    {f.count === 1 ? `One place says ${f.words}.` : `${f.count} places say the number of a clause, such as ${f.words}.`} It stays right when the clause moves.
                  </span>
                </span>
              ) : f.what === 'figures' ? (
                <span className="flex-1">
                  Have the words follow the tables and figures
                  <span className="block text-muted">
                    {f.count === 1 ? `One place says ${f.words}.` : `${f.count} places say the number of one, such as ${f.words}.`} It stays right when another goes before it.
                  </span>
                </span>
              ) : (
                <>
                  <span className="min-w-0 flex-1 [overflow-wrap:anywhere]">
                    {f.words}
                    {f.count > 1 && <span className="text-muted"> and {f.count - 1} more</span>}
                  </span>
                  <span className="shrink-0 text-muted">{becomes(f)}</span>
                </>
              )}
            </label>
          </li>
        ))}
      </ul>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
