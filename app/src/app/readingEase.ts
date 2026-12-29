// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How easy English writing is to read (issue #511), by the measure of Rudolf
// Flesch that Word gives too: long sentences and long words make it harder.
// Nothing leaves the computer.

export interface Ease {
  /** Of 100, where more is easier. */
  score: number;
  /** Words in a sentence, on average. */
  each: number;
  longest: { words: number; text: string };
}

/** Fewer words than this say little. */
const ENOUGH = 100;

const BANDS: readonly [least: number, words: string][] = [
  [80, 'easy'],
  [60, 'plain English'],
  [50, 'a little hard'],
  [30, 'hard'],
  [0, 'very hard'],
];

export const sayEase = (score: number) => BANDS.find(([least]) => score >= least)![1];

/** About how many syllables a word has. English spelling has no rule for it, but over a page the ones that are off even out. */
export function syllables(word: string): number {
  const letters = word.toLowerCase().normalize('NFD').replace(/[^a-z]/g, '');
  if (letters.length <= 3) return 1;
  const said = letters.replace(/(?:[^laeiouy]es|[^dt]ed|[^laeiouy]e)$/, '').replace(/^y/, '');
  return Math.max(1, said.match(/[aeiouy]{1,2}/g)?.length ?? 1);
}

/** The words of `text` that are said as words, and not a number or a sign. */
const wordsOf = (text: string) => (text.match(/[\p{L}\p{M}\p{N}'’-]+/gu) ?? []).filter((w) => /\p{L}/u.test(w));

/** A stop after one of these is not the end of a sentence. */
const SHORT = /(?:^|[\s(])(?:e\.g|i\.e|etc|cf|vs|no|nos|p|pp|ch|fig|figs|eq|sec|vol|ed|eds|al|mr|mrs|ms|dr|prof|st|\p{Lu})\.$/iu;

function sentences(paragraph: string): string[] {
  const out: string[] = [];
  let start = 0;
  for (const end of paragraph.matchAll(/[.!?…]+["”’)\]]*(?=\s|$)/g)) {
    const to = end.index + end[0].length;
    const next = paragraph.slice(to).trimStart();
    if (end[0] === '.' && next && (SHORT.test(paragraph.slice(start, to)) || /^\p{Ll}/u.test(next))) continue;
    out.push(paragraph.slice(start, to).trim());
    start = to;
  }
  const rest = paragraph.slice(start).trim();
  return rest ? [...out, rest] : out;
}

/** How easy `paragraphs` are to read. Those with no whole sentence, such as headings and cells, do not count. Null where there is too little. */
export function readingEase(paragraphs: readonly string[]): Ease | null {
  let [words, parts, count] = [0, 0, 0];
  let longest = { words: 0, text: '' };
  for (const p of paragraphs) {
    if (!/[.!?…]["”’)\]]*$/.test(p.trim())) continue;
    for (const text of sentences(p.replaceAll('\ufffc', ' '))) {
      const said = wordsOf(text);
      if (said.length === 0) continue;
      count++;
      words += said.length;
      for (const w of said) parts += syllables(w);
      if (said.length > longest.words) longest = { words: said.length, text: text.replace(/\s+/g, ' ') };
    }
  }
  if (words < ENOUGH) return null;
  const score = 206.835 - 1.015 * (words / count) - 84.6 * (parts / words);
  return { score: Math.round(Math.min(Math.max(score, 0), 100)), each: Math.round(words / count), longest };
}
