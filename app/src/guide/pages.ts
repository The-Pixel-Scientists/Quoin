// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The guide's pages, as they are in docs/guide, built into the app so that
// they can be read with no connection (issue #522). This file is only
// loaded once somebody looks for something in it.

import { isMac } from '../ui/icons.tsx';
import { flat, read } from './markdown.ts';
import type { Block, Inline } from './markdown.ts';

export interface Page {
  id: string;
  title: string;
  blocks: Block[];
}

/** A paragraph, an item of a list or a table: what a search answers with. */
export interface Passage {
  page: string;
  /** Its place on the page, as the panel marks it. */
  at: string;
  /** What it says it is about: the start of an item, or the heading above. */
  title: string;
  pageTitle: string;
  heading: string;
  /** The names in bold: what to choose, mostly. */
  names: string;
  text: string;
}

const files = {
  ...import.meta.glob<string>('../../../docs/guide/*.md', { query: '?raw', import: 'default', eager: true }),
  ...import.meta.glob<string>('../../../docs/TEMPLATES.md', { query: '?raw', import: 'default', eager: true }),
};

/** The page a file of the guide is, such as `data` for docs/guide/data.md. */
const idOf = (path: string) => path.split('/').pop()!.replace(/\.md$/, '');

/** The first page: what there is, by name. */
export const CONTENTS = 'README';

/** A search leaves these out: the second is for those who write templates by hand. */
const ASIDE = [CONTENTS, 'TEMPLATES'];

/** Keys as this computer has them. Ctrl+Space is Ctrl on a Mac too, where ⌘+Space is the system's. */
export const keysHere = (text: string, mac = isMac) => (mac ? text.replace(/\bCtrl\b(?!\+Space)/g, '⌘') : text);

/** Where a link in the guide leads: to a page here, or outside. */
export function follow(link: string, from: string): { page: string; at?: string } | { outside: string } | null {
  if (/^https?:/.test(link)) return { outside: link };
  const [file, anchor] = link.split('#');
  const page = file ? idOf(file) : from;
  if (!pages().some((p) => p.id === page)) return null;
  return anchor ? { page, at: anchor } : { page };
}

/** The contents without what only those who read the files themselves need: how to install Quoin, and a Mac's keys. */
const inApp = (blocks: Block[]) =>
  blocks
    .filter((b) => !(b.kind === 'paragraph' && says(b).startsWith('On a Mac')))
    .map((b): Block => (b.kind === 'list' ? { ...b, items: b.items.filter((i) => !says(i[0]!).startsWith('Installing')) } : b));

let made: Page[] | undefined;

/** Every page, the contents first and the others in its order. */
export function pages(): Page[] {
  if (made) return made;
  const all = Object.entries(files).map(([path, text]): Page => {
    const blocks = read(keysHere(text).split(/\r?\n/));
    const first = blocks[0];
    const id = idOf(path);
    const kept = id === CONTENTS ? inApp(blocks) : blocks;
    return { id, title: first?.kind === 'heading' ? flat(first.words) : id, blocks: first?.kind === 'heading' ? kept.slice(1) : kept };
  });
  const order = JSON.stringify(all.find((p) => p.id === CONTENTS)?.blocks);
  const place = (p: Page) => (p.id === CONTENTS ? -1 : (order.indexOf(`"${p.id}.md`) + 1 || order.length));
  made = all.sort((a, b) => place(a) - place(b));
  return made;
}

/** All that a block says, on one line. */
export function says(block: Block): string {
  if (block.kind === 'heading' || block.kind === 'paragraph') return flat(block.words);
  if (block.kind === 'code') return block.text;
  if (block.kind === 'table') return [block.head, ...block.rows].map((r) => r.map(flat).join(': ')).join('. ');
  return block.items.map((i) => i.map(says).join(' ')).join(' ');
}

const bold = (words: readonly Inline[]): string[] => words.flatMap((w) => (typeof w === 'string' ? [] : w.kind === 'bold' ? [flat(w.words)] : bold(w.words)));
function namesIn(block: Block): string[] {
  if (block.kind === 'heading' || block.kind === 'paragraph') return bold(block.words);
  if (block.kind === 'code') return [];
  if (block.kind === 'table') return block.rows.flat().flatMap(bold);
  return block.items.flat().flatMap(namesIn);
}

/** The start of what an item says, up to a pause: "To put a list in order". */
export function opening(text: string): string {
  let end = 0;
  for (const m of text.matchAll(/[,.:;](?= |$)/g)) {
    end = m.index;
    if (text.slice(0, end).split(' ').length > 3) break;
  }
  const start = end ? text.slice(0, end) : text;
  return start.length <= 80 ? start : `${start.slice(0, start.lastIndexOf(' ', 78))}…`;
}

/** What a passage says after its title, which may be how it starts. */
export function rest(p: Passage): string {
  const start = p.title.replace(/…$/, '');
  return p.text.startsWith(start) ? p.text.slice(start.length).replace(/^[\s,.:;]+/, '').replace(/^\p{Ll}/u, '… $&') : p.text;
}

let split: Passage[] | undefined;

/** The guide in pieces small enough to answer one question. */
export function passages(): Passage[] {
  split ??= pages()
    .filter((p) => !ASIDE.includes(p.id))
    .flatMap((p) => {
      let heading = '';
      return p.blocks.flatMap((block, n): Passage[] => {
        const piece = (at: string, title: string, what: Block[]): Passage => ({ page: p.id, at, title, pageTitle: p.title, heading, names: what.flatMap(namesIn).join(', '), text: what.map(says).join(' ') });
        if (block.kind === 'heading') {
          heading = flat(block.words);
          return [];
        }
        // Steps to follow belong together, and so do the parts of a sentence.
        // The other points of a list are each about something else.
        const apart = block.kind === 'list' && !block.numbered && block.items.every((i) => !/^\p{Ll}/u.test(says(i[0]!)));
        if (block.kind === 'list' && apart) return block.items.map((item, i) => piece(`b${n}-${i}`, opening(says(item[0]!)), item));
        return [piece(`b${n}`, heading || p.title, [block])];
      });
    });
  return split;
}
