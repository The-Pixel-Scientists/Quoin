// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The grid a document's template sets, read from `template/look.toml`
// (issues #30 and #34):
//
//   [grid]
//   columns = 6
//   rows = 8
//   gutter = 5     # millimetres
//
// A document without one gets twelve columns, 5 mm apart, and follows its
// lines of text down the page.

import { parse } from 'smol-toml';

import { LOOK_FILE } from '../template/look.ts';
import { toPt } from './geometry.ts';

export { LOOK_FILE };

export interface Grid {
  columns: number;
  rows: number;
  /** Points. */
  gutter: number;
}

export const USUAL_GRID: Grid = { columns: 12, rows: 0, gutter: toPt(5) };

/** The grid in a look file; anything missing or unreadable is as usual. */
export function readGrid(toml: string): Grid {
  let grid: unknown;
  try {
    grid = parse(toml)['grid'];
  } catch {
    return USUAL_GRID;
  }
  if (typeof grid !== 'object' || grid === null) return USUAL_GRID;
  const g = grid as Record<string, unknown>;
  const count = (v: unknown, least: number, usual: number) => (typeof v === 'number' && Number.isInteger(v) && v >= least && v <= 60 ? v : usual);
  return {
    columns: count(g['columns'], 1, USUAL_GRID.columns),
    rows: count(g['rows'], 0, USUAL_GRID.rows),
    gutter: typeof g['gutter'] === 'number' && g['gutter'] >= 0 && g['gutter'] < 100 ? toPt(g['gutter']) : USUAL_GRID.gutter,
  };
}
