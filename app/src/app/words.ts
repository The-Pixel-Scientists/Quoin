// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How long the writing is, in words, and the most it may have (issue #490).
// A limit is the writer's own business, so it stays on this computer and is
// no part of the document.

/** Words that are no part of the text itself. */
export interface Apart {
  headings: number;
  notes: number;
  tables: number;
}

export interface Length {
  words: number;
  apart?: Apart;
}

export interface Limit {
  most: number;
  /** Only the words of the text itself count. */
  alone: boolean;
}

const KEY = 'quoin.wordLimits';
/** Documents whose limit is kept, the oldest going first. */
const KEPT = 200;

function limits(): [document: string, limit: Limit][] {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(kept) ? (kept as [string, Limit][]).filter((k) => Array.isArray(k) && Number.isInteger(k[1]?.most) && k[1].most > 0) : [];
  } catch {
    // Storage that is refused or damaged has none.
    return [];
  }
}

export const limitOf = (document: string): Limit | null => limits().find(([d]) => d === document)?.[1] ?? null;

export function keepLimit(document: string, limit: Limit | null) {
  const others = limits().filter(([d]) => d !== document);
  try {
    localStorage.setItem(KEY, JSON.stringify([...(limit ? [[document, limit]] : []), ...others].slice(0, KEPT)));
  } catch {
    // It holds until the window closes.
  }
}

export const apartFrom = ({ apart }: Length) => (apart ? apart.headings + apart.notes + apart.tables : 0);

/** The words of both together. */
export function together(one: Length, other: Length | null): Length {
  if (!other) return one;
  const sum = (what: keyof Apart) => (one.apart?.[what] ?? 0) + (other.apart?.[what] ?? 0);
  return { words: one.words + other.words, apart: { headings: sum('headings'), notes: sum('notes'), tables: sum('tables') } };
}

export function sayReading(words: number): string {
  const minutes = (each: number) => Math.max(1, Math.round(words / each));
  const [quiet, aloud] = [minutes(240), minutes(130)];
  return `About ${quiet === 1 ? 'a minute' : `${quiet.toLocaleString()} minutes`} to read${aloud > quiet ? `, or ${aloud.toLocaleString()} aloud` : ''}`;
}

const inWords = (n: number) => (n === 1 ? '1 word' : `${n.toLocaleString()} words`);

/** How much of the limit `length` takes, or how far over it is. */
export function sayLimit(length: Length, { most, alone }: Limit): string {
  const words = length.words - (alone ? apartFrom(length) : 0);
  return words > most ? `${inWords(words)}, ${(words - most).toLocaleString()} over the limit` : `${words.toLocaleString()} of ${inWords(most)}`;
}

/** How long the writing is: this file's words, and the whole document's where it has more files (#212). With some `chosen`, how many of them. */
export function sayWords(here: Length, rest: (Length & { files: number }) | null, main: boolean, chosen: number, limit: Limit | null = null): string {
  const all = together(here, rest);
  const many = !!rest?.files && !main;
  if (limit) {
    const parts = [chosen > 0 && `${inWords(chosen)} selected`, many && `${inWords(here.words)} here`, sayLimit(all, limit)];
    return parts.filter(Boolean).join(', ');
  }
  if (chosen > 0) return `${chosen.toLocaleString()} of ${sayWords(here, rest, main, 0)}`;
  return many ? `${inWords(here.words)}, ${all.words.toLocaleString()} in the whole document` : inWords(all.words);
}
