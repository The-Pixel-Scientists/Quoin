// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How wide the columns of a table are (issue #431): as Typst writes it, as
// CSS draws it, and after somebody has dragged an edge.

import type { Stands } from './model.ts';

/** The width of a column: a number of units, or null for one written another way, such as `auto`. */
export type Amount = { n: number; unit: string } | null;

export function amountOf(width: string): Amount {
  const [, n, unit] = /^(\d*\.?\d+)(fr|%|cm|mm|in|pt|em)$/.exec(width.trim()) ?? [];
  return n && Number(n) > 0 ? { n: Number(n), unit: unit! } : null;
}

/** The width of each column as written: `columns: 3` means three `auto` columns. */
export function widthsOf({ widths, columns }: { widths: string | null; columns: number }): string[] {
  const t = widths?.trim() ?? '';
  if (t.startsWith('(') && t.endsWith(')')) {
    const parts = t
      .slice(1, -1)
      .split(',')
      .map((p) => p.trim())
      .filter((p) => p !== '');
    if (parts.length === columns) return parts;
  }
  return Array.from({ length: columns }, () => 'auto');
}

/** The value of `columns:` for these widths. One column needs the comma that makes it a list. */
export const written = (widths: string[]) => (widths.every((w) => w === 'auto') ? String(widths.length) : `(${widths.join(', ')}${widths.length === 1 ? ',' : ''})`);

const round = (n: number, decimals: number) => String(Number(n.toFixed(decimals)));
const all = (amounts: Amount[], unit: string): number[] | null => (amounts.every((a) => a?.unit === unit) ? amounts.map((a) => a!.n) : null);
const sum = (ns: number[]) => ns.reduce((a, b) => a + b, 0);

/** Whether it takes all the width of the text. */
export const isWide = (widths: string[]) => widths.some((w) => amountOf(w)?.unit === 'fr');

/** The style of a table with those columns, as wide in the writing as it is on the pages. */
export function columnsStyle(widths: string[], stands: Stands): string {
  const amounts = widths.map(amountOf);
  const shares = all(amounts, '%');
  const track = (a: Amount) => {
    if (!a || (a.unit === '%' && !isWide(widths))) return 'minmax(4em, auto)';
    return a.unit === 'fr' ? `minmax(2em, ${a.n}fr)` : `${a.n}${a.unit}`;
  };
  const tracks = shares ? shares.map((n) => `minmax(2em, ${n}fr)`) : amounts.map(track);
  const wide = isWide(widths) ? '100%' : shares ? `${round(Math.min(sum(shares), 100), 2)}%` : 'fit-content';
  const margin = stands === 'left' ? '' : stands === 'middle' ? '; margin-inline: auto' : '; margin-inline-start: auto';
  return `grid-template-columns: ${tracks.join(' ')}; width: ${wide}; max-width: 100%${margin}`;
}

/** Shares of the text that say all of it, for per cent that come to 100, or as they are. */
export function wholeAsShares(widths: string[]): string[] {
  const shares = all(widths.map(amountOf), '%');
  const total = shares ? sum(shares) : 0;
  return shares && total >= 100 * FULL && total <= 101 ? shares.map((n) => `${round((n / total) * shares.length, 2)}fr`) : widths;
}

/** The other way round: the per cent of the text that each has when they share it all. */
export function sharesAsPart(widths: string[]): string[] {
  const shares = all(widths.map(amountOf), 'fr');
  return shares ? shares.map((n) => `${round((n / sum(shares)) * 100, 1)}%`) : widths;
}

/** The least that a column is dragged to, in pixels. */
const LEAST = 28;
/** So near the width of the text, a table is as wide as that. */
const FULL = 0.985;

/**
 * The widths in pixels with the edge after the column `edge` moved `by`. The
 * column on the other side gives way. The last edge makes all of the table
 * wider or narrower, up to `room`.
 */
export function pulled(widths: number[], edge: number, by: number, room: number): number[] {
  const own = widths[edge]!;
  const next = widths[edge + 1];
  if (next === undefined) {
    const was = sum(widths);
    const least = Math.min(was, LEAST * widths.length);
    const to = Math.max(least, Math.min(Math.max(was, room), was + by));
    return widths.map((w) => (w * to) / was);
  }
  const to = Math.max(Math.min(0, LEAST - own), Math.min(Math.max(0, next - LEAST), by));
  return widths.map((w, i) => (i === edge ? w + to : i === edge + 1 ? w - to : w));
}

/**
 * How `now` is written, the widths in pixels after a drag from `before`:
 * shares of the text when the table is as wide as that, and per cent of it
 * otherwise. Columns that nobody touched keep what they had.
 */
export function measured(was: string[], before: number[], now: number[], room: number): string[] {
  const total = sum(now);
  const amounts = was.map(amountOf);
  const full = total >= room * FULL;
  const unit = full ? 'fr' : '%';
  const had = all(amounts, unit);
  const kept = full || !had || Math.abs(sum(before) / room - sum(had) / 100) < 0.01 ? had : null;
  const whole = full ? (had ? sum(had) : now.length) : (total / room) * 100;
  return now.map((w, i) => (kept && Math.abs(w - before[i]!) < 0.5 ? was[i]! : `${round((w / total) * whole, full ? 2 : 1)}${unit}`));
}
