// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Adds up the numbers in cells of a table (issue #426), and writes the sum the
// way they are written.

interface Amount {
  /** The digits with no sign for the decimals, and how many of them are decimals. */
  digits: bigint;
  decimals: number;
  /** What stands before and after it, such as £, % or days. */
  before: string;
  after: string;
  /** What parts its thousands, if anything does. */
  group: string;
  /** Four digits or more, with nothing between them. */
  run: boolean;
  /** One below zero is in brackets. */
  brackets: boolean;
}

const SHAPE = /^(\()?([-−–])?\s?((?:\p{L}{0,3}\p{Sc}|\p{L}{2,3}(?=\s?\d))?)\s?([-−–])?(\d(?:[\d.,'’\s]*\d)?)\s?(%|\p{Sc}|\p{L}{1,8})?(\))?$/u;
/** A cell with only this has nothing to add. */
const NOTHING = /^[-−–—]?$/;
const SIGN = /[%\p{Sc}]/u;

/** The sign before the decimals in `language`, and the one between thousands. */
function signsOf(language: string): [decimal: string, group: string] {
  try {
    const parts = new Intl.NumberFormat(language).formatToParts(1234567.8);
    const of = (type: string) => parts.find((p) => p.type === type)?.value;
    return [of('decimal') === ',' ? ',' : '.', of('group') ?? ','];
  } catch {
    return ['.', ','];
  }
}

/** The sign before the decimals, by the first of `numbers` that leaves no doubt. */
function decimalIn(numbers: string[], otherwise: string): string {
  const other = (sign: string) => (sign === '.' ? ',' : '.');
  for (const n of numbers) {
    const signs = n.replace(/[^.,]/g, '');
    if (!signs) continue;
    const last = signs.at(-1)!;
    if (signs.includes(other(last))) return last;
    if (signs.length > 1) return other(last);
    if (!/[.,]\d{3}$/.test(n) || /^0[.,]|\d{4}[.,]/.test(n)) return last;
  }
  return otherwise;
}

function read(words: string, decimal: string): Amount | null {
  const [, open, minus, before = '', inner, number, after = '', close] = SHAPE.exec(words) ?? [];
  if (!number || !open !== !close) return null;
  const [whole = '', part = '', ...more] = number.split(decimal);
  const group = /\D/.exec(whole)?.[0] ?? '';
  const groups = group ? whole.split(group) : [whole];
  // Those before the last three digits are two in India.
  const parted = groups.every((g, n) => /^\d+$/.test(g) && (n === 0 || g.length === 3 || (g.length === 2 && n < groups.length - 1)));
  if (more.length > 0 || !parted || /\D/.test(part)) return null;
  const digits = BigInt(groups.join('') + part);
  return { digits: open || minus || inner ? -digits : digits, decimals: part.length, before, after, group, run: !group && whole.length > 3, brackets: !!open };
}

export interface Sum {
  text: string;
  /** How many numbers it is of. */
  count: number;
  /** What is among them and is no number. */
  left: string[];
}

/**
 * The sum of the numbers in `cells`, or why there is none. What stands before
 * the first of them is a heading.
 */
export function sumOf(cells: string[], language: string): Sum | { refused: string; /** There are numbers, of more than one kind. */ unlike?: true } {
  const words = cells.map((c) => c.replace(/[\u200e\u200f]/g, '').trim());
  const [usual, between] = signsOf(language);
  const decimal = decimalIn(
    words.flatMap((w) => SHAPE.exec(w)?.[5] ?? []),
    usual,
  );
  const amounts: Amount[] = [];
  const left: string[] = [];
  for (const cell of words) {
    const one = read(cell, decimal);
    if (one) amounts.push(one);
    else if (amounts.length > 0 && !NOTHING.test(cell)) left.push(cell);
  }
  if (amounts.length === 0) return { refused: 'There are no numbers above this cell, or before it in its row, to add up.' };
  const said = (what: 'before' | 'after') => [...new Set(amounts.map((a) => a[what]).filter(Boolean))];
  const signs = [...new Set([...said('before'), ...said('after')])];
  if (signs.length > 1 && signs.some((s) => SIGN.test(s))) return { refused: `These numbers are not all of one kind: some have ${signs[0]} and some ${signs[1]}. They have no sum.`, unlike: true };
  const decimals = Math.max(...amounts.map((a) => a.decimals));
  const total = amounts.reduce((sum, a) => sum + a.digits * 10n ** BigInt(decimals - a.decimals), 0n);
  const digits = String(total < 0n ? -total : total).padStart(decimals + 1, '0');
  const whole = digits.slice(0, digits.length - decimals);
  const mark = amounts.find((a) => a.group)?.group ?? (amounts.some((a) => a.run) ? '' : between);
  // The usual sign may be the one that this table has before the decimals.
  const group = mark === decimal ? (decimal === ',' ? '.' : ',') : mark;
  const number = whole.replace(/\B(?=(\d{3})+$)/g, group) + (decimals > 0 ? decimal + digits.slice(-decimals) : '');
  const one = (what: 'before' | 'after') => (said(what).length === 1 ? said(what)[0]! : '');
  const [before, after] = [one('before'), one('after')];
  const spaced = (sign: string) => sign !== '' && words.some((w) => (sign === before ? w.includes(`${sign} `) || w.includes(`${sign}\u00a0`) : w.includes(` ${sign}`) || w.includes(`\u00a0${sign}`)));
  const shown = `${before}${spaced(before) ? ' ' : ''}${number}${spaced(after) ? ' ' : ''}${after}`;
  const below = total < 0n;
  const text = !below ? shown : amounts.some((a) => a.brackets) ? `(${shown})` : `-${shown}`;
  return { text, count: amounts.length, left };
}
