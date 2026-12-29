// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Looks through the guide. Every word must start one in the passage; what
// it is about counts for more than what it says in passing.

import { gist, nearly, plain } from '../shell/words.ts';
import type { Passage } from './pages.ts';

const words = (s: string) => plain(s).split(' ');
/** "tables" is after a table too. */
const single = (w: string) => (w.length > 3 && w.endsWith('s') ? w.slice(0, -1) : w);

/** Words that people have for the same thing, where the guide uses only one of them. */
const SAME = ['bigger larger enlarge', 'photo image picture photograph', 'excel spreadsheet csv', 'delete remove', 'formula equation', 'maths equation', 'toc contents', 'bibliography sources', 'landscape sideways', 'capital uppercase capitals', 'watermark draft', 'colour color', 'centre center', 'grey gray', 'dictionary spelling'].map((s) => s.split(' '));
const others = (w: string) => SAME.filter((s) => s.includes(w)).flat();

type Fits = (typed: string, word: string) => boolean;
const starts: Fits = (typed, word) => word.startsWith(single(typed));
const almost: Fits = (typed, word) => starts(typed, word) || (typed.length > 3 && nearly(typed, word));

function rate(p: Passage, phrase: string, typed: readonly string[], fits: Fits, all: boolean): number {
  const parts: [string[], number][] = [
    [words(p.title), 6],
    [words(p.names), 4],
    [words(`${p.heading} ${p.pageTitle}`), 3],
    [words(p.text), 1],
  ];
  let total = 0;
  let met = 0;
  for (const t of typed) {
    const before = total;
    for (const [where, worth] of parts) if ([t, ...others(t)].some((o) => where.some((w) => fits(o, w)))) total += worth;
    if (total > before) met += 1;
  }
  if (all ? met < typed.length : met * 2 <= typed.length) return 0;
  // What it says first is what it is mostly about.
  if (parts[3]![0].slice(0, 12).some((w) => typed.some((t) => fits(t, w)))) total += 1;
  // The words together, as they were typed, count for more than apart.
  for (const said of new Set([phrase, typed.join(' ')])) if (said.includes(' ')) for (const [where, worth] of parts) if (where.join(' ').includes(said)) total += worth;
  // Bringing files in and out says a little about everything.
  const aside = ['importing', 'exporting'].includes(p.page) && !typed.some((t) => words(p.pageTitle).some((w) => fits(t, w)));
  return total * (met / typed.length) * (aside ? 0.6 : 1);
}

/** The passages that answer `query`, the best first. `strictly` leaves out what only nearly does. */
export function searchGuide(all: readonly Passage[], query: string, max = 30, strictly = false): Passage[] {
  const typed = [...new Set(gist(query).split(' '))].filter(Boolean);
  if (typed.length === 0) return [];
  const by = (fits: Fits, every: boolean) => {
    const seen = new Set<string>();
    return all
      .map((p) => ({ p, r: rate(p, plain(query), typed, fits, every) }))
      .filter((x) => x.r > 0)
      .sort((a, b) => b.r - a.r)
      .filter(({ p }) => {
        // Two paragraphs under one heading are one answer.
        const key = `${p.page} ${p.title}`;
        return !seen.has(key) && seen.add(key);
      })
      .slice(0, max)
      .map((x) => x.p);
  };
  const tries: [Fits, boolean][] = strictly ? [[starts, true]] : [[starts, true], [almost, true], [almost, false]];
  for (const [fits, every] of tries) {
    const some = by(fits, every);
    if (some.length > 0) return some;
  }
  return [];
}
