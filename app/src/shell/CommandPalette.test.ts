// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, it } from 'vitest';

import { score } from './CommandPalette.tsx';

it('puts whole words before the middles of others', () => {
  expect(score('Add a chart graph', 'graph')).toBeGreaterThan(score('Centre the paragraph', 'graph'));
  // Bits of words still count: part of a file’s name is a way to find it.
  expect(score('data/oldsurvey.csv', 'survey.csv')).toBeGreaterThan(0);
  expect(score('Heading 2', 'heading 2')).toBeGreaterThan(score('2 The harbours heading section', 'heading 2'));
  expect(score('Add a table', 'table picture')).toBe(0);
  expect(score('Today’s date', 'today’s')).toBeGreaterThan(0);
  // Signs alone are not in any name, and nothing typed is everything.
  expect(score('Add a table', '???')).toBe(0);
  expect(score('Add a table', ' ')).toBe(1);
});
