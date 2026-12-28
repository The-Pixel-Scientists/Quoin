// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Several cells of a table chosen at once (issue #396).

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { CellsTools } from './FigureTools.tsx';
import type { Edit, EditorView } from './model.ts';
import sample from './sample-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { Place, VisualEditorHandle } from './VisualEditor.tsx';

const view = sample as EditorView;

afterEach(() => vi.restoreAllMocks());

function open() {
  const edits: Edit[] = [];
  const places: (Place | null)[] = [];
  const chosen: number[] = [];
  const ref = createRef<VisualEditorHandle>();
  // The web view says where a line of words ends, which jsdom cannot.
  vi.spyOn(PMView.prototype, 'endOfTextblock').mockReturnValue(true);
  render(<VisualEditor ref={ref} file="a.typ" view={view} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={() => {}} onPlace={(p) => places.push(p)} onChosen={(n) => chosen.push(n)} />);
  const box = screen.getByRole('textbox');
  const cells = [...box.querySelectorAll<HTMLElement>('.q-cell')];
  const drag = (from: HTMLElement, to: HTMLElement) =>
    act(() => {
      box.focus();
      getSelection()!.setBaseAndExtent(from, 0, to, to.childNodes.length);
      document.dispatchEvent(new Event('selectionchange'));
    });
  const shown = () => [...box.querySelectorAll('.q-cell-chosen')].map((c) => c.textContent);
  const table = places;
  return { edits, places: table, chosen, box, cells, drag, shown, editor: ref.current! };
}

describe('several cells of a table (issue #396)', () => {
  it('chooses the block between two cells, not all that is between them along the rows', () => {
    const { cells, drag, shown, places, chosen, editor } = open();
    const words = cells.map((c) => c.textContent);
    // The second column, from the header down.
    drag(cells[1]!, cells[5]!);
    expect(shown()).toEqual([words[1], words[3], words[5]]);
    expect(places.at(-1)!.cells).toEqual({ rows: [0, 2], columns: [1, 1] });
    expect(chosen.at(-1)).toBe(3);
    // A dialog that is opened for them asks where they are.
    expect(editor.selection()!.place!.cells).toEqual({ rows: [0, 2], columns: [1, 1] });
  });

  it('marks and empties them all in one edit, and keeps them chosen', async () => {
    const { box, cells, drag, edits, shown, places, editor } = open();
    drag(cells[2]!, cells[5]!);
    const { start: from, end: to } = places.at(-1)!.cell!.table;
    const block = { rows: [1, 2], columns: [0, 1] };
    const was = shown();
    fireEvent.keyDown(box, { key: 'b', ctrlKey: true });
    fireEvent.keyDown(box, { key: ' ', ctrlKey: true });
    fireEvent.keyDown(box, { key: 'Delete' });
    await act(async () => void (await editor.apply({ op: 'colour', from: 0, to: 1, colour: [1, 2, 3] })));
    expect(edits).toEqual([
      { op: 'markCells', from, to, block, look: { type: 'mark', mark: 'strong' } },
      { op: 'markCells', from, to, block, look: { type: 'plain' } },
      { op: 'changeCells', from, to, block, change: 'clear' },
      { op: 'markCells', from, to, block, look: { type: 'colour', colour: [1, 2, 3] } },
    ]);
    expect(shown()).toEqual(was);
  });

  it('grows with Shift and the arrows, and an arrow alone leaves it', async () => {
    const { box, cells, edits, shown } = open();
    act(() => {
      box.focus();
      getSelection()!.collapse(cells[2]!, 0);
      document.dispatchEvent(new Event('selectionchange'));
    });
    const words = cells.map((c) => c.textContent);
    const press = (key: string, shiftKey = true) => fireEvent.keyDown(box, { key, shiftKey });
    press('ArrowRight');
    expect(shown()).toEqual([words[2], words[3]]);
    press('ArrowDown');
    expect(shown()).toEqual([words[2], words[3], words[4], words[5]]);
    // There is no column past the last.
    press('ArrowRight');
    expect(shown()).toHaveLength(4);
    press('ArrowLeft');
    expect(shown()).toEqual([words[2], words[4]]);
    press('ArrowUp', false);
    expect(shown()).toEqual([]);
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits).toHaveLength(1));
    expect(edits[0]!.op).toBe('returnInCell');
  });

  it('chooses whole rows, whole columns and all of the table', () => {
    const { cells, drag, shown, editor } = open();
    const words = cells.map((c) => c.textContent);
    drag(cells[3]!, cells[3]!);
    act(() => editor.selectCells('rows'));
    expect(shown()).toEqual([words[2], words[3]]);
    act(() => editor.selectCells('columns'));
    expect(shown()).toEqual(words);
    drag(cells[3]!, cells[3]!);
    act(() => editor.selectCells('columns'));
    expect(shown()).toEqual([words[1], words[3], words[5]]);
    act(() => editor.selectCells('table'));
    expect(shown()).toEqual(words);
  });

  it('copies them as a table of their own', () => {
    const { box, cells, drag } = open();
    drag(cells[3]!, cells[5]!);
    const data: Record<string, string> = {};
    fireEvent.copy(box, { clipboardData: { clearData: () => {}, setData: (type: string, text: string) => (data[type] = text) } });
    const words = cells.map((c) => c.textContent);
    expect(data['text/plain']).toBe(`${words[3]}\n${words[5]}`);
    expect(new DOMParser().parseFromString(data['text/html']!, 'text/html').querySelectorAll('td, th')).toHaveLength(2);
  });

  it('offers what can be done with them', () => {
    const { cells, drag, places } = open();
    drag(cells[2]!, cells[5]!);
    const { cell, cells: block } = places.at(-1)!;
    const apply = vi.fn();
    render(<CellsTools cell={cell!} block={block!} apply={apply} ask={vi.fn()} />);
    fireEvent.click(screen.getByRole('button', { name: 'Merge the cells' }));
    expect(apply).toHaveBeenCalledWith({ op: 'changeCells', from: cell!.table.start, to: cell!.table.end, block, change: 'merge' });
    expect(screen.getByRole('button', { name: 'Delete 2 columns' })).toHaveProperty('disabled', true);
    fireEvent.click(screen.getByRole('button', { name: 'Add 2 rows below' }));
    expect(apply).toHaveBeenLastCalledWith(expect.objectContaining({ block, change: 'rowsBelow' }));
    fireEvent.click(screen.getByRole('button', { name: 'Delete 2 rows' }));
    expect(apply).toHaveBeenLastCalledWith(expect.objectContaining({ change: 'deleteRows' }));
  });
});
