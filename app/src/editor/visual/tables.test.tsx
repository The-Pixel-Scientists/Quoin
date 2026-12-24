// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Going about a table with the arrow keys (issue #265).

import { act, fireEvent, render, screen } from '@testing-library/react';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import type { EditorView } from './model.ts';
import { build } from './model.ts';
import sample from './sample-view.json';

const view = sample as EditorView;

// There is no layout here to tell the last line of a cell from.
beforeEach(() => void vi.spyOn(PMView.prototype, 'endOfTextblock').mockReturnValue(true));
afterEach(() => vi.restoreAllMocks());

it('goes to the cell above, below or beside, and out of the table at its edges', () => {
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={vi.fn()} onView={() => {}} onRefused={() => {}} onCaret={() => {}} onPlace={() => {}} />);
  const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
  // Name | Age, then Ann | 30, then an empty cell | Bo.
  const cells = build(view).blocks.filter((b) => b.role === 'cell');
  const go = (cell: number) => act(() => ref.current!.reveal(cells[cell]!.src.start + 1));
  const press = (key: string) => {
    fireEvent.keyDown(box, { key });
    // Nothing here means a picture is chosen, which is out of the table.
    const at = ref.current!.selection()?.from ?? -1;
    const n = cells.findIndex((c) => at >= c.src.start && at <= c.src.end);
    return n < 0 ? 'out' : n;
  };
  go(1);
  expect(['ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'ArrowRight'].map(press)).toEqual([3, 5, 3, 2, 3, 4]);
  expect(['ArrowUp', 'ArrowUp', 'ArrowUp'].map(press)).toEqual([2, 0, 'out']);
  go(5);
  expect(press('ArrowDown')).toBe('out');
});

it('tells a screen reader of the rows, the headings and the cells', () => {
  render(<VisualEditor file="main.typ" view={view} send={vi.fn()} onView={() => {}} onRefused={() => {}} onCaret={() => {}} onPlace={() => {}} />);
  const table = screen.getByRole('table');
  expect([...table.children].map((row) => [...row.children].map((c) => [c.getAttribute('role'), c.textContent]))).toEqual([
    [
      ['columnheader', 'Name'],
      ['columnheader', 'Age'],
    ],
    [
      ['cell', 'Ann'],
      ['cell', '30'],
    ],
    [
      ['cell', ''],
      ['cell', 'Bo'],
    ],
  ]);
});
