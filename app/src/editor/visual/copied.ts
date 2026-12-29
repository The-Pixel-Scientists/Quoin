// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What goes on the clipboard. The writing draws tables, lists and links with
// boxes of its own. Another program needs real ones, without the buttons and
// labels Quoin adds, and a spreadsheet given plain words needs a tab between
// cells and a line for each row.
//
// Words are not all there is to a document, so Quoin also remembers the
// Typst of what was copied last. The clipboard carries only its number:
// anybody can write there, and no Typst is ever read from it.

import { DOMSerializer } from 'prosemirror-model';
import type { DOMOutputSpec, Fragment, Mark, Node as PMNode, Slice } from 'prosemirror-model';

import { isDark } from '../../template/look.ts';
import { chipText, schema } from './model.ts';
import type { ContentsLine, EquationDrawing } from './model.ts';
import type { Drawn } from './svgPictures.ts';

/** The blocks that what was copied is in, as Typst, and which part of them it is. */
export interface HeldCopy {
  /** The file they are in, from the document's folder. */
  file: string;
  source: string;
  from: number;
  to: number;
}

let last: { id: string; held: HeldCopy } | null = null;
/** The number for the copy being made now. What is dragged later has none. */
let making: string | null = null;

/** Remembers what is copied, or that nothing needs to be. Called just before the copy is made. */
export function hold(held: HeldCopy | null) {
  last = held && { id: crypto.randomUUID(), held };
  making = last && last.id;
}

const isAddress = (url: string | null): url is string => /^(https?:\/\/|mailto:)./i.test(url ?? '');

/** What was copied with this number. */
export const heldCopy = (id: string | null): HeldCopy | null => (last && last.id === id ? last.held : null);

/** Dropped again before it goes on the clipboard. */
const GONE: DOMOutputSpec = ['span', { class: 'q-gone' }];

const MATHML = 'http://www.w3.org/1998/Math/MathML';

/** An equation as MathML, which Word makes one of its own of (issue #560). Nothing but maths comes out of `written`. */
function mathOf(written: string | undefined, ownLine: boolean): HTMLElement | null {
  const math = written ? new DOMParser().parseFromString(written, 'text/html').querySelector('math') : null;
  if (!math) return null;
  for (const el of [math, ...math.querySelectorAll('*')]) {
    if (el.namespaceURI !== MATHML) return null;
    for (const { name } of [...el.attributes]) if (/^(on|href|src|style$)/i.test(name)) el.removeAttribute(name);
  }
  math.setAttribute('xmlns', MATHML);
  math.setAttribute('display', ownLine ? 'block' : 'inline');
  return document.importNode(math, true) as Element as HTMLElement;
}

/**
 * The sources that a list of them has on the pages, under its name. A citation
 * is copied as "(Lee 2020)", so a number beside each source says nothing.
 */
function sourcesOf(node: PMNode): DOMOutputSpec {
  const lines = JSON.parse(node.attrs['lines'] as string) as ContentsLine[];
  return ['div', { class: 'q-chip q-apart', contenteditable: 'false' }, ...(node.attrs['note'] === 'none' ? [] : [['h1', node.attrs['label'] as string]]), ...lines.map((l): DOMOutputSpec => ['p', l.words])];
}

const NODES: Record<string, (node: PMNode) => DOMOutputSpec> = {
  table: (node) => ['table', { 'data-lines': node.attrs['lines'] as string }, ['tbody', 0]],
  row: () => ['tr', 0],
  cell: (node) => {
    const { header, span, deep, side, behind, edges } = node.attrs as { header: boolean; span: number; deep: number; side: string | null; behind: string | null; edges: string };
    const style = [side && `text-align: ${side}`, behind && `background-color: ${behind}${isDark(behind) ? '; color: white' : ''}`].filter(Boolean).join('; ');
    const attrs = { ...(span > 1 ? { colspan: String(span) } : {}), ...(deep > 1 ? { rowspan: String(deep) } : {}), ...(style ? { style } : {}), ...(edges ? { 'data-edges': edges } : {}) };
    return [header ? 'th' : 'td', attrs, 0];
  },
  caption: (node) => {
    const before = node.attrs['before'] as string | null;
    return ['figcaption', { class: 'q-caption' }, ...(before ? [['span', { class: 'q-before', contenteditable: 'false' }, before]] : []), ['span', 0]];
  },
  fixed: (node) => (node.attrs['setting'] || node.attrs['comment'] ? GONE : ['p', { class: 'q-block q-fixed', contenteditable: 'false' }, node.attrs['label'] as string]),
  piece: (node) => (node.attrs['name'] === 'pagebreak' ? ['div', { class: 'q-block q-piece', contenteditable: 'false', style: 'page-break-after: always' }] : node.attrs['name'] === 'line' ? ['hr'] : GONE),
  slot: () => GONE,
  edge: () => GONE,
  frame: (node) => {
    const { callee, side } = node.attrs as { callee: string; side: string | null };
    return [callee === 'quote' ? 'blockquote' : 'div', { class: `q-block q-frame q-frame-${callee}${side ? ` q-side q-side-${side}` : ''}`, ...(side ? { style: `text-align: ${side}` } : {}) }, 0];
  },
  part: (node) => ['p', { class: node.attrs['source'] ? 'q-part q-quote-source' : 'q-part' }, 0],
  // The items of a list in a cell are put together as one.
  sign: () => GONE,
  chip: (node) => {
    const kind = node.attrs['kind'] as string;
    if (kind === 'linebreak' || kind === 'parbreak') return ['br'];
    const [tag, attrs, label] = schema.nodes['chip']!.spec.toDOM!(node) as [string, Record<string, string | undefined>, string];
    const own = { ...attrs, title: undefined };
    if (node.attrs['lines']) return sourcesOf(node);
    if (kind === 'math') {
      const ownLine = node.attrs['ownLine'] as boolean;
      const math = mathOf((node.attrs['drawn'] as EquationDrawing | null)?.mathml, ownLine);
      return [tag, { ...own, class: `${attrs['class'] ?? ''}${ownLine ? ' q-apart' : ''}`, ...(math ? { 'data-math': label } : {}) }, math ?? label];
    }
    if (kind === 'entry' || kind === 'label') return [tag, own];
    if (kind === 'footnote') return ['sup', own, label];
    if (kind === 'link') return [isAddress(label) ? 'a' : tag, isAddress(label) ? { ...own, href: label } : own, label];
    return [tag, own, kind === 'cite' || kind.startsWith('gap') || kind.startsWith('blank') ? chipText(node) : label];
  },
};

const MARKS = {
  ...DOMSerializer.marksFromSchema(schema),
  line: (mark: Mark): DOMOutputSpec => mark.attrs['marker'] === 'heading' ? [`h${mark.attrs['depth'] as number}`, { class: 'q-block' }, 0] : ['div', { class: `q-item q-${mark.attrs['marker'] as string}`, 'data-depth': String(mark.attrs['depth']), 'data-number': (mark.attrs['number'] as string | null) ?? undefined }, 0],
  link: (mark: Mark): DOMOutputSpec => {
    const url = mark.attrs['url'] as string | null;
    return isAddress(url) ? ['a', { href: url }, 0] : ['span', 0];
  },
};

/** What an item to tick off starts with, as it does in the file. */
const BOXES: Readonly<Record<string, string>> = { tick: '- ☐', done: '- ☑' };

/** The lines of a list, drawn one under the other, as lists in lists. */
function intoLists(dom: ParentNode) {
  // One on its own is the words of an item, not a list.
  if (dom.children.length < 2 && !(dom instanceof HTMLElement)) return;
  let open: { list: HTMLElement; depth: number }[] = [];
  for (const el of [...dom.children] as HTMLElement[]) {
    if (!el.matches('.q-bullet, .q-tick, .q-done, .q-enum')) {
      open = [];
      continue;
    }
    const depth = Number(el.dataset['depth']);
    const tag = el.classList.contains('q-enum') ? 'OL' : 'UL';
    while (open.length > 0 && (open.at(-1)!.depth > depth || (open.at(-1)!.depth === depth && open.at(-1)!.list.tagName !== tag))) open.pop();
    if (open.at(-1)?.depth !== depth) {
      const list = document.createElement(tag);
      list.className = 'q-block';
      const first = Number(/^\d+/.exec(el.dataset['number'] ?? '')?.[0] ?? 1);
      if (tag === 'OL' && first !== 1) list.setAttribute('start', String(first));
      const around = open.at(-1)?.list.lastElementChild;
      if (around) around.append(list);
      else el.before(list);
      open.push({ list, depth });
    }
    const item = document.createElement('li');
    if (el.matches('.q-tick, .q-done')) item.append(`${el.matches('.q-done') ? '☑' : '☐'} `);
    item.append(...el.childNodes);
    open.at(-1)!.list.append(item);
    el.remove();
  }
}

/** Which of the top, right, bottom and left of a cell have a line, by the lines of its table. */
function linesOf(lines: string, row: number, column: number): string[] {
  if (lines === 'all' || lines === 'document') return ['top', 'right', 'bottom', 'left'];
  if (lines === 'across') return row === 0 ? ['top', 'bottom'] : ['bottom'];
  if (lines === 'top') return row === 0 ? ['bottom'] : [];
  return lines === 'signing' && column % 2 === 1 ? ['bottom'] : [];
}

/** Has a table look as it does in Quoin in a program that gives one no lines or space of its own (issue #560). */
function dressTable(table: HTMLElement) {
  const lines = table.dataset['lines'] ?? 'all';
  delete table.dataset['lines'];
  table.style.borderCollapse = 'collapse';
  [...table.querySelectorAll('tr')].forEach((tr, row) =>
    ([...tr.children] as HTMLElement[]).forEach((cell, column) => {
      const own = (cell.dataset['edges'] ?? '').split(/\s+/).filter((e) => /^(top|right|bottom|left)$/.test(e));
      delete cell.dataset['edges'];
      cell.style.padding = '3pt 5pt';
      cell.style.verticalAlign = 'top';
      for (const edge of new Set([...linesOf(lines, row, column), ...own])) cell.style.setProperty(`border-${edge}`, '0.75pt solid #7f7f7f');
    }),
  );
}

/** Puts what stands on a line of its own, such as an equation, in a paragraph of its own. */
function setApart(dom: ParentNode) {
  const says = (el: Element) => Boolean(el.textContent?.trim()) || el.querySelector('img, math') !== null;
  for (const el of dom.querySelectorAll<HTMLElement>('.q-apart')) {
    el.classList.remove('q-apart');
    const around = el.parentElement;
    if (around?.tagName !== 'P') continue;
    const after = around.cloneNode(false) as HTMLElement;
    while (el.nextSibling) after.append(el.nextSibling);
    const own = around.cloneNode(false) as HTMLElement;
    own.append(el);
    around.after(...(el.tagName === 'DIV' ? el.children : [own]), ...(says(after) ? [after] : []));
    if (!says(around)) around.remove();
  }
}

/** What the footnotes say, under the words that have them. Quoin reads that from their numbers. */
function withNotes(dom: ParentNode) {
  const notes = [...dom.querySelectorAll<HTMLElement>('.q-chip-footnote[data-words]')];
  if (notes.length === 0) return;
  const under = document.createElement('div');
  under.className = 'q-notes';
  under.setAttribute('contenteditable', 'false');
  const said = new Set<string>();
  for (const note of notes) {
    // Another mark of the same one.
    const what = `${note.textContent} ${note.dataset['words']}`;
    if (said.has(what)) continue;
    said.add(what);
    const line = document.createElement('p');
    const number = document.createElement('sup');
    number.textContent = note.textContent;
    line.append(number, ` ${note.dataset['words']!}`);
    under.append(line);
  }
  dom.append(under);
}

/** Puts what is copied on the clipboard, with a picture as `drawn` has it and a chart, which is an SVG, as `chart` has it. */
export class Copier extends DOMSerializer {
  constructor(drawn: (picture: PMNode) => string | null = () => null, chart: (svg: string) => Drawn | null = () => null) {
    const picture = (node: PMNode): DOMOutputSpec => {
      const alt = (node.attrs['alt'] as string | null) ?? '';
      const src = drawn(node);
      return ['p', { class: 'q-picture', contenteditable: 'false' }, src ? ['img', { src, alt }] : alt || (node.attrs['path'] as string)];
    };
    const data = (node: PMNode): DOMOutputSpec => {
      const made = node.attrs['svg'] ? chart(node.attrs['svg'] as string) : null;
      const words = (node.attrs['alt'] ?? node.attrs['words']) as string;
      return ['p', { class: 'q-data', contenteditable: 'false' }, made ? ['img', { src: made.src, width: String(made.width), alt: words }] : words];
    };
    super({ ...DOMSerializer.nodesFromSchema(schema), ...NODES, picture, shot: picture, data }, MARKS);
  }

  override serializeFragment(fragment: Fragment, options?: { document?: Document }, target?: HTMLElement | DocumentFragment): HTMLElement | DocumentFragment {
    const dom = super.serializeFragment(fragment, options, target);
    // Only once, round all of it.
    if (target) return dom;
    dom.querySelectorAll('.q-gone').forEach((el) => el.remove());
    intoLists(dom);
    dom.querySelectorAll('td, th').forEach(intoLists);
    dom.querySelectorAll('table').forEach(dressTable);
    setApart(dom);
    withNotes(dom);
    if (making && dom.firstElementChild) (dom.firstElementChild as HTMLElement).dataset['quoin'] = making;
    making = null;
    return dom;
  }
}

/** What stands before the words of an item. */
const signOf = ({ attrs }: PMNode) => (attrs['marker'] === 'heading' ? ((attrs['number'] as string | null) ?? '') : `${'  '.repeat(attrs['depth'] as number)}${(attrs['number'] as string | null) ?? BOXES[attrs['marker'] as string] ?? '-'} `);

const leafText = (leaf: PMNode) => (leaf.type.name === 'chip' ? chipText(leaf) : leaf.type.name === 'sign' ? `\n${signOf(leaf)}` : '');

/** The plain words of what is copied. */
export function copiedText(slice: Slice): string {
  let out = '';
  /** What parts the next words from the ones before. */
  let gap = '';
  /** The first column copied, and the one the last cell is in. */
  let edge = Infinity;
  let column = 0;
  let lines = 0;
  let inList = false;
  slice.content.descendants((node) => {
    if (node.type.name === 'cell') edge = Math.min(edge, node.attrs['column'] as number);
    if (node.isTextblock) lines += 1;
  });
  slice.content.descendants((node, _pos, _parent, index) => {
    if (node.type.name === 'row') {
      out += index > 0 ? '\n' : gap;
      column = edge;
    }
    if (node.isTextblock) {
      const item = node.type.name === 'item' && lines > 1;
      if (node.type.name === 'cell') {
        // One for each place that a merged cell covers, too.
        const here = node.attrs['column'] as number;
        out += '\t'.repeat(Math.max(0, here - column));
        column = here;
      } else out += item && inList ? '\n' : gap;
      if (item) out += signOf(node);
      inList = item;
      gap = '\n\n';
      // A list in a cell may be all there is in it.
      let words = node.textBetween(0, node.content.size, undefined, leafText);
      // In a cell a tab would start the next one.
      if (node.type.name === 'cell') words = words.replaceAll('\t', ' ');
      out += node.firstChild?.type.name === 'sign' ? words.slice(1) : words;
      return false;
    }
    if (node.isText) out += node.text ?? '';
    else if (node.isLeaf) out += leafText(node);
    return true;
  });
  return out;
}
