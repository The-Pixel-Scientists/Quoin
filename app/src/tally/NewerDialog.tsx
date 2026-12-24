// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The newer figures Tally has for the document (issue #286): each analysis
// that says something else now, with every number on the page before and
// after. The writer takes them or leaves them. Then the places that changed
// are listed, because the words around a number may no longer be true. That
// list is kept while they go from one to the next.

import { useEffect, useRef, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../ui/DialogBody.tsx';
import { reasons, when } from './tally.ts';
import type { TallyBackend, TallyChange, TallyNewer, TallyNews, TallyPlace } from './tally.ts';

const said = (e: unknown) => (e instanceof Error ? e.message : String(e));
const some = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
const key = (n: TallyNews, r: TallyNewer) => `${n.file} ${r.id}`;
/** Whether the page would ask for something that is not there any more. */
const lacks = (r: TallyNewer) => r.changes.some((c) => c.after === null);

/** What becomes of one figure, in a line. */
function Line({ change: c }: { change: TallyChange }) {
  if (c.kind === 'chart') return <>The chart {c.name}: {c.after === null ? <strong>not in Tally any more</strong> : c.back ? 'in Tally again' : 'drawn again'}</>;
  if (c.kind === 'table') return <>The table {c.name}: {c.back ? 'in Tally again' : c.after === null ? <strong>not in Tally any more</strong> : c.cells === null ? 'has other rows or columns' : `${some(c.cells, 'cell', 'cells')} changed`}</>;
  return (
    <>
      <span className="text-muted">{c.around[0]}</span>
      {!c.back && (
        <del className="text-danger line-through">
          <span className="sr-only"> was </span>
          {c.before}
        </del>
      )}{' '}
      <ins className="font-semibold text-info no-underline">
        <span className="sr-only"> now </span>
        {c.after ?? 'not in Tally any more'}
      </ins>
      <span className="text-muted">{c.around[1]}</span>
      <span className="block text-xs text-muted">{c.name}</span>
    </>
  );
}

interface Props {
  open: boolean;
  /** The changes made, once they are and until the writer has read them. */
  done: TallyChange[] | null;
  onDone: (changes: TallyChange[] | null) => void;
  /** The old figures are in the document again. */
  onBack?: () => void;
  tally: TallyBackend;
  /** Reads what Tally has, now. */
  check: () => Promise<TallyNews[]>;
  /** Goes to a place in the writing. */
  onGo: (place: TallyPlace) => void;
  /** Closes the window. The changes made are kept. */
  onClose: () => void;
}

export function NewerDialog({ open, tally, check, done, onDone, onBack, onGo, onClose }: Props) {
  const [news, setNews] = useState<TallyNews[] | null>(null);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const [wrong, setWrong] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const live = useRef(false);

  const read = async () => {
    try {
      const found = await check();
      if (!live.current) return;
      setNews(found);
      // One that lost a figure the page asks for is the writer's to decide.
      setTicked(new Set(found.flatMap((n) => n.results.filter((r) => r.after && !lacks(r)).map((r) => key(n, r)))));
    } catch (e) {
      if (!live.current) return;
      setNews([]);
      setWrong(said(e));
    }
  };
  useEffect(() => {
    live.current = open;
    if (!open) return;
    setNews(null);
    setWrong(null);
    setBusy(false);
    if (!done) void read();
    return () => {
      live.current = false;
    };
    // Only an opening starts again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const accept = async () => {
    if (!news || busy) return;
    setBusy(true);
    setWrong(null);
    try {
      const taken = news.map((n) => ({ n, results: n.results.filter((r) => ticked.has(key(n, r))) })).filter(({ results }) => results.length > 0);
      await tally.accept(taken.map(({ n, results }) => ({ file: n.file, ids: results.map((r) => r.id), stamp: n.stamp })));
      onDone(taken.flatMap(({ results }) => results.flatMap((r) => r.changes)));
      void check().catch(() => {});
    } catch (e) {
      setWrong(said(e));
      // What is shown is what is there now.
      await read();
    } finally {
      setBusy(false);
    }
  };

  const find = async (file: string) => {
    try {
      if (await tally.choose(file)) await read();
      setWrong(null);
    } catch (e) {
      setWrong(said(e));
    }
  };

  const finish = () => {
    onDone(null);
    onClose();
  };

  const go = async (c: TallyChange) => {
    setWrong(null);
    try {
      const place = await tally.where(c.figure);
      if (place) onGo(place);
      else setWrong(`${c.name} is not in the writing any more.`);
    } catch (e) {
      setWrong(said(e));
    }
  };

  const putBack = async () => {
    try {
      await tally.putBack();
      void check().catch(() => {});
      finish();
      onBack?.();
    } catch (e) {
      setWrong(said(e));
    }
  };

  const changing = (news ?? []).flatMap((n) => n.results.filter((r) => r.after && r.changes.length > 0).map((r) => ({ n, r })));
  const same = (news ?? []).flatMap((n) => n.results.filter((r) => r.after && r.changes.length === 0));
  const gone = (news ?? []).flatMap((n) => n.results.filter((r) => !r.after));
  const away = (news ?? []).filter((n) => !n.found || n.problem);
  // One that reads the same may still have a new table or chart to take.
  const newer = changing.length > 0 || same.length > 0;
  const picked = (news ?? []).some((n) => n.results.some((r) => ticked.has(key(n, r))));
  const several = new Set(changing.map(({ n }) => n.file)).size > 1;

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && (done?.length === 0 ? finish() : onClose())}
      title={done ? 'The newer figures are in' : 'Newer figures from Tally'}
      description={done ? (done.length > 0 ? 'Read these places again. The words around a figure may need to change with it.' : 'Nothing on the page reads differently.') : 'Nothing changes until you say so.'}
      wide
      actions={
        done ? (
          <>
            <Button onClick={() => void putBack()}>Put the old figures back</Button>
            <Button variant="primary" onClick={finish}>
              Done
            </Button>
          </>
        ) : newer ? (
          <>
            <Button data-autofocus onClick={onClose}>
              Not now
            </Button>
            <Button variant="primary" onClick={() => void accept()} disabled={!picked || busy}>
              Use the newer figures
            </Button>
          </>
        ) : (
          <Button onClick={onClose}>Close</Button>
        )
      }
    >
      {done ? (
        <DialogBody {...(done.length === 0 ? { label: 'What changed' } : {})}>
          <ul className="flex flex-col gap-1.5 text-sm">
            {done.map((c, i) => (
              <li key={i} className="flex items-start gap-3 rounded-md border border-divider p-2.5">
                <span className="min-w-0 flex-1 [overflow-wrap:anywhere]">
                  <Line change={c} />
                </span>
                <Button aria-label={`Go to ${c.name}`} onClick={() => void go(c)}>
                  Go there
                </Button>
              </li>
            ))}
          </ul>
        </DialogBody>
      ) : news === null ? (
        <p className="text-sm text-muted">Reading the projects…</p>
      ) : (
        <DialogBody>
          <div className="flex flex-col gap-4 text-sm">
            {changing.map(({ n, r }) => (
              <section key={key(n, r)} aria-label={r.title} className="flex flex-col gap-2 rounded-md border border-divider p-3">
                <label className="flex cursor-pointer items-start gap-2.5">
                  <input
                    type="checkbox"
                    checked={ticked.has(key(n, r))}
                    onChange={(e) => {
                      const next = new Set(ticked);
                      if (e.target.checked) next.add(key(n, r));
                      else next.delete(key(n, r));
                      setTicked(next);
                    }}
                    className="mt-0.5 size-4 shrink-0 accent-(--color-accent)"
                  />
                  <span>
                    <span className="block font-semibold">{several ? `${r.title}, in ${n.name}` : r.title}</span>
                    <span className="block text-muted">{[when(r.after!.at) && `Run again on ${when(r.after!.at)}.`, ...reasons(r)].filter(Boolean).join(' ')}</span>
                  </span>
                </label>
                {r.outOfDate && <p>Tally says it is out of date already: {r.outOfDate} You may want to run it again first.</p>}
                {lacks(r) && <p className="text-danger">Something this document shows is not in it any more. If you use these figures, the page stops there until you take it out or choose another.</p>}
                <ul className="flex flex-col gap-1.5 pl-6.5">
                  {r.changes.map((c, i) => (
                    <li key={i} className="[overflow-wrap:anywhere]">
                      <Line change={c} />
                    </li>
                  ))}
                </ul>
              </section>
            ))}
            {!newer && away.length === 0 && <p>{news.length === 0 ? 'This document has no figures from Tally.' : 'The figures in this document are the newest Tally has saved.'}</p>}
            {same.length > 0 && <p className="text-muted">Run again, and nothing on the page reads differently: {same.map((r) => r.title).join(', ')}. The newer run may have tables or charts to add.</p>}
            {gone.length > 0 && <p>Not in the Report any more: {gone.map((r) => r.title).join(', ')}. The document keeps the figures it has.</p>}
            {away.map((n) => (
              <p key={n.file} className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <span className="flex-1">{n.problem ?? `${n.name || n.file} is not on this computer, or not where it was, so Quoin cannot tell if it has newer figures.`}</span>
                <Button aria-label={`Find ${n.name || n.file}`} onClick={() => void find(n.file)}>
                  Find it…
                </Button>
              </p>
            ))}
          </div>
        </DialogBody>
      )}
      {wrong && (
        <p role="alert" className="text-sm text-danger">
          {wrong}
        </p>
      )}
    </Dialog>
  );
}
