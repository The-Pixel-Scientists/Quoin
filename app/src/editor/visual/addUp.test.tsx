// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The sum of a column in the cell the cursor is in (issue #426).
// sums-view.json is what the shell's mapper answers.

import { act, render, screen } from '@testing-library/react';
import { createRef } from 'react';
import { expect, it, vi } from 'vitest';

import type { Edit, EditorView } from './model.ts';
import sums from './sums-view.json';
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
