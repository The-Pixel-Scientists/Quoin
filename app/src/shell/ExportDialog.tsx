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
import { Icon } from '../ui/icons.tsx';
import type { ExportFormat, Remark } from '../app/backend.ts';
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
  { id: 'png', label: 'PNG pictures', about: 'One picture for each page, for slides and the web.', format: { kind: 'png', ppi: 150 }, ext: 'png' },
  { id: 'svg', label: 'SVG pictures', about: 'One drawing for each page, sharp at any size: the same as the preview.', format: { kind: 'svg' }, ext: 'svg' },
  {
    id: 'html',
    label: 'Web page',
    about: 'One HTML file with the pictures inside, for a website or an email. Text, headings, lists, tables and links carry over; page layout such as columns does not.',
    format: { kind: 'html' },
    ext: 'html',
  },
  {
    id: 'docx',
    label: 'Word document',
    about: 'For people who edit in Word. Headings, lists, tables, links, pictures and maths carry over with Word\'s own styles; page layout does not. Word makes pages of its own, so choose Update Table on a contents list there to put its page numbers right.',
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
    about: 'A .zip with main.tex and its pictures, for a journal or Overleaf. Build it with LuaLaTeX or XeLaTeX. Maths comes across as LaTeX maths; page layout does not.',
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

/** `preset` is the workspace preset's choice, which it starts on instead of the last one used. */
export function ExportDialog({ open, onClose, onChoose, expert = true, preset, findings = 0, onCheck, remarks }: { /** The document's comments, which a Word file or a PDF can take along. */ remarks?: () => Promise<Remark[]>; /** How many things the accessibility check found. */ findings?: number; onCheck?: () => void; open: boolean; onClose: () => void; onChoose: (choice: ExportChoice) => void; /** Expert lists every format at once. */ expert?: boolean; preset?: ExportDefault }) {
  const [more, setMore] = useState(false);
  const [id, setId] = useState('pdf');
  const [ppi, setPpi] = useState(150);
  useEffect(() => {
    if (!open) return;
    const last = readExportChoice();
    const start = preset?.format ?? last.id;
    setId(start);
    // Never hide the one that is chosen.
    setMore(!FIRST.includes(start));
    setPpi(preset?.ppi ?? last.ppi);
  }, [open, preset]);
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
  const choice = EXPORT_CHOICES.find((c) => c.id === id)!;
  /** Not in the PDFs that are held to a standard: a comment is not part of what they are kept or checked for. */
  const carries = id === 'docx' || id === 'pdf';
  const go = () => {
    localStorage.setItem(KEY, JSON.stringify({ id, ppi }));
    onChoose(choice.format.kind === 'png' ? { ...choice, format: { kind: 'png', ppi } } : carries && comments ? { ...choice, format: { kind: id, comments } } : choice);
  };
  const row = (c: ExportChoice) => (
    <label key={c.id} className="flex cursor-pointer items-start gap-2.5 rounded-md px-2 py-1.5 hover:bg-sunken">
      <input type="radio" name="export" className="mt-1" checked={id === c.id} onChange={() => setId(c.id)} data-autofocus={id === c.id ? true : undefined} />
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
          <Button variant="primary" onClick={go}>
            Choose where to save
          </Button>
        </>
      }
    >
      <DialogBody>
        <fieldset className="flex flex-col gap-1">
          <legend className="sr-only">Export as</legend>
          {(expert ? EXPORT_CHOICES : COMMON).map(row)}
          {!expert && (
            <button type="button" aria-expanded={more} onClick={() => setMore((m) => !m)} disabled={!FIRST.includes(id)} className="flex items-start gap-2.5 rounded-md px-2 py-1.5 text-left enabled:hover:bg-sunken">
              <Icon name="chevron" className={cx('mt-1 shrink-0 transition-transform duration-(--motion-fast)', more && 'rotate-90')} />
              <span className="flex flex-col">
                <span className="font-semibold">More formats</span>
                <span className="text-sm text-muted">Accessible and archive PDFs, pictures of the pages, a book for e-readers, and LaTeX.</span>
              </span>
            </button>
          )}
          {!expert && more && REST.map(row)}
        </fieldset>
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
          <label className="flex items-start gap-2.5 text-sm">
            <input type="checkbox" checked={comments} onChange={(e) => setComments(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
            <span>
              <span className="font-semibold">{found.length === 1 ? 'With the comment' : `With the ${found.length} comments`}</span>
              <span className="block text-muted">
                Names, dates and answers go too{found.some((r) => r.resolved) ? ', and the settled ones are marked as settled' : ''}. Leave this off when the copy is for somebody who should not see them.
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
