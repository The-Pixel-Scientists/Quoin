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

import { chipText, schema } from './model.ts';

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

const NODES: Record<string, (node: PMNode) => DOMOutputSpec> = {
  table: () => ['table', ['tbody', 0]],
  row: () => ['tr', 0],
  cell: (node) => {
    const { header, span, deep, side } = node.attrs as { header: boolean; span: number; deep: number; side: string | null };
    const attrs = { ...(span > 1 ? { colspan: String(span) } : {}), ...(deep > 1 ? { rowspan: String(deep) } : {}), ...(side ? { style: `text-align: ${side}` } : {}) };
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
  data: (node) => ['p', { class: 'q-data', contenteditable: 'false' }, (node.attrs['alt'] ?? node.attrs['words']) as string],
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

/** What the footnotes say, under the words that have them. Quoin reads that from their numbers. */
function withNotes(dom: ParentNode) {
  const notes = [...dom.querySelectorAll<HTMLElement>('.q-chip-footnote[data-words]')];
  if (notes.length === 0) return;
  const under = document.createElement('div');
  under.className = 'q-notes';
  under.setAttribute('contenteditable', 'false');
  for (const note of notes) {
    const line = document.createElement('p');
    const number = document.createElement('sup');
    number.textContent = note.textContent;
    line.append(number, ` ${note.dataset['words']!}`);
    under.append(line);
  }
  dom.append(under);
}

/** Puts what is copied on the clipboard, with a picture as `drawn` has it. */
export class Copier extends DOMSerializer {
  constructor(drawn: (picture: PMNode) => string | null = () => null) {
    const picture = (node: PMNode): DOMOutputSpec => {
      const alt = (node.attrs['alt'] as string | null) ?? '';
      const src = drawn(node);
      return ['p', { class: 'q-picture', contenteditable: 'false' }, src ? ['img', { src, alt }] : alt || (node.attrs['path'] as string)];
    };
    super({ ...DOMSerializer.nodesFromSchema(schema), ...NODES, picture, shot: picture }, MARKS);
  }

  override serializeFragment(fragment: Fragment, options?: { document?: Document }, target?: HTMLElement | DocumentFragment): HTMLElement | DocumentFragment {
    const dom = super.serializeFragment(fragment, options, target);
    // Only once, round all of it.
    if (target) return dom;
    dom.querySelectorAll('.q-gone').forEach((el) => el.remove());
    intoLists(dom);
    dom.querySelectorAll('td, th').forEach(intoLists);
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
