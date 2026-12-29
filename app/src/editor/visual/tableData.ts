// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The words of a table in the document as a data file, to draw a chart of
// (issue #492).

import { givesWay } from './sums.ts';

const quoted = (cell: string) => (/[",\n\r]/.test(cell) ? `"${cell.replaceAll('"', '""')}"` : cell);
const isNumber = (cell: string) => /\d/.test(cell) && givesWay(cell);
/** A row that adds up the others would dwarf them in a chart. */
const TOTAL = /^(?:sub-?|grand )?totals?\b|^sum\b/i;

/** Whether the first row says what the numbers under it are: words over a column of nothing but numbers (issue #560). */
function namesColumns([first, ...under]: string[][]): boolean {
  const over = (n: number) => under.map((r) => r[n] ?? '').filter((c) => c !== '');
  return (first ?? []).some((name, n) => name !== '' && !isNumber(name) && over(n).length > 0 && over(n).every(isNumber));
}

/** `rows` as CSV with a name for every column, or null where there is nothing to draw. The first of them has the names, if it is `headed` or reads as if it were, as cells from a spreadsheet do. */
export function chartData(rows: string[][], headed: boolean): string | null {
  headed ||= namesColumns(rows);
  const wide = Math.max(0, ...rows.map((r) => r.length));
  const names = new Set<string>();
  for (let n = 0; n < wide; n += 1) {
    const said = (headed && rows[0]?.[n]) || `Column ${n + 1}`;
    let name = said;
    for (let more = 2; names.has(name); more += 1) name = `${said} ${more}`;
    names.add(name);
  }
  const body = rows.slice(headed ? 1 : 0).filter((r) => r.some((c) => c !== '') && !TOTAL.test(r[0] ?? ''));
  if (!body.some((r) => r.some(isNumber))) return null;
  return [[...names], ...body].map((r) => Array.from({ length: wide }, (_, n) => quoted(r[n] ?? '')).join(',')).join('\n') + '\n';
}
