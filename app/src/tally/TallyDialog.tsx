// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Takes a figure from an analysis in Tally (issue #286): a number or a
// sentence for the text, a table, or a chart. The analysis is shown as the
// Report has it, and a number is chosen by clicking it there. For a figure
// already in the document, it says where that came from, and another can be
// chosen in its place.

import { useEffect, useRef, useState } from 'react';
import type { KeyboardEvent } from 'react';

import type { DataUse, Edit } from '../editor/visual/model.ts';
import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../ui/DialogBody.tsx';
import { insertFor, itemFor, sentence, tallyUse, when } from './tally.ts';
import type { Pick, TallyBackend, TallyListed, TallyProject, TallyResult, TallyTable } from './tally.ts';

/** The rows of a long table shown here; the page has them all. */
const MOST_ROWS = 100;

const said = (e: unknown) => (e instanceof Error ? e.message : String(e));
const field = 'rounded-md border border-divider bg-surface px-2.5 py-1.5 font-normal';

/** What the list calls an analysis: its title, what it is about, and the day it was run where that tells two apart. */
function called(r: TallyListed, all: readonly TallyListed[]): string {
  const name = (one: TallyListed) => (one.about && one.about !== one.title ? `${one.title}: ${one.about}` : one.title);
  const same = all.filter((o) => name(o) === name(r)).length > 1;
  return same && when(r.made.at) ? `${name(r)}, run ${when(r.made.at)}` : name(r);
}

/** A table whose figures are chosen by clicking one, or with the arrow keys and Enter. */
function Figures({ table, chosen, onPick }: { table: TallyTable; /** The figure the document has now, as its row and column. */ chosen: string | null; onPick: ((row: string, column: string) => void) | null }) {
  const body = useRef<HTMLTableSectionElement>(null);
  const shown = table.rows.slice(0, MOST_ROWS);
  const isNamed = (r: number, c: number) => shown[r]?.cells[c]?.named === true;
  const first = shown.flatMap((row, r) => row.cells.map((cell, c) => (cell.named ? `${r},${c}` : null))).find((k) => k !== null) ?? '';
  const [at, setAt] = useState(first);
  useEffect(() => setAt(first), [first, table]);
  const move = (e: KeyboardEvent, r: number, c: number) => {
    const by = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] }[e.key];
    if (!by) return;
    e.preventDefault();
    let [y, x] = [r + by[0]!, c + by[1]!];
    while (y >= 0 && y < shown.length && x >= 0 && x < table.headings.length) {
      if (isNamed(y, x)) return body.current?.querySelector<HTMLElement>(`[data-at="${y},${x}"]`)?.focus();
      [y, x] = [y + by[0]!, x + by[1]!];
    }
  };
  return (
    <div className="overflow-x-auto">
      <table className="w-full border-collapse text-sm">
        <caption className="sr-only">{table.title || table.name}</caption>
        <thead>
          <tr>
            {table.headings.map((h, i) => (h.trim() ? <th key={i} scope="col" className={cx('border-b border-edge px-2 py-1 font-semibold', table.columns[i] ? 'text-right' : 'text-left')}>{h}</th> : <td key={i} className="border-b border-edge" />))}
          </tr>
        </thead>
        <tbody ref={body}>
          {shown.map((row, r) => (
            <tr key={r} className="border-b border-divider">
              {row.cells.map((cell, c) => {
                const column = table.columns[c];
                if (!cell.named || !row.name || !column || !onPick) return <td key={c} className={cx('px-2 py-1', column && 'text-right')}>{cell.text}</td>;
                const now = chosen === JSON.stringify([row.name, column]);
                return (
                  <td key={c} className="px-0.5 text-right">
                    <button
                      type="button"
                      data-at={`${r},${c}`}
                      tabIndex={at === `${r},${c}` ? 0 : -1}
                      aria-pressed={chosen === null ? undefined : now}
                      aria-label={`${cell.text}, ${row.name}: ${column}`}
                      onFocus={() => setAt(`${r},${c}`)}
                      onKeyDown={(e) => move(e, r, c)}
                      onClick={() => onPick(row.name!, column)}
                      className={cx('min-h-7 min-w-7 rounded-sm px-1.5 text-accent underline decoration-dotted underline-offset-2 hover:bg-accent-soft hover:decoration-solid', now && 'bg-accent-soft font-semibold')}
                    >
                      {cell.text}
                    </button>
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
      {table.rows.length > MOST_ROWS && <p className="pt-1 text-sm text-muted">These are the first {MOST_ROWS} rows. The page will have all {table.rows.length}.</p>}
    </div>
  );
}

interface Props {
  open: boolean;
  /** Where a new figure goes, in source bytes. */
  at: number | null;
  /** The figure in the document it was opened from, or null to add one. */
  use: DataUse | null;
  tally: TallyBackend;
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  /** Opens the newer figures. */
  onNewer: () => void;
  onClose: () => void;
}

export function TallyDialog({ open, at, use, tally, apply, onNewer, onClose }: Props) {
  const [projects, setProjects] = useState<TallyProject[] | null>(null);
  const [file, setFile] = useState('');
  const [id, setId] = useState('');
  const [result, setResult] = useState<TallyResult | null>(null);
  const [wrong, setWrong] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const now = tallyUse(use?.item);
  /** Only the newest question counts. */
  const asked = useRef(0);

  const show = (project: TallyProject | undefined, wanted?: string) => {
    setFile(project?.file ?? '');
    setId(project?.results.some((r) => r.id === wanted) ? wanted! : (project?.results[0]?.id ?? ''));
  };

  useEffect(() => {
    if (!open) return;
    let live = true;
    setProjects(null);
    setResult(null);
    setWrong(null);
    setBusy(false);
    tally.projects().then(
      (found) => {
        if (!live) return;
        setProjects(found);
        show(found.find((p) => p.file === now?.file) ?? found[0], now?.id);
      },
      (e: unknown) => {
        if (!live) return;
        setProjects([]);
        setWrong(said(e));
      },
    );
    return () => {
      live = false;
    };
    // Only an opening starts again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    const n = ++asked.current;
    setResult(null);
    if (!open || !file || !id) return;
    tally.result(file, id).then(
      (r) => n === asked.current && setResult(r),
      (e: unknown) => n === asked.current && setWrong(said(e)),
    );
  }, [open, tally, file, id, projects]);

  // It opened on Cancel, while the projects were being read.
  const form = useRef<HTMLDivElement>(null);
  const ready = projects !== null;
  useEffect(() => {
    if (open && ready) form.current?.querySelector<HTMLElement>('[data-autofocus]')?.focus();
  }, [open, ready]);

  const choose = async (moved?: string) => {
    try {
      const chosen = await tally.choose(moved);
      if (!chosen) return;
      setWrong(null);
      setProjects((all) => [...(all ?? []).filter((p) => p.file !== chosen.file), chosen]);
      show(chosen, moved ? id : undefined);
    } catch (e) {
      setWrong(said(e));
    }
  };

  const pick = async (what: Pick) => {
    if (busy) return;
    setBusy(true);
    try {
      const pictures = await tally.take(file, id);
      const edit: Edit | null = use && what.kind !== 'chart' ? { op: 'replaceData', from: use.range.start, to: use.range.end, item: itemFor(file, id, what) } : at === null ? null : insertFor(at, file, id, what, pictures);
      if (!edit) return setWrong('That chart has no picture in the project. Open the project in Tally and save it again.');
      const why = await apply(edit);
      if (why) setWrong(why);
      else onClose();
    } catch (e) {
      setWrong(said(e));
    } finally {
      setBusy(false);
    }
  };

  const project = projects?.find((p) => p.file === file);
  const listed = project?.results.find((r) => r.id === id);
  /** What of the analysis can be taken: all of it, or what can stand where the figure is now. */
  const inText = !use || use.item?.type === 'value' || use.item?.type === 'cell';
  const asTable = !use || use.item?.type === 'table';
  const has = now !== null && now.file === file && now.id === id ? now.at : [];
  const verb = use ? 'Use' : 'Add';
  const instead = use ? ' instead' : '';

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={use ? 'Where this figure is from' : 'Add figures from Tally'}
      description={use ? 'It stays as it is until you use newer figures from Tally.' : 'They stay as they are while you write. When you run the analysis again and save it in Tally, Quoin tells you.'}
      wide
      actions={<Button onClick={onClose}>{use ? 'Close' : 'Cancel'}</Button>}
    >
      {projects === null ? (
        <p className="text-sm text-muted">Looking for the Tally projects this document uses…</p>
      ) : (
        <DialogBody>
          <div ref={form} className="flex flex-col gap-4 text-sm">
            <div className="flex flex-wrap items-end gap-3">
              {projects.length > 0 ? (
                <label className="flex min-w-0 flex-1 flex-col gap-1 font-semibold">
                  Project
                  <select className={field} value={file} onChange={(e) => show(projects.find((p) => p.file === e.target.value))}>
                    {projects.map((p) => (
                      <option key={p.file} value={p.file}>
                        {p.name || p.file}
                      </option>
                    ))}
                  </select>
                </label>
              ) : (
                <p className="flex-1">Choose a project you have saved in Tally, or figures someone sent you from one. Quoin copies the analyses you use into this document. It never copies the data.</p>
              )}
              <Button onClick={() => void choose()} {...(projects.length === 0 ? { 'data-autofocus': true } : {})}>
                {projects.length > 0 ? 'Choose another project…' : 'Choose a project…'}
              </Button>
            </div>

            {project && !project.found && (
              <p className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <span className="flex-1">The project is not on this computer, or not where it was. The document still has the figures below.</span>
                <Button onClick={() => void choose(project.file)}>Find it…</Button>
              </p>
            )}
            {project?.problem && (
              <p role="alert" className="text-danger">
                {project.problem}
              </p>
            )}

            {project && project.results.length > 0 && (
              <label className="flex min-w-0 flex-col gap-1 font-semibold">
                Analysis
                <select data-autofocus className={field} value={id} onChange={(e) => setId(e.target.value)}>
                  {project.results.map((r) => (
                    <option key={r.id} value={r.id}>
                      {called(r, project.results)}
                    </option>
                  ))}
                </select>
              </label>
            )}

            {listed && (
              <div className="flex flex-col gap-1">
                <p className="text-muted">
                  {when(listed.made.at) && `Run on ${when(listed.made.at)}. `}
                  {sentence(listed.made.how)}
                </p>
                {listed.outOfDate && <p>Tally says it is out of date: {listed.outOfDate}</p>}
                {listed.newer && (
                  <p className="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <span className="flex-1">It has been run again in Tally since. These are the figures this document has, so that all of them agree.</span>
                    <Button onClick={onNewer}>See what changed</Button>
                  </p>
                )}
              </div>
            )}

            {result && (
              <>
                {inText && result.sentences.length > 0 && (
                  <section aria-label="Sentences" className="flex flex-col gap-2 border-t border-divider pt-3">
                    {result.sentences.map((s) => (
                      <div key={s.name} className="flex items-start gap-3">
                        <p className="flex-1">{s.text}</p>
                        {has[0] === 'sentences' && has[1] === s.name ? <span className="py-1.5 text-muted">In use here</span> : <Button aria-label={`${verb} this sentence${instead}: ${s.text}`} onClick={() => void pick({ kind: 'sentence', name: s.name })}>{verb} sentence</Button>}
                      </div>
                    ))}
                  </section>
                )}
                {(inText || asTable) &&
                  result.tables.map((t) => (
                    <section key={t.name} aria-label={t.name} className="flex flex-col gap-2 border-t border-divider pt-3">
                      <div className="flex items-start gap-3">
                        <div className="flex-1">
                          <h3 className="font-semibold">{t.name}</h3>
                          {inText && <p className="text-muted">{use ? 'Choose a number to use it here instead.' : 'Choose a number to put it in your text.'}</p>}
                        </div>
                        {asTable && (has[0] === 'tables' && has[1] === t.name ? <span className="py-1.5 text-muted">In use here</span> : <Button aria-label={`${verb} the table ${t.name}${instead}`} onClick={() => void pick({ kind: 'table', table: t })}>{verb} table</Button>)}
                      </div>
                      <Figures table={t} chosen={has[0] === 'tables' && has[1] === t.name && has[2] === 'cells' ? JSON.stringify(has.slice(3)) : null} onPick={inText ? (row, column) => void pick({ kind: 'number', table: t.name, row, column }) : null} />
                    </section>
                  ))}
                {!use &&
                  result.charts.map((c) => (
                    <section key={c.name} aria-label={`Chart: ${c.name}`} className="flex flex-col gap-2 border-t border-divider pt-3">
                      <div className="flex items-start gap-3">
                        <h3 className="flex-1 font-semibold">{c.headline || c.title}</h3>
                        {c.svg && <Button aria-label={`Add the chart ${c.title}`} onClick={() => void pick({ kind: 'chart', chart: c })}>Add chart</Button>}
                      </div>
                      {c.svg ? (
                        // As a picture, so nothing in it can run or be fetched.
                        <img src={`data:image/svg+xml,${encodeURIComponent(c.svg)}`} alt={c.description} className="mx-auto max-h-80 max-w-full rounded-md border border-divider bg-[#fff] p-2" />
                      ) : (
                        <p className="text-muted">This chart has no picture in the project. Open the project in Tally and save it again.</p>
                      )}
                    </section>
                  ))}
                {result.sentences.length + result.tables.length + result.charts.length === 0 && <p className="text-muted">There is nothing in this analysis to take.</p>}
              </>
            )}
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
