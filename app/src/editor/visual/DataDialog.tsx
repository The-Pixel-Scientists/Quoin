// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Live data (issue #27): choose a CSV or JSON file in the document's
// folder, then one number from it, a table or a chart. Typst draws the
// choice below as it is made, with the same functions the page uses, so
// what is added is what was seen. The same dialog changes one already in
// the document.

import { useEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import type { Backend, DataFile, DataTable } from '../../app/backend.ts';
import { Button } from '../../fairfold/Button.tsx';
import { cx } from '../../fairfold/cx.ts';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../../ui/DialogBody.tsx';
import { onEnter } from '../../ui/onEnter.ts';
import type { ChartKind, DataDrawing, DataItem, DataUse, Edit } from './model.ts';
import { DRAWING_WIDTH } from './useDrawings.ts';

type Shape = 'number' | 'table' | 'chart';

/** Everything the form can hold, for every shape at once, so that trying another shape loses nothing. */
export interface Choice {
  file: string;
  shape: Shape;
  /** Which table or single value of the file: its way in, as JSON, after `t` or `v`. */
  place: string;
  /** For a number from a table: a row's number, `=` and what its first column says, or `*` for each copy's own. */
  row: string;
  column: string;
  /** For a table: the columns shown, and what to call the renamed ones. */
  columns: string[];
  headings: Record<string, string>;
  rows: string;
  kind: ChartKind;
  x: string;
  y: string[];
  names: Record<string, string>;
  xTitle: string;
  yTitle: string;
  digits: string;
  percent: boolean;
  /** What goes between thousands, or nothing. */
  thousands: string;
}

/** The row that is another in each copy of the document. */
const EACH = '*';

const placeOf = (kind: 't' | 'v', at: readonly string[]) => kind + JSON.stringify(at);
const pathOf = (place: string): string[] => (place ? (JSON.parse(place.slice(1)) as string[]) : []);
const same = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((v, i) => v === b[i]);

/** The table chosen, if a table is. */
export const tableOf = (file: DataFile | undefined, place: string): DataTable | undefined => (place.startsWith('t') ? file?.tables.find((t) => same(t.at, pathOf(place))) : undefined);

/**
 * How to point at row `i`: by what its first column says where that is
 * unique and short, so it is still found after the file is sorted, or else
 * by its number.
 */
export function rowKey(table: DataTable, i: number): string {
  const name = table.rows[i]?.[0] ?? '';
  const all = table.count === table.rows.length;
  // A decimal is written differently in different places.
  const plain = name !== '' && !name.endsWith('…') && !/^-?\d*\.\d+$/.test(name);
  return all && plain && table.rows.filter((r) => r[0] === name).length === 1 ? `=${name}` : String(i + 1);
}

/** A sensible first choice for a file: a chart of its first numbers, or its first value. */
export function firstChoice(file: DataFile | undefined, shape?: Shape): Choice {
  const table = file?.tables[0];
  const numbers = table?.columns.filter((c) => c.numeric).map((c) => c.name) ?? [];
  const x = table?.columns.find((c) => !c.numeric)?.name ?? table?.columns[0]?.name ?? '';
  const y = numbers.find((n) => n !== x) ?? numbers[0];
  const wanted = shape ?? (y && !file?.values.length ? 'chart' : 'number');
  // Only tables hold tables and charts; a number may be a single value.
  const value = file?.values[0];
  const place = wanted === 'number' && value ? placeOf('v', value.at) : table ? placeOf('t', table.at) : '';
  return {
    file: file?.file ?? '',
    shape: wanted,
    place,
    row: table?.rows.length ? rowKey(table, 0) : '1',
    column: y ?? table?.columns[0]?.name ?? '',
    columns: table?.columns.map((c) => c.name) ?? [],
    headings: {},
    rows: '',
    kind: 'column',
    x,
    y: y ? [y] : [],
    names: {},
    xTitle: '',
    yTitle: '',
    digits: '',
    percent: false,
    thousands: '',
  };
}

/** What another copy of the document has from another row of `file`'s first table. */
export function forEach(file: DataFile | undefined): Choice {
  const table = file?.tables[0];
  const first = firstChoice(file, 'number');
  return table ? { ...first, place: placeOf('t', table.at), row: EACH, column: table.columns[0]?.name ?? '' } : first;
}

/** The form for one already in the document. */
export function choiceOf(item: DataItem, files: readonly DataFile[]): Choice {
  const file = files.find((f) => f.file === item.file);
  const at = item.at ?? [];
  const base: Choice = {
    ...firstChoice(file),
    file: item.file,
    place: placeOf(item.type === 'value' ? 'v' : 't', at),
    digits: item.digits == null ? '' : String(item.digits),
    percent: item.percent ?? false,
    thousands: item.thousands ?? '',
  };
  const renamed = (names: readonly string[], to: readonly string[] | null | undefined) => Object.fromEntries((to ?? []).flatMap((h, i) => (names[i] !== undefined && h !== names[i] ? [[names[i], h]] : [])));
  const all = tableOf(file, base.place)?.columns.map((c) => c.name) ?? [];
  switch (item.type) {
    case 'value':
      return { ...base, shape: 'number' };
    case 'cell':
      return { ...base, shape: 'number', column: item.column, row: typeof item.row === 'number' ? String(item.row) : `=${item.row}` };
    case 'each':
      return { ...base, shape: 'number', column: item.column, row: EACH };
    case 'table': {
      const columns = item.columns ?? all;
      return { ...base, shape: 'table', columns, headings: renamed(columns, item.headings), rows: item.rows == null ? '' : String(item.rows) };
    }
    case 'chart':
      return { ...base, shape: 'chart', kind: item.kind, x: item.x, y: item.y, names: renamed(item.y, item.names), xTitle: item.xTitle ?? '', yTitle: item.yTitle ?? '' };
  }
}

/**
 * The same choice made of another file. Everything is kept where the file
 * has the same columns, as this year's export does beside last year's.
 */
export function onto(c: Choice, file: DataFile | undefined): Choice {
  const has = tableOf(file, c.place)?.columns.map((x) => x.name);
  const used = c.shape === 'number' ? [c.column] : c.shape === 'table' ? c.columns : [c.x, ...c.y];
  // With its old file gone, a table may have no columns to compare.
  const fits = has ? used.length > 0 && used.every((n) => has.includes(n)) : c.shape === 'number' && file?.values.some((v) => placeOf('v', v.at) === c.place);
  if (file && fits) return { ...c, file: file.file };
  return { ...firstChoice(file, c.shape), kind: c.kind, xTitle: c.xTitle, yTitle: c.yTitle, digits: c.digits, percent: c.percent, thousands: c.thousands };
}

/** What the form asks for, or null while something is still to be chosen. */
export function itemOf(c: Choice, file: DataFile | undefined): DataItem | null {
  if (!c.file || !c.place) return null;
  const at = pathOf(c.place);
  const style = { ...(c.digits === '' ? {} : { digits: Number(c.digits) }), ...(c.percent ? { percent: true } : {}), ...(c.thousands ? { thousands: c.thousands } : {}) };
  const base = { file: c.file, at, ...style };
  if (c.shape === 'number') {
    if (c.place.startsWith('v')) return { ...base, type: 'value' };
    if (c.row === EACH) return c.column ? { ...base, type: 'each', column: c.column } : null;
    return c.column && c.row ? { ...base, type: 'cell', column: c.column, row: c.row.startsWith('=') ? c.row.slice(1) : Number(c.row) } : null;
  }
  const table = tableOf(file, c.place);
  const renamed = (names: string[], to: Record<string, string>) => (names.some((n) => to[n]?.trim()) ? names.map((n) => to[n]?.trim() || n) : null);
  if (c.shape === 'table') {
    if (c.columns.length === 0) return null;
    const every = table && same(c.columns, table.columns.map((x) => x.name));
    const rows = Number.parseInt(c.rows, 10);
    return { ...base, type: 'table', columns: every ? null : c.columns, headings: renamed(c.columns, c.headings), rows: rows > 0 ? rows : null };
  }
  if (!c.x || c.y.length === 0) return null;
  return { ...base, type: 'chart', kind: c.kind, x: c.x, y: c.y, names: renamed(c.y, c.names), xTitle: c.xTitle.trim() || null, yTitle: c.yTitle.trim() || null };
}

const KINDS: { id: ChartKind; label: string }[] = [
  { id: 'column', label: 'Columns' },
  { id: 'bar', label: 'Bars' },
  { id: 'line', label: 'Lines' },
  { id: 'points', label: 'Points' },
];

/** One that is another in each copy is a number or word too, with no row of its own. */
const SHAPES: { id: Shape | 'each'; label: string }[] = [
  { id: 'number', label: 'One number or word' },
  { id: 'table', label: 'Table' },
  { id: 'chart', label: 'Chart' },
  { id: 'each', label: 'A copy for each row' },
];

/** The rows of a long table drawn in the dialog; the page has them all. */
const PREVIEW_ROWS = 8;

/** The most series one chart shows, as `quoin-data.typ` has it. */
const MOST_SERIES = 8;

const field = 'rounded-md border border-divider bg-surface px-2.5 py-1.5 font-normal';

function Field({ label, children, className }: { label: string; children: ReactNode; className?: string }) {
  return (
    <label className={cx('flex min-w-0 flex-col gap-1 text-sm font-semibold', className)}>
      {label}
      {children}
    </label>
  );
}

/** A tick for each column, with a box to rename the ticked ones. */
function Columns({ legend, all, chosen, renamed, onChoose, onRename, limit }: { legend: string; all: string[]; chosen: string[]; renamed: Record<string, string>; onChoose: (names: string[]) => void; onRename: (to: Record<string, string>) => void; limit?: number }) {
  return (
    <fieldset className="flex flex-col gap-1">
      <legend className="mb-1 text-sm font-semibold">{legend}</legend>
      <div className="flex max-h-44 flex-col gap-1 overflow-y-auto">
        {all.map((name, i) => {
          const on = chosen.includes(name);
          return (
            // By place: a file may give two columns one name.
            <div key={i} className="flex min-h-9 items-center gap-3 text-sm">
              <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-2">
                <input type="checkbox" checked={on} disabled={!on && limit !== undefined && chosen.length >= limit} onChange={() => onChoose(on ? chosen.filter((n) => n !== name) : all.filter((n) => n === name || chosen.includes(n)))} />
                <span className="truncate">{name}</span>
              </label>
              {on && <input aria-label={`What to call ${name}`} placeholder={name} value={renamed[name] ?? ''} onChange={(e) => onRename({ ...renamed, [name]: e.target.value })} className={cx(field, 'w-44')} />}
            </div>
          );
        })}
      </div>
    </fieldset>
  );
}

interface Props {
  open: boolean;
  /** Where a new one goes, in source bytes. */
  at: number | null;
  /** The one being changed, or null to add one. */
  use: DataUse | null;
  /** The file to begin with, for something new. */
  start?: string | null;
  /** The file whose rows the document has copies for. */
  copies?: string | null;
  /** `start` was made from a table in the writing, to have a chart of it. */
  fromTable?: boolean;
  /** A copy for each row is what was asked for. */
  forEachRow?: boolean;
  data: NonNullable<Backend['data']>;
  /** Takes figures from a Tally project instead, where the app can (issue #286). */
  onTally?: (() => void) | undefined;
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
}

export function DataDialog({ open, at, use, start = null, fromTable = false, copies = null, forEachRow = false, data, onTally, apply, onClose }: Props) {
  const [files, setFiles] = useState<DataFile[] | null>(null);
  const [choice, setChoice] = useState<Choice>(() => firstChoice(undefined));
  const [caption, setCaption] = useState('');
  const [alt, setAlt] = useState('');
  const [drawing, setDrawing] = useState<DataDrawing | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  /** What the document already has between thousands, for a tick taken off and put back. */
  const separator = use?.item?.thousands || ',';
  /** What a file begins as. */
  const fresh = (file: DataFile | undefined) => (forEachRow && file && file.tables.length > 0 ? forEach(file) : firstChoice(file));
  /** Another file for the same thing, or for a new one. */
  const chooseFile = (file: DataFile | undefined) => setChoice((c) => (use ? onto(c, file) : fresh(file)));
  /** The finer choices are open. They start open where some are already made. */
  const [detailed, setDetailed] = useState(false);
  const set = (change: Partial<Choice>) => setChoice((c) => ({ ...c, ...change }));

  // The files are read each time it opens: an export from a moment ago is there.
  useEffect(() => {
    if (!open) return;
    let live = true;
    setFiles(null);
    setCaption('');
    setAlt('');
    setDrawing(null);
    setRefused(null);
    data.files().then(
      (found) => {
        if (!live) return;
        const rows = start === null && copies !== null ? found.find((f) => f.file === copies && f.tables.length > 0) : undefined;
        const likely = found.find((f) => f.file === start) ?? found.find((f) => !f.problem) ?? found[0];
        const first = use?.item ? choiceOf(use.item, found) : rows ? forEach(rows) : fresh(likely);
        setFiles(found);
        setChoice(first);
        setDetailed(Boolean(first.xTitle || first.yTitle || first.digits || first.percent || first.thousands));
      },
      (e: unknown) => {
        if (!live) return;
        setFiles([]);
        setRefused(e instanceof Error ? e.message : String(e));
      },
    );
    return () => {
      live = false;
    };
    // Only an opening starts again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  // It opened on Cancel, while the files were being read. The first thing to
  // choose takes the focus once it is there.
  const form = useRef<HTMLDivElement>(null);
  const ready = files !== null;
  useEffect(() => {
    if (open && ready) form.current?.querySelector<HTMLElement>('[data-autofocus]')?.focus();
  }, [open, ready]);

  const file = files?.find((f) => f.file === choice.file);
  const table = tableOf(file, choice.place);
  const item = useMemo(() => (file && !file.problem ? itemOf(choice, file) : null), [choice, file]);

  // Draw the choice after a short pause, keeping only the newest answer.
  const asked = useRef(0);
  const shortened = item?.type === 'table' && table !== undefined && (item.rows ?? table.count) > PREVIEW_ROWS;
  const wanted = JSON.stringify(shortened ? { ...item, rows: PREVIEW_ROWS } : item);
  useEffect(() => {
    if (!open) return;
    const n = ++asked.current;
    const ask = JSON.parse(wanted) as DataItem | null;
    if (!ask) {
      setDrawing(null);
      return;
    }
    const timer = setTimeout(() => {
      data.draw([ask], DRAWING_WIDTH).then(
        ([d]) => n === asked.current && setDrawing(d ?? null),
        () => n === asked.current && setDrawing(null),
      );
    }, 120);
    return () => clearTimeout(timer);
  }, [open, wanted, data]);

  const add = async () => {
    try {
      const path = await data.add();
      if (!path) return;
      const found = await data.files();
      setFiles(found);
      chooseFile(found.find((f) => f.file === path));
      setRefused(null);
    } catch (e) {
      setRefused(`That file could not be added: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const choosePlace = (place: string) => {
    const t = tableOf(file, place);
    if (!t) return set({ place });
    const { row, column, columns, x, y } = firstChoice({ file: choice.file, tables: [t], values: [] });
    set({ place, row, column, columns, headings: {}, x, y, names: {} });
  };

  const each = choice.shape === 'number' && choice.row === EACH;
  const chooseShape = (shape: Shape | 'each') => {
    if (shape === 'each') return setChoice((c) => ({ ...forEach(file), digits: c.digits, percent: c.percent, thousands: c.thousands }));
    // A table or chart needs a table to draw from.
    if (shape !== 'number' && !choice.place.startsWith('t') && file?.tables[0]) return setChoice({ ...firstChoice(file, shape), digits: choice.digits, percent: choice.percent, thousands: choice.thousands });
    set({ shape, ...(each && table ? { row: rowKey(table, 0) } : {}) });
  };

  const going = useRef(false);
  const go = async () => {
    if (!item || drawing?.problem || going.current) return;
    if (!use && at === null) return;
    going.current = true;
    const why = await apply(use ? { op: 'replaceData', from: use.range.start, to: use.range.end, item } : { op: 'insertData', at: at!, item, ...(choice.shape === 'number' ? {} : { caption, alt: choice.shape === 'chart' ? alt : '' }) }).finally(() => (going.current = false));
    if (why) setRefused(why);
    else onClose();
  };

  const names = table?.columns.map((c) => c.name) ?? [];
  const numbers = table?.columns.filter((c) => c.numeric).map((c) => c.name) ?? [];
  const noun = choice.shape === 'chart' ? 'chart' : choice.shape === 'table' ? 'table' : 'number';
  const places = file ? [...(choice.shape === 'number' ? file.values.map((v) => ({ id: placeOf('v', v.at), label: `${v.at.join(' › ')}: ${v.text}` })) : []), ...file.tables.map((t) => ({ id: placeOf('t', t.at), label: t.at.length ? `The table ${t.at.join(' › ')}` : 'The whole file' }))] : [];
  const unknownRow = table && choice.shape === 'number' && !each && !table.rows.some((_, i) => rowKey(table, i) === choice.row);

  const written = (
    <div className="flex flex-wrap items-end gap-x-5 gap-y-2 text-sm">
      <Field label="Decimal places">
        <select className={field} value={choice.digits} onChange={(e) => set({ digits: e.target.value })}>
          <option value="">As in the file</option>
          {['0', '1', '2', '3'].concat(['', '0', '1', '2', '3'].includes(choice.digits) ? [] : [choice.digits]).map((d) => (
            <option key={d}>{d}</option>
          ))}
        </select>
      </Field>
      <label className="flex min-h-9 cursor-pointer items-center gap-2">
        <input type="checkbox" checked={choice.percent} onChange={(e) => set({ percent: e.target.checked })} />
        Write 0.5 as 50%
      </label>
      {choice.shape !== 'chart' && (
        <label className="flex min-h-9 cursor-pointer items-center gap-2">
          <input type="checkbox" checked={choice.thousands !== ''} onChange={(e) => set({ thousands: e.target.checked ? separator : '' })} />
          Write 1000 as 1{separator}000
        </label>
      )}
    </div>
  );

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={use ? (each ? 'Change what each copy has here' : `Change this ${noun}`) : fromTable ? 'Make a chart of the table' : 'Add data from a file'}
      description={fromTable ? `The table’s numbers are copied to ${start ?? 'a file'}. If you change the table later, change them there too, or make the chart again.` : 'It is drawn from the file each time, so when the file changes, the page does too.'}
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void go()} disabled={!item || Boolean(drawing?.problem)}>
            {use ? 'Save changes' : each ? 'Add to each copy' : `Add ${noun}`}
          </Button>
        </>
      }
    >
      {files === null ? (
        <p className="text-sm text-muted">Reading the document’s data files…</p>
      ) : (
        <DialogBody>
          <div ref={form} className="flex flex-col gap-4" onKeyDown={onEnter(() => void go())}>
            {!fromTable && <div className="flex flex-wrap items-end gap-3">
              {files.length > 0 ? (
                <Field label="File" className="flex-1">
                  <select data-autofocus className={field} value={choice.file} onChange={(e) => chooseFile(files.find((f) => f.file === e.target.value))}>
                    {!file && <option value={choice.file}>{choice.file ? `${choice.file} (missing)` : 'Choose a file'}</option>}
                    {files.map((f) => (
                      <option key={f.file} value={f.file}>
                        {f.file}
                      </option>
                    ))}
                  </select>
                </Field>
              ) : (
                <p className="flex-1 text-sm">There are no CSV or JSON files in this document’s folder yet. Quoin copies the one you choose into it.</p>
              )}
              <Button onClick={() => void add()} {...(files.length === 0 ? { 'data-autofocus': true } : {})}>
                Add a file…
              </Button>
              {onTally && !use && <Button onClick={onTally}>From Tally…</Button>}
            </div>}
            {file?.problem && (
              <p role="alert" className="text-sm text-danger">
                {file.problem}
              </p>
            )}
            {file && !file.problem && (
              <>
                {!fromTable && <fieldset className="flex flex-wrap items-center gap-x-5 gap-y-1 text-sm">
                  <legend className="mb-1 font-semibold">Show it as</legend>
                  {SHAPES.map((s) => (
                    <label key={s.id} className={cx('flex items-center gap-2', s.id !== 'number' && file.tables.length === 0 ? 'text-muted' : 'cursor-pointer')}>
                      <input type="radio" name="shape" checked={each ? s.id === 'each' : choice.shape === s.id} disabled={(s.id !== 'number' && file.tables.length === 0) || (use !== null && (s.id === 'number' || s.id === 'each') !== (choice.shape === 'number'))} onChange={() => chooseShape(s.id)} />
                      {s.label}
                    </label>
                  ))}
                </fieldset>}

                {places.length > 1 && (
                  <Field label={choice.shape === 'number' ? 'Which one' : 'Which table'}>
                    <select className={field} value={choice.place} onChange={(e) => choosePlace(e.target.value)}>
                      {places.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.label}
                        </option>
                      ))}
                    </select>
                  </Field>
                )}

                {choice.shape === 'number' && table && (
                  <div className="grid gap-3 sm:grid-cols-2">
                    {!each && (
                      <Field label="Row">
                        <select className={field} value={choice.row} onChange={(e) => set({ row: e.target.value })}>
                          {unknownRow && <option value={choice.row}>{choice.row.startsWith('=') ? choice.row.slice(1) : `Row ${choice.row}`}</option>}
                          {table.rows.map((r, i) => (
                            <option key={i} value={rowKey(table, i)}>
                              {r[0] || `Row ${i + 1}`}
                            </option>
                          ))}
                        </select>
                      </Field>
                    )}
                    <Field label="Column">
                      <select className={field} value={choice.column} onChange={(e) => set({ column: e.target.value })}>
                        {names.map((n) => (
                          <option key={n}>{n}</option>
                        ))}
                      </select>
                    </Field>
                    {each && <p className="text-sm text-muted sm:col-span-2">For letters, certificates and the like. Add each thing that differs, such as a name, where it goes. The pages show one copy, and Export makes {table.count === 1 ? 'one for the row' : `one for each of the ${table.count} rows`}.</p>}
                  </div>
                )}

                {choice.shape === 'table' && table && (
                  <>
                    <Columns legend="Columns, and what to call them" all={names} chosen={choice.columns} renamed={choice.headings} onChoose={(columns) => set({ columns })} onRename={(headings) => set({ headings })} />
                    <Field label="Rows to show" className="w-40">
                      <input inputMode="numeric" placeholder={`All ${table.count}`} value={choice.rows} onChange={(e) => set({ rows: e.target.value.replace(/\D/g, '') })} className={field} />
                    </Field>
                  </>
                )}

                {choice.shape === 'chart' && table && (
                  <>
                    <div className="grid gap-3 sm:grid-cols-2">
                      <Field label="Kind of chart">
                        <select {...(fromTable ? { 'data-autofocus': true } : {})} className={field} value={choice.kind} onChange={(e) => set({ kind: e.target.value as ChartKind })}>
                          {KINDS.map((k) => (
                            <option key={k.id} value={k.id}>
                              {k.label}
                            </option>
                          ))}
                        </select>
                      </Field>
                      <Field label={choice.kind === 'points' ? 'Numbers along the bottom' : 'Name each one by'}>
                        <select className={field} value={choice.x} onChange={(e) => set({ x: e.target.value })}>
                          {(choice.kind === 'points' ? numbers.concat(numbers.includes(choice.x) ? [] : [choice.x]) : names).map((n) => (
                            <option key={n}>{n}</option>
                          ))}
                        </select>
                      </Field>
                    </div>
                    {numbers.length > 0 ? (
                      <Columns legend="Numbers to draw, and what to call them" all={numbers} chosen={choice.y} renamed={choice.names} onChoose={(y) => set({ y })} onRename={(n) => set({ names: n })} limit={MOST_SERIES} />
                    ) : (
                      <p className="text-sm text-muted">No column of this table is all numbers, so there is nothing to draw.</p>
                    )}
                  </>
                )}

                {choice.shape === 'number' ? (
                  written
                ) : (
                  <details open={detailed} onToggle={(e) => setDetailed(e.currentTarget.open)}>
                    <summary className="min-h-9 cursor-pointer py-1.5 text-sm font-semibold">{choice.shape === 'chart' ? 'Axis titles and how numbers are written' : 'How numbers are written'}</summary>
                    <div className="flex flex-col gap-3 pt-2">
                      {choice.shape === 'chart' && (
                        <div className="grid gap-3 sm:grid-cols-2">
                          <Field label="What the numbers measure">
                            <input value={choice.yTitle} placeholder="Such as People, or £ million" onChange={(e) => set({ yTitle: e.target.value })} className={field} />
                          </Field>
                          <Field label="What the names are">
                            <input value={choice.xTitle} placeholder="Such as Year" onChange={(e) => set({ xTitle: e.target.value })} className={field} />
                          </Field>
                        </div>
                      )}
                      {written}
                    </div>
                  </details>
                )}

                <section aria-label="Preview" className="flex flex-col gap-2 border-t border-divider pt-3">
                  {drawing?.problem ? (
                    <p role="alert" className="text-sm text-danger">
                      {drawing.problem}
                    </p>
                  ) : drawing?.svg ? (
                    // Typst's SVG of the person's own data: no script, drawn as is.
                    <div role="img" aria-label={`${noun === 'chart' ? 'Chart' : 'Table'}: ${drawing.text}`} className="rounded-md border border-divider bg-[#fff] p-3 [&>svg]:mx-auto [&>svg]:h-auto [&>svg]:max-w-full" dangerouslySetInnerHTML={{ __html: drawing.svg }} />
                  ) : drawing ? (
                    <p className="text-sm">
                      In the text it reads <strong className="text-base">{drawing.text}</strong>
                    </p>
                  ) : (
                    <p className="text-sm text-muted">{item ? 'Drawing…' : 'Choose what to show and it is drawn here.'}</p>
                  )}
                  {shortened && drawing?.svg && (
                    <p className="text-sm text-muted">
                      These are the first {PREVIEW_ROWS} rows. The page will have {item.rows ?? table.count}.
                    </p>
                  )}
                </section>

                {!use && choice.shape !== 'number' && (
                  <Field label="Caption">
                    <input value={caption} onChange={(e) => setCaption(e.target.value)} className={field} />
                  </Field>
                )}
                {!use && choice.shape === 'chart' && (
                  <Field label="Alt text: what the chart shows, for readers who cannot see it">
                    <textarea rows={2} value={alt} onChange={(e) => setAlt(e.target.value)} className={field} />
                  </Field>
                )}
              </>
            )}
          </div>
        </DialogBody>
      )}
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
