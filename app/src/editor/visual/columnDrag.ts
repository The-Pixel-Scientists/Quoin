// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Dragging the edge of a table's column (issue #431). The table follows the
// pointer, and the document hears of it once, when the button is let go.

import type { EditorView } from 'prosemirror-view';

import { measured, pulled, widthsOf } from './columns.ts';

/** How near the pointer has to be to an edge, in pixels. */
const NEAR = 5;
/** Less than this is a click with an unsteady hand. */
const MOVED = 3;

export interface Edge {
  table: HTMLElement;
  /** Where the table is in the document that is shown. */
  pos: number;
  /** The column before the edge. */
  column: number;
  fromRight: boolean;
}

/** The edge between two columns, or at the end of the last, that the pointer is on. */
export function edgeUnder(view: EditorView, e: MouseEvent): Edge | null {
  const cell = e.target instanceof Element && !e.target.closest('[data-action]') ? e.target.closest<HTMLElement>('.q-cell') : null;
  const table = cell?.closest<HTMLElement>('.q-table');
  if (!cell || !table || !view.dom.contains(table)) return null;
  const { left, right } = cell.getBoundingClientRect();
  const fromRight = getComputedStyle(table).direction === 'rtl';
  const [start, end] = fromRight ? [right, left] : [left, right];
  const atEnd = Math.abs(e.clientX - end) <= NEAR;
  if (!atEnd && Math.abs(e.clientX - start) > NEAR) return null;
  const place = view.state.doc.resolve(view.posAtDOM(cell, 0));
  for (let depth = place.depth; depth > 0; depth--) {
    const node = place.node(depth);
    if (node.type.name !== 'cell') continue;
    const { column, span } = node.attrs as { column: number; span: number };
    const before = atEnd ? column + span - 1 : column - 1;
    return before < 0 ? null : { table, pos: place.before(depth - 2), column: before, fromRight };
  }
  return null;
}

/** The width of each column as it is drawn. */
const drawnWidths = (table: HTMLElement) => getComputedStyle(table).gridTemplateColumns.split(' ').map(parseFloat);

/**
 * Follows the pointer from `e`, which pressed the button on `edge`. `done`
 * gets what the widths are then, and answers whether the document took them.
 * With nothing moved it was a click, and Escape puts everything back.
 */
export function dragEdge(view: EditorView, edge: Edge, e: MouseEvent, done: (widths: string[]) => Promise<boolean>, clicked: () => void) {
  const { table, column, fromRight } = edge;
  const before = drawnWidths(table);
  const box = getComputedStyle(table.parentElement!);
  const room = table.parentElement!.clientWidth - parseFloat(box.paddingLeft) - parseFloat(box.paddingRight);
  const was = widthsOf(view.state.doc.nodeAt(edge.pos)!.attrs as { widths: string | null; columns: number });
  const style = table.getAttribute('style') ?? '';
  // One in the middle of the page grows at both sides, so its edge keeps up
  // with the pointer only when it grows twice as much.
  const last = column === before.length - 1;
  const twice = last && view.state.doc.nodeAt(edge.pos)!.attrs['stands'] === 'middle';
  let now = before;
  let moved = false;
  const move = (m: MouseEvent) => {
    const by = (m.clientX - e.clientX) * (fromRight ? -1 : 1);
    if (!moved && Math.abs(by) < MOVED) return;
    moved = true;
    now = pulled(before, column, twice ? by * 2 : by, room);
    table.style.gridTemplateColumns = now.map((w) => `${w}px`).join(' ');
    table.style.width = `${now.reduce((a, b) => a + b, 0)}px`;
  };
  const end = (keep: boolean) => {
    window.removeEventListener('mousemove', move);
    window.removeEventListener('mouseup', up);
    window.removeEventListener('keydown', key, true);
    document.documentElement.classList.remove('q-pulling');
    const back = () => table.setAttribute('style', style);
    if (!keep) back();
    else if (!moved) clicked();
    else void done(measured(was, before, now, room)).then((taken) => taken || back());
  };
  const up = (m: MouseEvent) => {
    move(m);
    end(true);
  };
  const key = (k: KeyboardEvent) => {
    if (k.key !== 'Escape') return;
    k.preventDefault();
    k.stopPropagation();
    end(false);
  };
  window.addEventListener('mousemove', move);
  window.addEventListener('mouseup', up);
  window.addEventListener('keydown', key, true);
  document.documentElement.classList.add('q-pulling');
}
