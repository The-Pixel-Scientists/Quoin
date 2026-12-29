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
  send: (edit: Edit) => Promise<unknown>;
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
      description={path ? `It goes into the document's folder as ${path}.` : undefined}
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

/** What each person who signs may fill in. */
const TO_FILL = ['Signed', 'Name', 'Position', 'Date'] as const;

/** Places to sign, for an agreement or minutes (issue #417). */
export function SigningDialog({ open, at, refused, send, onClose }: Bits) {
  const [people, setPeople] = useState('');
  const [words, setWords] = useState<readonly string[]>(TO_FILL);
  useEffect(() => setPeople(''), [open]);
  const ready = at !== null && words.length > 0;
  const go = () => ready && void send({ op: 'insertSigning', at, people: people.split('\n').map((p) => p.trim()).filter(Boolean), words: TO_FILL.filter((w) => words.includes(w)) });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Places to sign"
      description="They go where the cursor was, and stay together on one page. The words in them can be changed afterwards."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!ready}>
            Add places to sign
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Who signs, each on a line of their own (optional)
        <textarea data-autofocus rows={3} value={people} placeholder={'For the supplier\nFor the customer'} onChange={(e) => setPeople(e.target.value)} className={field} />
      </label>
      <fieldset className="flex flex-wrap items-center gap-x-5 text-sm">
        <legend className="font-semibold">What each of them fills in</legend>
        {TO_FILL.map((word) => (
          <label key={word} className="flex min-h-control items-center gap-2">
            <input type="checkbox" checked={words.includes(word)} onChange={(e) => setWords(e.target.checked ? [...words, word] : words.filter((w) => w !== word))} className="size-4 accent-(--color-accent)" />
            {word}
          </label>
        ))}
      </fieldset>
      <Refused why={refused} />
    </Dialog>
  );
}

/** The first of the week, as JavaScript counts its days. */
const WEEK_STARTS = [
  [1, 'Monday'],
  [0, 'Sunday'],
  [6, 'Saturday'],
] as const;

/** The month `month` (from 0) of `year` in words of `language`, for the table that has it. */
export function monthOf(year: number, month: number, starts: number, language: string) {
  const day = (n: number) => new Date(year, month, n);
  const words = (options: Intl.DateTimeFormatOptions, d: Date) => new Intl.DateTimeFormat(language, options).format(d);
  const before = (day(1).getDay() - starts + 7) % 7;
  return {
    title: words({ month: 'long', year: 'numeric' }, day(1)),
    days: Array.from({ length: 7 }, (_, i) => words({ weekday: 'short' }, day(1 - before + i))),
    before,
    // The day before the first of the next month.
    count: new Date(year, month + 1, 0).getDate(),
  };
}

/** A month as a table, for a rota or a planner (issue #513). */
export function MonthDialog({ open, at, language, refused, send, onClose }: Bits & { /** What the document is written in. */ language: string }) {
  const [month, setMonth] = useState(0);
  const [year, setYear] = useState('');
  const [starts, setStarts] = useState<number>(1);
  useEffect(() => {
    if (!open) return;
    const now = new Date();
    setMonth(now.getMonth());
    setYear(String(now.getFullYear()));
    setStarts(language === 'en-US' ? 0 : 1);
  }, [open, language]);
  const n = Number(year);
  const fits = /^\d{4}$/.test(year.trim()) && n >= 1900;
  const ready = at !== null && fits;
  const go = () => ready && void send({ op: 'insertMonth', at, ...monthOf(n, month, starts, language) });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="A calendar of a month"
      description="It is a table with room to write in each day, and goes where the cursor was."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!ready}>
            Add calendar
          </Button>
        </>
      }
    >
      <div className="flex flex-wrap gap-4">
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Month
          <select data-autofocus value={month} onChange={(e) => setMonth(Number(e.target.value))} className={field}>
            {Array.from({ length: 12 }, (_, m) => (
              <option key={m} value={m}>
                {new Intl.DateTimeFormat('en-GB', { month: 'long' }).format(new Date(2000, m, 1))}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Year
          <input
            inputMode="numeric"
            value={year}
            onChange={(e) => setYear(e.target.value)}
            onFocus={(e) => e.target.select()}
            onKeyDown={(e) => {
              if (e.key !== 'Enter') return;
              e.preventDefault();
              go();
            }}
            className={`${field} w-24`}
          />
        </label>
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Weeks start on a
          <select value={starts} onChange={(e) => setStarts(Number(e.target.value))} className={field}>
            {WEEK_STARTS.map(([day, name]) => (
              <option key={day} value={day}>
                {name}
              </option>
            ))}
          </select>
        </label>
      </div>
      {!fits && <p className="text-sm text-muted">The year is four figures, such as {new Date().getFullYear()}.</p>}
      <Refused why={refused} />
    </Dialog>
  );
}

/** The most lines that go in at once, as `blanks.rs` has it. */
const MOST_LINES = 30;

/** How high an empty box can be, in centimetres, as `blanks.rs` has it. */
const LEAST_HIGH = 0.5;
const MOST_HIGH = 25;

/** Lines to write an answer on, or an empty box to draw in, for a form or a worksheet (issues #423 and #483). */
export function BlanksDialog({ open, at, box = false, few = false, refused, send, onClose }: Bits & { /** The box was asked for. */ box?: boolean; /** After words such as "Name:", where one line is meant. */ few?: boolean }) {
  const [isBox, setIsBox] = useState(box);
  const [lines, setLines] = useState('3');
  const [high, setHigh] = useState('4');
  useEffect(() => {
    // It keeps its words while it closes.
    if (!open) return;
    setIsBox(box);
    setLines(few ? '1' : '3');
    setHigh('4');
  }, [open, box, few]);
  const n = Number((isBox ? high : lines).replace(',', '.'));
  const fits = isBox ? n >= LEAST_HIGH && n <= MOST_HIGH : Number.isInteger(n) && n >= 1 && n <= MOST_LINES;
  const ready = at !== null && fits;
  const go = () => ready && void send(isBox ? { op: 'insertEmptyBox', at, high: n } : { op: 'insertBlanks', at, lines: n });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={isBox ? 'An empty box' : 'Lines to write on'}
      description={
        isBox
          ? 'To draw or write in by hand. It goes under the words where the cursor was, and is as wide as the writing.'
          : 'For answers written by hand. They go under the words where the cursor was, up to the side of the page. A single line goes after the words, as in “Name:”.'
      }
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!ready}>
            {isBox ? 'Add box' : 'Add lines'}
          </Button>
        </>
      }
    >
      <fieldset className="flex flex-wrap items-center gap-x-5 text-sm">
        <legend className="sr-only">What to add</legend>
        {[false, true].map((b) => (
          <label key={String(b)} className="flex min-h-control items-center gap-2">
            <input type="radio" name="blanks" checked={isBox === b} onChange={() => setIsBox(b)} className="size-4 accent-(--color-accent)" />
            {b ? 'An empty box' : 'Lines'}
          </label>
        ))}
      </fieldset>
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        {isBox ? 'How high, in centimetres' : 'How many lines'}
        <input
          data-autofocus
          inputMode={isBox ? 'decimal' : 'numeric'}
          value={isBox ? high : lines}
          onChange={(e) => (isBox ? setHigh : setLines)(e.target.value)}
          onFocus={(e) => e.target.select()}
          onKeyDown={(e) => {
            if (e.key !== 'Enter') return;
            e.preventDefault();
            go();
          }}
          className={`${field} w-24`}
        />
      </label>
      {!fits && <p className="text-sm text-muted">{isBox ? `A number from ${LEAST_HIGH} to ${MOST_HIGH}.` : `A number from 1 to ${MOST_LINES}.`}</p>}
      <Refused why={refused} />
    </Dialog>
  );
}
