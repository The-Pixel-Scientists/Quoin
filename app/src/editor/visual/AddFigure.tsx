// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Adding a picture or a table from the Insert bar (issue #121). A picture
// is copied into the document's folder first and then asks for words for
// people who cannot see it; a table asks for its size. Each sends one
// edit, and the shell writes the Typst.

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { Edit } from './model.ts';

/** Most rows or columns a new table starts with, as the shell checks it. */
export const MOST_CELLS = 50;

const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

interface Bits {
  open: boolean;
  /** Where the cursor was, in source bytes. */
  at: number | null;
  refused: string | null;
  send: (edit: Edit) => Promise<void>;
  onClose: () => void;
}

function Refused({ why }: { why: string | null }) {
  return why ? (
    <p role="alert" className="text-sm text-danger">
      {why}
    </p>
  ) : null;
}

/** Words for the picture and its caption, once the file is in the folder. */
export function PictureDialog({ open, at, path, refused, send, onClose }: Bits & { path: string | null }) {
  const [alt, setAlt] = useState('');
  const [caption, setCaption] = useState('');
  useEffect(() => {
    setAlt('');
    setCaption('');
  }, [open, path]);
  const ready = at !== null && path !== null;
  const go = () => ready && void send({ op: 'insertPicture', at, path, alt: alt.trim(), caption: caption.trim() });
  const enter = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      go();
    }
  };
  return (
    <Dialog
      open={open && path !== null}
      onOpenChange={(o) => !o && onClose()}
      title="Add a picture"
      description={path ? `The picture is in the document's folder as ${path}.` : undefined}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!ready}>
            Add picture
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        What it shows
        <span className="font-normal text-muted">For people who cannot see it. A screen reader reads this out.</span>
        <textarea data-autofocus rows={2} value={alt} onChange={(e) => setAlt(e.target.value.replace(/[\r\n]+/g, ' '))} onKeyDown={enter} className={field} />
      </label>
      {/* Hidden, not gone, once there are words: the caption and the buttons stay under the mouse (issue #184). */}
      <p className={`text-sm text-muted ${alt.trim() === '' ? '' : 'invisible'}`}>Without these words the picture is silent to a screen reader, and an accessible PDF export will ask for them.</p>
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Caption (optional)
        <input value={caption} onChange={(e) => setCaption(e.target.value)} onKeyDown={enter} className={field} />
      </label>
      <Refused why={refused} />
    </Dialog>
  );
}

/** The size of a new table, whether its first row is a header, and a caption. */
export function TableDialog({ open, at, refused, send, onClose }: Bits) {
  const [rows, setRows] = useState('3');
  const [columns, setColumns] = useState('3');
  const [header, setHeader] = useState(true);
  const [caption, setCaption] = useState('');
  useEffect(() => setCaption(''), [open]);
  const count = (s: string) => (/^\d+$/.test(s.trim()) ? Number(s.trim()) : NaN);
  const r = count(rows);
  const c = count(columns);
  const fits = (n: number) => n >= 1 && n <= MOST_CELLS;
  const ready = at !== null && fits(r) && fits(c);
  const go = () => ready && void send({ op: 'insertTable', at, rows: r, columns: c, header, caption: caption.trim() });
  const enter = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      go();
    }
  };
  const number = (label: string, value: string, set: (v: string) => void, first = false) => (
    <label className="flex flex-col gap-1.5 text-sm font-semibold">
      {label}
      <input {...(first ? { 'data-autofocus': true } : {})} inputMode="numeric" value={value} onChange={(e) => set(e.target.value)} onFocus={(e) => e.target.select()} onKeyDown={enter} className={`${field} w-24`} />
    </label>
  );
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Add a table"
      description="It goes where the cursor was. Rows and columns can be added or taken away later from the table's own bar."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!ready}>
            Add table
          </Button>
        </>
      }
    >
      <div className="flex gap-4">
        {number('Rows', rows, setRows, true)}
        {number('Columns', columns, setColumns)}
      </div>
      {(!fits(r) || !fits(c)) && <p className="text-sm text-muted">Rows and columns are each a number from 1 to {MOST_CELLS}.</p>}
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={header} onChange={(e) => setHeader(e.target.checked)} className="size-4 accent-(--color-accent)" />
        The first row holds headings
      </label>
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Caption (optional)
        <input value={caption} onChange={(e) => setCaption(e.target.value)} onKeyDown={enter} className={field} />
      </label>
      <Refused why={refused} />
    </Dialog>
  );
}
