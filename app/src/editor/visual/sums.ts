// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Adds up the numbers in cells of a table (issue #426), multiplies them and
// finds their average (issue #466), and writes what comes out the way they are
// written.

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
export function signsOf(language: string): [decimal: string, group: string] {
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

/** Whether `cell` is empty or has a number, which what is worked out can take the place of. */
export const givesWay = (cell: string) => NOTHING.test(plain(cell)) || SHAPE.test(plain(cell));

const plain = (cell: string) => cell.replace(/[\u200e\u200f]/g, '').trim();
const decimalOf = (words: string[], usual: string) =>
  decimalIn(
    words.flatMap((w) => SHAPE.exec(w)?.[5] ?? []),
    usual,
  );

/** `digits` with fewer or more of them after the sign for the decimals. A half goes up. */
function withDecimals(digits: bigint, has: number, wants: number): bigint {
  if (wants >= has) return digits * 10n ** BigInt(wants - has);
  return divided(digits, 10n ** BigInt(has - wants));
}

/** The nearest whole number to `n / by`. */
function divided(n: bigint, by: bigint): bigint {
  const half = (n < 0n ? -n : n) * 2n + by;
  return (n < 0n ? -1n : 1n) * (half / (by * 2n));
}

/** `total` as `amounts` are written in `words`, with `before` and `after` of their signs. */
function said(total: bigint, decimals: number, { amounts, words, before, after, decimal, between }: { amounts: Amount[]; words: string[]; before: string; after: string; decimal: string; between: string }): string {
  const digits = String(total < 0n ? -total : total).padStart(decimals + 1, '0');
  const whole = digits.slice(0, digits.length - decimals);
  const mark = amounts.find((a) => a.group)?.group ?? (amounts.some((a) => a.run) ? '' : between);
  // The usual sign may be the one that this table has before the decimals.
  const group = mark === decimal ? (decimal === ',' ? '.' : ',') : mark;
  const number = whole.replace(/\B(?=(\d{3})+$)/g, group) + (decimals > 0 ? decimal + digits.slice(-decimals) : '');
  const spaced = (sign: string) => sign !== '' && words.some((w) => (sign === before ? w.includes(`${sign} `) || w.includes(`${sign}\u00a0`) : w.includes(` ${sign}`) || w.includes(`\u00a0${sign}`)));
  const shown = `${before}${spaced(before) ? ' ' : ''}${number}${spaced(after) ? ' ' : ''}${after}`;
  if (total >= 0n) return shown;
  return amounts.some((a) => a.brackets) ? `(${shown})` : `-${shown}`;
}

/**
 * The sum of the numbers in `cells`, or their average, or why there is none.
 * What stands before the first of them is a heading.
 */
export function sumOf(cells: string[], language: string, average = false): Sum | { refused: string; /** There are numbers, of more than one kind. */ unlike?: true } {
  const words = cells.map(plain);
  const [usual, between] = signsOf(language);
  const decimal = decimalOf(words, usual);
  const amounts: Amount[] = [];
  const left: string[] = [];
  for (const cell of words) {
    const one = read(cell, decimal);
    if (one) amounts.push(one);
    else if (amounts.length > 0 && !NOTHING.test(cell)) left.push(cell);
  }
  if (amounts.length === 0) return { refused: 'There are no numbers above this cell, or before it in its row, to work with.' };
  const signsAt = (what: 'before' | 'after') => [...new Set(amounts.map((a) => a[what]).filter(Boolean))];
  const signs = [...new Set([...signsAt('before'), ...signsAt('after')])];
  if (signs.length > 1 && signs.some((s) => SIGN.test(s))) return { refused: `These numbers are not all of one kind: some have ${signs[0]} and some ${signs[1]}. They have no ${average ? 'average' : 'sum'}.`, unlike: true };
  let decimals = Math.max(...amounts.map((a) => a.decimals));
  let total = amounts.reduce((sum, a) => sum + withDecimals(a.digits, a.decimals, decimals), 0n);
  const one = (what: 'before' | 'after') => (signsAt(what).length === 1 ? signsAt(what)[0]! : '');
  const [before, after] = [one('before'), one('after')];
  if (average) {
    const count = BigInt(amounts.length);
    // One decimal more than they have says enough, and money has two.
    const wants = total % count === 0n ? decimals : isMoney(amounts) ? Math.max(decimals, 2) : decimals + 1;
    total = divided(withDecimals(total, decimals, wants), count);
    decimals = wants;
  }
  return { text: said(total, decimals, { amounts, words, before, after, decimal, between }), count: amounts.length, left };
}

const isMoney = (amounts: Amount[]) => amounts.some((a) => a.before !== '' || /\p{Sc}/u.test(a.after));

/**
 * Each of `rows` multiplied: the two numbers in it, or null where there are
 * not two, or both are money. A percentage is one, so 20% of £50 is £10.
 */
export function productsOf(rows: readonly (readonly [string, string])[], language: string): (string | null)[] {
  const words = rows.map((row) => row.map(plain));
  const [usual, between] = signsOf(language);
  const decimal = decimalOf(words.flat(), usual);
  const all = words.map((row) => row.map((w) => read(w, decimal)));
  const amounts = all.flat().filter((a) => a !== null);
  return all.map(([a, b]) => {
    if (!a || !b || (isMoney([a]) && isMoney([b]))) return null;
    const money = [a, b].find((x) => isMoney([x]));
    const has = a.decimals + b.decimals + (a.after === '%' ? 2 : 0) + (b.after === '%' ? 2 : 0);
    const exact = a.digits * b.digits;
    // As many as it takes, up to two or what they have themselves; money has all of its own.
    const most = Math.max(2, a.decimals, b.decimals);
    let decimals = Math.min(has, most);
    const least = money?.decimals ?? 0;
    const whole = (n: number) => withDecimals(withDecimals(exact, has, n), n, most) === withDecimals(exact, has, most);
    while (decimals > least && whole(decimals - 1)) decimals -= 1;
    if (money) decimals = decimals > least ? 2 : least;
    return said(withDecimals(exact, has, decimals), decimals, { amounts, words: words.flat(), before: money?.before ?? '', after: money && money.after !== '%' ? money.after : '', decimal, between });
  });
}
