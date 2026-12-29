// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What was copied from a web page, an email, a word processor or Quoin
// itself, read into the few kinds of block and mark the writing has (issue
// #206). Fonts, colours and sizes stay behind: the document has its own.
// Only a colour, a size or a language given to words in Quoin comes along (issues #281, #475 and #497).
// The shell writes these as Typst (src-tauri/src/clip.rs).

import type { Entry, Side } from './model.ts';
import { shareOf } from './sizes.ts';

export type RichMark = 'strong' | 'emph' | 'underline' | 'strike' | 'highlight' | 'super' | 'sub' | 'code';

export type RichRun =
  | { text: string; marks?: RichMark[]; link?: string; colour?: string; /** In hundredths of that around it. */ size?: number; /** The code of the language they say they are in (issue #497). */ language?: string }
  /** `shown` is how it read, for a document that does not have what it points at. */
  | { reference: string; words?: string; /** How a citation reads, when not as its style has it, or a cross-reference that says the page. */ form?: 'year' | 'prose' | 'page'; shown: string }
  | { math: string }
  | { footnote: string }
  /** A mark for the index or the glossary (issue #307). */
  | { entry: Entry }
  | { break: true };

export type Rich =
  | { type: 'paragraph'; runs: RichRun[] }
  | { type: 'heading'; level: number; runs: RichRun[] }
  | { type: 'list'; start?: number; items: Rich[][] }
  | { type: 'quote'; blocks: Rich[] }
  /** Paragraphs in the middle or on the right (issue #226). */
  | { type: 'aligned'; side: Side; blocks: Rich[] }
  | { type: 'code'; text: string }
  | { type: 'table'; header: number; rows: RichCell[][] }
  | { type: 'rule' };

export interface RichCell {
  blocks: Rich[];
  columns: number;
  rows: number;
}

/** An item on its own, with how deep it is, before the lists are put together. */
interface Item {
  type: 'item';
  level: number;
  numbered: boolean;
  runs: RichRun[];
}

/** More than this is not read, so that a whole site copied by mistake does not stop the window. */
const MOST = 4_000_000;

const SKIPPED = new Set(['SCRIPT', 'STYLE', 'HEAD', 'META', 'TITLE', 'LINK', 'NOSCRIPT', 'TEMPLATE', 'BUTTON', 'SVG', 'IFRAME', 'OBJECT', 'SELECT', 'TEXTAREA', 'INPUT']);
const BLOCKS = new Set(['P', 'DIV', 'SECTION', 'ARTICLE', 'ASIDE', 'HEADER', 'FOOTER', 'MAIN', 'NAV', 'ADDRESS', 'FIGURE', 'FIGCAPTION', 'DL', 'DT', 'DD', 'FORM', 'FIELDSET', 'DETAILS', 'SUMMARY', 'CENTER', 'CAPTION', 'TR', 'TD', 'TH', 'LI']);
const MARKS: Record<string, RichMark> = { B: 'strong', STRONG: 'strong', I: 'emph', EM: 'emph', CITE: 'emph', DFN: 'emph', VAR: 'emph', U: 'underline', INS: 'underline', S: 'strike', STRIKE: 'strike', DEL: 'strike', MARK: 'highlight', SUP: 'super', SUB: 'sub', CODE: 'code', KBD: 'code', SAMP: 'code', TT: 'code' };

interface Around {
  marks: ReadonlySet<RichMark>;
  link?: string;
  /** The colour the words were given in Quoin, as `#rrggbb`. */
  colour?: string;
  /** The size they were given there, in hundredths of that around them. */
  size?: number;
  /** The language they were said to be in there. */
  language?: string;
  /** In a heading, whose words are bold already. */
  heading?: boolean;
  /** The side its paragraphs are set to, where they can keep it. */
  side?: Side | undefined;
  /** The document runs from the right, where lines start of themselves. */
  fromRight?: boolean;
  /** In a cell or an item, where a heading is only bold words and a table only its words. */
  small?: boolean;
}

/** Whether a word processor highlighted what is in `el`. A pale or grey ground is only how a page looks. */
function isHighlighted(el: HTMLElement): boolean {
  if (/mso-highlight/i.test(el.getAttribute('style') ?? '')) return true;
  const rgb = el.tagName === 'SPAN' && /^rgba?\((\d+), (\d+), (\d+)/.exec(el.style.backgroundColor);
  if (!rgb) return false;
  const parts = rgb.slice(1).map(Number);
  return Math.max(...parts) - Math.min(...parts) >= 90;
}

/** The colour given in Quoin to what is in `el`. */
function colourOf(el: HTMLElement): string | undefined {
  const rgb = el.classList.contains('q-dress-text') && /^rgb\((\d+), (\d+), (\d+)\)$/.exec(el.style.color);
  return rgb ? `#${rgb.slice(1).map((n) => Number(n).toString(16).padStart(2, '0')).join('')}` : undefined;
}

/** The size given in Quoin to what is in `el`. */
function sizeOf(el: HTMLElement): number | undefined {
  const share = el.classList.contains('q-dress-text') ? shareOf(el.style.fontSize) : 100;
  return share === 100 ? undefined : share;
}

/** The language said in Quoin of what is in `el`. Word says one of all it copies. */
function languageOf(el: HTMLElement): string | undefined {
  return (el.classList.contains('q-dress-text') && el.lang) || undefined;
}

/** The marks on what is in `el`, its own style before its tag. */
function marksOf(el: HTMLElement, around: Around): ReadonlySet<RichMark> {
  const marks = new Set(around.marks);
  const tag = MARKS[el.tagName];
  if (tag) marks.add(tag);
  const { fontWeight, fontStyle, verticalAlign } = el.style;
  if (fontWeight) marks[/^(bold|bolder|[6-9]00)$/.test(fontWeight) ? 'add' : 'delete']('strong');
  if (fontStyle) marks[/^(italic|oblique)/.test(fontStyle) ? 'add' : 'delete']('emph');
  const line = el.style.textDecorationLine || el.style.textDecoration;
  if (/underline/.test(line)) marks.add('underline');
  if (/line-through/.test(line)) marks.add('strike');
  if (isHighlighted(el)) marks.add('highlight');
  if (verticalAlign === 'super' || verticalAlign === 'sub') marks.add(verticalAlign);
  if (around.heading) marks.delete('strong');
  // Links look underlined where they come from, not here.
  if (around.link || el.tagName === 'A') marks.delete('underline');
  return marks;
}

/** The side `el` sets its words to, from its own style, or from around it. */
function sideOf(el: HTMLElement, around: Around): Around['side'] {
  if (around.small) return undefined;
  const far = around.fromRight ? 'left' : 'right';
  if (el.classList.contains('q-side')) return el.classList.contains('q-side-center') ? 'center' : el.classList.contains(`q-side-${far}`) ? far : undefined;
  const set = el.style.textAlign || el.getAttribute('align') || (el.tagName === 'CENTER' ? 'center' : '');
  if (!set) return around.side;
  return /center$/i.test(set) ? 'center' : [far, 'end'].includes(set.toLowerCase()) ? far : undefined;
}

/** The mark in a copy, which anybody could have written. */
function entryIn(json: string): Entry | null {
  try {
    const e = JSON.parse(json) as Record<string, unknown> | null;
    const words = (...of: unknown[]) => of.every((w) => typeof w === 'string');
    if (e?.['type'] === 'index' && words(e['word'], e['under'] ?? '')) return { type: 'index', word: e['word'] as string, ...(e['under'] ? { under: e['under'] as string } : {}) };
    if (e?.['type'] === 'glossary' && words(e['word'], e['meaning'])) return { type: 'glossary', word: e['word'] as string, meaning: e['meaning'] as string };
  } catch {
    // Not one of Quoin's.
  }
  return null;
}

class Reader {
  blocks: (Rich | Item)[] = [];
  runs: RichRun[] = [];

  /** Ends the paragraph being read, as `made` of its words. */
  flush(made: (runs: RichRun[]) => Rich | Item = (runs) => ({ type: 'paragraph', runs }), side?: Side) {
    const runs = trimmed(this.runs);
    this.runs = [];
    if (runs.length === 0) return;
    const block = made(runs);
    const last = this.blocks.at(-1);
    if (!side) this.blocks.push(block);
    else if (last?.type === 'aligned' && last.side === side) last.blocks.push(block as Rich);
    else this.blocks.push({ type: 'aligned', side, blocks: [block as Rich] });
  }

  text(words: string, { marks, link, colour, size, language }: Around) {
    if (!words) return;
    const last = this.runs.at(-1);
    const all = [...marks];
    if (last && 'text' in last && last.link === link && last.colour === colour && last.size === size && last.language === language && all.length === (last.marks?.length ?? 0) && all.every((m) => last.marks!.includes(m))) last.text += words;
    else this.runs.push({ text: words, ...(all.length > 0 ? { marks: all } : {}), ...(link ? { link } : {}), ...(colour ? { colour } : {}), ...(size ? { size } : {}), ...(language ? { language } : {}) });
  }

  /** One of Quoin's own chips, which stand in a line for what is not plain words. */
  chip(el: HTMLElement, around: Around) {
    const shown = el.textContent ?? '';
    const { target, words, entry, form } = el.dataset;
    const is = (kind: string) => el.classList.contains(`q-chip-${kind}`);
    if (target) this.runs.push({ reference: target, ...(words ? { words } : {}), ...(form === 'year' || form === 'prose' || form === 'page' ? { form } : {}), shown });
    else if (el.classList.contains('q-code-lines') && !around.small) {
      this.flush();
      this.blocks.push({ type: 'code', text: shown });
    } else if (is('raw')) this.text(shown, { ...around, marks: new Set([...around.marks, 'code']) });
    else if (is('link')) this.text(shown, { ...around, link: shown });
    else if (is('math')) this.runs.push({ math: shown });
    else if (is('linebreak')) this.runs.push({ break: true });
    else if (is('footnote') && words) this.runs.push({ footnote: words });
    else if (is('entry')) {
      const read = entry && entryIn(entry);
      if (read) this.runs.push({ entry: read });
    } else if (is('data') || is('fixed-text')) this.text(shown, around);
  }

  within(node: Node, around: Around) {
    for (const child of node.childNodes) this.read(child, around);
  }

  read(node: Node, around: Around) {
    if (node.nodeType === Node.TEXT_NODE) return this.text(spaced(node.textContent ?? ''), around);
    // By its nature and not its class: this document is another than the window's.
    if (node.nodeType !== Node.ELEMENT_NODE) return;
    const el = node as HTMLElement;
    const tag = el.tagName.toUpperCase();
    const style = el.getAttribute('style') ?? '';
    if (SKIPPED.has(tag) || el.style?.display === 'none' || /mso-list:\s*ignore/i.test(style)) return;
    if (el.classList.contains('q-chip')) return this.chip(el, around);
    // What Quoin says about the writing, such as the name of a frame, is not in it.
    if (el.getAttribute('contenteditable') === 'false' && /(^| )q-/.test(el.className)) return;
    if (tag === 'BR') return void this.runs.push({ break: true });
    if (tag === 'HR') {
      this.flush();
      if (!around.small) this.blocks.push({ type: 'rule' });
      return;
    }
    const inner: Around = { ...around, marks: marksOf(el, around) };
    const colour = colourOf(el);
    if (colour) inner.colour = colour;
    const size = sizeOf(el);
    if (size) inner.size = size;
    const language = languageOf(el);
    if (language) inner.language = language;
    const url = tag === 'A' ? el.getAttribute('href') : el.dataset['url'];
    if (url && /^(https?:\/\/|mailto:)./i.test(url)) inner.link = url;
    const own = (more: Partial<Around> = {}) => {
      const reader = new Reader();
      reader.within(el, { ...inner, ...more });
      reader.flush();
      return reader.done();
    };
    if (/^H[1-6]$/.test(tag)) {
      this.flush();
      this.within(el, around.small ? { ...inner, marks: new Set([...inner.marks, 'strong']) } : { ...inner, heading: true, marks: new Set([...inner.marks].filter((m) => m !== 'strong')) });
      return this.flush(around.small ? undefined : (runs) => ({ type: 'heading', level: Number(tag[1]), runs }));
    }
    if (tag === 'PRE') {
      this.flush();
      el.querySelectorAll('br').forEach((br) => br.replaceWith('\n'));
      const text = (el.textContent ?? '').replace(/^\n|\s+$/g, '');
      if (text) this.blocks.push({ type: 'code', text });
      return;
    }
    if (tag === 'BLOCKQUOTE' || el.classList.contains('q-frame-quote')) {
      this.flush();
      const blocks = own();
      if (around.small) this.blocks.push(...blocks);
      else if (blocks.length > 0) this.blocks.push({ type: 'quote', blocks });
      return;
    }
    if (tag === 'UL' || tag === 'OL') {
      this.flush();
      const items: Rich[][] = [];
      for (const child of el.children) {
        const reader = new Reader();
        // An item to tick off, as Google Docs and GitHub write one.
        const box = child.matches('[role=checkbox]') ? child.getAttribute('aria-checked') === 'true' : child.querySelector<HTMLInputElement>(':scope > input[type=checkbox], :scope > p:first-child > input[type=checkbox], :scope > label:first-child > input[type=checkbox]')?.hasAttribute('checked');
        reader.read(child, { ...inner, small: true, side: undefined });
        reader.flush();
        const blocks = reader.done();
        const words = blocks[0];
        if (box !== undefined && words?.type === 'paragraph') {
          const sign = box ? '☑ ' : '☐ ';
          const first = words.runs[0];
          if (first && 'text' in first && !first.marks && !first.link && !first.colour && !first.size && !first.language) first.text = sign + first.text;
          else words.runs.unshift({ text: sign });
        }
        // A list straight inside a list belongs to the item before it.
        if (/^[UO]L$/.test(child.tagName) && items.length > 0) items.at(-1)!.push(...blocks);
        else if (blocks.length > 0) items.push(blocks);
      }
      const start = tag === 'OL' ? whole(el.getAttribute('start')) : undefined;
      if (items.length > 0) this.blocks.push({ type: 'list', ...(start === undefined ? {} : { start }), items });
      return;
    }
    if (tag === 'TABLE') {
      this.flush();
      const table = around.small || el.getAttribute('role') === 'presentation' ? null : tableOf(el, inner);
      const caption = table ? el.querySelector(':scope > caption') : null;
      if (caption) {
        this.within(caption, inner);
        this.flush();
      }
      if (table) this.blocks.push(table);
      else this.within(el, inner);
      return this.flush();
    }
    // Word writes a list as paragraphs that say how deep they are, with the
    // bullet or number as text; Quoin draws its items the same way.
    const word = wordItem(el, style);
    if (word || el.classList.contains('q-item')) {
      this.flush();
      if (el.matches('.q-tick, .q-done')) this.text(el.matches('.q-done') ? '☑ ' : '☐ ', { marks: new Set() });
      this.within(el, inner);
      const { level, numbered } = word ?? { level: Number(el.dataset['depth'] ?? 0), numbered: el.classList.contains('q-enum') || el.classList.contains('q-term') };
      return this.flush((runs) => ({ type: 'item', level, numbered, runs: word?.left ? without(runs, word.left) : runs }));
    }
    const block = BLOCKS.has(tag);
    if (block) {
      this.flush(undefined, around.side);
      inner.side = sideOf(el, around);
    }
    this.within(el, inner);
    if (block) this.flush(undefined, inner.side);
  }

  /** What was read, with each run of items put together as a list. */
  done(): Rich[] {
    const out: Rich[] = [];
    let items: Item[] = [];
    const close = () => {
      if (items.length > 0) out.push(...listed(items));
      items = [];
    };
    for (const b of this.blocks) {
      if (b.type === 'item') items.push(b);
      else {
        close();
        out.push(b);
      }
    }
    close();
    return out;
  }
}

/** A number or letter, or one of the bullets Word uses, before the wide space Word puts after it. */
const MARKER = /^\s*(\(?(?:\d+|[a-z]{1,5})[.)]|[·•o§▪\uf000-\uf0ff-])[ \u00a0]*\u00a0[ \u00a0]*/i;
const isNumber = (marker: string) => /^\(?(\d+|[a-z]{1,5})[.)]/i.test(marker);

/**
 * What Word says of an item. WebKit takes Word's own styles out of what is
 * copied, and leaves the class, the indent and the marker among the words:
 * `left` is as much of the text as the marker takes.
 */
function wordItem(el: HTMLElement, style: string): { level: number; numbered: boolean; left?: number } | null {
  const level = /mso-list:[^;]*level(\d+)/i.exec(style)?.[1];
  if (level !== undefined) {
    // An entry of a bibliography is in a list that shows no sign: its words are a paragraph.
    const sign = el.querySelector('[style*="ignore" i]')?.textContent?.trim();
    return sign ? { level: Number(level) - 1, numbered: isNumber(sign) } : null;
  }
  if (!/(^| )MsoList/.test(el.className)) return null;
  const marker = MARKER.exec(el.textContent ?? '');
  if (!marker) return null;
  const indent = /^([\d.]+)(pt|px|in|cm)$/.exec(el.style.marginLeft);
  // Word moves each level in by half an inch.
  const inches = indent ? Number(indent[1]) / { pt: 72, px: 96, in: 1, cm: 2.54 }[indent[2] as 'pt' | 'px' | 'in' | 'cm'] : 0;
  return { level: Math.max(0, Math.round(inches * 2) - 1), numbered: isNumber(marker[1]!), left: spaced(marker[0]).trim().length };
}

/** Runs less their first `left` characters, and the space after those. */
function without(runs: RichRun[], left: number): RichRun[] {
  const out = [...runs];
  while (left > 0 && out[0] && 'text' in out[0]) {
    const run = out[0];
    const cut = Math.min(left, run.text.length);
    left -= cut;
    if (cut === run.text.length) out.shift();
    else out[0] = { ...run, text: run.text.slice(cut) };
  }
  return trimmed(out);
}

/** Items one after another as lists, the deeper ones inside the item above them. */
function listed(items: Item[]): Rich[] {
  const top = Math.min(...items.map((i) => i.level));
  const out: Extract<Rich, { type: 'list' }>[] = [];
  let i = 0;
  while (i < items.length) {
    const item = items[i]!;
    let end = i + 1;
    while (end < items.length && items[end]!.level > top) end++;
    if (item.level > top) {
      // The first is deeper than those after it, so it has none to go in.
      out.push(...(listed(items.slice(i, end)) as typeof out));
    } else {
      const blocks: Rich[] = [{ type: 'paragraph', runs: item.runs }, ...(end > i + 1 ? listed(items.slice(i + 1, end)) : [])];
      const last = out.at(-1);
      if (last && (last.start !== undefined) === item.numbered) last.items.push(blocks);
      else out.push({ type: 'list', ...(item.numbered ? { start: 1 } : {}), items: [blocks] });
    }
    i = end;
  }
  return out;
}

function tableOf(el: HTMLElement, around: Around): Rich | null {
  const cell = (c: HTMLElement): RichCell => {
    const reader = new Reader();
    const header = c.tagName === 'TH';
    reader.within(c, { ...around, marks: marksOf(c, around), small: true, side: undefined, heading: header });
    reader.flush();
    const span = (name: string) => Math.max(1, whole(c.getAttribute(name)));
    return { blocks: reader.done(), columns: span('colspan'), rows: span('rowspan') };
  };
  const rows: { cells: RichCell[]; header: boolean }[] = [];
  for (const tr of el.querySelectorAll('tr')) {
    if (tr.closest('table') !== el) continue;
    const cells = [...tr.children].filter((c) => /^T[DH]$/.test(c.tagName)) as HTMLElement[];
    if (cells.length > 0) rows.push({ cells: cells.map(cell), header: tr.parentElement?.tagName === 'THEAD' || cells.every((c) => c.tagName === 'TH') });
  }
  // One cell is a box round some writing, not a table.
  if (rows.length === 0 || (rows.length === 1 && rows[0]!.cells.length === 1)) return null;
  const below = rows.findIndex((r) => !r.header);
  return { type: 'table', header: below < 0 ? 0 : below, rows: rows.map((r) => r.cells) };
}

/** A whole number from an attribute, and 1 for anything else. */
const whole = (value: string | null) => (value !== null && /^\d{1,9}$/.test(value.trim()) ? Number(value) : 1);

/** Line ends in HTML are spaces, and so are the fixed ones programs put beside a space or at an end. */
const spaced = (text: string) => text.replace(/[ \t\r\n\u00a0]*[ \t\r\n][ \t\r\n\u00a0]*|^\u00a0+|\u00a0+$/g, ' ');

/** Runs with no space or line break at either end; none when they say nothing. */
function trimmed(runs: RichRun[]): RichRun[] {
  const out = runs.map((r) => ({ ...r }));
  const blank = (r: RichRun | undefined) => r !== undefined && ('break' in r || ('text' in r && r.text.trim() === ''));
  while (blank(out[0])) out.shift();
  while (blank(out.at(-1))) out.pop();
  const [first, last] = [out[0], out.at(-1)];
  if (first && 'text' in first) first.text = first.text.replace(/^ +/, '');
  if (last && 'text' in last) last.text = last.text.replace(/ +$/, '');
  return out;
}

/**
 * How Word (`_ftn1`, `_edn1`), LibreOffice (`sdfootnote1sym`) and Google Docs
 * (`ftnt1`) point from a number in the text to its note, and back.
 */
const TO_NOTE = /#(?:_((?:ftn|edn)\d+)|sd((?:foot|end)note\d+)sym|(ftnt\d+))$/;
const TO_NUMBER = /#(?:_(ftn|edn)ref(\d+)|sd((?:foot|end)note\d+)anc|(ftnt)_ref(\d+))$/;

/** Puts each note where its number is, as Quoin copies its own, and takes it out of the foot of the page. */
function placeNotes(body: HTMLElement) {
  const notes = new Map<string, { words: string; holder: Element }>();
  const placed = new Set<Element>();
  const anchors = [...body.querySelectorAll('a')];
  // By where it leads, or by its own name: WebKit leaves out links to the same page.
  const key = (a: HTMLElement, leads: RegExp, named: RegExp) => (leads.exec(a.getAttribute('href') ?? '') ?? named.exec(`#${a.getAttribute('name') || a.id}`))?.slice(1).join('');
  for (const a of anchors) {
    const back = key(a, TO_NUMBER, TO_NOTE);
    // Word and LibreOffice put a note of any length in a box of its own.
    const holder = a.closest('div[id^="ftn"], div[id^="edn"], div[id^="sdfootnote"], div[id^="sdendnote"]') ?? a.closest('p, li, div');
    if (!back || !holder || notes.has(back)) continue;
    a.dataset['back'] = '';
    const copy = holder.cloneNode(true) as Element;
    copy.querySelector('[data-back]')?.remove();
    delete a.dataset['back'];
    const paragraphs = copy.querySelectorAll('p');
    notes.set(back, { words: spaced((paragraphs.length > 0 ? [...paragraphs] : [copy]).map((part) => part.textContent ?? '').join(' ')).trim(), holder });
  }
  for (const a of anchors) {
    const to = key(a, TO_NOTE, TO_NUMBER);
    const note = to ? notes.get(to) : undefined;
    if (!note?.words) continue;
    placed.add(note.holder);
    const chip = body.ownerDocument.createElement('span');
    chip.className = 'q-chip q-chip-footnote';
    chip.dataset['words'] = note.words;
    // LibreOffice and Google Docs raise the number from outside the link.
    const raised = a.parentElement;
    (raised?.tagName === 'SUP' && raised.childNodes.length === 1 ? raised : a).replaceWith(chip);
  }
  // One whose number was not copied stays, as a paragraph with its number.
  for (const { holder } of notes.values()) {
    if (!placed.has(holder)) continue;
    // The short line over the first of them.
    let first = holder;
    while (!first.previousElementSibling && first.parentElement && first.parentElement !== body) first = first.parentElement;
    if (first.previousElementSibling?.tagName === 'HR') first.previousElementSibling.remove();
    holder.remove();
  }
}

/** Whether these are only paragraphs of plain words, which the shell pastes better from the plain text. */
const isPlain = (blocks: Rich[]) => blocks.every((b) => b.type === 'paragraph' && b.runs.every((r) => 'text' in r && !r.marks && !r.link && !r.colour && !r.size && !r.language));

/** `blocks` as paragraphs, lists and tables of plain words, for a paste as plain text. */
function unmarked(blocks: Rich[]): Rich[] {
  const words = (runs: RichRun[]): RichRun[] => {
    const out: RichRun[] = [];
    for (const r of runs) {
      const last = out.at(-1);
      if (!('text' in r)) out.push(r);
      else if (last && 'text' in last) last.text += r.text;
      else out.push({ text: r.text });
    }
    return out;
  };
  return blocks.flatMap((b): Rich[] => {
    switch (b.type) {
      case 'paragraph':
      case 'heading':
        return [{ type: 'paragraph', runs: words(b.runs) }];
      case 'quote':
      case 'aligned':
        return unmarked(b.blocks);
      case 'list':
        return [{ ...b, items: b.items.map(unmarked) }];
      case 'table':
        return [{ ...b, rows: b.rows.map((r) => r.map((c) => ({ ...c, blocks: unmarked(c.blocks) }))) }];
      case 'code':
        return [b];
      case 'rule':
        return [];
    }
  });
}

/** What was read of some copied HTML. */
export interface Copied {
  /** Null when it has no formatting the writing keeps. */
  blocks: Rich[] | null;
  /** How many pictures were with the words. They are not in `blocks`. */
  pictures: number;
  /** The number of a copy made in Quoin, which may know more of it. */
  id: string | null;
}

/** Whether an `img` is there to be seen, and not to count who opened an email. */
const isSeen = (img: Element) => !['width', 'height'].some((d) => /^[01](px)?$/.test(img.getAttribute(d) ?? ''));

/** What is in some copied HTML; with `plain`, only how its words are set out. */
export function readCopied(html: string, plain = false, fromRight = false): Copied {
  const id = /<[^>]*\sdata-quoin="([\w-]{1,40})"/.exec(html)?.[1] ?? null;
  // The pictures in it, which can be large, are only counted.
  html = html.replace(/(<img[^>]*\ssrc=")data:[^"]*"/gi, '$1data:,"');
  if (!html || html.length > MOST) return { blocks: null, pictures: 0, id };
  // Parsed in a document of its own: nothing in it runs or is fetched.
  const { body } = new DOMParser().parseFromString(html, 'text/html');
  const pictures = [...body.querySelectorAll('img')].filter(isSeen).length;
  // Quoin puts its own words on the clipboard with an empty line between paragraphs.
  const several = body.querySelectorAll('p').length > 1 && !body.querySelector('.q-block');
  if (plain && !several && !body.querySelector('li')) return { blocks: null, pictures, id };
  placeNotes(body);
  const reader = new Reader();
  reader.within(body, { marks: new Set(), fromRight });
  reader.flush();
  const blocks = reader.done();
  if (plain) return { blocks: body.querySelector('.q-block') ? null : unmarked(blocks), pictures, id };
  return { blocks: isPlain(blocks) && (!several || blocks.length < 2) ? null : blocks, pictures, id };
}

/** The formatted blocks in some copied HTML, or null when it has no formatting the writing keeps. */
export const readClipboard = (html: string): Rich[] | null => readCopied(html).blocks;
