// SPDX-License-Identifier: AGPL-3.0-or-later
import { expect, it } from 'vitest';

import { readingEase, sayEase, syllables } from './readingEase.ts';

it('knows about how many syllables words have', () => {
  const words = { cat: 1, table: 2, water: 2, walked: 1, wanted: 2, area: 2, reading: 2, organisation: 5, safe: 1, Yes: 1, 'far-off': 2 };
  expect(Object.fromEntries(Object.keys(words).map((w) => [w, syllables(w)]))).toEqual(words);
});

it('tells easy writing from hard', () => {
  const easy = readingEase(Array.from({ length: 12 }, () => 'The cat sat on the mat. It was warm there, and the dog came too.'))!;
  expect([easy.score > 90, easy.each, sayEase(easy.score)]).toEqual([true, 8, 'easy']);
  const hard = readingEase(Array.from({ length: 7 }, () => 'The implementation of organisational accountability necessitates comprehensive evaluation of institutional responsibilities, notwithstanding considerable operational uncertainty regarding intergovernmental administrative arrangements.'))!;
  expect([hard.score, sayEase(hard.score)]).toEqual([0, 'very hard']);
});

it('counts whole sentences, and not headings, cells or numbers', () => {
  const text = ['Results', 'Port', 'We asked e.g. Dr. Jones and 2.5 of the others in Hull, etc. and so on (see fig. 3).', 'Why? “It works.” So we went'];
  const long = `${'word '.repeat(120)}end.`;
  // The last of them ends in no stop.
  const ease = readingEase([...text, long, 'It is short.'])!;
  expect(ease.longest.words).toBe(121);
  expect(ease.each).toBe(Math.round((17 + 121 + 3) / 3));
  expect(readingEase(['Too little to go by.'])).toBeNull();
});
