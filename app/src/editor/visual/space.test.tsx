// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Empty space on a page (issue #427). space-view.json is what the shell's
// mapper answers.

import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';

import { pieceIn } from './model.ts';
import type { EditorView } from './model.ts';
import { PieceDialog } from './PageTools.tsx';
import space from './space-view.json';
import { VisualEditor } from './VisualEditor.tsx';

const view = space as EditorView;
const pieces = view.blocks.map((b) => pieceIn(view, b.index)?.piece ?? null);

it('is as high in the writing as on the pages, and says how much it is', () => {
  render(<VisualEditor file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={vi.fn()} />);
  const shown = [...screen.getByRole('textbox').querySelectorAll<HTMLElement>('.q-piece-space')];
  expect(shown.map((s) => [s.style.height, s.textContent])).toEqual([
    ['3em', 'Empty space2 lines'],
    ['6em', 'Empty spaceall that the page has left'],
    ['2cm', 'Empty space2 cm'],
  ]);
  // One worked out by code is still Typst.
  expect(pieces.filter((p) => p !== null)).toHaveLength(3);
});

it('goes in as so many lines, or as all that the page has left', async () => {
  const user = userEvent.setup();
  const send = vi.fn(async () => {});
  const { unmount } = render(<PieceDialog piece={null} first="space" at={7} refused={null} send={send} onClose={() => {}} />);
  const much = screen.getByRole('textbox', { name: 'How much space' });
  await user.clear(much);
  await user.type(much, '0{Enter}');
  expect(send).not.toHaveBeenCalled();
  await user.clear(much);
  await user.type(much, '4{Enter}');
  expect(send).toHaveBeenLastCalledWith({ op: 'insertSpace', at: 7, high: '6em' });
  await user.click(screen.getByRole('radio', { name: /All that the page has left/ }));
  await user.click(screen.getByRole('button', { name: 'Add space' }));
  expect(send).toHaveBeenLastCalledWith({ op: 'insertSpace', at: 7, high: '1fr' });
  unmount();
  const piece = pieces.find((p) => p?.name === 'space' && p.high === '2cm')!;
  render(<PieceDialog piece={piece} at={0} refused={null} send={send} onClose={() => {}} />);
  await user.selectOptions(screen.getByRole('combobox', { name: 'Counted in' }), 'lines');
  await user.click(screen.getByRole('button', { name: 'Save' }));
  expect(send).toHaveBeenLastCalledWith({ op: 'setSpace', block: piece.block, high: '3em' });
});
