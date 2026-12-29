// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Reads the guide's pages (docs/guide), which are plain Markdown: headings,
// paragraphs, lists, tables, lines of code, and bold, code and links among
// the words. It reads no more than those pages use, and pages.test.ts holds
// them to it.

export type Inline = string | { kind: 'bold'; words: Inline[] } | { kind: 'code'; words: Inline[] } | { kind: 'link'; to: string; words: Inline[] };

export type Block =
  | { kind: 'heading'; level: number; id: string; words: Inline[] }
  | { kind: 'paragraph'; words: Inline[] }
  | { kind: 'code'; text: string }
  | { kind: 'table'; head: Inline[][]; rows: Inline[][][] }
  | { kind: 'list'; numbered: boolean; items: Block[][] };

/** The words alone, without their looks. */
export const flat = (words: readonly Inline[]): string => words.map((w) => (typeof w === 'string' ? w : flat(w.words))).join('');

/** The name a heading is linked to by, made as GitHub makes it. */
export const slug = (heading: string) =>
  heading
    .toLowerCase()
    .replace(/[^\p{L}\p{N} -]/gu, '')
    .replaceAll(' ', '-');

/** Code between backticks, with the space at each end that lets it hold a backtick itself taken off. */
const code = (text: string) => (text.length > 2 && text.startsWith(' ') && text.endsWith(' ') && text.trim() ? text.slice(1, -1) : text);

export function inlines(text: string): Inline[] {
  const out: Inline[] = [];
  let from = 0;
  for (const m of text.matchAll(/(?<!`)(`+)(?!`)(.+?)(?<!`)\1(?!`)|\*\*(.+?)\*\*|\[([^\]]+)\]\(([^)\s]+)\)/g)) {
    if (m.index > from) out.push(text.slice(from, m.index));
    if (m[2] !== undefined) out.push({ kind: 'code', words: [code(m[2])] });
    else if (m[3] !== undefined) out.push({ kind: 'bold', words: inlines(m[3]) });
    else out.push({ kind: 'link', to: m[5]!, words: inlines(m[4]!) });
    from = m.index + m[0].length;
  }
  if (from < text.length) out.push(text.slice(from));
  return out;
}

const ITEM = /^(?:[-*]|(\d+)\.) +/;
const cells = (row: string) =>
  row
    .trim()
    .replace(/^\||\|$/g, '')
    .split('|')
    .map((c) => inlines(c.trim()));

export function read(lines: readonly string[]): Block[] {
  const out: Block[] = [];
  let at = 0;
  const next = () => lines[at] ?? '';
  while (at < lines.length) {
    const line = next();
    const heading = /^(#{1,4}) +(.+)$/.exec(line);
    const item = ITEM.exec(line);
    if (!line.trim()) {
      at += 1;
    } else if (heading) {
      const words = inlines(heading[2]!.trim());
      out.push({ kind: 'heading', level: heading[1]!.length, id: slug(flat(words)), words });
      at += 1;
    } else if (line.startsWith('```')) {
      const end = lines.indexOf('```', at + 1);
      const last = end < 0 ? lines.length : end;
      out.push({ kind: 'code', text: lines.slice(at + 1, last).join('\n') });
      at = last + 1;
    } else if (line.startsWith('|')) {
      const from = at;
      while (next().startsWith('|')) at += 1;
      const [head, , ...rows] = lines.slice(from, at);
      out.push({ kind: 'table', head: cells(head!), rows: rows.map(cells) });
    } else if (item) {
      const numbered = item[1] !== undefined;
      const items: Block[][] = [];
      for (;;) {
        const sign = ITEM.exec(next());
        if (!sign || (sign[1] !== undefined) !== numbered) break;
        const inside = [next().slice(sign[0].length)];
        const room = ' '.repeat(sign[0].length);
        at += 1;
        while (at < lines.length && (!next().trim() || next().startsWith(room))) {
          inside.push(next().slice(room.length));
          at += 1;
        }
        items.push(read(inside));
      }
      out.push({ kind: 'list', numbered, items });
    } else {
      const from = at;
      while (next().trim() && !(at > from && (/^(#{1,4} |```|\|)/.test(next()) || ITEM.test(next())))) at += 1;
      out.push({ kind: 'paragraph', words: inlines(lines.slice(from, at).join(' ').replace(/\s+/g, ' ').trim()) });
    }
  }
  return out;
}
