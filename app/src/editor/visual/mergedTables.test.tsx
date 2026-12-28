// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Tables with merged cells, two rows of headings and a row of totals.

import { act, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { readClipboard } from './clipboard.ts';
import { Copier, copiedText } from './copied.ts';
import { TableTools } from './FigureTools.tsx';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import type { EditorView } from './model.ts';
import { build } from './model.ts';
import sample from './tables-view.json';

const view = sample as EditorView;
const cells = build(view).blocks.filter((b) => b.role === 'cell');
const NAMES = ['Area', 'Score', '2024', '2025', 'North', '1', '2', '3', '4', 'South', '5', '6', 'All', '21'];
const cellOf = (name: string) => cells[NAMES.indexOf(name)]!;

// There is no layout here to tell the last line of a cell from.
beforeEach(() => void vi.spyOn(PMView.prototype, 'endOfTextblock').mockReturnValue(true));
afterEach(() => vi.restoreAllMocks());

it('puts every cell where the page has it, the headings and totals too', () => {
  const places = cells.map(({ cell }) => [cell!.row, cell!.column, cell!.deep, cell!.span, cell!.side, cell!.part.name]);
  expect(Object.fromEntries(NAMES.map((name, n) => [name, places[n]]))).toEqual({
    Area: [0, 0, 2, 1, 'left', 'header'],
    Score: [0, 1, 1, 2, 'right', 'header'],
    2024: [1, 1, 1, 1, 'right', 'header'],
    2025: [1, 2, 1, 1, 'center', 'header'],
    North: [2, 0, 2, 1, 'left', 'body'],
    1: [2, 1, 1, 1, 'right', 'body'],
    2: [2, 2, 1, 1, 'center', 'body'],
    3: [3, 1, 1, 1, 'right', 'body'],
    4: [3, 2, 1, 1, 'left', 'body'],
    South: [4, 0, 1, 1, 'left', 'body'],
    5: [4, 1, 1, 1, 'right', 'body'],
    6: [4, 2, 1, 1, 'center', 'body'],
    All: [5, 0, 1, 1, 'left', 'footer'],
    21: [5, 1, 1, 2, 'right', 'footer'],
  });
  expect(cellOf('North').cell).toMatchObject({ rows: 6, columns: 3, hasHeader: true, part: { from: 2, to: 5 } });
});

it('draws a merged cell over the places it covers, and says so to a screen reader', () => {
  render(<VisualEditor file="main.typ" view={view} send={vi.fn()} onView={() => {}} onRefused={() => {}} onCaret={() => {}} onPlace={() => {}} />);
  const north = screen.getByRole('cell', { name: 'North' });
  expect(north.getAttribute('aria-rowspan')).toBe('2');
  expect(north.getAttribute('style')).toContain('3 / 1 / span 2 / span 1');
  expect(screen.getByRole('columnheader', { name: 'Score' }).getAttribute('aria-colspan')).toBe('2');
  expect(screen.getByRole('cell', { name: '21' }).style.textAlign).toBe('right');
});

it('goes up and down through merged cells with the arrow keys', () => {
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={vi.fn()} onView={() => {}} onRefused={() => {}} onCaret={() => {}} onPlace={() => {}} />);
  const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
  const walk = (from: string, key: string, times: number) => {
    act(() => ref.current!.reveal(cellOf(from).src.start + 1));
    return Array.from({ length: times }, () => {
      fireEvent.keyDown(box, { key });
      const at = ref.current!.selection()?.from ?? -1;
      return NAMES[cells.findIndex((c) => at >= c.src.start && at <= c.src.end)];
    });
  };
  expect(walk('Area', 'ArrowDown', 4)).toEqual(['North', 'South', 'All', undefined]);
  expect(walk('6', 'ArrowUp', 4)).toEqual(['4', '2', '2025', 'Score']);
  expect(walk('6', 'ArrowDown', 1)).toEqual(['21']);
});

it('is copied as a table, which a spreadsheet and Quoin itself can read', () => {
  const { doc } = build(view);
  const all = doc.slice(0, doc.content.size);
  const html = document.createElement('div');
  html.append(new Copier().serializeFragment(all.content));
  const [table] = readClipboard(html.innerHTML)!;
  const spans = table!.type === 'table' ? table!.rows.map((row) => row.map((c) => [c.columns, c.rows])) : [];
  expect(table).toMatchObject({ type: 'table', header: 2 });
  expect(spans).toEqual([[[1, 2], [2, 1]], [[1, 1], [1, 1]], [[1, 2], [1, 1], [1, 1]], [[1, 1], [1, 1]], [[1, 1], [1, 1], [1, 1]], [[1, 1], [2, 1]]]);
  expect(html.querySelector('td')!.style.textAlign).toBe('left');
  expect(copiedText(all)).toBe('Area\tScore\n\t2024\t2025\nNorth\t1\t2\n\t3\t4\nSouth\t5\t6\nAll\t21\n\nScores\n\nAfter it.');
  // Only the cells from one to the other.
  expect(copiedText(doc.slice(cellOf('5').pmFrom, cellOf('21').pmTo))).toBe('\t5\t6\nAll\t21');
});

it('keeps the tools used most in sight and the rest under More', async () => {
  const user = userEvent.setup();
  const apply = vi.fn();
  const show = (name: string) => <TableTools cell={cellOf(name).cell!} apply={apply} addUp={vi.fn()} multiply={vi.fn()} ask={vi.fn()} />;
  const { rerender } = render(show('North'));
  const bar = screen.getByRole('toolbar', { name: 'Table' });
  expect(within(bar).getByRole('button', { name: 'Left' }).getAttribute('aria-pressed')).toBe('true');
  await user.click(within(bar).getByRole('button', { name: 'Right' }));
  await user.click(within(bar).getByRole('button', { name: 'Split cell' }));
  expect(within(bar).queryByRole('button', { name: 'Delete row' })).toBeNull();
  await user.click(within(bar).getByRole('button', { name: 'More' }));
  const more = screen.getByRole('group', { name: 'More for the table' });
  expect(within(more).getByRole('button', { name: 'Move row up' })).toHaveProperty('disabled', true);
  await user.click(within(more).getByRole('button', { name: 'Move row down' }));
  const { start: from, end: to } = cellOf('North').cell!.table;
  expect(apply.mock.calls.slice(0, 3).map(([e]) => e)).toEqual(['alignRight', 'split', 'rowDown'].map((change) => ({ op: 'changeTable', from, to, row: 2, column: 0, change })));
  await user.click(within(bar).getByRole('button', { name: 'More' }));
  await user.click(screen.getByRole('button', { name: 'Delete table' }));
  expect(apply).toHaveBeenLastCalledWith({ op: 'removePiece', block: 0 });
  await user.click(within(bar).getByRole('button', { name: 'More' }));
  await user.click(screen.getByRole('button', { name: 'Swap rows and columns' }));
  expect(apply).toHaveBeenLastCalledWith({ op: 'turnTable', from, to, row: 2, column: 0 });
  // Only in columns is there anything to run across (#354).
  expect(within(bar).queryByRole('button', { name: 'Across all columns' })).toBeNull();
  rerender(<TableTools cell={{ ...cellOf('North').cell!, across: false }} apply={apply} addUp={vi.fn()} multiply={vi.fn()} ask={vi.fn()} />);
  await user.click(within(bar).getByRole('button', { name: 'Across all columns' }));
  expect(apply).toHaveBeenLastCalledWith({ op: 'setAcross', from, to, across: true });
  // A cell of its own that ends its row has nothing to split or to merge with.
  rerender(show('6'));
  expect(within(bar).queryByRole('button', { name: 'Split cell' })).toBeNull();
  expect(within(bar).getByRole('button', { name: 'Merge with next cell' })).toHaveProperty('disabled', true);
});
