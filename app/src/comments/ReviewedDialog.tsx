// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What came back in a reviewed Word file (issue #278): its comments go in
// with the others, and each change is there to tick or leave. Nothing in the
// document changes until the person says so, and then one undo in each file
// takes it back.

import { useEffect, useId, useMemo, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import type { Edit } from '../editor/visual/model.ts';
import { DialogBody } from '../ui/DialogBody.tsx';
import type { CommentThread } from './comments.ts';
import { WHY, asComments, byHand, inWords, isWhole, joinComments, plain } from './reviewed.ts';
import type { Reviewed, ReviewedChange } from './reviewed.ts';

const some = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

const day = (iso: string) => {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? '' : d.toLocaleDateString('en-GB', { day: 'numeric', month: 'long' });
};

/** How many of the words that look different are shown. */
const MOST_LOOKS = 6;
const quotedList = (words: string[]) => new Intl.ListFormat('en-GB').format(words.map((w) => `“${plain(w)}”`));

/** The words beside a change, without a sign for each picture among them. */
const aside = (s: string) => s.replace(/\ufffc/g, '…');

function Words({ change: c }: { change: ReviewedChange }) {
  if (c.joins) return <>{inWords(c)}</>;
  const lines = (s: string) => s.replace(/\n/g, ' ¶ ');
  return (
    <>
      {c.row && <>{c.added.includes('\n') ? 'New rows' : 'A new row'} in a table: </>}
      {c.before && <>{c.before.length >= 40 && '…'}{aside(c.before)}</>}
      {c.removed && (
        <del className="text-danger line-through">
          <span className="sr-only"> removed: </span>
          {c.removed}
          <span className="sr-only">, </span>
        </del>
      )}
      {c.added && (
        <ins className="text-info underline">
          <span className="sr-only"> added: </span>
          {lines(c.added)}
          <span className="sr-only">, </span>
        </ins>
      )}
      {c.after && <>{aside(c.after)}{c.after.length >= 40 && '…'}</>}
    </>
  );
}

function Changes({ title, note, list, taken, onTake }: { title: string; note?: string; list: { change: ReviewedChange; n: number }[]; taken: ReadonlySet<number>; onTake: (which: number[], on: boolean) => void }) {
  const id = useId();
  if (list.length === 0) return null;
  const all = list.every(({ n }) => taken.has(n));
  return (
    <section aria-labelledby={id} className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <h3 id={id} className="text-sm font-semibold">
          {title}
        </h3>
        {list.length > 1 && (
          <Button variant="quiet" onClick={() => onTake(list.map(({ n }) => n), !all)}>
            {all ? 'Untick all' : 'Tick all'}
          </Button>
        )}
      </div>
      {note && <p className="text-sm text-muted">{note}</p>}
      <ul className="flex flex-col gap-1.5">
        {list.map(({ change, n }) => (
          <li key={n}>
            <label className="flex items-start gap-2.5 rounded-md border border-divider p-2.5 text-sm">
              <input type="checkbox" checked={taken.has(n)} onChange={(e) => onTake([n], e.target.checked)} className="mt-0.5 size-4 shrink-0 accent-(--color-accent)" />
              <span className="min-w-0 [overflow-wrap:anywhere]">
                <Words change={change} />
                {change.by && (
                  <span className="block text-xs text-muted">
                    {change.by}
                    {day(change.at) && `, ${day(change.at)}`}
                  </span>
                )}
              </span>
            </label>
          </li>
        ))}
      </ul>
    </section>
  );
}

export interface ReviewedDialogProps {
  /** The file's path, or null when none is being brought back. */
  path: string | null;
  read: (path: string) => Promise<Reviewed>;
  /** Makes an edit in a file, and answers why not when it could not. */
  editIn: (file: string, edit: Edit) => Promise<string | null>;
  threads: readonly CommentThread[];
  /** Saves the threads as `how` makes them. */
  change: (how: (all: CommentThread[]) => CommentThread[]) => Promise<boolean>;
  onClose: () => void;
  /** Says how it went, and whether there are comments to show. */
  onDone: (said: string, comments: boolean, wrong: boolean) => void;
}

export function ReviewedDialog({ path, read, editIn, threads, change, onClose, onDone }: ReviewedDialogProps) {
  const [came, setCame] = useState<Reviewed | null>(null);
  const [wrong, setWrong] = useState<string | null>(null);
  const [taken, setTaken] = useState<ReadonlySet<number>>(new Set());
  const [keep, setKeep] = useState(true);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    setCame(null);
    setWrong(null);
    setTaken(new Set());
    setKeep(true);
    setBusy(false);
    if (path === null) return;
    let live = true;
    read(path).then(
      (r) => live && setCame(r),
      (e: unknown) => live && setWrong(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      live = false;
    };
  }, [path, read]);

  const name = path?.split(/[\\/]/).pop() ?? '';
  const joined = useMemo(() => joinComments(threads, came?.comments ?? []), [threads, came]);
  const list = useMemo(() => (came?.changes ?? []).map(({ change: c }, n) => ({ change: c, n })), [came]);
  const tracked = list.filter(({ change: c }) => c.by !== '' && c.why === null);
  const untracked = list.filter(({ change: c }) => c.by === '' && c.why === null);
  const others = list.filter(({ change: c }) => c.by === '' && c.why !== null);
  const hand = came ? byHand(came) : [];
  const news = [joined.comments > 0 && some(joined.comments, 'new comment', 'new comments'), joined.answers > 0 && some(joined.answers, 'new answer', 'new answers'), joined.settled > 0 && some(joined.settled, 'comment settled', 'comments settled')].filter((n) => n !== false);
  const something = news.length > 0 || taken.size > 0 || (keep && hand.length > 0);
  const at = came?.lookedAt ?? [];
  const looks = (came?.looks ?? 0) + at.length;
  const nothing = came !== null && list.length === 0 && news.length === 0;

  const take = (which: number[], on: boolean) =>
    setTaken((now) => {
      const next = new Set(now);
      for (const n of which) if (on) next.add(n); else next.delete(n);
      return next;
    });

  const bringIn = async () => {
    if (!came || path === null || busy) return;
    setBusy(true);
    const files = new Map<string, unknown[]>();
    for (const { change: c, n } of list) if (taken.has(n) && c.file !== null) files.set(c.file, [...(files.get(c.file) ?? []), c.take]);
    const failed: string[] = [];
    let made = 0;
    for (const [file, takes] of files) {
      const why = await editIn(file, { op: 'takeChanges', takes });
      if (why === null) made += takes.length;
      else failed.push(`${file}: ${why}`);
    }
    // Read again, for where the words are now.
    const now = made > 0 ? await read(path).catch(() => came) : came;
    const all = [...now.comments, ...(keep ? asComments(byHand(now)) : [])];
    const add = joinComments(threads, all);
    const more = add.comments + add.answers + add.settled > 0;
    const saved = !more || (await change((t) => joinComments(t, all).threads));
    const did = [made > 0 && `made ${some(made, 'change', 'changes')}`, more && saved && `added ${some(add.comments + add.answers, 'comment', 'comments')}`].filter((d) => d !== false);
    onClose();
    onDone([did.length > 0 ? `From ${name}, Quoin ${did.join(' and ')}.` : `Nothing was brought in from ${name}.`, ...failed].join(' '), more && saved, failed.length > 0 || !saved);
  };

  return (
    <Dialog
      open={path !== null}
      onOpenChange={(o) => !o && !busy && onClose()}
      wide
      title={`What came back in ${name}`}
      description={came && !nothing ? 'Tick the changes to make. Any you leave stay in the Word file, which is not changed.' : undefined}
      actions={
        <>
          <Button onClick={onClose} disabled={busy}>
            {nothing || wrong !== null ? 'Close' : 'Cancel'}
          </Button>
          {!nothing && wrong === null && (
            <Button variant="primary" disabled={!something || busy} onClick={() => void bringIn()}>
              {taken.size > 0 ? `Make ${some(taken.size, 'change', 'changes')}` : news.length > 0 || hand.length > 0 ? 'Add the comments' : 'Make the changes'}
            </Button>
          )}
        </>
      }
    >
      {wrong !== null && <p role="alert" className="text-sm">{wrong}</p>}
      {wrong === null && came === null && <p role="status" className="text-sm text-muted">Reading it…</p>}
      {came && (
        <DialogBody {...(list.length === 0 ? { label: 'What came back' } : {})}>
          <div className="flex flex-col gap-4">
            {nothing && <p className="text-sm">{came.had > 0 ? 'Everything in it is in the document already.' : 'It has no changes and no new comments.'}</p>}
            {news.length > 0 && <p className="text-sm">{new Intl.ListFormat('en-GB').format(news)}, for the Comments panel.</p>}
            <Changes title={some(tracked.length, 'tracked change', 'tracked changes')} list={tracked} taken={taken} onTake={take} />
            <Changes title={some(untracked.length, 'difference that Word did not track', 'differences that Word did not track')} note="Some of these may be your own changes, made since you sent the copy. Ticking one puts back the words in the Word file." list={untracked} taken={taken} onTake={take} />
            {hand.length > 0 && (
              <section className="flex flex-col gap-2">
                <h3 className="text-sm font-semibold">{some(hand.length, 'change', 'changes')} to make by hand</h3>
                <ul className="flex list-disc flex-col gap-1 pl-5 text-sm [overflow-wrap:anywhere]">
                  {hand.map(({ change: c }, i) => (
                    <li key={i}>
                      {inWords(c)} <span className="text-muted">{c.by}. {c.why && WHY[c.why]}</span>
                    </li>
                  ))}
                </ul>
                <label className="flex items-start gap-2.5 text-sm">
                  <input type="checkbox" checked={keep} onChange={(e) => setKeep(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
                  Put {hand.length === 1 ? 'it' : 'them'} in the Comments panel, so {hand.length === 1 ? 'it is' : 'they are'} not forgotten
                </label>
              </section>
            )}
            {others.length > 0 && (
              <details className="text-sm">
                <summary className="cursor-pointer font-semibold">{some(others.length, 'other difference', 'other differences')}, which cannot be ticked</summary>
                <ul className="mt-2 flex list-disc flex-col gap-1 pl-5 [overflow-wrap:anywhere]">
                  {others.map(({ change: c, n }) => (
                    <li key={n}>
                      {isWhole(c) ? <>{c.added ? 'Only in the Word file' : 'Only in the document'}: “{plain(c.added || c.removed)}”</> : <>{inWords(c)} <span className="text-muted">{c.why && WHY[c.why]}</span></>}
                    </li>
                  ))}
                </ul>
              </details>
            )}
            {(came.had > 0 && !nothing) && <p className="text-sm text-muted">{some(came.had, 'more change is', 'more changes are')} in the document already.</p>}
            {looks > 0 && (
              <p className="text-sm text-muted">
                {some(looks, 'change', 'changes')} to how words look, such as bold, {looks === 1 ? 'is' : 'are'} not brought back{at.length > 0 && <>: {quotedList(at.slice(0, MOST_LOOKS))}{at.length > MOST_LOOKS && ' and others'}</>}.
              </p>
            )}
            {!came.compared && <p className="text-sm text-muted">The document has an error in it, so changes made without tracking could not be looked for.</p>}
          </div>
        </DialogBody>
      )}
    </Dialog>
  );
}
