// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { HANDLES, SMALLEST, boxBetween, columnEdges, linesOn, mmText, moveBox, sizeBox, tidyAngle, toPt, turnBox, usualMargins } from './geometry.ts';
import type { Box, PageGrid } from './geometry.ts';
import { USUAL_GRID, readGrid } from './look.ts';

const box: Box = { x: 100, y: 100, width: 80, height: 40, rotate: 0 };
const grid: PageGrid = { width: 400, height: 600, margins: { top: 50, right: 50, bottom: 50, left: 50 }, columns: 3, gutter: 15, rows: 0, line: 12, sure: true };
const handle = (id: string) => HANDLES.find((h) => h.id === id)!;

/** Where a corner of a turned box is on the page. */
function corner(b: Box, sx: -1 | 1, sy: -1 | 1) {
  const a = (b.rotate * Math.PI) / 180;
  const px = (sx * b.width) / 2;
  const py = (sy * b.height) / 2;
  return [b.x + b.width / 2 + px * Math.cos(a) - py * Math.sin(a), b.y + b.height / 2 + px * Math.sin(a) + py * Math.cos(a)];
}

describe('snapping', () => {
  const lines = linesOn(grid, [{ x: 200, y: 300, width: 60, height: 60, rotate: 0 }]);

  it('lines up with margins, columns, lines of text and other frames', () => {
    expect(columnEdges(grid)).toEqual([
      [50, 140],
      [155, 245],
      [260, 350],
    ]);
    // Left edge to the margin; top to the second line of text.
    expect(moveBox(box, -47, -37, lines, 5)).toEqual({ box: { ...box, x: 50, y: 62 }, x: 50, y: 62 });
    // Right edge to a column's right edge.
    expect(moveBox(box, 63, 0, lines, 5).box.x).toBe(165);
    // Left edge to another frame's left edge.
    expect(moveBox(box, 98, 0, lines, 3).x).toBe(200);
  });

  it('leaves a frame where it is let go when there is nothing near, or snapping is off', () => {
    expect(moveBox(box, 1, 1, { x: [], y: [] }, 5).box).toEqual({ ...box, x: 101, y: 101 });
    expect(moveBox(box, -47, -37, null, 5)).toEqual({ box: { ...box, x: 53, y: 63 }, x: null, y: null });
  });

  it('snaps a turned frame by its middle only', () => {
    const turned = { ...box, rotate: 30 };
    // The middle is at 140; 58 across puts it near the page's middle, 200.
    expect(moveBox(turned, 58, 0, { x: [200, 158], y: [] }, 5).box.x).toBe(160);
  });
});

describe('sizing', () => {
  it('moves only the edges the handle holds', () => {
    expect(sizeBox(box, handle('e'), 20, 99, null, 5).box).toEqual({ ...box, width: 100 });
    expect(sizeBox(box, handle('nw'), 10, -10, null, 5).box).toEqual({ x: 110, y: 90, width: 70, height: 50, rotate: 0 });
    expect(sizeBox(box, handle('se'), 0, 0, { x: [183], y: [138] }, 5).box).toEqual({ ...box, width: 83, height: 38 });
  });

  it('never turns a frame inside out', () => {
    const small = sizeBox(box, handle('w'), 500, 0, null, 5).box;
    expect(small.width).toBe(SMALLEST);
    expect(small.x + small.width).toBeCloseTo(180);
  });

  it('keeps the far corner still on a turned frame', () => {
    const turned = { ...box, rotate: 35 };
    const sized = sizeBox(turned, handle('se'), 30, 12, null, 5).box;
    const [ax, ay] = corner(turned, -1, -1);
    const [bx, by] = corner(sized, -1, -1);
    expect(bx).toBeCloseTo(ax!, 6);
    expect(by).toBeCloseTo(ay!, 6);
    // The handle's own corner followed the pointer.
    const [cx, cy] = corner(turned, 1, 1);
    const [dx, dy] = corner(sized, 1, 1);
    expect(dx! - cx!).toBeCloseTo(30, 6);
    expect(dy! - cy!).toBeCloseTo(12, 6);
  });
});

describe('turning and measuring', () => {
  it('points the top at the pointer and settles on each 15 degrees', () => {
    expect(turnBox(box, 140, 0, true).rotate).toBe(0);
    expect(turnBox(box, 300, 120, false).rotate).toBe(90);
    expect(turnBox(box, 243, 23, true).rotate).toBe(45);
    expect(turnBox(box, 243, 23, false).rotate).not.toBe(45);
    expect([tidyAngle(180), tidyAngle(-190), tidyAngle(361.04), tidyAngle(-0.01)]).toEqual([-180, 170, 1, 0]);
  });

  it('writes millimetres plainly', () => {
    expect([mmText(toPt(20)), mmText(toPt(12.345)), mmText(-0.0001)]).toEqual(['20', '12.35', '0']);
    expect(boxBetween(30, 40, 10, 5)).toEqual({ x: 10, y: 5, width: 20, height: 35, rotate: 0 });
    expect(usualMargins(595.28, 841.89).top).toBeCloseTo(70.87, 1);
  });
});

describe('the template’s grid', () => {
  it('is read from look.toml, with the usual one for what is missing or wrong', () => {
    expect(readGrid('[grid]\ncolumns = 6\nrows = 8\ngutter = 4')).toEqual({ columns: 6, rows: 8, gutter: toPt(4) });
    expect(readGrid('[grid]\ncolumns = 0\ngutter = "wide"')).toEqual(USUAL_GRID);
    expect(readGrid('not toml [')).toEqual(USUAL_GRID);
    expect(readGrid('[page]\ntop = 20')).toEqual(USUAL_GRID);
  });
});
