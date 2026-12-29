// SPDX-License-Identifier: AGPL-3.0-or-later
import { expect, it } from 'vitest';

import { chartData } from './tableData.ts';

it('has the numbers of a table, with names for its columns and no totals (#492)', () => {
  const rows = [
    ['Port', 'Ships', ''],
    ['Hull, east', '1,200', '3'],
    ['The "Quay"', '80', ''],
    ['', '', ''],
    ['Total', '1,280', '3'],
  ];
  expect(chartData(rows, true)).toBe('Port,Ships,Column 3\n"Hull, east","1,200",3\n"The ""Quay""",80,\n');
  expect(chartData([['Hull', '£3'], ['Goole', '£4']], false)).toBe('Column 1,Column 2\nHull,£3\nGoole,£4\n');
  // Cells from a spreadsheet have their names in the first row, whether or not it is a heading.
  expect(chartData([['Port', 'Ships'], ['Hull', '3'], ['Goole', '4']], false)).toBe('Port,Ships\nHull,3\nGoole,4\n');
  expect(chartData([['a', 'a', 'a'], ['1', '2', '3']], true)).toBe('a,a 2,a 3\n1,2,3\n');
});

it('is nothing where a table has no numbers', () => {
  expect(chartData([['Day', 'Opens'], ['Monday', 'Ada']], true)).toBeNull();
  expect(chartData([['2024', '2025']], true)).toBeNull();
});
