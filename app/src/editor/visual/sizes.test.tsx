// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Words larger or smaller than those around them (issue #475).
// sizes-view.json is what the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { expect, it, vi } from 'vitest';

import { runEditCommand } from '../../shell/editCommands.ts';
import { readClipboard } from './clipboard.ts';
import type { Edit, EditorView } from './model.ts';
import { SizeDialog } from './SizeDialog.tsx';
import { nextSize, shareOf } from './sizes.ts';
import sizes from './sizes-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { Place, VisualEditorHandle } from './VisualEditor.tsx';

const view = sizes as EditorView;
const at = (piece: string) => view.source.indexOf(piece);

function open() {
  const edits: Edit[] = [];
  const places: (Place | null)[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(
    <VisualEditor
      ref={ref}
      file="sizes.typ"
      view={view}
      send={async (e) => {
        edits.push(e);
        return view;
      }}
      onView={() => {}}
      onRefused={() => {}}
      onPlace={(p) => places.push(p)}
    />,
  );
  return { edits, places, editor: ref.current!, box: screen.getByRole('textbox') };
}

it('shows the words in their size, and leaves a call that does more to Typst', () => {
  const { box, places, editor } = open();
  const sized = [...box.querySelectorAll<HTMLElement>('.q-dress-text')].map((el) => [el.textContent, el.style.fontSize]);
  expect(sized).toEqual([
    ['large and ', '1.5em'],
    ['slanted', '1.5em'],
    ['small ones', '9pt'],
  ]);
  act(() => editor.reveal(at('arge')));
  expect(places.at(-1)?.size).toBe('1.5em');
  act(() => editor.reveal(at('ome')));
  expect(places.at(-1)?.size).toBeNull();
});

it('goes up and down a size by its keys, for the word the cursor is in', async () => {
  const { edits, editor, box } = open();
  const word = (piece: string) => ({ from: at(piece), to: at(piece) + piece.length });
  act(() => editor.reveal(at('arge')));
  fireEvent.keyDown(box, { key: ']', code: 'BracketRight', ctrlKey: true });
  await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'resize', ...word('large'), size: 200 }));
  act(() => editor.reveal(at('ome')));
  fireEvent.keyDown(box, { key: '[', code: 'BracketLeft', ctrlKey: true });
  await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'resize', ...word('Some'), size: 80 }));
  expect(edits).toHaveLength(2);
});

it('knows the sizes next to one that is not in the list, and stops at the ends', () => {
  expect([nextSize(140, true), nextSize(140, false), nextSize(300, true), nextSize(65, false), nextSize(80, true)]).toEqual([150, 125, 300, 65, 100]);
  expect([shareOf('1.25em'), shareOf('9pt'), shareOf(null)]).toEqual([125, 100, 100]);
});

it('asks for a size, from the one the words have', async () => {
  const user = userEvent.setup();
  const edits: Edit[] = [];
  const onClose = vi.fn();
  render(<SizeDialog open at={{ from: 3, to: 9, block: null }} now="1.5em" apply={async (e) => (edits.push(e), null)} onClose={onClose} />);
  expect(screen.getByRole<HTMLInputElement>('radio', { name: 'Larger' }).checked).toBe(true);
  await user.click(screen.getByRole('radio', { name: 'As the words around it' }));
  await user.click(screen.getByRole('button', { name: 'Use this size' }));
  await waitFor(() => expect(edits).toEqual([{ op: 'resize', from: 3, to: 9, size: null }]));
  expect(onClose).toHaveBeenCalledTimes(1);
});

it('keeps a size in a paste, but none from elsewhere', () => {
  const runs = (html: string) => readClipboard(`<p>${html}</p>`)?.flatMap((b) => (b.type === 'paragraph' ? b.runs : []));
  expect(runs('<span class="q-dress-text" style="font-size: 1.5em">ours</span>')).toEqual([{ text: 'ours', size: 150 }]);
  expect(runs('<span style="font-size: 1.5em">theirs</span>')).toBeUndefined();
});

it('shows what has its own look as selected along with the words', () => {
  const { box } = open();
  expect(box.querySelectorAll('.q-chip-chosen')).toHaveLength(0);
  act(() => {
    box.focus();
    runEditCommand('select-all');
  });
  expect(box.querySelectorAll('.q-chip-chosen')).toHaveLength(1);
});
