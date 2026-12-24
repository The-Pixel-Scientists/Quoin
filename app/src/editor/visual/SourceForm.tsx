// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The form for a source (issue #280): a few boxes for each kind, or a DOI
// that fills them in. It sits in the Citation dialog, which writes what it
// holds.

import { useEffect, useRef, useState } from 'react';

import type { Source, SourceKind, SourceName } from '../../app/backend.ts';
import { Button } from '../../fairfold/Button.tsx';
import { Icon } from '../../ui/icons.tsx';

const today = () => new Date().toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });

const NOBODY: SourceName = { family: '', given: '' };

export const emptySource = (): Source => ({ kind: 'book', title: '', authors: [NOBODY], editors: [NOBODY], within: '', publisher: '', date: '', volume: '', number: '', pages: '', edition: '', doi: '', url: '', read: today() });

/** A source as the form needs it, with a row to write a name in. */
export const inForm = (s: Source): Source => ({ ...s, authors: s.authors.length > 0 ? s.authors : [NOBODY], editors: s.editors.length > 0 ? s.editors : [NOBODY], read: s.read || (s.url ? '' : today()) });

type Box = Exclude<keyof Source, 'kind' | 'authors' | 'editors'>;

/** What each kind asks for after its title and who wrote it. */
const KINDS: { kind: SourceKind; label: string; boxes: [Box, string][] }[] = [
  { kind: 'book', label: 'Book', boxes: [['date', 'Year'], ['publisher', 'Publisher'], ['edition', 'Edition, if not the first']] },
  { kind: 'article', label: 'Article in a journal or newspaper', boxes: [['within', 'Journal or newspaper'], ['date', 'Year or date'], ['volume', 'Volume'], ['number', 'Issue'], ['pages', 'Pages']] },
  { kind: 'chapter', label: 'Chapter or paper in a book', boxes: [['within', 'Title of the book'], ['date', 'Year'], ['publisher', 'Publisher'], ['pages', 'Pages']] },
  { kind: 'report', label: 'Report', boxes: [['publisher', 'Published by'], ['date', 'Year or date'], ['number', 'Number, if it has one'], ['url', 'Web address, if you read it online'], ['read', 'Date you read it']] },
  { kind: 'web', label: 'Web page', boxes: [['within', 'Name of the website'], ['url', 'Web address'], ['date', 'Date it was published, if it says'], ['read', 'Date you read it']] },
  { kind: 'other', label: 'Something else', boxes: [['publisher', 'Published or held by'], ['date', 'Year or date'], ['url', 'Web address, if it has one'], ['read', 'Date you read it']] },
];

const field = 'w-full rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

interface Props {
  source: Source;
  onChange: (source: Source) => void;
  /** Asks the DOI system what a work is. */
  lookUp: (doi: string) => Promise<Source>;
  onEnter: () => void;
}

export function SourceForm({ source, onChange, lookUp, onEnter }: Props) {
  const [looking, setLooking] = useState(false);
  const [said, setSaid] = useState<{ words: string; wrong: boolean } | null>(null);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const kind = KINDS.find((k) => k.kind === source.kind)!;
  const set = (part: Partial<Source>) => onChange({ ...source, ...part });
  const look = async () => {
    if (looking || !source.doi.trim()) return;
    setLooking(true);
    setSaid(null);
    try {
      const found = await lookUp(source.doi);
      if (!live.current) return;
      onChange(inForm(found));
      setSaid({ words: 'Filled in from the publisher’s details. Check them against the source.', wrong: false });
    } catch (e) {
      if (live.current) setSaid({ words: e instanceof Error ? e.message : String(e), wrong: true });
    } finally {
      if (live.current) setLooking(false);
    }
  };
  const enter = (then: () => void) => (e: React.KeyboardEvent) => {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    then();
  };
  const box = (name: Box, label: string) => (
    <label key={name} className="flex flex-col gap-1.5 text-sm font-semibold">
      {label}
      <input type="text" data-box={name} value={source[name]} onChange={(e) => set({ [name]: e.target.value })} onKeyDown={enter(onEnter)} className={field} />
    </label>
  );
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-1.5 text-sm">
        <label htmlFor="source-doi" className="font-semibold">
          DOI, if it has one
        </label>
        <div className="flex gap-2">
          <input id="source-doi" data-autofocus type="text" value={source.doi} placeholder="10.1038/nature12373" onChange={(e) => set({ doi: e.target.value })} onKeyDown={enter(() => void look())} aria-describedby="source-doi-about" className={field} />
          <Button className="shrink-0" onClick={() => void look()} disabled={looking || !source.doi.trim()}>
            Look it up
          </Button>
        </div>
        <span id="source-doi-about" className="text-muted">
          Fills in the form from doi.org. Only the DOI is sent, and only when you press the button.
        </span>
        <span role={said?.wrong ? 'alert' : 'status'} className={said?.wrong ? 'text-danger' : undefined}>
          {looking ? 'Looking it up…' : (said?.words ?? '')}
        </span>
      </div>
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        What it is
        <select value={source.kind} onChange={(e) => set({ kind: e.target.value as SourceKind })} className={field}>
          {KINDS.map((k) => (
            <option key={k.kind} value={k.kind}>
              {k.label}
            </option>
          ))}
        </select>
      </label>
      {box('title', 'Title')}
      <Names label="Who wrote it" one="author" names={source.authors} onChange={(authors) => set({ authors })} onEnter={onEnter} />
      {(source.kind === 'chapter' || source.kind === 'book') && <Names label={source.kind === 'book' ? 'Who edited it, if it has editors' : 'Who edited the book'} one="editor" names={source.editors} onChange={(editors) => set({ editors })} onEnter={onEnter} />}
      <div className="grid gap-4 sm:grid-cols-2">{kind.boxes.map(([name, label]) => box(name, label))}</div>
    </div>
  );
}

function Names({ label, one, names, onChange, onEnter }: { label: string; one: string; names: SourceName[]; onChange: (names: SourceName[]) => void; onEnter: () => void }) {
  const set = (n: number, part: Partial<SourceName>) => onChange(names.map((name, i) => (i === n ? { ...name, ...part } : name)));
  const list = useRef<HTMLFieldSetElement>(null);
  /** The row to go to once it is drawn. */
  const next = useRef<number | null>(null);
  useEffect(() => {
    if (next.current === null) return;
    list.current?.querySelectorAll<HTMLInputElement>('input')[next.current * 2]?.focus();
    next.current = null;
  }, [names]);
  const enter = (e: React.KeyboardEvent) => {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    onEnter();
  };
  return (
    <fieldset ref={list} className="flex flex-col gap-1.5 text-sm">
      <legend className="mb-1.5 font-semibold">{label}</legend>
      {names.map((name, n) => {
        const which = names.length > 1 ? `, ${one} ${n + 1}` : one === 'editor' ? ', editor' : '';
        return (
          <div key={n} className="flex items-center gap-2">
            <input type="text" value={name.family} placeholder="Family name, or organisation" aria-label={`Family name, or organisation${which}`} onChange={(e) => set(n, { family: e.target.value })} onKeyDown={enter} className={field} />
            <input type="text" value={name.given} placeholder="First names" aria-label={`First names${which}`} onChange={(e) => set(n, { given: e.target.value })} onKeyDown={enter} className={field} />
            {names.length > 1 && (
              <button
                type="button"
                onClick={() => {
                  next.current = Math.max(n - 1, 0);
                  onChange(names.filter((_, i) => i !== n));
                }}
                className="inline-flex min-h-target min-w-target shrink-0 items-center justify-center rounded-md text-muted hover:bg-sunken hover:text-ink"
              >
                <Icon name="close" />
                <span className="sr-only">{`Remove ${one} ${n + 1}`}</span>
              </button>
            )}
          </div>
        );
      })}
      <div>
        <button
          type="button"
          onClick={() => {
            next.current = names.length;
            onChange([...names, NOBODY]);
          }}
          className="rounded-sm text-accent underline underline-offset-2"
        >
          {`Add another ${one}`}
        </button>
      </div>
    </fieldset>
  );
}
