// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Footnotes, cross-references, links and names in the visual editor
// (issue #19). Each dialog asks for one thing and sends one edit; the shell
// writes the Typst. Numbers are never written: Typst counts footnotes,
// headings and figures when it draws the page, so they follow any change.

import { useCallback, useEffect, useMemo, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { cx } from '../../fairfold/cx.ts';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { onEnter } from '../../ui/onEnter.ts';
import { NO_EQUATIONS, drawEquationIn, itemNumber } from './model.ts';
import type { Edit, EquationDrawing, Equations, RefTarget, Unnamed } from './model.ts';

/** What is being asked for. */
export type Asking = 'footnote' | 'reference' | 'citation' | 'link' | 'math' | 'code' | 'data' | 'copies' | 'tally' | 'comment' | 'name' | 'colour' | 'size' | 'language' | 'style' | 'entry' | 'symbol' | 'number' | 'lines' | 'heights' | 'widths' | 'behind';

/** Where the cursor was when the dialog opened, in source bytes. */
export interface At {
  from: number;
  to: number;
  /** The block to name, for `name`. */
  block: number | null;
  /** What naming would name, for `name`, and the words it would start from. */
  naming?: { kind: RefTarget['kind']; text: string; /** Where it starts, for a figure beside others. */ at?: number } | null;
  /** What is changed, when it is in the writing already (issue #186). */
  change?: Changing | null;
}

/** A footnote, reference, citation or link in the writing, in source bytes, and what it holds now. */
export interface Changing {
  from: number;
  to: number;
  /** A footnote's words, the label a reference points at, or a link's address; null when Typst works the address out. */
  now: string | null;
  /** The page or other words after a citation. */
  words?: string;
  /** A cross-reference that says the page (issue #533). */
  page?: boolean;
  /** Where a footnote's words are, when this is another mark of it (issue #574). */
  written?: { from: number; to: number };
  /** An address with no words of its own, which goes whole. */
  bare?: boolean;
}

const KIND_WORD: Record<RefTarget['kind'], string> = { heading: 'Heading', figure: 'Figure', table: 'Table', equation: 'Equation', item: 'Item', other: 'Label' };
const PREFIX: Record<RefTarget['kind'], string> = { heading: '', figure: 'fig:', table: 'tab:', equation: 'eq:', item: 'item:', other: '' };

/** A name made from some words: `Getting started` becomes `getting-started`. */
export function suggestName(kind: RefTarget['kind'], text: string, taken: readonly string[]): string {
  const slug =
    text
      .normalize('NFKD')
      .replace(/[\u0300-\u036f]/g, '')
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .split('-')
      .slice(0, 4)
      .join('-') || kind;
  const base = `${PREFIX[kind]}${/^\d/.test(slug) ? `n${slug}` : slug}`;
  let name = base;
  for (let n = 2; taken.includes(name); n++) name = `${base}-${n}`;
  return name;
}

/** Whether `name` can be a label, as the shell checks it. */
export const nameOk = (name: string) => /^[\p{L}\p{N}_:.-]+$/u.test(name) && !/^\d/.test(name) && !/[.:]$/.test(name);

type Beside = Record<string, { headings: string[]; figures: string[]; equations: string[] }>;
const NOTHING_BESIDE: Beside = {};

interface Props {
  asking: Asking | null;
  at: At | null;
  targets: RefTarget[];
  /** What has no name yet, and gets one when a reference is pointed at it. */
  nameless?: Unnamed[];
  /** What the pages print beside each, such as "Table 1", in each file. */
  beside?: Beside;
  /** Shows the names that are only seen in the source. */
  expert?: boolean;
  /** The document's files in their order, for listing what is in them. */
  files?: readonly string[];
  /** The file on screen. */
  file?: string | null;
  /** What its equations look like. */
  equations?: Equations;
  /** Whether the pages have numbers. */
  numbered?: boolean;
  /** Sends the edit; answers why it was refused, or null. A reference may be to something that takes its label as its name first. */
  apply: (edit: Edit, names?: Unnamed) => Promise<string | null>;
  onClose: () => void;
}

/** The dialog for whatever is being asked for. */
export function InsertDialogs({ asking, at, targets, nameless = [], beside = NOTHING_BESIDE, expert = false, files = [], file = null, equations = NO_EQUATIONS, numbered = true, apply, onClose }: Props) {
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => setRefused(null), [asking, at]);
  const send = async (edit: Edit, names?: Unnamed) => {
    const why = await apply(edit, names);
    if (why) setRefused(why);
    else onClose();
  };
  const common = { at, refused, send, onClose };
  return (
    <>
      <FootnoteDialog open={asking === 'footnote'} {...common} />
      <ReferenceDialog open={asking === 'reference'} targets={targets} nameless={nameless} beside={beside} expert={expert} files={files} file={file} equations={equations} numbered={numbered} {...common} />
      <LinkDialog open={asking === 'link'} {...common} />
      <NameDialog open={asking === 'name'} taken={targets.map((t) => t.name)} {...common} />
    </>
  );
}

interface DialogBits {
  open: boolean;
  at: At | null;
  refused: string | null;
  send: (edit: Edit, names?: Unnamed) => Promise<void>;
  onClose: () => void;
}

function Refused({ why }: { why: string | null }) {
  return why ? (
    <p role="alert" className="text-sm text-danger">
      {why}
    </p>
  ) : null;
}

/** Brings the one chosen now into sight in a long list. */
const intoView = (row: HTMLElement | null) => row?.scrollIntoView?.({ block: 'nearest' });

const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

/** The buttons under a dialog that adds something, or changes or removes what is there. */
function Actions({ change, add, save, remove, ready, go, onRemove, onClose }: { change: Changing | null; add: string; save: string; remove: string; ready: boolean; go: () => void; onRemove: () => void; onClose: () => void }) {
  return (
    <>
      {change && (
        <Button className="mr-auto" onClick={onRemove}>
          {remove}
        </Button>
      )}
      <Button onClick={onClose}>Cancel</Button>
      <Button variant="primary" onClick={go} disabled={!ready}>
        {change ? save : add}
      </Button>
    </>
  );
}

function FootnoteDialog({ open, at, refused, send, onClose }: DialogBits) {
  const change = at?.change ?? null;
  const [text, setText] = useState('');
  useEffect(() => setText((open && change?.now) || ''), [open, change]);
  const ready = text.trim() !== '' && at !== null;
  const go = () => {
    if (!ready) return;
    if (!change) return void send({ op: 'insertFootnote', at: at.to, text: text.trim() });
    if (text === change.now) onClose();
    else void send({ op: 'setNote', ...(change.written ?? { from: change.from, to: change.to }), text });
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={change ? 'Change the footnote' : 'Add a footnote'}
      description={change?.written ? 'Its words change everywhere that this footnote is marked. Removing it takes away this mark only.' : change ? 'Bold and italic words stay as they are, unless you change those words.' : 'It goes where the cursor was, and its words at the foot of the page. The numbers follow any change.'}
      actions={<Actions change={change} add="Add footnote" save="Save footnote" remove="Remove footnote" ready={ready} go={go} onRemove={() => change && void send({ op: 'deleteRange', from: change.from, to: change.to })} onClose={onClose} />}
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Footnote
        <textarea
          data-autofocus
          rows={change ? 5 : 3}
          value={text}
          // A note keeps the line ends it has already.
          onChange={(e) => setText(change?.now?.includes('\n') ? e.target.value : e.target.value.replace(/[\r\n]+/g, ' '))}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              go();
            }
          }}
          className={field}
        />
      </label>
      <Refused why={refused} />
    </Dialog>
  );
}

/** Something to point at: its name, or where it is when it has none. */
interface Point {
  key: string;
  kind: RefTarget['kind'];
  text: string;
  /** What the pages call it, such as "Table 1", or what kind of thing it is. */
  said: string;
  name: string | null;
  place: [file: number, start: number];
  unnamed?: Unnamed;
}

/** An equation as the pages show it. */
function Equation({ drawn, source }: { drawn: EquationDrawing; source: string }) {
  const place = useCallback((el: HTMLSpanElement | null) => void (el && drawEquationIn(el, drawn)), [drawn]);
  return <span ref={place} role="img" aria-label={source} className="min-w-0 flex-1 overflow-hidden py-1 [&>svg]:inline-block [&>svg]:overflow-visible" />;
}

function ReferenceDialog({ open, at, targets, nameless, beside, expert, files, file, equations, numbered, refused, send, onClose }: DialogBits & { targets: RefTarget[]; nameless: Unnamed[]; beside: Beside; expert: boolean; files: readonly string[]; file: string | null; equations: Equations; numbered: boolean }) {
  const change = at?.change ?? null;
  const [filter, setFilter] = useState('');
  const [chosen, setChosen] = useState<string | null>(null);
  const [page, setPage] = useState(false);
  useEffect(() => {
    setFilter('');
    setChosen((open && change?.now) || null);
    setPage((open && change?.page) || false);
  }, [open, change]);
  const points = useMemo(() => {
    const said = (f: string | null | undefined, kind: RefTarget['kind'], nth: number | undefined): string => {
      const all = f ? beside[f] : undefined;
      const by = { heading: all?.headings, figure: all?.figures, table: all?.figures, equation: all?.equations, item: undefined, other: undefined }[kind];
      const number = (nth === undefined ? undefined : by?.[nth])?.trim().replace(/[:.]$/, '').replace(/^\((.+)\)$/, '$1');
      if (!number) return KIND_WORD[kind];
      // A heading or an equation has only its number there.
      return /^\p{L}{2}/u.test(number) ? number : `${KIND_WORD[kind]} ${number}`;
    };
    const item = (f: string | null | undefined, i: { number?: string; under?: number }) => {
      const number = itemNumber(i, f ? beside[f]?.headings : undefined);
      return number ? `${KIND_WORD.item} ${number}` : KIND_WORD.item;
    };
    // One the document does not say the place of comes last.
    const order = (f: string | null | undefined) => (f && files.includes(f) ? files.indexOf(f) : files.length);
    const all: Point[] = [
      ...targets.map((t): Point => ({ key: t.name, kind: t.kind, said: t.kind === 'item' ? item(t.file ?? file, t) : said(t.file ?? file, t.kind, t.nth), text: t.text, name: t.name, place: [order(t.file ?? file), t.range.start] })),
      ...nameless.map((n): Point => ({ key: `${n.file}#${n.block}#${n.at ?? ''}`, kind: n.kind, said: n.kind === 'item' ? item(n.file, n) : said(n.file, n.kind, n.nth), text: n.text, name: null, place: [order(n.file), n.start], unnamed: n })),
    ];
    return all.sort((a, b) => a.place[0] - b.place[0] || a.place[1] - b.place[1]);
  }, [targets, nameless, beside, files, file]);
  // The words of a point have no line ends and no more than one space in a row.
  const pictured = useMemo(() => new Map([...equations].flatMap(([source, d]) => (d ? [[source.trim().replace(/\s+/g, ' '), d] as const] : []))), [equations]);
  const shown = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return f ? points.filter((t) => `${t.name ?? ''} ${t.text} ${KIND_WORD[t.kind]} ${t.said}`.toLowerCase().includes(f)) : points;
  }, [points, filter]);
  // One that points at something in another file is not moved to the first here.
  // What is written about is mostly the figure, table or equation just before it.
  const before = filter.trim() === '' && at ? points.findLast((t) => ['figure', 'table', 'equation'].includes(t.kind) && t.said !== KIND_WORD[t.kind] && files[t.place[0]] === file && t.place[1] < at.to) : undefined;
  const first = change && filter.trim() === '' ? null : (before ?? shown[0]);
  const pick = (chosen !== null && shown.find((t) => t.key === chosen)) || first || null;
  const go = () => {
    if (!pick || !at) return;
    const taken = targets.map((t) => t.name);
    const label = pick.name ?? suggestName(pick.kind, pick.text, taken);
    if (!change) return void send({ op: 'insertReference', at: at.to, label, ...(page ? { page } : {}) }, pick.unnamed);
    const turned = page !== (change.page ?? false);
    if (label === change.now && !turned) onClose();
    else void send({ op: 'pointReference', from: change.from, to: change.to, label, ...(turned ? { page } : {}) }, pick.unnamed);
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={change ? 'Change the cross-reference' : 'Add a cross-reference'}
      description="Point at a heading, figure, table, equation or numbered item. What it says follows any change."
      wide
      actions={<Actions change={change} add="Add cross-reference" save="Save cross-reference" remove="Remove cross-reference" ready={pick !== null} go={go} onRemove={() => change && void send({ op: 'deleteRange', from: change.from, to: change.to })} onClose={onClose} />}
    >
      {change && !targets.some((t) => t.name === change.now) && <p className="text-sm">It points at @{change.now} now, and nothing in the document has that name.</p>}
      {points.length === 0 ? (
        <p className="text-sm text-muted">There is nothing to point at yet. Add a heading, a numbered list, a picture or table with a caption, or an equation on its own line.</p>
      ) : (
        <>
          <label className="flex flex-col gap-1.5 text-sm font-semibold">
            Find
            <input
              data-autofocus
              type="search"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  go();
                }
                const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
                const next = step && shown[(pick ? shown.indexOf(pick) : -1) + step];
                if (step) e.preventDefault();
                if (next) setChosen(next.key);
              }}
              className={field}
            />
          </label>
          <fieldset className="flex max-h-72 flex-col gap-0.5 overflow-y-auto" onKeyDown={onEnter(go)}>
            <legend className="sr-only">What to point at</legend>
            {shown.length === 0 && <p className="text-sm text-muted">Nothing matches.</p>}
            {shown.map((t) => (
              <label key={t.key} ref={pick === t ? intoView : undefined} className={cx('flex cursor-pointer items-baseline gap-2 rounded-md px-2 py-1.5 text-sm', pick === t && 'bg-accent-soft')}>
                <input type="radio" name="target" checked={pick === t} onChange={() => setChosen(t.key)} />
                <span className="font-semibold">{t.said}</span>{' '}
                {t.kind === 'equation' && pictured.has(t.text) ? <Equation drawn={pictured.get(t.text)!} source={t.text} /> : <span className="min-w-0 flex-1 truncate">{t.text || t.name || 'No caption'}</span>}{' '}
                {expert && t.name && <code className="text-xs text-muted">@{t.name}</code>}
              </label>
            ))}
          </fieldset>
          <label className="flex flex-col gap-1.5 text-sm font-semibold">
            What it says
            <select value={page ? 'page' : 'number'} onChange={(e) => setPage(e.target.value === 'page')} className={field}>
              <option value="number">Its number, or a heading’s words when it has none</option>
              <option value="page">Its page, such as “page 12”</option>
            </select>
            {page && !numbered && <span className="font-normal text-muted">The pages have no numbers yet, so they get them at the foot too.</span>}
          </label>
        </>
      )}
      <Refused why={refused} />
    </Dialog>
  );
}

function LinkDialog({ open, at, refused, send, onClose }: DialogBits) {
  const change = at?.change ?? null;
  const [url, setUrl] = useState('');
  const [words, setWords] = useState('');
  useEffect(() => {
    setUrl((open && change?.now) || '');
    setWords('');
  }, [open, change]);
  const selected = at !== null && at.to > at.from;
  /** A link to a place in the document, which only Typst can send elsewhere. */
  const inside = change !== null && change.now === null;
  const full = /^(https?:\/\/|mailto:|tel:)/i.test(url.trim()) ? url.trim() : url.includes('@') && !url.includes('/') ? `mailto:${url.trim()}` : `https://${url.trim()}`;
  const ready = at !== null && url.trim() !== '' && !/\s/.test(url.trim());
  const go = () => {
    if (!ready || !at) return;
    if (!change) return void send(selected ? { op: 'makeLink', from: at.from, to: at.to, url: full } : { op: 'insertLink', at: at.to, text: words.trim(), url: full });
    if (url.trim() === change.now || full === change.now) onClose();
    else void send({ op: 'setLink', from: change.from, to: change.to, url: full });
  };
  const remove = () => change && void send({ op: change.bare ? 'deleteRange' : 'removeLink', from: change.from, to: change.to });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={change ? 'Change the link' : 'Make a link'}
      description={change ? (change.bare ? undefined : 'Remove link keeps the words.') : selected ? 'The selected words become a link to this address.' : 'It goes where the cursor was.'}
      actions={<Actions change={change} add="Make link" save="Save link" remove={change?.bare ? 'Remove address' : 'Remove link'} ready={ready} go={go} onRemove={remove} onClose={onClose} />}
    >
      {inside ? (
        <p className="text-sm">This link goes to a place in the document. Change where it goes in the Typst view.</p>
      ) : (
        <>
          {!change && !selected && (
            <label className="flex flex-col gap-1.5 text-sm font-semibold">
              Words to show
              <input data-autofocus value={words} onChange={(e) => setWords(e.target.value)} onKeyDown={onEnter(go)} placeholder="The address itself" className={field} />
            </label>
          )}
          <label className="flex flex-col gap-1.5 text-sm font-semibold">
            Web or email address
            <input {...(change || selected ? { 'data-autofocus': true } : {})} type="url" value={url} onChange={(e) => setUrl(e.target.value)} onKeyDown={onEnter(go)} className={field} />
          </label>
        </>
      )}
      <Refused why={refused} />
    </Dialog>
  );
}

function NameDialog({ open, at, taken, refused, send, onClose }: DialogBits & { taken: string[] }) {
  const naming = at?.naming ?? null;
  const [name, setName] = useState('');
  useEffect(() => {
    if (open && naming) setName(suggestName(naming.kind, naming.text, taken));
    // Only a new opening suggests a name.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  const clash = taken.includes(name);
  const ready = naming !== null && at?.block != null && nameOk(name) && !clash;
  const go = () => ready && at?.block != null && void send({ op: 'addLabel', block: at.block, name, ...(naming.at === undefined ? {} : { at: naming.at }) });
  const what = naming ? KIND_WORD[naming.kind].toLowerCase() : 'part';
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={`Name this ${what}`}
      description={`A name lets cross-references point at this ${what}. Readers never see it.`}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!ready}>
            Save name
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Name
        <input
          data-autofocus
          value={name}
          aria-invalid={!nameOk(name) || clash}
          aria-describedby="name-help"
          onChange={(e) => setName(e.target.value.trim())}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              go();
            }
          }}
          className={field}
        />
      </label>
      <p id="name-help" className={cx('text-sm', (clash || (name !== '' && !nameOk(name))) && 'text-danger')}>
        {clash ? 'Something else already has that name.' : name !== '' && !nameOk(name) ? 'Use letters, digits and - _ : . only, not starting with a digit.' : `Cross-references will read @${name || '…'}.`}
      </p>
      <Refused why={refused} />
    </Dialog>
  );
}
