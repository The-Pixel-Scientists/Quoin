// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The sums behind frames on the page (issue #34): moving, sizing and
// turning, and snapping to the page's margins, columns and lines of text
// and to other frames. Everything is in points from the page's top left
// corner, as Typst counts; a turn is in degrees clockwise about the middle.

export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
  rotate: number;
}

export interface Margins {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

/** What the guides on a page follow. */
export interface PageGrid {
  width: number;
  height: number;
  margins: Margins;
  /** Columns across the text, and the space between them. */
  columns: number;
  gutter: number;
  /** Rows down the text; 0 for none, when the lines of text guide instead. */
  rows: number;
  /** From one line of text to the next; 0 when not known. */
  line: number;
  /** Whether a frame has told where the margins are; until then they are a guess, not drawn. */
  sure: boolean;
}

/** Points in a millimetre. */
export const PT_PER_MM = 72 / 25.4;
export const toMm = (pt: number) => pt / PT_PER_MM;
export const toPt = (mm: number) => mm * PT_PER_MM;

/** The smallest side a frame can be dragged to: 2 mm. */
export const SMALLEST = toPt(2);

/** Millimetres to at most two places, for a box to type in. */
export const mmText = (pt: number) => String(Math.round(toMm(pt) * 100) / 100 || 0);

/** An angle from -180 up to 180, to one place. */
export function tidyAngle(degrees: number): number {
  const turned = ((((degrees + 180) % 360) + 360) % 360) - 180;
  return Math.round(turned * 10) / 10 || 0;
}

/** Lines a frame's edges and middle can snap to. */
export interface Lines {
  x: number[];
  y: number[];
}

/** The columns' left and right edges across a page's text. */
export function columnEdges(g: PageGrid): [number, number][] {
  const across = g.width - g.margins.left - g.margins.right;
  const wide = (across - g.gutter * (g.columns - 1)) / g.columns;
  if (g.columns < 1 || wide <= 0) return [];
  return Array.from({ length: g.columns }, (_, i) => {
    const left = g.margins.left + i * (wide + g.gutter);
    return [left, left + wide];
  });
}

/** The rows' top and bottom edges down a page's text. */
export function rowEdges(g: PageGrid): [number, number][] {
  const down = g.height - g.margins.top - g.margins.bottom;
  const tall = (down - g.gutter * (g.rows - 1)) / g.rows;
  if (g.rows < 1 || tall <= 0) return [];
  return Array.from({ length: g.rows }, (_, i) => {
    const top = g.margins.top + i * (tall + g.gutter);
    return [top, top + tall];
  });
}

/** Where lines of text start, down the page. */
export function lineTops(g: PageGrid): number[] {
  if (g.line < 2) return [];
  const out: number[] = [];
  for (let y = g.margins.top; y <= g.height - g.margins.bottom + 0.01; y += g.line) out.push(y);
  return out;
}

/** Everything to snap to on a page, other than the frame being moved. */
export function linesOn(g: PageGrid, others: readonly Box[]): Lines {
  const x = [0, g.width / 2, g.width, g.margins.left, g.width - g.margins.right, ...columnEdges(g).flat()];
  const y = [0, g.height / 2, g.height, g.margins.top, g.height - g.margins.bottom, ...(g.rows > 0 ? rowEdges(g).flat() : lineTops(g))];
  for (const o of others) {
    // A turned frame has no straight edges to line up with, only a middle.
    if (o.rotate === 0) {
      x.push(o.x, o.x + o.width);
      y.push(o.y, o.y + o.height);
    }
    x.push(o.x + o.width / 2);
    y.push(o.y + o.height / 2);
  }
  return { x, y };
}

/** The nearest line to any of `points` within `reach`: how far to move, and the line. */
function nearest(points: readonly number[], lines: readonly number[], reach: number): { by: number; line: number } | null {
  let best: { by: number; line: number } | null = null;
  for (const p of points)
    for (const line of lines) {
      const by = line - p;
      if (Math.abs(by) <= reach && (best === null || Math.abs(by) < Math.abs(best.by) - 1e-9)) best = { by, line };
    }
  return best;
}

export interface Snapped {
  box: Box;
  /** The lines it snapped to, to draw. */
  x: number | null;
  y: number | null;
}

/** Moves a box by (`dx`, `dy`), then onto lines within `reach` points. No lines means no snapping. */
export function moveBox(start: Box, dx: number, dy: number, lines: Lines | null, reach: number): Snapped {
  const box = { ...start, x: start.x + dx, y: start.y + dy };
  if (!lines) return { box, x: null, y: null };
  const middle = [box.x + box.width / 2, box.y + box.height / 2] as const;
  const straight = box.rotate === 0;
  const x = nearest(straight ? [box.x, box.x + box.width, middle[0]] : [middle[0]], lines.x, reach);
  const y = nearest(straight ? [box.y, box.y + box.height, middle[1]] : [middle[1]], lines.y, reach);
  return { box: { ...box, x: box.x + (x?.by ?? 0), y: box.y + (y?.by ?? 0) }, x: x?.line ?? null, y: y?.line ?? null };
}

/** Which edges a handle moves: -1 the left or top, 1 the right or bottom, 0 neither. */
export interface Handle {
  id: string;
  x: -1 | 0 | 1;
  y: -1 | 0 | 1;
}

export const HANDLES: readonly Handle[] = [
  { id: 'nw', x: -1, y: -1 },
  { id: 'n', x: 0, y: -1 },
  { id: 'ne', x: 1, y: -1 },
  { id: 'e', x: 1, y: 0 },
  { id: 'se', x: 1, y: 1 },
  { id: 's', x: 0, y: 1 },
  { id: 'sw', x: -1, y: 1 },
  { id: 'w', x: -1, y: 0 },
];

/**
 * Drags a handle by (`dx`, `dy`) on the page. The opposite edge or corner
 * stays where it is, also when the frame is turned.
 */
export function sizeBox(start: Box, handle: Handle, dx: number, dy: number, lines: Lines | null, reach: number): Snapped {
  const a = (start.rotate * Math.PI) / 180;
  const cos = Math.cos(a);
  const sin = Math.sin(a);
  // The drag along the frame's own sides.
  let along = dx * cos + dy * sin;
  let down = -dx * sin + dy * cos;
  let snapX: number | null = null;
  let snapY: number | null = null;
  if (lines && start.rotate === 0) {
    if (handle.x !== 0) {
      const edge = handle.x < 0 ? start.x : start.x + start.width;
      const hit = nearest([edge + along], lines.x, reach);
      if (hit) {
        along += hit.by;
        snapX = hit.line;
      }
    }
    if (handle.y !== 0) {
      const edge = handle.y < 0 ? start.y : start.y + start.height;
      const hit = nearest([edge + down], lines.y, reach);
      if (hit) {
        down += hit.by;
        snapY = hit.line;
      }
    }
  }
  const width = handle.x === 0 ? start.width : Math.max(SMALLEST, start.width + handle.x * along);
  const height = handle.y === 0 ? start.height : Math.max(SMALLEST, start.height + handle.y * down);
  // Keep the side opposite the handle still: the middle moves half as far
  // as the sides grew, along the frame's own sides.
  const mx = (handle.x * (width - start.width)) / 2;
  const my = (handle.y * (height - start.height)) / 2;
  const cx = start.x + start.width / 2 + mx * cos - my * sin;
  const cy = start.y + start.height / 2 + mx * sin + my * cos;
  return { box: { x: cx - width / 2, y: cy - height / 2, width, height, rotate: start.rotate }, x: snapX, y: snapY };
}

/** Turns a frame so that its top points at (`px`, `py`), settling on each 15 degrees when snapping. */
export function turnBox(start: Box, px: number, py: number, snap: boolean): Box {
  const angle = (Math.atan2(px - (start.x + start.width / 2), start.y + start.height / 2 - py) * 180) / Math.PI;
  const step = Math.round(angle / 15) * 15;
  return { ...start, rotate: tidyAngle(snap && Math.abs(angle - step) <= 4 ? step : angle) };
}

/** The box between two corners of a drag, whichever way it went. */
export function boxBetween(ax: number, ay: number, bx: number, by: number): Box {
  return { x: Math.min(ax, bx), y: Math.min(ay, by), width: Math.abs(bx - ax), height: Math.abs(by - ay), rotate: 0 };
}

/** The typical page margin Typst uses when the document sets none. */
export function usualMargins(width: number, height: number): Margins {
  const m = (Math.min(width, height) * 2.5) / 21;
  return { top: m, right: m, bottom: m, left: m };
}

/** Whether two places are the same on paper, to a fiftieth of a millimetre. */
export function sameBox(a: Box, b: Box): boolean {
  const near = (p: number, q: number) => Math.abs(p - q) < 0.06;
  return near(a.x, b.x) && near(a.y, b.y) && near(a.width, b.width) && near(a.height, b.height) && near(a.rotate, b.rotate);
}
