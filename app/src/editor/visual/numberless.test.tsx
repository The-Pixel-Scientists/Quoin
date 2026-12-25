// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A heading without a number (issue #387). Its label is not in the writing,
// and what is typed at its end goes before it.
// numberless-view.json is what the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { expect, it, vi } from 'vitest';

import type { Edit, EditorView } from './model.ts';
import view from './numberless-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

it('is written in like any other heading', async () => {
  const edits: Edit[] = [];
  const ref = createRef<VisualEditorHandle>();
  const shown = view as EditorView;
  render(
    <VisualEditor
      ref={ref}
      file="main.typ"
      view={shown}
      send={async (e) => {
        edits.push(e);
        return shown;
      }}
      onView={() => {}}
      onRefused={vi.fn()}
    />,
  );
  const box = screen.getByRole('textbox');
  expect([...box.querySelectorAll('h1')].map((h) => h.textContent.trim())).toEqual(['One', 'Thanks']);
  expect(box.textContent).not.toContain('unnumbered');
  const end = shown.source.indexOf(' <unnumbered>\n');
  act(() => ref.current!.reveal(end));
  fireEvent.keyDown(box, { key: 'Enter' });
  await waitFor(() => expect(edits).toEqual([{ op: 'splitBlock', at: end }]));
});
