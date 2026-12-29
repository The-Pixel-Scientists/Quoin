// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What was copied from a web page, an email, a word processor or Quoin
// itself, read into the few kinds of block and mark the writing has (issue
// #206). Fonts and sizes stay behind: the document has its own. Only a size, a
// colour or a language given to words in Quoin comes along (issues #281, #475
// and #497), and from Word the colour of words that have one of their own (#555).
// The shell writes these as Typst (src-tauri/src/clip.rs).

import type { Entry, Side } from './model.ts';
import { bytesOf, isAsWide, paired, rtfPictures } from './rtfPictures.ts';
import { shareOf } from './sizes.ts';

export type RichMark = 'strong' | 'emph' | 'underline' | 'strike' | 'highlight' | 'super' | 'sub' | 'code';

export type RichRun =
  | { text: string; marks?: RichMark[]; link?: string; colour?: string; /** In hundredths of that around it. */ size?: number; /** The code of the language they say they are in (issue #497). */ language?: string }
  /** `shown` is how it read, for a document that does not have what it points at. */
  | { reference: string; words?: string; /** How a citation reads, when not as its style has it, or a cross-reference that says the page. */ form?: 'year' | 'prose' | 'page'; shown: string }
  | { math: string }
  /** An equation from elsewhere (issue #568): its LaTeX, its MathML or Word's own form of it, for the shell to read. */
  | { equation: { tex?: string; xml?: string }; /** On a line of its own. */ block: boolean; shown: string }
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
  | { type: 'table'; header: number; rows: RichCell[][]; caption?: RichRun[] }
  /** `path` is where the document has it: what is read has only its number among the files (issue #555). */
  | { type: 'picture'; path: string; file?: number; alt: string; /** In centimetres. */ width?: number; side?: Side; caption?: RichRun[] }
  /** The document's own table of contents, or its list of pictures or tables. */
  | { type: 'contents'; of: 'headings' | 'pictures' | 'tables'; title?: string }
  | { type: 'rule' };

export interface RichCell {
  blocks: Rich[];
  columns: number;
  rows: number;
  /** The side that all of it is set to. */
  side?: Side;
}

/** An item on its own, with how deep it is, before the lists are put together. */
interface Item {
  type: 'item';
  level: number;
  numbered: boolean;
  /** Its number, where that is known. */
  number?: number;
  runs: RichRun[];
}

/** The words over or under a table or picture, before they go with it. */
interface Caption {
  type: 'caption';
  runs: RichRun[];
  /** Word wrote its number, whatever the language calls it. */
  word?: boolean;
}

type Piece = Rich | Item | Caption;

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
  /** It was copied from Word, whose own names for things tell what they are. */
  word?: boolean;
}

/** Whether a word processor highlighted what is in `el`. A pale or grey ground is only how a page looks. */
function isHighlighted(el: HTMLElement): boolean {
  if (/mso-highlight/i.test(el.getAttribute('style') ?? '')) return true;
  const rgb = el.tagName === 'SPAN' && /^rgba?\((\d+), (\d+), (\d+)/.exec(el.style.backgroundColor);
  if (!rgb) return false;
  const parts = rgb.slice(1).map(Number);
  return Math.max(...parts) - Math.min(...parts) >= 90;
}

/** The colour given in Quoin or Word to what is in `el`. */
function colourOf(el: HTMLElement, around: Around): string | undefined {
  const own = el.classList.contains('q-dress-text');
  const word = around.word && !around.heading && !around.link && !/^(A|H[1-6])$/.test(el.tagName) && el.style.color !== '';
  if (!own && !word) return around.colour;
  const rgb = /^rgb\((\d+), (\d+), (\d+)\)$/.exec(el.style.color)?.slice(1).map(Number);
  // Black, white and grey words from Word are as the document has its own.
  if (!rgb || (!own && Math.max(...rgb) - Math.min(...rgb) < 40)) return own ? around.colour : undefined;
  return `#${rgb.map((n) => n.toString(16).padStart(2, '0')).join('')}`;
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
  const set = saidSide(el);
  if (!set) return around.side;
  return /center$/i.test(set) ? 'center' : [far, 'end'].includes(set.toLowerCase()) ? far : undefined;
}

const saidSide = (el: HTMLElement) => el.style.textAlign || el.getAttribute('align') || (el.tagName === 'CENTER' ? 'center' : '');

/** The side of a cell: its own, unless all its paragraphs have another. */
function cellSide(c: HTMLElement): Side | undefined {
  const paragraphs = [...c.querySelectorAll<HTMLElement>('p, div')].filter((p) => p.textContent?.trim());
  const [first, ...others] = paragraphs.map((p) => saidSide(p).toLowerCase());
  const set = (first && others.every((o) => o === first) ? first : saidSide(c)).toLowerCase();
  return /center$/.test(set) ? 'center' : set === 'right' || set === 'end' ? 'right' : undefined;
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

const OFFICE = 'http://schemas.openxmlformats.org/officeDocument/2006/math';

type Equation = Extract<RichRun, { equation: object }>;

/** What pages put round an equation: KaTeX, MathJax and Wikipedia, each with the MathML in it beside what they draw. */
const DRAWN = '.katex, mjx-container, .MathJax, .mwe-math-element';
const APART = '.katex-display, .MathJax_Display, .MathJax_SVG_Display, .mwe-math-mathml-display, .mwe-math-fallback-image-display';

/** The equation that `el` is, once, though a page may have it in three forms. */
function equationIn(el: HTMLElement): Equation | null {
  const word = el.getAttribute('data-equation');
  if (word) return { equation: { xml: word }, block: el.getAttribute('data-block') === 'true', shown: '' };
  const drawn = el.matches(DRAWN);
  const math = el.tagName.toLowerCase() === 'math' ? el : drawn ? el.querySelector('math') : null;
  const picture = drawn ? el.querySelector('img[alt]') : null;
  if (!math && !picture) return null;
  const written = math?.querySelector('annotation[encoding="application/x-tex"], annotation[encoding="application/x-latex"], annotation[encoding="TeX"], annotation[encoding="LaTeX"]')?.textContent;
  const tex = (written ?? math?.getAttribute('alttext') ?? picture?.getAttribute('alt') ?? '').trim();
  const block = math?.getAttribute('display') === 'block' || el.getAttribute('display') === 'true' || el.closest(APART) !== null || el.querySelector(APART) !== null;
  return { equation: { ...(tex ? { tex } : {}), ...(math ? { xml: new XMLSerializer().serializeToString(math) } : {}) }, block, shown: tex || (math?.textContent ?? '') };
}

/** One of Word's equations from a comment in its HTML, where its elements stand among those for how it looks. */
function ofWord(html: string): string {
  // As elements of HTML they would lose their capitals, and those with nothing in them their ends.
  const named = html.replace(/<m:(\w+)([^>]*?)\/>/g, '<q-m data-m="$1"$2></q-m>').replace(/<m:(\w+)/g, '<q-m data-m="$1"').replace(/<\/m:\w+>/g, '</q-m>');
  const { body } = new DOMParser().parseFromString(named, 'text/html');
  const made = document.implementation.createDocument(OFFICE, 'm:oMathPara');
  const add = (el: HTMLElement, name: string, to: Element) => {
    const one = to.appendChild(made.createElementNS(OFFICE, `m:${name}`));
    const value = el.getAttribute('m:val');
    if (value !== null) one.setAttributeNS(OFFICE, 'm:val', value);
    if (name !== 'r') return copy(el, one);
    const looks = el.querySelector<HTMLElement>('[data-m=rPr]');
    looks?.remove();
    if (looks) add(looks, 'rPr', one);
    one.appendChild(made.createElementNS(OFFICE, 'm:t')).textContent = (el.textContent ?? '').replace(/\s*[\r\n]\s*/g, ' ');
  };
  const copy = (from: Element, to: Element) => {
    for (const child of from.children as unknown as HTMLElement[]) {
      const name = child.dataset['m'];
      if (name && name !== 'oMathPara') add(child, name, to);
      else copy(child, to);
    }
  };
  copy(body, made.documentElement);
  return made.documentElement.childElementCount > 0 ? new XMLSerializer().serializeToString(made) : '';
}

/** Puts Word's equations where a picture of each stands for programs that have none. */
function placeEquations(body: HTMLElement) {
  const walker = document.createTreeWalker(body, NodeFilter.SHOW_COMMENT);
  const comments: Comment[] = [];
  while (walker.nextNode()) comments.push(walker.currentNode as Comment);
  comments.forEach((comment, i) => {
    if (!/^\[if gte msEquation/i.test(comment.data)) return;
    const xml = ofWord(comment.data.replace(/^\[[^\]]*\]>|<!\[endif\]$/gi, ''));
    if (!xml) return;
    const equation = document.createElement('span');
    equation.dataset['equation'] = xml;
    equation.dataset['block'] = String(comment.data.includes('<m:oMathPara'));
    // The picture stands from the next one, which may be out of the words that hold this one, to its
    // own end. Word has more of the kind between them, some whole in one comment (issue #581).
    const from = comments[i + 1];
    if (from && /^\[if !msEquation/i.test(from.data)) {
      let open = 0;
      const to = comments.slice(i + 1).find((c) => {
        if (/^\[if/i.test(c.data) && !/\[endif\]$/i.test(c.data)) open++;
        else if (/^\[endif/i.test(c.data)) open--;
        return open === 0;
      });
      if (to && from.parentNode === to.parentNode) while (from.nextSibling && from.nextSibling !== to) from.nextSibling.remove();
    }
    comment.replaceWith(equation);
  });
}

class Reader {
  blocks: Piece[] = [];
  runs: RichRun[] = [];
  /** Pictures among the words being read, which go under them. */
  pictures: Rich[] = [];

  /** Ends the paragraph being read, as `made` of its words. */
  flush(made: (runs: RichRun[]) => Piece = (runs) => ({ type: 'paragraph', runs }), side?: Side) {
    const runs = trimmed(this.runs);
    this.runs = [];
    if (runs.length > 0) this.put(made(runs), side);
    this.blocks.push(...this.pictures);
    this.pictures = [];
  }

  put(block: Piece, side?: Side) {
    const last = this.blocks.at(-1);
    if (!side) this.blocks.push(block);
    else if (last?.type === 'aligned' && last.side === side) last.blocks.push(block as Rich);
    else this.blocks.push({ type: 'aligned', side, blocks: [block as Rich] });
  }

  text(words: string, { marks, link, colour, size, language }: Around) {
    const last = this.runs.at(-1);
    // One space is shown for two, though something stood between them that is left out.
    if (last && 'text' in last && last.text.endsWith(' ') && !marks.has('code')) words = words.replace(/^ /, '');
    if (!words) return;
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
    else if (is('math')) this.runs.push({ math: el.dataset['math'] ?? shown });
    else if (is('linebreak')) this.runs.push({ break: true });
    else if (is('footnote') && words) this.runs.push({ footnote: words });
    else if (is('entry')) {
      const read = entry && entryIn(entry);
      if (read) this.runs.push({ entry: read });
    } else if (is('data') || is('fixed-text')) this.text(shown, around);
  }

  /** A picture whose file came with the words, on a line of its own. */
  picture(el: HTMLElement, around: Around) {
    const file = el.dataset['file'];
    if (!file) return;
    const wide = widthOf(el);
    // The width of an A4 page's text is as wide as one goes.
    const width = wide > 0 && wide < 595 ? { width: Math.round((wide / 96) * 254) / 100 } : {};
    const made: Rich = { type: 'picture', path: '', file: Number(file), alt: altOf(el), ...width, ...(around.side ? { side: around.side } : {}) };
    if (trimmed(this.runs).length === 0) this.blocks.push(made);
    else this.pictures.push(made);
  }

  equation(found: Equation) {
    if (found.block) this.flush();
    this.runs.push(found);
    if (found.block) this.flush();
  }

  within(node: Node, around: Around) {
    for (const child of node.childNodes) this.read(child, around);
  }

  read(node: Node, around: Around) {
    if (node.nodeType === Node.TEXT_NODE) return this.text(spaced(node.textContent ?? ''), around);
    // By its nature and not its class: this document is another than the window's.
    if (node.nodeType !== Node.ELEMENT_NODE) return;
    const el = node as HTMLElement;
    const equation = equationIn(el);
    if (equation) return this.equation(equation);
    const tag = el.tagName.toUpperCase();
    const style = el.getAttribute('style') ?? '';
    if (SKIPPED.has(tag) || el.style?.display === 'none' || /mso-list:\s*ignore/i.test(style)) return;
    if (el.classList.contains('q-chip')) return this.chip(el, around);
    // A picture or chart copied in another of Quoin's documents.
    if (el.matches('.q-picture, .q-data')) return void el.querySelectorAll('img').forEach((img) => this.picture(img, around));
    // What Quoin says about the writing, such as the name of a frame, is not in it.
    if (el.getAttribute('contenteditable') === 'false' && /(^| )q-/.test(el.className)) return;
    if (tag === 'IMG') return this.picture(el, around);
    if (tag === 'BR') return void this.runs.push({ break: true });
    if (tag === 'HR') {
      this.flush();
      if (!around.small) this.blocks.push({ type: 'rule' });
      return;
    }
    const inner: Around = { ...around, marks: marksOf(el, around) };
    const colour = colourOf(el, around);
    if (colour) inner.colour = colour;
    else delete inner.colour;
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
    // Word's own list of the headings, or of its figures: Quoin writes those itself.
    if (around.word && !around.small && /(^| )Mso(Toc\d|TableofFigures)/i.test(el.className)) {
      this.flush();
      const of = /MsoToc\d/i.test(el.className) ? 'headings' : /^\s*table\b/i.test(el.textContent ?? '') ? 'tables' : 'pictures';
      const last = this.blocks.at(-1);
      if (last?.type !== 'contents' || last.of !== of) this.blocks.push({ type: 'contents', of });
      return;
    }
    if (around.word && !around.small && /(^| )MsoTocHeading/.test(el.className)) {
      this.flush();
      this.within(el, { ...inner, heading: true, marks: new Set() });
      return this.flush((runs) => ({ type: 'heading', level: 1, runs }));
    }
    const word = around.word && /(^| )MsoCaption/.test(el.className);
    if (word || tag === 'FIGCAPTION') {
      this.flush();
      this.within(el, { ...inner, side: undefined });
      return this.flush((runs) => ({ type: 'caption', runs, ...(word ? { word } : {}) }));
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
        this.flush((runs) => ({ type: 'caption', runs }));
      }
      if (table) this.blocks.push(table);
      else this.within(el, inner);
      return this.flush();
    }
    // Word writes a list as paragraphs that say how deep they are, with the
    // bullet or number as text; Quoin draws its items the same way.
    const item = wordItem(el, style);
    if (item || el.classList.contains('q-item')) {
      this.flush();
      if (el.matches('.q-tick, .q-done')) this.text(el.matches('.q-done') ? '☑ ' : '☐ ', { marks: new Set() });
      this.within(el, inner);
      const { level, numbered, number }: Omit<Item, 'type' | 'runs'> = item ?? { level: Number(el.dataset['depth'] ?? 0), numbered: el.classList.contains('q-enum') || el.classList.contains('q-term') };
      return this.flush((runs) => ({ type: 'item', level, numbered, ...(number === undefined ? {} : { number }), runs: item?.left ? without(runs, item.left) : runs }));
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
    for (const b of titled(captioned(this.blocks))) {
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

/** "Figure 2: " and the like in front of a caption, which Quoin counts itself. */
const COUNTED = /^\s*\p{L}+\.?[ \u00a0]\d+(?:[.\u2011-]\d+)*(?:\s*[:.\u2013\u2014-]\s*|\s+|$)/u;
const TYPED = /^\s*(?:fig(?:ure|\.)?|table|chart|map|image|photo)[ \u00a0]\d+(?:[.-]\d+)*\s*[:.\u2013\u2014-]/i;

const wordsOf = (runs: RichRun[]) => runs.map((r) => ('text' in r ? r.text : 'break' in r ? ' ' : '')).join('');

/** The pieces with each caption in the picture or table it is of. */
function captioned(pieces: Piece[]): Exclude<Piece, Caption>[] {
  const words = pieces.map((p) => {
    if (p.type === 'caption') return p.runs;
    const typed = p.type === 'aligned' && p.blocks.length === 1 ? p.blocks[0]! : p;
    return typed.type === 'paragraph' && TYPED.test(wordsOf(typed.runs)) ? typed.runs : null;
  });
  const taken = new Set<number>();
  const give = (to: Piece | undefined, at: number) => {
    const runs = words[at];
    if (!runs || taken.has(at) || (to?.type !== 'picture' && to?.type !== 'table') || to.caption) return;
    const from = pieces[at]!;
    const number = (from.type === 'caption' && from.word ? COUNTED : TYPED).exec(wordsOf(runs))?.[0].trim() ?? '';
    const caption = without(runs, number.length);
    taken.add(at);
    if (caption.length > 0) to.caption = caption;
    if (to.type === 'picture') delete to.side;
  };
  // Under a picture or over it, unless it says that it is of the table on its other side.
  const ofTable = (at: number, table: number) => pieces[table]?.type === 'table' && /^\s*tab/i.test(wordsOf(words[at] ?? []));
  pieces.forEach((p, i) => p.type === 'picture' && !ofTable(i + 1, i + 2) && give(p, i + 1));
  pieces.forEach((p, i) => p.type === 'picture' && !ofTable(i - 1, i - 2) && give(p, i - 1));
  // All tables have theirs on the side that the first has.
  const first = pieces.findIndex((p) => p.type === 'table');
  const above = words[first - 1] && !taken.has(first - 1);
  pieces.forEach((p, i) => p.type === 'table' && give(p, above ? i - 1 : i + 1));
  return pieces.filter((_, i) => !taken.has(i)).map((p) => (p.type === 'caption' ? { type: 'paragraph', runs: p.runs } : p));
}

/** The pieces with the heading over a table of contents as its title. */
function titled(pieces: Exclude<Piece, Caption>[]): Exclude<Piece, Caption>[] {
  const title = (p: Piece | undefined) => (p?.type === 'heading' || (p?.type === 'paragraph' && /^(table of )?contents$/i.test(wordsOf(p.runs))) ? wordsOf(p.runs) : null);
  return pieces.flatMap((p, i) => {
    if (title(p) !== null && pieces[i + 1]?.type === 'contents') return [];
    const over = p.type === 'contents' ? title(pieces[i - 1]) : null;
    return [over === null ? p : { ...p, title: over } as typeof p];
  });
}

/** A number or letter, or one of the bullets Word uses, before the wide space Word puts after it. */
const MARKER = /^\s*(\(?(?:\d+|[a-z]{1,5})[.)]|[·•o§▪\uf000-\uf0ff-])[ \u00a0]*\u00a0[ \u00a0]*/i;
const isNumber = (marker: string) => /^\(?(\d+|[a-z]{1,5})[.)]/i.test(marker);
/** The number that a marker is, unless it is a letter or a Roman one. */
const countOf = (marker: string) => {
  const digits = /^\(?(\d{1,6})[.)]$/.exec(marker)?.[1];
  return digits ? { number: Number(digits) } : {};
};

/**
 * What Word says of an item. WebKit takes Word's own styles out of what is
 * copied, and leaves the class, the indent and the marker among the words:
 * `left` is as much of the text as the marker takes.
 */
function wordItem(el: HTMLElement, style: string): { level: number; numbered: boolean; number?: number; left?: number } | null {
  const level = /mso-list:[^;]*level(\d+)/i.exec(style)?.[1];
  // "List Bullet 2" is a list of its own to Word, whose first level is further in.
  const named = Number(/(?:^| )MsoList(?:Bullet|Number)([2-5])/.exec(el.className)?.[1] ?? 1) - 1;
  if (level !== undefined) {
    // An entry of a bibliography is in a list that shows no sign: its words are a paragraph.
    const sign = el.querySelector('[style*="ignore" i]')?.textContent?.trim();
    return sign ? { level: Math.max(Number(level) - 1, named), numbered: isNumber(sign), ...countOf(sign) } : null;
  }
  if (!/(^| )MsoList/.test(el.className)) return null;
  const marker = MARKER.exec(el.textContent ?? '');
  if (!marker) return null;
  const indent = /^([\d.]+)(pt|px|in|cm)$/.exec(el.style.marginLeft);
  // Word moves each level in by half an inch.
  const inches = indent ? Number(indent[1]) / { pt: 72, px: 96, in: 1, cm: 2.54 }[indent[2] as 'pt' | 'px' | 'in' | 'cm'] : 0;
  return { level: Math.max(named, Math.round(inches * 2) - 1), numbered: isNumber(marker[1]!), ...countOf(marker[1]!), left: spaced(marker[0]).trim().length };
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
      else out.push({ type: 'list', ...(item.numbered ? { start: item.number ?? 1 } : {}), items: [blocks] });
    }
    i = end;
  }
  return out;
}

/** Whether all the words in a row are bold, and there are some that ask for nothing beside them. */
function isBold(cells: RichCell[]): boolean {
  const words = cells.filter((c) => c.blocks.length > 0);
  const strong = (r: RichRun) => 'break' in r || ('text' in r && (r.marks?.includes('strong') || r.text.trim() === ''));
  const asks = (c: RichCell) => c.blocks.some((b) => b.type === 'paragraph' && wordsOf(b.runs).trimEnd().endsWith(':'));
  return words.length > 0 && words.every((c) => c.blocks.every((b) => b.type === 'paragraph' && b.runs.every(strong))) && words.filter(asks).length * 2 < words.length;
}

function tableOf(el: HTMLElement, around: Around): Rich | null {
  const cell = (c: HTMLElement): RichCell => {
    const reader = new Reader();
    const header = c.tagName === 'TH';
    reader.within(c, { ...around, marks: marksOf(c, around), small: true, side: undefined, heading: header });
    reader.flush();
    const span = (name: string) => Math.max(1, whole(c.getAttribute(name)));
    const side = cellSide(c);
    return { blocks: reader.done(), columns: span('colspan'), rows: span('rowspan'), ...(side ? { side } : {}) };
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
  // One whose first row alone is bold has its headings there, whatever program it is from.
  const only = below === 0 && isBold(rows[0]!.cells) && rows.slice(1).some((r) => !isBold(r.cells));
  return { type: 'table', header: only ? 1 : below < 0 ? 0 : below, rows: rows.map((r) => r.cells) };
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
      case 'picture':
      case 'contents':
      case 'rule':
        return [];
    }
  });
}

/** What was read of some copied HTML. */
export interface Copied {
  /** Null when it has no formatting the writing keeps. */
  blocks: Rich[] | null;
  /** How many pictures were with the words and are not in `blocks`. */
  pictures: number;
  /** Those that are, by their number there (issue #555). */
  files: File[];
  /** It is from Word. */
  word: boolean;
  /** The number of a copy made in Quoin, which may know more of it. */
  id: string | null;
}

/** Whether an `img` is there to be seen, and not to count who opened an email or to draw an equation. */
const isSeen = (img: Element) => !img.closest(DRAWN) && !['width', 'height'].some((d) => /^[01](px)?$/.test(img.getAttribute(d) ?? ''));

/** How wide a picture is shown, in pixels, or 0. */
function widthOf(img: HTMLElement): number {
  const styled = /^([\d.]+)(px|pt|in|cm)$/.exec(img.style.width);
  if (styled) return Number(styled[1]) * { px: 1, pt: 96 / 72, in: 96, cm: 96 / 2.54 }[styled[2] as 'px' | 'pt' | 'in' | 'cm'];
  return Number(/^(\d+)(px)?$/.exec(img.getAttribute('width') ?? '')?.[1] ?? 0);
}

/** What a picture shows, in the words of who put it there. Word makes some up, and says so. */
function altOf(img: HTMLElement): string {
  const alt = (img.getAttribute('alt') ?? '').replace(/\s+/g, ' ').trim();
  return /AI-generated content may be incorrect|^(picture|image|graphic) ?\d*$|\.(png|jpe?g|gif|bmp|tiff?|webp|svg)$/i.test(alt) ? '' : alt;
}

/** How the file of each kind of picture starts, with a dot for any letter. */
const STARTS: [RegExp, type: string, ending: string][] = [
  [/^\x89PNG/, 'image/png', 'png'],
  [/^\xff\xd8\xff/, 'image/jpeg', 'jpg'],
  [/^GIF8/, 'image/gif', 'gif'],
  [/^RIFF[^]{4}WEBP/, 'image/webp', 'webp'],
];
/** The most of one picture, as letters in the address that holds it. */
const MOST_PICTURE = 40_000_000;

/**
 * A picture as a file, named for what is in it. Browsers and Word say that
 * many a JPEG is a PNG, and Typst goes by the name (issue #580).
 */
function fileOf(bytes: Uint8Array<ArrayBuffer>): File | null {
  const start = String.fromCharCode(...bytes.subarray(0, 12));
  const kind = STARTS.find(([sign]) => sign.test(start));
  return kind ? new File([bytes], `picture.${kind[2]}`, { type: kind[1] }) : null;
}

/** A picture written into its own address, as a file. */
function fileIn(address: string | undefined): File | null {
  const read = address && address.length <= MOST_PICTURE ? /^data:image\/[\w.+-]+;base64,/i.exec(address) : null;
  if (!read) return null;
  try {
    return fileOf(Uint8Array.from(atob(address!.slice(read[0].length).replace(/\s/g, '')), (c) => c.charCodeAt(0)));
  } catch {
    return null;
  }
}

/** Finds the file of each picture in `body`, and writes its number on it. */
function findPictures(body: HTMLElement, addresses: string[], word: boolean, rtf: () => string): File[] {
  const seen = [...body.querySelectorAll('img')].filter(isSeen);
  const own = seen.map((img) => fileIn(addresses[Number(/^data:,(\d+)$/.exec(img.getAttribute('src') ?? '')?.[1] ?? -1)]));
  // Word and LibreOffice say where on the computer theirs are. On Windows
  // those of Word are in the address by now, with only the dots of a screen.
  const local = seen.filter((img, i) => (word || !own[i]) && !/^(https?|cid|blob):/i.test(img.getAttribute('src') ?? ''));
  const whole = local.length > 0 ? paired(local.map(widthOf), rtfPictures(rtf())) : [];
  const files: File[] = [];
  seen.forEach((img, i) => {
    const held = whole[local.indexOf(img)];
    const small = own[i];
    // Only the same picture, as it is on the page, may stand in for one that is there.
    const better = held?.type && (!small || (!held.changed && isAsWide(held, widthOf(img)) && held.digits.length > 2 * small.size));
    const file = (better ? fileOf(bytesOf(held.digits)) : null) ?? small;
    if (file) img.dataset['file'] = String(files.push(file) - 1);
  });
  return files;
}

/** Excel says how its cells look in rules at the top, by a class for each look. */
function lookOfCells(html: string, body: HTMLElement) {
  const looks = new Map<string, string>();
  for (const [, name, rules] of html.matchAll(/\.(xl\d+)\s*\{([^}]*)\}/g)) {
    const kept = [...rules!.matchAll(/(?:^|[;\s])(font-weight|font-style|text-align|text-decoration)\s*:\s*([\w-]+)/g)];
    looks.set(name!, kept.map(([, rule, value]) => `${rule}:${value}`).join(';'));
  }
  if (looks.size === 0) return;
  for (const cell of body.querySelectorAll('td, th')) {
    const look = looks.get(cell.className);
    if (look) cell.setAttribute('style', `${look};${cell.getAttribute('style') ?? ''}`);
  }
}

/** The pieces of `blocks` and of all that is in them. */
function* allOf(blocks: Rich[]): Generator<Rich> {
  for (const b of blocks) {
    yield b;
    if (b.type === 'quote' || b.type === 'aligned') yield* allOf(b.blocks);
    else if (b.type === 'list') yield* allOf(b.items.flat());
    else if (b.type === 'table') yield* allOf(b.rows.flat().flatMap((c) => c.blocks));
  }
}

/** `blocks` with the path of each picture, from `paths` by its number, and without those that have none. */
export function withPaths(blocks: Rich[], paths: (string | null)[]): Rich[] {
  return blocks.flatMap((b): Rich[] => {
    if (b.type === 'picture') {
      const { file, ...picture } = b;
      const path = paths[file ?? -1];
      return path ? [{ ...picture, path }] : b.caption ? [{ type: 'paragraph', runs: b.caption }] : [];
    }
    if (b.type === 'quote' || b.type === 'aligned') return [{ ...b, blocks: withPaths(b.blocks, paths) }];
    if (b.type === 'list') return [{ ...b, items: b.items.map((i) => withPaths(i, paths)) }];
    if (b.type === 'table') return [{ ...b, rows: b.rows.map((r) => r.map((c) => ({ ...c, blocks: withPaths(c.blocks, paths) }))) }];
    return [b];
  });
}

export interface Reading {
  /** Only how the words are set out, without how they look. */
  plain?: boolean;
  /** The document's lines start on the right. */
  fromRight?: boolean;
  /** The same copy as RTF, asked for only where pictures are to be found. */
  rtf?: () => string;
}

/** What is in some copied HTML. */
export function readCopied(html: string, { plain = false, fromRight = false, rtf = () => '' }: Reading = {}): Copied {
  const id = /<[^>]*\sdata-quoin="([\w-]{1,40})"/.exec(html)?.[1] ?? null;
  // The pictures in it can be large, so they are kept apart from the words.
  const addresses: string[] = [];
  html = html.replace(/(<img[^>]*\ssrc=")(data:[^"]*)"/gi, (_, before: string, address: string) => `${before}data:,${addresses.push(address) - 1}"`);
  const word = /\sclass=["']?Mso|urn:schemas-microsoft-com:office:word/.test(html);
  if (!html || html.length > MOST) return { blocks: null, pictures: 0, files: [], word, id };
  // Parsed in a document of its own: nothing in it runs or is fetched.
  const { body } = new DOMParser().parseFromString(html, 'text/html');
  // Google Docs draws the box of an item to tick off as one.
  body.querySelectorAll('li[role=checkbox] > img').forEach((img) => img.remove());
  if (word) placeEquations(body);
  const pictures = [...body.querySelectorAll('img')].filter(isSeen).length;
  const none = { pictures, files: [], word, id };
  // Quoin puts its own words on the clipboard with an empty line between paragraphs.
  const several = body.querySelectorAll('p').length > 1 && !body.querySelector('.q-block');
  if (plain && !several && !body.querySelector('li')) return { blocks: null, ...none };
  placeNotes(body);
  const files = plain ? [] : findPictures(body, addresses, word, rtf);
  if (!plain) lookOfCells(html, body);
  const reader = new Reader();
  reader.within(body, { marks: new Set(), fromRight, word: word && !plain });
  reader.flush();
  const blocks = reader.done();
  if (plain) return { blocks: body.querySelector('.q-block') ? null : unmarked(blocks), ...none };
  if (isPlain(blocks) && (!several || blocks.length < 2)) return { blocks: null, ...none };
  const placed = [...allOf(blocks)].filter((b) => b.type === 'picture').length;
  return { blocks, pictures: pictures - placed, files, word, id };
}

/** The formatted blocks in some copied HTML, or null when it has no formatting the writing keeps. */
export const readClipboard = (html: string): Rich[] | null => readCopied(html).blocks;
