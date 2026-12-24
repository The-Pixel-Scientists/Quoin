// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, it } from 'vitest';

import recorded from '../sample/pages.json';
import { inRuns } from './runs.ts';

const letter = (id: string, x: string, fill = '#000000') => `<use xlink:href="#g${id}" x="${x}" y="0" fill="${fill}" fill-rule="nonzero"/>`;
const shape = (id: string, d: string) => `<symbol id="g${id}" overflow="visible"><path d="${d}" fill="none"/></symbol>`;

it('makes one shape of the letters of a run', () => {
  const defs = `<defs>${shape('A1', 'M 0 0m 1 2l 3 0Z ')}${shape('B2', 'M 0 0m 5 5h 1Z ')}</defs>`;
  const drawn = inRuns(`<g>${letter('A1', '0')}${letter('B2', '7.5')}${letter('A1', '9', '#ff0000')}</g><g>${letter('A1', '4')}</g>${defs}`);
  // Another colour is another shape, and a letter alone is left as it is.
  expect(drawn).toBe(`<g><path fill="#000000" fill-rule="nonzero" d="M 0 0m 1 2l 3 0Z M 7.5 0m 5 5h 1Z "/><path fill="#ff0000" fill-rule="nonzero" d="M 9 0m 1 2l 3 0Z "/></g><g>${letter('A1', '4')}</g>${defs}`);
});

it('leaves what it does not know as it is', () => {
  // A picture for a letter, a shape that says where it is, and a shade.
  const picture = `${letter('A1', '0')}${letter('C3', '7')}${shape('A1', 'M 0 0m 1 2Z ')}`;
  const placed = `${letter('A1', '0')}${letter('A1', '7')}${shape('A1', 'M 0 0L 1 2Z ')}`;
  const shaded = `${letter('A1', '0', 'url(#s1)')}${letter('A1', '7', 'url(#s1)')}${shape('A1', 'M 0 0m 1 2Z ')}`;
  for (const svg of [picture, placed, shaded, '<svg></svg>']) expect(inRuns(svg)).toBe(svg);
});

it('leaves few letters on a page that Typst drew', () => {
  const { svg } = recorded.pages[0]!;
  const letters = (s: string) => s.split('<use ').length - 1;
  expect(letters(svg)).toBeGreaterThan(300);
  expect(letters(inRuns(svg))).toBeLessThan(20);
});
