// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A template's slots in the visual editor (issue #30): each marker reads as
// the slot's name, and an empty slot keeps a line to write on.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import { describeLocked } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import sample from './slots-view.json';

const view = sample as EditorView;
const blank = view.source.indexOf('#slot("summary")') + '#slot("summary")'.length + 2;

function setup(at: number) {
  const edits: Edit[] = [];
  const send = vi.fn(async (edit: Edit) => {
    edits.push(edit);
    return view;
  });
  const onRefused = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={() => {}} onRefused={onRefused} onCaret={() => {}} onPlace={() => {}} />);
  const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
  act(() => ref.current!.reveal(at));
  return { box, edits, onRefused, ref };
}

describe('slots in the visual editor', () => {
  it('names each slot, and says what goes in an empty one', () => {
    const { box } = setup(0);
    expect([...box.querySelectorAll('.q-slot')].map((s) => s.textContent)).toEqual(['Title', 'Summarywhat the report found', 'Report']);
    expect(box.textContent).not.toContain('slot(');
  });

  it('names the template and its layout in plain words', () => {
    expect(describeLocked('#import "template/lib.typ": *')).toBe('Uses this document’s template');
    expect(describeLocked('#show: report')).toBe('Page layout: report');
    expect(describeLocked('#show heading: strong')).toBe('Style rule');
  });

  it('keeps the line of an empty slot when Backspace or Delete is pressed', async () => {
    const { box, edits } = setup(blank);
    fireEvent.keyDown(box, { key: 'Backspace' });
    fireEvent.keyDown(box, { key: 'Delete' });
    fireEvent.keyDown(box, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'undo' }]));
  });

  it('never joins writing to the slot before it', async () => {
    const { box, edits } = setup(view.source.indexOf('Harbour'));
    fireEvent.keyDown(box, { key: 'Backspace' });
    fireEvent.keyDown(box, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'undo' }]));
  });

  it('writes on the line of an empty slot', async () => {
    const { ref, edits } = setup(blank);
    expect(ref.current!.selection()).toMatchObject({ from: blank, to: blank });
    await act(async () => {
      await ref.current!.apply({ op: 'insertText', at: blank, text: 'It is safe.' });
    });
    expect(edits).toEqual([{ op: 'insertText', at: blank, text: 'It is safe.' }]);
  });
});
