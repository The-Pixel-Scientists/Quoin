// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Settling what two people changed in the same place (issue #153). Each
// place shows both texts, and the person says which to keep. Nothing in the
// document changes until every place has an answer, and what has been
// answered is still there if the dialog is closed and opened again.

import { useId, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../ui/DialogBody.tsx';
import { differing } from './publishing.ts';
import type { ClashPlace, Clashes, Keep, Settled } from './publishing.ts';

/** Without the empty lines around it. What a line starts with says how deep it is in a list. */
const shown = (text: string) => text.replace(/^(?:[ \t]*\r?\n)+/, '').trimEnd();

const sameWords = (a: string, b: string) => a.replace(/\s+/g, ' ').trim() === b.replace(/\s+/g, ' ').trim();

/** What a side is called. Spaces are hard to see, and a screen reader says nothing of them, so a side that differs only by those says how. */
function sideName(name: string, text: string, other: string) {
  if (!sameWords(text, other)) return name;
  const lines = (t: string) => shown(t).split(/\r?\n/);
  const empty = (t: string) => lines(t).filter((l) => !l.trim()).length;
  const ends = (t: string) => lines(t).reduce((n, l) => n + l.length - l.trimEnd().length, 0);
  if (empty(text) !== empty(other)) return `${name}, with ${empty(text) === 0 ? 'no empty line' : empty(text) === 1 ? 'one empty line' : `${empty(text)} empty lines`}`;
  if (ends(text) !== ends(other)) return `${name}, with ${ends(text) > ends(other) ? 'more' : 'fewer'} spaces at the ends of lines`;
  return name;
}

function Words({ text, other }: { text: string; other: string }) {
  const [before, own, after] = differing(shown(text), shown(other));
  return (
    <span className="block text-sm break-words whitespace-pre-wrap">
      {before}
      {own && <mark className="rounded-sm bg-accent-soft font-semibold text-ink">{own}</mark>}
      {after}
    </span>
  );
}

/** What each choice in a place is called, and the words it keeps. */
function choicesFor(place: ClashPlace): { keep: Keep; label: string; text?: string; other?: string }[] {
  if (place.kind === 'file')
    return [
      { keep: 'yours', label: place.yours ? 'Your file' : 'Leave it out, as you did, along with their changes' },
      { keep: 'theirs', label: place.theirs ? 'Their file' : 'Leave it out, as they did, along with your changes' },
    ];
  const { yours, theirs } = place;
  return [
    yours.trim() ? { keep: 'yours', label: sideName('Yours', yours, theirs), text: yours, other: theirs } : { keep: 'yours', label: 'Take it out, as you did' },
    theirs.trim() ? { keep: 'theirs', label: sideName('Theirs', theirs, yours), text: theirs, other: yours } : { keep: 'theirs', label: 'Take it out, as they did' },
    ...(yours.trim() && theirs.trim() && !sameWords(yours, theirs) ? [{ keep: 'both' as const, label: 'Both, with yours first' }] : []),
  ];
}

function PlaceField({ title, place, value, onChange }: { title: string; place: ClashPlace; value: Keep | undefined; onChange: (keep: Keep) => void }) {
  const name = useId();
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="mb-2 text-sm font-semibold break-all">{title}</legend>
      {choicesFor(place).map((c) => (
        <label
          key={c.keep}
          className={cx(
            'flex cursor-pointer items-start gap-2.5 rounded-md border px-3 py-2 has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-focus',
            value === c.keep ? 'border-accent bg-accent-soft' : 'border-divider hover:border-edge',
          )}
        >
          <input type="radio" name={name} className="mt-0.5 size-4 shrink-0 accent-(--color-accent)" checked={value === c.keep} onChange={() => onChange(c.keep)} />
          <span className="min-w-0">
            <span className={cx('block', c.text === undefined ? 'text-sm' : 'text-xs text-muted')}>{c.label}</span>
            {c.text !== undefined && <Words text={c.text} other={c.other!} />}
          </span>
        </label>
      ))}
    </fieldset>
  );
}

/** Stays in place while `open` is false, so that answers already given are kept. */
export function SettleDialog({ clashes, open, busy, onClose, onSettle }: { clashes: Clashes; open: boolean; busy: boolean; onClose: () => void; onSettle: (settled: Settled[]) => void }) {
  const places = clashes.files.flatMap(({ path, places }) => places.map((place) => ({ path, place })));
  const [answers, setAnswers] = useState<(Keep | undefined)[]>(() => places.map(() => undefined));
  const done = answers.filter((a) => a !== undefined).length;
  const finish = () => {
    let next = 0;
    onSettle(clashes.files.map(({ path, places }) => ({ path, keep: places.map(() => answers[next++]!) })));
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && !busy && onClose()}
      title="Settle what you both changed"
      description="You and someone else changed the same words. Choose what to keep in each place. Everything else comes in by itself, and your document stays as it is until you finish."
      wide
      actions={
        <>
          <p role="status" className="mr-auto self-center text-sm text-muted">
            {done} of {places.length} settled
          </p>
          <Button onClick={onClose} disabled={busy}>
            Leave it for now
          </Button>
          <Button variant="primary" onClick={finish} disabled={busy || done < places.length}>
            Bring them in
          </Button>
        </>
      }
    >
      <DialogBody>
        <div className="flex flex-col gap-6">
          {places.length > 1 && (
            <div className="-ml-control-x flex flex-wrap gap-1.5">
              <Button variant="quiet" onClick={() => setAnswers(places.map(() => 'yours'))}>
                Choose yours everywhere
              </Button>
              <Button variant="quiet" onClick={() => setAnswers(places.map(() => 'theirs'))}>
                Choose theirs everywhere
              </Button>
            </div>
          )}
          {places.map(({ path, place }, i) => (
            <PlaceField key={i} title={places.length > 1 ? `${i + 1} of ${places.length}: ${path}` : path} place={place} value={answers[i]} onChange={(keep) => setAnswers(answers.with(i, keep))} />
          ))}
        </div>
      </DialogBody>
    </Dialog>
  );
}
