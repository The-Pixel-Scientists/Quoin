// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import axe from 'axe-core';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import type { Edit, EditorView } from './model.ts';
import sample from './sample-view.json';

const view = sample as EditorView;

/** Draws the pane with a shell that records each edit and answers `answer`. */
function setup(answer: (edit: Edit) => Promise<EditorView> = async () => view) {
  const edits: Edit[] = [];
  const send = vi.fn(async (edit: Edit) => {
    edits.push(edit);
    return answer(edit);
  });
  const onView = vi.fn();
  const onRefused = vi.fn();
  const onCaret = vi.fn();
  const onBlock = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  const utils = render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={onView} onRefused={onRefused} onCaret={onCaret} onBlock={onBlock} />);
  const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
  return { ...utils, edits, send, onView, onRefused, onCaret, onBlock, ref, box };
}

describe('the visual editor', () => {
  it('shows text, headings, lists and chips for the Typst it leaves alone', () => {
    const { box } = setup();
    expect(box.querySelector('h1')?.textContent).toBe('Café notes');
    expect(box.querySelector('strong')?.textContent).toBe('bold');
    expect(box.querySelector('em')?.textContent).toBe('soft');
    expect([...box.querySelectorAll('.q-chip')].map((c) => c.textContent)).toEqual(['@intro', '$x^2$', 'figure']);
    expect(box.querySelectorAll('.q-bullet')).toHaveLength(2);
    expect(box.querySelectorAll('.q-enum')).toHaveLength(2);
  });

  it('sends Enter as a split at the source offset and shows the answer', async () => {
    const { ref, box, edits, onView, onCaret, onBlock } = setup();
    // Byte 23 is between "bo" and "ld" in "*bold*".
    act(() => ref.current!.reveal(23));
    expect(onCaret).toHaveBeenLastCalledWith(23);
    expect(onBlock).toHaveBeenLastCalledWith({ type: 'paragraph' });
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(onView).toHaveBeenCalledWith(view));
    expect(edits).toEqual([{ op: 'splitBlock', at: 23 }]);
  });

  it('runs edits one after another, each against the answer before it', async () => {
    let release: () => void = () => {};
    const { ref, box, edits } = setup(
      (edit) =>
        new Promise((resolve) => {
          if (edit.op === 'splitBlock') release = () => resolve(view);
          else resolve(view);
        }),
    );
    act(() => ref.current!.reveal(23));
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toHaveLength(1));
    release();
    await waitFor(() => expect(edits).toHaveLength(2));
    expect(edits[1]).toEqual({ op: 'deleteRange', from: 22, to: 23 });
  });

  it('joins with the block before when Backspace is pressed at the start', async () => {
    const { ref, box, edits } = setup();
    // Byte 91 is the start of "second", the second numbered item.
    act(() => ref.current!.reveal(91));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([{ op: 'joinWithNext', block: 8 }]));
  });

  it('indents a list item with Tab and leaves Tab alone elsewhere', async () => {
    const { ref, box, edits } = setup();
    act(() => ref.current!.reveal(70));
    fireEvent.keyDown(box, { key: 'Tab' });
    await waitFor(() => expect(edits).toEqual([{ op: 'indentItem', block: 4 }]));
    act(() => ref.current!.reveal(17));
    expect(fireEvent.keyDown(box, { key: 'Tab' })).toBe(true);
  });

  it('changes the kind of the block the cursor is in', async () => {
    const { ref, edits } = setup();
    act(() => ref.current!.reveal(5));
    act(() => ref.current!.setKind({ type: 'heading', level: 2 }));
    await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKind', block: 0, kind: { type: 'heading', level: 2 } }]));
  });

  it('passes on why the shell refused an edit and keeps what was shown', async () => {
    const { ref, box, onRefused, onView } = setup(async () => {
      throw new Error('That part is Typst the visual editor leaves alone.');
    });
    act(() => ref.current!.reveal(23));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(onRefused).toHaveBeenCalledWith('That part is Typst the visual editor leaves alone.'));
    expect(onView).not.toHaveBeenCalled();
    expect(box.querySelector('h1')?.textContent).toBe('Café notes');
  });

  it('undoes and redoes through the shell', async () => {
    const { box, edits } = setup();
    fireEvent.keyDown(box, { key: 'z', ctrlKey: true });
    fireEvent.keyDown(box, { key: 'z', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'undo' }, { op: 'redo' }]));
  });

  it('has no axe violations', async () => {
    const { container } = setup();
    const result = await axe.run(container, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations).toEqual([]);
  });
});
