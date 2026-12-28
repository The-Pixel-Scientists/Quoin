// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Choosing what to export as (issue #23): a PDF, perhaps to an archive or
// accessibility standard, a picture of each page, a web page, a Word
// document, PowerPoint slides, a book for e-readers or LaTeX. Typst's own
// writers do the work (Word, PowerPoint, EPUB and LaTeX are written from its
// HTML), and the SVG is the same one the preview draws.

import { useEffect, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../ui/DialogBody.tsx';
import { onEnter } from '../ui/onEnter.ts';
import { Icon } from '../ui/icons.tsx';
import type { Copies, ExportFormat, Remark } from '../app/backend.ts';
import { countFindings } from '../app/findings.ts';

export interface ExportChoice {
  id: string;
  label: string;
  about: string;
  format: ExportFormat;
  ext: 'pdf' | 'png' | 'svg' | 'html' | 'docx' | 'pptx' | 'epub' | 'zip';
}

export const EXPORT_CHOICES: ExportChoice[] = [
  { id: 'pdf', label: 'PDF', about: 'For reading, sharing and printing. Tagged, so screen readers can follow it.', format: { kind: 'pdf' }, ext: 'pdf' },
  { id: 'ua-1', label: 'PDF/UA-1', about: 'Checked for people who use assistive technology. Needs a title: set one in Settings.', format: { kind: 'pdf', standard: 'ua-1' }, ext: 'pdf' },
  { id: 'a-2b', label: 'PDF/A-2b', about: 'For keeping: archives and repositories ask for this one.', format: { kind: 'pdf', standard: 'a-2b' }, ext: 'pdf' },
  { id: 'a-3b', label: 'PDF/A-3b', about: 'For keeping, with other files attached.', format: { kind: 'pdf', standard: 'a-3b' }, ext: 'pdf' },
  { id: 'a-4', label: 'PDF/A-4', about: 'The newest archive standard. Check the archive accepts it.', format: { kind: 'pdf', standard: 'a-4' }, ext: 'pdf' },
  { id: 'print', label: 'PDF for a print shop', about: 'With crop marks. Whatever touches the edge of a page goes on 3 mm past it, so that no white shows where the paper is cut.', format: { kind: 'print' }, ext: 'pdf' },
  { id: 'booklet', label: 'Booklet to print and fold', about: 'A PDF with two pages side by side on each sheet, in the order they need. Print it on both sides, turned over the short edge, and fold the sheets together down the middle. A5 pages keep their size on A4 paper; larger ones are made smaller.', format: { kind: 'booklet' }, ext: 'pdf' },
  { id: 'labels', label: 'Labels or cards on sheets', about: 'A PDF with as many as fit on each sheet, for address labels, name badges and place cards. One page fills the sheet with copies of itself; more go on one after another. Choose the size of a label under Paper in Settings first.', format: { kind: 'labels', first: 1 }, ext: 'pdf' },
  { id: 'png', label: 'PNG pictures', about: 'One picture for each page, for slides and the web.', format: { kind: 'png', ppi: 150 }, ext: 'png' },
  { id: 'svg', label: 'SVG pictures', about: 'One drawing for each page, sharp at any size: the same as the preview.', format: { kind: 'svg' }, ext: 'svg' },
  {
    id: 'html',
    label: 'Web page',
    about: 'One HTML file with the pictures inside, for a website or an email, in the fonts and colours of the document. It fits a phone as well as a large screen; page layout such as columns does not carry over.',
    format: { kind: 'html' },
    ext: 'html',
  },
  {
    id: 'docx',
    label: 'Word document',
    about: 'For people who edit in Word. Headings, lists, tables, links, pictures and maths carry over, in the fonts and colours of the document. Word makes pages of its own, so choose Update Table on a contents list there to put its page numbers right.',
    format: { kind: 'docx' },
    ext: 'docx',
  },
  {
    id: 'pptx',
    label: 'PowerPoint slides',
    about: 'A slide for each main heading and subheading, with its text, lists, pictures and tables. Text that does not fit carries on to another slide, and footnotes go in the speaker notes.',
    format: { kind: 'pptx' },
    ext: 'pptx',
  },
  {
    id: 'epub',
    label: 'EPUB book',
    about: 'For e-readers and phones, where each reader picks the size and font. Each top heading starts a chapter. Pictures, links, footnotes and maths carry over; page layout does not.',
    format: { kind: 'epub' },
    ext: 'epub',
  },
  {
    id: 'latex',
    label: 'LaTeX',
    about: 'A .zip with main.tex, its pictures and the works you cite, for a journal or Overleaf. Numbers, citations and maths are LaTeX’s own; page layout does not come across.',
    format: { kind: 'latex' },
    ext: 'zip',
  },
];

export const PPI = [72, 150, 300, 600];

/** What a workspace preset may ask the Export dialog to start on (issue #42). */
export interface ExportDefault {
  format: string;
  ppi?: number;
}

/** A preset's export setting, if Quoin knows its format. */
export function cleanExport(raw: unknown): ExportDefault | undefined {
  if (!raw || typeof raw !== 'object') return undefined;
  const { format, ppi } = raw as { format?: unknown; ppi?: unknown };
  if (typeof format !== 'string' || !EXPORT_CHOICES.some((c) => c.id === format)) return undefined;
  return PPI.includes(ppi as number) ? { format, ppi: ppi as number } : { format };
}

/** The last choice, kept for next time. */
const KEY = 'quoin.export';

export function readExportChoice(): { id: string; ppi: number } {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '') as { id?: unknown; ppi?: unknown };
    const id = EXPORT_CHOICES.some((c) => c.id === v.id) ? (v.id as string) : 'pdf';
    const ppi = PPI.includes(v.ppi as number) ? (v.ppi as number) : 150;
    return { id, ppi };
  } catch {
    return { id: 'pdf', ppi: 150 };
  }
}

/** What most people want, in the order they are likely to; Basic keeps the rest a step away (#175). */
const FIRST = ['pdf', 'docx', 'pptx', 'html'];
const COMMON = FIRST.map((id) => EXPORT_CHOICES.find((c) => c.id === id)!);
const REST = EXPORT_CHOICES.filter((c) => !FIRST.includes(c.id));

/** What people send each other. An archive or a print shop wants the pictures whole. */
const SENT = ['pdf', 'ua-1', 'docx', 'pptx', 'html', 'epub'];
/** From how many bytes of pictures it is worth asking. */
const HEAVY = 5e6;

const COPIES = [
  { id: 'each', label: (count: number, file: string) => (count === 1 ? `A PDF for the one row in ${file}` : `A PDF for each of the ${count} rows in ${file}`) },
  { id: 'all', label: (count: number) => `All ${count} in one PDF, to print` },
  { id: 'one', label: () => 'Only the copy on the pages' },
] as const;

/** One for each row, or the one that the pages show, all over the sheet. */
const ON_SHEETS = [
  { id: 'all', label: (count: number, file: string) => (count === 1 ? `One label or card for the one row in ${file}` : `A label or card for each of the ${count} rows in ${file}`) },
  { id: 'one', label: () => 'The one on the pages, all over the sheet' },
] as const;

/** `preset` is the workspace preset's choice, which it starts on instead of the last one used. */
export function ExportDialog({ open, onClose, onChoose, expert = true, preset, page, start: first, findings = 0, onCheck, remarks, copies, heavy }: { /** How many bytes the pictures weigh that could have fewer dots. */ heavy?: (() => Promise<number>) | undefined; /** What the document has a copy for each row of, if anything. */ copies?: (() => Promise<Copies | null>) | undefined; /** The document's comments, which a Word file or a PDF can take along. */ remarks?: () => Promise<Remark[]>; /** The size of the first page, in points. */ page?: { width: number; height: number } | undefined; /** How many things the accessibility check found. */ findings?: number; onCheck?: () => void; /** The choice that was asked for by name. */ start?: string | undefined; open: boolean; onClose: () => void; onChoose: (choice: ExportChoice) => void; /** Expert lists every format at once. */ expert?: boolean; preset?: ExportDefault }) {
  const [more, setMore] = useState(false);
  /** Only the choice that was asked for by name, until somebody wants another. */
  const [alone, setAlone] = useState(false);
  const [id, setId] = useState('pdf');
  const [ppi, setPpi] = useState(150);
  useEffect(() => {
    if (!open) return;
    const last = readExportChoice();
    const start = first ?? preset?.format ?? last.id;
    setId(start);
    setAlone(first !== undefined);
    // Never hide the one that is chosen.
    setMore(!FIRST.includes(start));
    setPpi(preset?.ppi ?? last.ppi);
  }, [open, preset, first]);
  /** Off each time it opens, so that nobody sends remarks by accident (#278). */
  const [comments, setComments] = useState(false);
  const [found, setFound] = useState<Remark[]>([]);
  useEffect(() => {
    setComments(false);
    setFound([]);
    if (!open || !remarks) return;
    let live = true;
    remarks().then((r) => live && setFound(r), () => {});
    return () => {
      live = false;
    };
  }, [open, remarks]);
  /** Off each time too: a copy for a printer has the pictures whole. */
  const [smaller, setSmaller] = useState(false);
  const [weight, setWeight] = useState(0);
  useEffect(() => {
    setSmaller(false);
    setWeight(0);
    if (!open || !heavy) return;
    let live = true;
    heavy().then((bytes) => live && setWeight(bytes), () => {});
    return () => {
      live = false;
    };
  }, [open, heavy]);
  const [table, setTable] = useState<Copies | null>(null);
  /** A PDF for each row, one with them all, or only the copy on the pages. */
  const [which, setWhich] = useState<'each' | 'all' | 'one'>('each');
  const [by, setBy] = useState('');
  useEffect(() => {
    setTable(null);
    setWhich('each');
    if (!open || !copies) return;
    let live = true;
    copies().then(
      (found) => {
        if (!live) return;
        setTable(found);
        setBy(found?.columns[0] ?? '');
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }, [open, copies]);
  const onSheets = id === 'labels';
  const rows = table !== null && table.count > 0 && which !== 'one';
  const many = id === 'pdf' && rows;
  /** The label to start at, on a sheet that some have come off already. */
  const [start, setStart] = useState('1');
  const from = Math.max(1, Math.trunc(Number(start)) || 1);
  useEffect(() => setStart('1'), [open]);
  /** Two pages of A5 fill a sheet of A4. */
  const large = onSheets && page !== undefined && (Math.min(page.width, page.height) > 422 || Math.max(page.width, page.height) > 597);
  const choice = EXPORT_CHOICES.find((c) => c.id === id)!;
  /** Not in the PDFs that are held to a standard: a comment is not part of what they are kept or checked for. */
  const carries = id === 'docx' || (id === 'pdf' && !many);
  const shrinks = weight >= HEAVY && SENT.includes(id) && !many;
  const go = () => {
    if (large) return;
    if (id !== first) localStorage.setItem(KEY, JSON.stringify({ id, ppi }));
    if (many) return onChoose({ ...choice, format: { kind: 'pdf', copies: { by: which === 'each' ? by : null } } });
    if (onSheets) return onChoose({ ...choice, format: { kind: 'labels', first: from, ...(rows ? { copies: { by: null } } : {}) } });
    if (choice.format.kind === 'png') return onChoose({ ...choice, format: { kind: 'png', ppi } });
    onChoose({ ...choice, format: { ...choice.format, ...(carries && comments ? { comments } : {}), ...(shrinks && smaller ? { smaller } : {}) } });
  };
  const others = (e: { currentTarget: Element }) => {
    const list = e.currentTarget.closest('fieldset');
    setAlone(false);
    // The button is gone, so the choice has the keyboard.
    requestAnimationFrame(() => list?.querySelector<HTMLElement>('input:checked')?.focus());
  };
  const row = (c: ExportChoice) => (
    <label key={c.id} className="flex cursor-pointer items-start gap-2.5 rounded-md px-2 py-1.5 hover:bg-sunken">
      <input type="radio" name="export" className="mt-1" checked={id === c.id} onChange={() => setId(c.id)} onFocus={(e) => e.currentTarget.closest('label')?.scrollIntoView?.({ block: 'nearest' })} data-autofocus={id === c.id ? true : undefined} />
      <span className="flex flex-col">
        <span className="font-semibold">{c.label}</span>
        <span className="text-sm text-muted">{c.about}</span>
      </span>
    </label>
  );
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Export"
      description="Choose what to make. You pick where it goes next."
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} aria-disabled={large || undefined}>
            Choose where to save
          </Button>
        </>
      }
    >
      <DialogBody onKeyDown={onEnter(go)}>
        <fieldset className="flex flex-col gap-1">
          <legend className="sr-only">Export as</legend>
          {alone ? (
            <>
              {row(choice)}
              <button type="button" onClick={others} className="self-start rounded-md px-2 py-1 text-sm text-accent underline underline-offset-2">
                Export as something else
              </button>
            </>
          ) : (
            (expert ? EXPORT_CHOICES : COMMON).map(row)
          )}
          {!alone && !expert && (
            <button type="button" aria-expanded={more} onClick={() => setMore((m) => !m)} disabled={!FIRST.includes(id)} className="flex items-start gap-2.5 rounded-md px-2 py-1.5 text-left enabled:hover:bg-sunken">
              <Icon name="chevron" className={cx('mt-1 shrink-0 transition-transform duration-(--motion-fast)', more && 'rotate-90')} />
              <span className="flex flex-col">
                <span className="font-semibold">More formats</span>
                <span className="text-sm text-muted">Accessible and archive PDFs, a PDF for a print shop, a booklet to fold, labels and cards, pictures of the pages, a book for e-readers, and LaTeX.</span>
              </span>
            </button>
          )}
          {!alone && !expert && more && REST.map(row)}
        </fieldset>
        {table && !table.problem && id !== 'pdf' && !onSheets && table.count > 1 && <p className="rounded-md bg-sunken px-3 py-2 text-sm">This makes only the copy that is on the pages. Choose PDF to have all {table.count}.</p>}
        {table && (table.problem || id === 'pdf' || onSheets) && (
          <div role="group" aria-labelledby="copies-heading" className="flex flex-col gap-1 rounded-md bg-sunken px-3 py-2 text-sm">
            <p id="copies-heading" className="font-semibold">{onSheets ? 'What goes on the sheets' : 'Copies'}</p>
            {table.problem ? (
              <p>{table.problem}</p>
            ) : (
              <>
                {(onSheets ? ON_SHEETS : COPIES.filter((c) => c.id !== 'all' || table.count > 1)).map((c) => (
                  <label key={c.id} className="flex min-h-7 cursor-pointer items-center gap-2.5">
                    <input type="radio" name="copies" checked={which === c.id || (onSheets && c.id === 'all' && which === 'each')} onChange={() => setWhich(c.id)} />
                    {c.label(table.count, table.file)}
                  </label>
                ))}
                {which === 'each' && !onSheets && (
                  <label className="flex flex-wrap items-center gap-x-2.5 gap-y-1 pt-1">
                    Name each one by
                    <select value={by} onChange={(e) => setBy(e.target.value)} className="rounded-md border border-divider bg-surface px-2 py-1">
                      {[...new Set(table.columns)].map((name) => (
                        <option key={name}>{name}</option>
                      ))}
                    </select>
                    <span className="basis-full text-muted">They go in a new folder. If you name it Letter, the PDFs in it are Letter - Ann Jones and so on.</span>
                  </label>
                )}
              </>
            )}
          </div>
        )}
        {large && (
          <p role="status" className="rounded-md bg-sunken px-3 py-2 text-sm">
            The pages are too large for this now. Cancel, choose the size of a label or a card under Paper in Settings, and come back.
          </p>
        )}
        {onSheets && !large && (
          <label className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 py-3 text-sm">
            <span className="font-semibold">Start at label number</span>
            <input type="number" min={1} value={start} onChange={(e) => setStart(e.target.value)} className="w-20 rounded-md border border-divider bg-surface px-2 py-1" />
            <span className="basis-full text-muted">For a sheet that some have come off already. Count along each row from the top left.</span>
          </label>
        )}
        {findings > 0 && onCheck && (
          <p className="flex flex-wrap items-baseline gap-x-2 rounded-md bg-sunken px-3 py-2 text-sm">
            <span>
              {id === 'ua-1' ? 'Quoin may not be able to make this one yet: the' : 'The'} accessibility check found {countFindings(findings)} to put right.
            </span>
            <button type="button" onClick={onCheck} className="rounded-sm text-accent underline underline-offset-2">
              See what they are
            </button>
          </p>
        )}
        {carries && found.length > 0 && (
          <label className="flex items-start gap-2.5 pt-3 text-sm">
            <input type="checkbox" checked={comments} onChange={(e) => setComments(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
            <span>
              <span className="font-semibold">{found.length === 1 ? 'With the comment' : `With the ${found.length} comments`}</span>
              <span className="block text-muted">
                Names, dates and answers go too{found.some((r) => r.resolved) ? ', and the settled ones are marked as settled' : ''}. Leave this off when the copy is for somebody who should not see them.
              </span>
            </span>
          </label>
        )}
        {shrinks && (
          <label className="flex items-start gap-2.5 pt-3 text-sm">
            <input type="checkbox" checked={smaller} onChange={(e) => setSmaller(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
            <span>
              <span className="font-semibold">Smaller file, to send by email</span>
              <span className="block text-muted">
                The pictures weigh {Math.round(weight / 1e6)} MB as they are. With this they keep 200 dots to the inch, which is sharp on a screen and on most printers.
              </span>
            </span>
          </label>
        )}
        {id === 'png' && (
          <label className="flex items-center justify-between gap-4 text-sm font-semibold">
            Resolution
            <select value={ppi} onChange={(e) => setPpi(Number(e.target.value))} className="rounded-md border border-divider bg-surface px-2 py-1 font-normal">
              {PPI.map((p) => (
                <option key={p} value={p}>
                  {p} pixels per inch{p === 150 ? ', for screens' : p === 300 ? ', for print' : ''}
                </option>
              ))}
            </select>
          </label>
        )}
      </DialogBody>
    </Dialog>
  );
}
