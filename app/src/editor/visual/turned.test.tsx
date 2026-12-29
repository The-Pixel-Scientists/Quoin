// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Words on their side in the cells of a table (issue #542).
// cell-turned-view.json is what the shell's mapper answers.

import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { describe, expect, it } from 'vitest';

import turned from './cell-turned-view.json';
import { CellsTools, TableTools, alone, turnChanges } from './FigureTools.tsx';
import { build, toPm, toSourceRange } from './model.ts';
import type { CellPlace, Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { Place, VisualEditorHandle } from './VisualEditor.tsx';

const view = turned as EditorView;
const after = (words: string) => view.source.indexOf(words) + words.length;

/** The cell that the cursor is in after `words`. */
function cellAfter(words: string): CellPlace {
  const places: (Place | null)[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="a.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onPlace={(p) => places.push(p)} />);
  act(() => screen.getByRole('textbox').focus());
  act(() => ref.current!.reveal(after(words)));
  return places.at(-1)!.cell!;
}

describe('words on their side (issue #542)', () => {
  it('stand so in the writing, bold ones among them', () => {
    const cell = cellAfter('likely');
    expect(cell.turned).toBe('up');
    const cells = [...screen.getByRole('textbox').querySelectorAll('.q-cell')];
    expect(cells.map((c) => c.firstElementChild?.className ?? '')).toEqual(['', 'q-turned-up', '', 'q-turned-down', '', '']);
    const [words] = cells[1]!.children;
    expect(words!.textContent).toBe('Very likely now');
    expect(words!.querySelector('strong')!.textContent).toBe('likely');
  });

  it('are typed over as any others', () => {
    const b = build(view);
    const [from, to] = [after('Very'), after('likely')];
    expect(toSourceRange(b, toPm(b, from), toPm(b, to))).toEqual({ from, to });
  });

  it('are turned and put back from the table’s tools', async () => {
    const user = userEvent.setup();
    const edits: Edit[] = [];
    const cell = cellAfter('likely');
    expect(turnChanges(cell).map((c) => c.id)).toEqual(['turnDown', 'upright']);
    expect(turnChanges({ ...cell, turned: null }).map((c) => c.id)).toEqual(['turnUp', 'turnDown']);
    const { unmount } = render(<TableTools cell={cell} apply={(e) => edits.push(e)} addUp={() => {}} multiply={() => {}} ask={() => {}} />);
    await user.click(screen.getByRole('button', { name: /^More/ }));
    await user.click(screen.getByRole('button', { name: 'Put the words upright' }));
    const table = { from: cell.table.start, to: cell.table.end };
    expect(edits.pop()).toEqual({ op: 'changeCells', ...table, block: { rows: [0, 0], columns: [1, 1] }, change: 'upright' });
    unmount();
    const block = { rows: [1, 2], columns: [0, 0] } as const;
    render(<CellsTools cell={{ ...cell, turned: null }} block={{ rows: [...block.rows], columns: [...block.columns] }} apply={(e) => edits.push(e)} ask={() => {}} />);
    await user.click(screen.getByRole('button', { name: /^More/ }));
    await user.click(screen.getByRole('button', { name: 'Turn the words on their side' }));
    expect(edits.pop()).toEqual({ op: 'changeCells', ...table, block, change: 'turnUp' });
  });

  it('take all of a cell that is merged', () => {
    expect(alone({ ...cellAfter('likely'), row: 1, deep: 2, column: 0, span: 3 })).toEqual({ rows: [1, 2], columns: [0, 2] });
  });
});
