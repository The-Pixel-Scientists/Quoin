// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A document's settings as an ordinary form (#124): title and author, paper
// and margins, language and text size, and the header, footer and page
// numbers (#197). Each change rewrites one argument of
// the document's own #set rules, so the Typst stays the person's to read.

import { useEffect, useId, useRef, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../../ui/DialogBody.tsx';
import { onEnter } from '../../ui/onEnter.ts';
import type { Design, FontFamily } from '../../app/backend.ts';
import { FontRow } from '../../ui/FontRow.tsx';
import { LANGUAGES, languageOf } from './language.ts';
import { isIndented } from './model.ts';
import type { DocSettings, Edit, Running } from './model.ts';

const PAPERS = [
  ['a4', 'A4'],
  ['a5', 'A5'],
  ['a3', 'A3'],
  ['us-letter', 'US Letter'],
  ['us-legal', 'US Legal'],
  ['iso-b5', 'B5'],
  ['a6', 'A6'],
  ['us-trade', 'Book, 6 × 9 in'],
  ['us-digest', 'Book, 5.5 × 8.5 in'],
  ['uk-book-b', 'UK paperback, 129 × 198 mm'],
  ['uk-book-a', 'UK small paperback, 111 × 178 mm'],
] as const;

/** Envelopes, as across and down (issue #458), and margins that put the address where it goes. */
const ENVELOPES = [
  ['(220mm, 110mm)', 'Envelope DL, 220 × 110 mm', '(left: 10cm, top: 5cm, rest: 1cm)'],
  ['(162mm, 114mm)', 'Envelope C6, 162 × 114 mm', '(left: 7cm, top: 5cm, rest: 1cm)'],
  ['(229mm, 162mm)', 'Envelope C5, 229 × 162 mm', '(left: 10cm, top: 7.5cm, rest: 1cm)'],
  ['(9.5in, 4.125in)', 'Envelope US No. 10, 9½ × 4⅛ in', '(left: 4.25in, top: 2in, rest: 0.5in)'],
] as const;

/**
 * Labels and cards, as across and down (issue #450). Those with a number to a
 * sheet are the ones that labels are sold in.
 */
const SMALL = [
  ['(63.5mm, 38.1mm)', 'Label, 63.5 × 38.1 mm, 21 to a sheet'],
  ['(63.5mm, 33.9mm)', 'Label, 63.5 × 33.9 mm, 24 to a sheet'],
  ['(99.1mm, 38.1mm)', 'Label, 99.1 × 38.1 mm, 14 to a sheet'],
  ['(99.1mm, 67.7mm)', 'Label, 99.1 × 67.7 mm, 8 to a sheet'],
  ['(2.625in, 1in)', 'Label, 2⅝ × 1 in, 30 to a US sheet'],
  ['(4in, 2in)', 'Label, 4 × 2 in, 10 to a US sheet'],
  ['(85mm, 55mm)', 'Business or place card, 85 × 55 mm'],
  ['(3.5in, 2in)', 'Business card, 3½ × 2 in'],
  ['(90mm, 60mm)', 'Name badge, 90 × 60 mm'],
] as const;

const MARGINS = [
  ['1.5cm', 'Narrow (1.5 cm)'],
  ['2.5cm', 'Normal (2.5 cm)'],
  ['3.5cm', 'Wide (3.5 cm)'],
  ['(inside: 14%, outside: 10%, y: 10%)', 'Wider on the inside, for binding'],
] as const;

/** Where a main heading goes (issues #383 and #445). */
const MAIN = [
  ['true', 'Start a page'],
  ['right', 'Start a page on the right, as in a book'],
] as const;

const SIZES = ['9pt', '10pt', '11pt', '12pt', '13pt', '14pt'] as const;

/** Ways to number pages, as Typst patterns. */
const NUMBERS = [
  ['"1"', '1, 2, 3'],
  ['"1 of 1"', '1 of 12, 2 of 12'],
  ['"i"', 'i, ii, iii'],
] as const;

/** Ways to number headings. */
const HEADINGS = [
  ['"1.1"', '1, then 1.1, 1.2'],
  ['"1."', '1., then 1.1., 1.2.'],
  ['"A.1"', 'A, then A.1, A.2'],
] as const;

/**
 * The space Typst puts between lines, for what word processors call one and a
 * half and double. Between paragraphs there is as much more as usual.
 */
const LINES = [
  ['1.1em', 'One and a half'],
  ['1.7em', 'Double'],
] as const;
const PARAGRAPHS: Record<string, string> = { '1.1em': '1.65em', '1.7em': '2.25em' };
/** How the start of a paragraph is shown (issue #374). */
const STARTS = [
  ['1.5em', 'An indented first line'],
  ['(amount: 1.5em, all: true)', 'An indented first line, under headings too'],
] as const;
/** The space between paragraphs that goes with the rest of the form: no more than between lines where the first of them is indented. */
const between = (f: { leading: string; indent: string }) => (isIndented(f.indent) ? f.leading || '0.65em' : PARAGRAPHS[f.leading]);

const PLACES = [
  ['bottom center', 'Bottom, in the middle'],
  ['bottom left', 'Bottom left'],
  ['bottom right', 'Bottom right'],
  ['top center', 'Top, in the middle'],
  ['top left', 'Top left'],
  ['top right', 'Top right'],
] as const;

const COLUMNS = [
  ['2', 'Two'],
  ['3', 'Three'],
] as const;

/** What people put across a page most. */
const MARKS = ['DRAFT', 'CONFIDENTIAL', 'SAMPLE', 'DO NOT COPY'] as const;

/** The line round every page (#428). */
const FRAMES = [
  ['thin', 'Thin'],
  ['thick', 'Thick'],
  ['double', 'Double'],
] as const;

/** Colours for the whole page, light enough to read on and print (#458). */
const PAGE_COLOURS = [
  ['rgb("#fdf6e3")', 'Cream'],
  ['rgb("#fffbe0")', 'Pale yellow'],
  ['rgb("#eaf4fb")', 'Pale blue'],
  ['rgb("#edf7ee")', 'Pale green'],
  ['rgb("#fdeef0")', 'Pale pink'],
  ['rgb("#f3f4f6")', 'Pale grey'],
] as const;

/** Signs for bulleted lists, at every level. */
const BULLETS = [
  ['[–]', '– Dash'],
  ['[▪]', '▪ Square'],
  ['[○]', '○ Circle'],
  ['[✓]', '✓ Tick'],
  ['[→]', '→ Arrow'],
] as const;

/** Colours for headings, dark enough to read on every one of those. */
const INK_COLOURS = [
  ['rgb("#1f3a5f")', 'Dark blue'],
  ['rgb("#1d5fa8")', 'Blue'],
  ['rgb("#0f5c5c")', 'Teal'],
  ['rgb("#1f6b3a")', 'Green'],
  ['rgb("#a32020")', 'Red'],
  ['rgb("#7a2048")', 'Burgundy'],
  ['rgb("#5b3a8e")', 'Purple'],
  ['rgb("#8a4b10")', 'Brown'],
  ['rgb("#4a5560")', 'Grey'],
] as const;

/** Where one that is not in the list starts. */
const OWN_COLOUR = 'rgb("#12263a")';

const NOTHING_RUNS: Running = { top: false, side: 'center', header: '', footer: '', headerByHand: false, footerByHand: false, later: false };

/** Whether a paper is a width and a height, and not one with a name. */
const isSize = (paper: string) => paper.startsWith('(');

/**
 * The form with another paper. A label has no room for the margins of a page,
 * or for its number.
 */
const onPaper = (f: Form, paper: string): Form => {
  const [now, was] = [paper, f.paper].map((p) => ENVELOPES.find(([size]) => size === p)?.[2]);
  const bare = isSize(paper) && !isSize(f.paper) ? { margin: '', flipped: '', numbers: '' } : {};
  return { ...f, ...bare, paper, ...(now || (was && f.margin === was) ? { margin: now ?? '' } : {}) };
};

/** `text` as a Typst string. */
export function typstString(text: string): string {
  return `"${text.replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/\n/g, '\\n')}"`;
}

const languages = new Intl.DisplayNames(['en'], { type: 'language' });

const MARGIN_SIDES: Record<string, string> = { x: 'at the sides', y: 'above and below', top: 'above', bottom: 'below', left: 'on the left', right: 'on the right', inside: 'inside', outside: 'outside', rest: 'elsewhere' };

/** A value that is none of the choices, without its Typst signs where that can be done. */
export function inWords(value: string): string {
  const spaced = (v: string) => v.trim().replace(/^"(.*)"$/, '$1').replace(/(\d)(cm|mm|in|pt|em)$/, '$1 $2');
  if (/^[a-z]{2,3}(-[a-z]{2})?$/.test(value)) return languages.of(value) ?? value;
  if (!/^\(.*\)$/.test(value)) return spaced(value);
  const size = /^\(([\d.]+(?:cm|mm|in|pt)), ([\d.]+(?:cm|mm|in|pt))\)$/.exec(value);
  if (size) return `${spaced(size[1]!)} × ${spaced(size[2]!)}`;
  const sides = value.slice(1, -1).split(',').filter((s) => s.trim()).map((s) => s.split(':'));
  const start = /^\(amount: ([\d.]+(?:cm|mm|in|pt|em)), all: true\)$/.exec(value);
  if (start) return `${spaced(start[1]!)}, under headings too`;
  // Anything but a length for each side stays as it is written.
  if (!sides.every(([name, size, more]) => MARGIN_SIDES[name!.trim()] && size && /^ *[\d.]+(cm|mm|in|pt|em) *$/.test(size) && more === undefined)) return value;
  return sides.map(([name, size]) => `${spaced(size!)} ${MARGIN_SIDES[name!.trim()]}`).join(', ');
}

interface Form {
  title: string;
  author: string;
  paper: string;
  flipped: string;
  margin: string;
  language: string;
  size: string;
  headings: string;
  font: string;
  headingFont: string;
  headingFill: string;
  /** `true` where each main heading has a line under it. */
  ruled: string;
  /** The captions of tables are above them. */
  captionsAbove: string;
  bullet: string;
  leading: string;
  indent: string;
  justify: string;
  /** Whether long words are broken at the ends of lines, where the document says: `true` or `false`. */
  hyphenate: string;
  /** The colour of the pages. */
  fill: string;
  chapters: string;
  numbers: string;
  /** Where the number goes: an edge and a side, as in `bottom center`. */
  place: string;
  header: string;
  footer: string;
  /** Words across every page. */
  mark: string;
  /** The line round every page. */
  frame: string;
  frameColour: string;
  /** The path of the picture behind them, and whether only the first has it. */
  behind: string;
  behindFirst: string;
  bareFirst: string;
  /** The words are right before the number. */
  beside: string;
  /** The header has the main heading that a page is under. */
  chapter: string;
  columns: string;
  lines: string;
}

function formOf(s: DocSettings, r: Running): Form {
  const language = languageOf(s) ?? '';
  return { title: s.title ?? '', author: s.author ?? '', paper: s.paper ?? '', flipped: s.flipped === 'false' ? '' : (s.flipped ?? ''), margin: s.margin ?? '', language, size: s.size ?? '', headings: s.headings ?? '', font: s.font ?? '', headingFont: s.headingFont ?? '', headingFill: s.headingFill ?? '', ruled: s.ruled ? 'true' : '', captionsAbove: s.captionsAbove ? 'true' : '', bullet: s.bullet ?? '', leading: s.leading ?? '', indent: isIndented(s.indent) ? s.indent! : '', justify: s.justify === 'false' ? '' : (s.justify ?? ''), hyphenate: s.hyphenate ?? '', fill: s.fill ?? '', chapters: s.chapters ?? '', chapter: r.chapter ? 'true' : '', numbers: r.numbers ?? '', place: `${r.top ? 'top' : 'bottom'} ${r.side}`, header: r.header, footer: r.footer, mark: r.mark ?? '', frame: r.frame ?? '', frameColour: r.frameColour ? `rgb("${r.frameColour}")` : '', behind: r.behind?.path ?? '', behindFirst: r.behind?.first ? 'true' : '', bareFirst: r.bareFirst ? 'true' : '', beside: r.beside ? 'true' : '', columns: s.columns === '1' ? '' : (s.columns ?? ''), lines: s.lines ?? '' };
}

type ByHand = Partial<Pick<Running, 'headerByHand' | 'footerByHand'>>;

/** Whether there are words at the edge that has the number, and no heading. */
function canBeBeside(f: Form) {
  const top = f.place.startsWith('top');
  return Boolean(f.numbers && (top ? f.header : f.footer).trim() && !(top && f.chapter));
}

/** Whether the pages have a header, a footer or a number that this form writes. */
const anyRuns = (f: Form, own: ByHand) => {
  const top = f.place.startsWith('top');
  return Boolean((!own.headerByHand && (f.header.trim() || f.chapter || (f.numbers && top))) || (!own.footerByHand && (f.footer.trim() || (f.numbers && !top))));
};

/** The edits that turn `was` into `now`, one argument each. */
export function settingEdits(was: Form, now: Form, /** The space between paragraphs, as Typst. */ spacing?: string, /** What the document has in Typst of its own. */ own: ByHand = {}): Edit[] {
  const out: Edit[] = [];
  const set = (rule: 'document' | 'page' | 'text' | 'heading' | 'heading text' | 'list' | 'table' | 'par' | 'par.line' | 'chapters', name: string, value: string | null) => out.push({ op: 'setDocSetting', rule, name, value });
  const str = (v: string) => (v.trim() ? typstString(v.trim()) : null);
  if (was.title !== now.title) set('document', 'title', str(now.title));
  if (was.author !== now.author) set('document', 'author', str(now.author));
  if (was.paper !== now.paper) set('page', 'paper', isSize(now.paper) ? now.paper : str(now.paper));
  if (was.flipped !== now.flipped) set('page', 'flipped', now.flipped || null);
  if (was.margin !== now.margin) set('page', 'margin', now.margin || null);
  if (was.size !== now.size) set('text', 'size', now.size || null);
  if (was.headings !== now.headings) set('heading', 'numbering', now.headings || null);
  if (was.font !== now.font) set('text', 'font', str(now.font));
  if (was.headingFont !== now.headingFont) set('heading text', 'font', str(now.headingFont));
  if (was.bullet !== now.bullet) set('list', 'marker', now.bullet || null);
  if (was.headingFill !== now.headingFill) set('heading text', 'fill', now.headingFill || null);
  if (was.ruled !== now.ruled) set('heading', 'line under', now.ruled || null);
  if (was.captionsAbove !== now.captionsAbove) set('table', 'captions above', now.captionsAbove || null);
  if (was.leading !== now.leading) set('par', 'leading', now.leading || null);
  if (was.indent !== now.indent) set('par', 'first-line-indent', now.indent || null);
  if (was.leading !== now.leading || was.indent !== now.indent) {
    // One that somebody chose stays as it is.
    const own = spacing !== undefined && spacing !== between(was);
    const wanted = between(now);
    if (!own && wanted !== spacing) set('par', 'spacing', wanted ?? null);
  }
  if (was.justify !== now.justify) set('par', 'justify', now.justify || null);
  if (was.hyphenate !== now.hyphenate) set('text', 'hyphenate', now.hyphenate || null);
  if (was.fill !== now.fill) set('page', 'fill', now.fill || null);
  if (was.chapters !== now.chapters) set('chapters', 'start a page', now.chapters || null);
  if (was.columns !== now.columns) set('page', 'columns', now.columns || null);
  if (was.lines !== now.lines) set('par.line', 'numbering', now.lines || null);
  if (was.language !== now.language) {
    const [lang, region] = now.language.split('-');
    const [oldLang, oldRegion] = was.language.split('-');
    if (lang !== oldLang) set('text', 'lang', lang ? typstString(lang) : null);
    if (region !== oldRegion) set('text', 'region', region ? typstString(region) : null);
  }
  const numbered = (f: Form) => (f.numbers ? `${f.numbers} ${f.place}` : '');
  /** Nothing on the pages is nothing to leave off the first. */
  const bare = (f: Form) => f.bareFirst !== '' && anyRuns(f, own);
  const beside = (f: Form) => f.beside !== '' && canBeBeside(f);
  const lineColour = (f: Form) => (f.frame && f.frameColour ? { frameColour: f.frameColour.slice(5, -2) } : {});
  const behind = (f: Form) => (f.behind ? { path: f.behind, ...(f.behindFirst ? { first: true } : {}) } : null);
  if (JSON.stringify(behind(was)) !== JSON.stringify(behind(now)) || bare(was) !== bare(now) || beside(was) !== beside(now) || numbered(was) !== numbered(now) || was.header !== now.header || was.chapter !== now.chapter || was.footer !== now.footer || was.mark !== now.mark || was.frame !== now.frame || lineColour(was).frameColour !== lineColour(now).frameColour) {
    const [edge, side] = now.place.split(' ');
    out.push({ op: 'setRunning', numbers: now.numbers || null, top: edge === 'top', side: side as Running['side'], header: now.header.trim(), footer: now.footer.trim(), mark: now.mark.trim(), frame: (now.frame || null) as NonNullable<Running['frame']> | null, ...lineColour(now), behind: behind(now), bareFirst: bare(now), chapter: now.chapter !== '', beside: beside(now) });
  }
  return out;
}

const field = 'min-h-control w-full rounded-md border border-divider bg-surface px-2 text-sm text-ink';

function Choice({ label, value, onChange, options, small, none = null }: { /** More of them, under a heading of their own. */ small?: { label: string; options: readonly (readonly [string, string])[] }; label: string; value: string; onChange: (v: string) => void; options: readonly (readonly [string, string])[]; /** What leaving it alone comes to, where that is a choice. */ none?: string | null }) {
  const known = value === '' || [...options, ...(small?.options ?? [])].some(([v]) => v === value);
  const option = ([v, l]: readonly [string, string]) => (
    <option key={v} value={v}>
      {l}
    </option>
  );
  return (
    <label className="flex flex-col gap-1 text-sm font-semibold">
      {label}
      <select value={value} onChange={(e) => onChange(e.target.value)} className={field}>
        {none !== null && <option value="">{none}</option>}
        {!known && <option value={value}>As it is now ({inWords(value)})</option>}
        {options.map(option)}
        {small && <optgroup label={small.label}>{small.options.map(option)}</optgroup>}
      </select>
    </label>
  );
}

function Tick({ label, on, onChange }: { label: string; on: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="flex min-h-control items-center gap-2 text-sm font-semibold">
      <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} />
      {label}
    </label>
  );
}

function Font({ byHand, ...row }: { byHand: boolean | undefined; label: string; value: string; fonts: readonly FontFamily[]; none: string; onChange: (v: string) => void }) {
  if (!byHand) return <FontRow strong {...row} />;
  return (
    <p className="flex flex-col gap-1 text-sm">
      <span className="font-semibold">{row.label}</span>
      <span className="text-muted">This document chooses it with Typst of its own, so it is changed there.</span>
    </p>
  );
}

/** Words such as DRAFT, from corner to corner of every page. */
function AcrossPages({ form, put, running }: { form: Form; put: (k: keyof Form) => (v: string) => void; running: Running }) {
  if (running.markByHand) {
    return (
      <p className="flex flex-col gap-1 text-sm">
        <span className="font-semibold">Words across the page</span>
        <span className="text-muted">This document puts something of its own over the pages, so it is changed in its Typst.</span>
      </p>
    );
  }
  return (
    <div className="flex flex-col gap-1.5 text-sm">
      <label className="flex flex-col gap-1 font-semibold">
        Words across the page
        <input value={form.mark} onChange={(e) => put('mark')(e.target.value)} maxLength={60} className={field} placeholder="None, or a word such as DRAFT" />
      </label>
      {/* Not a list that opens under the box: closing that takes the next click (#560). */}
      <div role="group" aria-label="Words to choose from" className="flex flex-wrap gap-1.5">
        {MARKS.map((m) => (
          <button key={m} type="button" aria-pressed={form.mark === m} onClick={() => put('mark')(form.mark === m ? '' : m)} className="min-h-7 rounded-sm border border-divider px-2 text-xs hover:border-edge aria-pressed:border-accent aria-pressed:bg-accent-soft">
            {m}
          </button>
        ))}
      </div>
    </div>
  );
}

/** The line round every page (issue #428). */
function RoundPages({ form, put, running }: { form: Form; put: (k: keyof Form) => (v: string) => void; running: Running }) {
  if (running.frameByHand) {
    return (
      <p className="flex flex-col gap-1 text-sm">
        <span className="font-semibold">Line round the page</span>
        <span className="text-muted">This document puts something of its own behind the pages, so it is changed in its Typst.</span>
      </p>
    );
  }
  return (
    <>
      <Choice label="Line round the page" value={form.frame} onChange={put('frame')} options={FRAMES} none="None" />
      {form.frame && <InkColour label="Colour of that line" what="that line" none="Black" value={form.frameColour} onChange={put('frameColour')} />}
    </>
  );
}

/** A picture that fills the page under the words, such as a letterhead (issue #471). */
function BehindPages({ form, put, running, pick }: { form: Form; put: (k: keyof Form) => (v: string) => void; running: Running; pick: () => Promise<string | null> }) {
  const id = useId();
  // What the document has there of its own is said beside the line.
  if (running.frameByHand) return null;
  const name = form.behind.split('/').at(-1);
  return (
    <div className="flex flex-col items-start gap-1 text-sm sm:col-span-2">
      <label id={`${id}-label`} htmlFor={id} className="font-semibold">
        Picture behind the page
      </label>
      <div className="flex flex-wrap items-center gap-2">
        {name && <span className="break-all">{name}</span>}
        <Button id={id} aria-labelledby={`${id}-label ${id}-does`} onClick={() => void pick().then((path) => path && put('behind')(path))}>
          <span id={`${id}-does`}>{name ? 'Choose another…' : 'Choose a picture…'}</span>
        </Button>
        {name && (
          <Button variant="quiet" onClick={() => put('behind')('')}>
            Take it off
          </Button>
        )}
      </div>
      {name ? <Tick label="Only on the first page" on={form.behindFirst !== ''} onChange={(on) => put('behindFirst')(on ? 'true' : '')} /> : <span className="text-muted">It fills the page, as a letterhead or a border for a certificate does.</span>}
    </div>
  );
}

/** A colour that can be told from the page, from a list or any other (issue #486). */
export function InkColour({ label, what, none, value, onChange }: { label: string; what: string; none: string; value: string; onChange: (v: string) => void }) {
  const listed = INK_COLOURS.some(([v]) => v === value);
  const own = /^rgb\("(#[\da-f]{6})"\)$/i.exec(value)?.[1];
  const [typed, setTyped] = useState(own ?? '');
  const say = (hex: string) => {
    setTyped(hex);
    if (/^#[\da-f]{6}$/i.test(hex)) onChange(`rgb("${hex.toLowerCase()}")`);
  };
  const more = own !== undefined && !listed ? value : OWN_COLOUR;
  return (
    <div className="flex flex-col gap-1">
      <Choice
        label={label}
        value={value}
        onChange={(v) => {
          setTyped(v === OWN_COLOUR ? '#12263a' : '');
          onChange(v);
        }}
        options={[...INK_COLOURS, [more, 'Another colour']]}
        none={none}
      />
      {own !== undefined && !listed && (
        <div className="flex items-center gap-2">
          <input type="color" aria-label={`Pick a colour for ${what}`} value={own.toLowerCase()} onChange={(e) => say(e.target.value)} className="size-9 cursor-pointer rounded-md border border-edge bg-surface p-0.5" />
          <input aria-label={`The colour of ${what}, as in #12263a`} value={typed} spellCheck={false} autoComplete="off" onChange={(e) => say(e.target.value)} className="min-h-control w-28 rounded-md border border-divider bg-surface px-2 font-mono text-sm" />
        </div>
      )}
    </div>
  );
}

const PageColour = ({ form, put }: { form: Form; put: (k: keyof Form) => (v: string) => void }) => <Choice label="Colour of the page" value={form.fill} onChange={put('fill')} options={PAGE_COLOURS} none="White" />;

/** Whether long words are broken at the ends of lines. Typst does it where both edges line up, if nothing else is said. */
const breaksWords = (f: Form) => (f.hyphenate === '' ? f.justify !== '' : f.hyphenate === 'true');

/** The header, footer and page numbers. */
function EveryPage({ form, put, running, design, expert, pick }: { form: Form; put: (k: keyof Form) => (v: string) => void; running: Running; design: Design | null; expert: boolean; pick?: (() => Promise<string | null>) | undefined }) {
  /** What a thing nobody has chosen here comes to. */
  const unset = (byDesign: boolean | undefined) => (running.look && byDesign ? 'Set by the design' : 'None');
  const byHand = (place: string) => (place.startsWith('top') ? running.headerByHand : running.footerByHand);
  const places = PLACES.filter(([p]) => !byHand(p));
  // A number that a header or footer of the document's own may well print.
  const inside = places.length === 0 || (running.numbers !== undefined && byHand(running.top ? 'top' : 'bottom'));
  const words = (k: 'header' | 'footer', label: string, own: boolean) =>
    own ? (
      <p className="flex flex-col gap-1 text-sm">
        <span className="font-semibold">{label}</span>
        <span className="text-muted">This document’s {k} is more than plain words, so it is changed in its Typst.</span>
      </p>
    ) : (
      <label className="flex flex-col gap-1 text-sm font-semibold">
        {label}
        <input value={form[k]} onChange={(e) => put(k)(e.target.value)} className={field} placeholder={unset(design?.[k])} />
      </label>
    );
  return (
    <fieldset className="mt-5 border-t border-divider pt-4">
      <legend className="float-left mb-3 w-full text-sm font-semibold">On every page</legend>
      <div className="clear-both grid gap-4 sm:grid-cols-2">
        {words('header', 'Header', running.headerByHand)}
        {words('footer', 'Footer', running.footerByHand)}
        {!inside && (
          <Choice
            label="Page numbers"
            value={form.numbers}
            onChange={(v) => {
              put('numbers')(v);
              if (byHand(form.place)) put('place')(places[0]![0]);
            }}
            options={NUMBERS}
            none={unset(design?.numbers)}
          />
        )}
        {!inside && form.numbers && <Choice label="Where the number goes" value={form.place} onChange={put('place')} options={places} />}
        <AcrossPages form={form} put={put} running={running} />
        <RoundPages form={form} put={put} running={running} />
        <PageColour form={form} put={put} />
        {pick && <BehindPages form={form} put={put} running={running} pick={pick} />}
      </div>
      {!running.headerByHand && <Tick label="Put the main heading that each page is under in the header" on={form.chapter !== ''} onChange={(on) => put('chapter')(on ? 'true' : '')} />}
      {!inside && canBeBeside(form) && <Tick label="Put the words right before the number, as in “Page 1”" on={form.beside !== ''} onChange={(on) => put('beside')(on ? 'true' : '')} />}
      {(anyRuns(form, running) || running.bareFirst) && (
        <>
          <Tick label="Leave the header, footer and number off the first page" on={form.bareFirst !== ''} onChange={(on) => put('bareFirst')(on ? 'true' : '')} />
          {(running.headerByHand || running.footerByHand) && <p className="text-sm text-muted">This document’s {running.headerByHand ? 'header' : 'footer'} stays on the first page, unless its own Typst leaves it off.</p>}
        </>
      )}
      {running.later && <p className="mt-3 text-sm text-muted">A part of this document further down sets some of these for itself, and keeps them.</p>}
      {running.look && (
        <p className="mt-3 text-sm text-muted">
          {expert ? (
            <>
              <code>{running.look}</code> lays out this document, and {design ? 'sets' : 'may set'} some of these itself.
            </>
          ) : (
            `This document has a design of its own, which ${design ? 'sets' : 'may set'} some of these itself.`
          )}{' '}
          If a change here does not show on the pages, make it in {design ? <code>{design.file}</code> : 'the design'}
          {expert ? '.' : ', which Expert opens.'}
        </p>
      )}
    </fieldset>
  );
}

export function SettingsDialog({ open, at = null, settings, running = NOTHING_RUNS, design = null, families, expert = true, templated = false, pickPicture, takeBack, onClose, apply }: { open: boolean; /** The label of the setting that was asked for. */ at?: string | null; settings: DocSettings; running?: Running; /** The file of its design that sets something for every page. */ design?: Design | null; /** The fonts there are to choose from. */ families?: (() => Promise<FontFamily[]>) | undefined; /** Expert sees the Typst, so it names it. */ expert?: boolean; /** The document's template sets its title, paper, margins, text size and page numbers. */ templated?: boolean; /** Asks for a picture and puts it with the document. Answers its path. */ pickPicture?: (() => Promise<string | null>) | undefined; /** Takes out one that is not used after all. */ takeBack?: (path: string) => void; onClose: () => void; apply: (edit: Edit) => Promise<string | null> }) {
  const [form, setForm] = useState<Form>(() => formOf(settings, running));
  const [saving, setSaving] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (open) {
      setForm(formOf(settings, running));
      setRefused(null);
    }
    // Only on opening: the form keeps what the person typed meanwhile.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  const inside = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open || !at) return;
    // Once the dialog has put the keyboard at its first setting.
    const wait = requestAnimationFrame(() => {
      const label = [...(inside.current?.querySelectorAll('label') ?? [])].find((l) => l.textContent?.startsWith(at));
      label?.control?.focus();
      label?.scrollIntoView?.({ block: 'center' });
    });
    return () => cancelAnimationFrame(wait);
  }, [open, at]);
  const [fonts, setFonts] = useState<FontFamily[]>([]);
  useEffect(() => {
    if (!open || templated || !families) return;
    let live = true;
    families().then((f) => live && setFonts(f), () => {});
    return () => {
      live = false;
    };
  }, [open, templated, families]);
  /** What a setting left alone comes to. */
  const usual = (what: string) => (expert ? `Typst’s default (${what})` : `${what} (the usual)`);
  const put = (k: keyof Form) => (v: string) => setForm((f) => ({ ...f, [k]: v }));

  /** Those that were chosen since the dialog opened. */
  const picked = useRef<string[]>([]);
  const pick = async () => {
    const path = (await pickPicture?.()) ?? null;
    if (path) picked.current.push(path);
    return path;
  };
  /** Closes it, and leaves no picture behind that the document does not use. */
  const close = (used: string) => {
    for (const path of picked.current.splice(0)) if (path !== used) takeBack?.(path);
    onClose();
  };
  const leave = () => close(running.behind?.path ?? '');

  const save = async () => {
    if (saving) return;
    setSaving(true);
    for (const edit of settingEdits(formOf(settings, running), form, settings.spacing, running)) {
      const why = await apply(edit);
      if (why) {
        setRefused(why);
        setSaving(false);
        return;
      }
    }
    setSaving(false);
    close(form.behind);
  };

  const counted = <Tick label="Number the lines, for reviewers" on={form.lines !== ''} onChange={(on) => put('lines')(on ? '"1"' : '')} />;

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && leave()}
      title="Document settings"
      description={`These change the whole document.${expert ? ' Each one is a line of Typst at the top.' : ''}`}
      wide
      actions={
        <>
          <Button onClick={leave}>Cancel</Button>
          <Button variant="primary" onClick={() => void save()} aria-disabled={saving || undefined}>
            {saving ? 'Saving…' : 'Save'}
          </Button>
        </>
      }
    >
      <DialogBody>
        <div ref={inside} onKeyDown={onEnter(() => void save())}>
          <div className="grid gap-4 sm:grid-cols-2">
            {!templated && (
              <label className="flex flex-col gap-1 text-sm font-semibold">
                Title
                <input value={form.title} onChange={(e) => put('title')(e.target.value)} className={field} data-autofocus />
              </label>
            )}
            <label className="flex flex-col gap-1 text-sm font-semibold">
              Author
              <input value={form.author} onChange={(e) => put('author')(e.target.value)} className={field} {...(templated ? { 'data-autofocus': true } : {})} />
            </label>
            {!templated && <Choice label="Paper" value={form.paper} onChange={(paper) => setForm((f) => onPaper(f, paper))} options={PAPERS} small={{ label: 'Envelopes, labels and cards', options: [...ENVELOPES.map(([size, name]) => [size, name] as const), ...SMALL] }} none={usual('A4')} />}
            {!templated && <Choice label="Which way up" value={form.flipped} onChange={put('flipped')} options={[['true', 'On its side']]} none="Upright" />}
            {!templated && <Choice label="Margins" value={form.margin} onChange={put('margin')} options={MARGINS} none={expert ? 'Typst’s default (by paper size)' : 'The usual for the paper'} />}
            <Choice label="Language" value={form.language} onChange={put('language')} options={LANGUAGES} none={usual('English')} />
            {!templated && <Font label="Text font" value={form.font} byHand={settings.fontByHand} fonts={fonts} none={usual('Libertinus Serif')} onChange={put('font')} />}
            {!templated && <Font label="Heading font" value={form.headingFont} byHand={settings.headingFontByHand} fonts={fonts} none="The same as the text" onChange={put('headingFont')} />}
            {!templated && <InkColour label="Colour of the headings" what="the headings" none="The same as the text" value={form.headingFill} onChange={put('headingFill')} />}
            {!templated && <Choice label="Text size" value={form.size} onChange={put('size')} options={SIZES.map((s) => [s, s.replace('pt', ' pt')] as const)} none={usual('11 pt')} />}
            {!templated && <Choice label="Heading numbers" value={form.headings} onChange={put('headings')} options={HEADINGS} none="None" />}
            {!templated && <Choice label="Bulleted lists" value={form.bullet} onChange={put('bullet')} options={BULLETS} none="• Round, and others further in" />}
            {!templated && <Choice label="Main headings" value={form.chapters} onChange={put('chapters')} options={MAIN} none="Carry on down the page" />}
            {!templated && <Choice label="Columns" value={form.columns} onChange={put('columns')} options={COLUMNS} none="One" />}
            {!templated && <Choice label="Space between lines" value={form.leading} onChange={put('leading')} options={LINES} none={usual('Single')} />}
            {!templated && <Choice label="Between paragraphs" value={form.indent} onChange={put('indent')} options={STARTS} none="A space" />}
            {!templated && (
              <div className="flex flex-col self-end">
                <Tick label="Line under each main heading" on={form.ruled !== ''} onChange={(on) => put('ruled')(on ? 'true' : '')} />
                <Tick label="Captions of tables above them" on={form.captionsAbove !== ''} onChange={(on) => put('captionsAbove')(on ? 'true' : '')} />
                <Tick label="Line up both edges of the text" on={form.justify !== ''} onChange={(on) => put('justify')(on ? 'true' : '')} />
                <Tick label="Break long words at the ends of lines" on={breaksWords(form)} onChange={(on) => put('hyphenate')(on === (form.justify !== '') ? '' : String(on))} />
                {counted}
              </div>
            )}
          </div>
          <p className="mt-3 text-sm text-muted">{templated ? 'The title comes from the words in the template’s title slot. For paper, margins, fonts, text size and page numbers, choose Template.' : <>The title is what PDF readers and screen readers announce, and {expert ? 'PDF/UA-1 export' : 'an accessible PDF'} needs one.</>}</p>
          {templated ? (
            <div className="mt-5 grid gap-4 border-t border-divider pt-4 sm:grid-cols-2">
              <AcrossPages form={form} put={put} running={running} />
              <RoundPages form={form} put={put} running={running} />
              <PageColour form={form} put={put} />
              <div className="flex flex-col self-end">{counted}</div>
              {pickPicture && <BehindPages form={form} put={put} running={running} pick={pick} />}
            </div>
          ) : (
            <EveryPage form={form} put={put} running={running} design={design} expert={expert} pick={pickPicture && pick} />
          )}
        </div>
      </DialogBody>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
