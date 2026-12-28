// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The sum of a column in the cell the cursor is in (issue #426).
// sums-view.json is what the shell's mapper answers.

import { act, render, screen } from '@testing-library/react';
import { createRef } from 'react';
import { expect, it, vi } from 'vitest';

import type { Edit, EditorView } from './model.ts';
import invoiceView from './invoice-view.json';
import sums from './sums-view.json';
import timetableView from './timetable-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const view = sums as EditorView;

async function addUp(row: number, column: number) {
  const edits: Edit[] = [];
  const refused = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  const { unmount } = render(<VisualEditor ref={ref} file="a.typ" view={view} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={refused} />);
  const box = screen.getByRole('textbox');
  const cell = box.querySelectorAll('.q-row')[row]!.querySelectorAll('.q-cell')[column]!;
  act(() => {
    box.focus();
    getSelection()!.collapse(cell, 0);
    document.dispatchEvent(new Event('selectionchange'));
  });
  let sum: unknown;
  await act(async () => void (sum = await ref.current!.addUp('en-GB')));
  unmount();
  return { edits, sum, refused: refused.mock.calls.at(-1)?.[0] as string | undefined };
}

it('takes the place of what the cell says, and leaves the headings out', async () => {
  const { edits, sum } = await addUp(4, 1);
  expect(sum).toEqual({ text: '£2,250.50', count: 2, left: [] });
  const [edit] = edits;
  expect(edit).toMatchObject({ op: 'replaceText', text: '£2,250.50' });
  const { from, to } = edit as { from: number; to: number };
  expect(new TextDecoder().decode(new TextEncoder().encode(view.source).subarray(from, to))).toBe('£1');
});

it('says why there is no sum, and changes nothing then', async () => {
  const { edits, refused } = await addUp(4, 2);
  expect(edits).toEqual([]);
  expect(refused).toContain('some have £ and some €');
  expect((await addUp(1, 1)).refused).toContain('no numbers above');
});

it('goes along the row where nothing is above, and into an empty cell', async () => {
  const { edits, sum } = await addUp(3, 1);
  expect(sum).toMatchObject({ text: '£2,250.50' });
  expect(edits[0]).toMatchObject({ op: 'insertText', text: '£2,250.50' });
  // The heading above says 2024.
  expect((await addUp(1, 2)).sum).toMatchObject({ text: '£1,350.00', count: 1 });
});

it('multiplies the two columns before it in every row there is room in (#466)', async () => {
  const invoice = invoiceView as EditorView;
  const edits: Edit[] = [];
  const refused = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="a.typ" view={invoice} send={async (e) => (edits.push(e), invoice)} onView={() => {}} onRefused={refused} />);
  const box = screen.getByRole('textbox');
  const stand = (row: number, column: number) =>
    act(() => {
      box.focus();
      getSelection()!.collapse(box.querySelectorAll('.q-row')[row]!.querySelectorAll('.q-cell')[column]!, 0);
      document.dispatchEvent(new Event('selectionchange'));
    });
  stand(5, 3);
  let rows: number | undefined;
  await act(async () => void (rows = await ref.current!.multiply('en-GB')));
  expect(rows).toBe(2);
  // Not over words, and not where there are not two numbers.
  expect(edits).toMatchObject([{ op: 'writeCells', from: 1, cells: [{ row: 1, column: 3, text: '£37.50' }, { row: 2, column: 3, text: '£2,500.00' }] }]);
  stand(5, 2);
  await act(async () => void (rows = await ref.current!.multiply('en-GB')));
  expect([rows, edits.length]).toEqual([0, 1]);
  expect(refused.mock.calls.at(-1)?.[0]).toContain('Nothing to multiply');
});

it('fills the empty cells after days, times and turns, and no others (#489)', async () => {
  const timetable = timetableView as EditorView;
  const edits: Edit[] = [];
  const refused = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="a.typ" view={timetable} send={async (e) => (edits.push(e), timetable)} onView={() => {}} onRefused={refused} />);
  const box = screen.getByRole('textbox');
  const fill = async (row: number, column: number, along: boolean) => {
    act(() => {
      box.focus();
      getSelection()!.collapse(box.querySelectorAll('.q-row')[row]!.querySelectorAll('.q-cell')[column]!, 0);
      document.dispatchEvent(new Event('selectionchange'));
    });
    let cells: number | undefined;
    await act(async () => void (cells = await ref.current!.carryOn('en-GB', along)));
    return cells;
  };
  // From an empty cell under the first, or from the first itself.
  expect(await fill(2, 0, false)).toBe(2);
  const down = { op: 'writeCells', from: 1, cells: [{ row: 2, column: 0, text: '10:00' }, { row: 3, column: 0, text: '11:00' }] };
  expect(edits).toMatchObject([down]);
  expect(await fill(1, 0, false)).toBe(2);
  expect(edits[1]).toMatchObject(down);
  // The headings are a row like any other.
  expect(await fill(0, 1, true)).toBe(2);
  expect(edits[2]).toMatchObject({ cells: [{ row: 0, column: 2, text: 'Tuesday' }, { row: 0, column: 3, text: 'Wednesday' }] });
  expect(await fill(3, 1, false)).toBe(1);
  expect(edits[3]).toMatchObject({ cells: [{ row: 4, column: 1, text: 'Grace' }] });
  const why = () => refused.mock.calls.at(-1)?.[0] as string;
  expect(await fill(2, 2, false)).toBe(0);
  expect(why()).toContain('What comes after “Ada” is not clear');
  expect(await fill(4, 0, false)).toBe(0);
  expect(why()).toContain('no empty cells under “Lunch”');
  expect(await fill(1, 3, false)).toBe(0);
  expect(why()).toContain('Type the first one in this column, under its heading');
  expect(edits).toHaveLength(4);
});
