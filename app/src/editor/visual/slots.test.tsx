// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A template's slots in the visual editor (issue #30): each marker reads as
// the slot's name, and an empty slot keeps a line to write on.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import { describeLocked } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import bareSample from './bare-heading-view.json';
import sample from './slots-view.json';

const view = sample as EditorView;
const bare = bareSample as EditorView;
const blank = view.source.indexOf('#slot("summary")') + '#slot("summary")'.length + 2;

function setup(at: number, view = sample as EditorView) {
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

  it('stays where it was scrolled to when a closed dialog gives the keyboard back', () => {
    const asked = vi.spyOn(HTMLElement.prototype, 'focus');
    const { box } = setup(0);
    asked.mockClear();
    box.focus();
    expect(asked).toHaveBeenCalledWith({ preventScroll: true });
    expect(document.activeElement).toBe(box);
    asked.mockRestore();
  });

  it('never joins writing to the slot before it', async () => {
    const { box, edits } = setup(view.source.indexOf('Harbour'));
    fireEvent.keyDown(box, { key: 'Backspace' });
    fireEvent.keyDown(box, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'undo' }]));
  });

  it('goes past a slot’s name with the arrow keys, so words never land in the slot before', () => {
    // There is no layout here to tell the last line of a paragraph from.
    const atEdge = vi.spyOn(PMView.prototype, 'endOfTextblock').mockReturnValue(true);
    try {
      const body = view.source.indexOf('Background');
      const { box, ref } = setup(blank);
      const at = () => ref.current!.selection()!.from;
      fireEvent.keyDown(box, { key: 'ArrowUp' });
      expect(at()).toBeLessThan(blank);
      expect(view.source.slice(at()).trimStart()).toMatch(/^#slot\("summary"\)/);
      fireEvent.keyDown(box, { key: 'ArrowRight' });
      expect(at()).toBe(blank);
      fireEvent.keyDown(box, { key: 'ArrowDown' });
      expect(at()).toBe(body);
    } finally {
      atEdge.mockRestore();
    }
  });

  it('goes from the end of one slot to the next with Tab, as in a form, and leaves the writing from the last (#351)', () => {
    const { box, ref } = setup(view.source.indexOf('Harbour'));
    const at = () => ref.current!.selection()!.from;
    const tab = (shiftKey = false) => fireEvent.keyDown(box, { key: 'Tab', shiftKey });
    const body = view.source.indexOf('Background');
    // From the middle of the words it leaves them, as it does elsewhere.
    act(() => ref.current!.reveal(view.source.indexOf('Harbour') + 3));
    expect(tab()).toBe(true);
    act(() => ref.current!.reveal(blank));
    expect(tab()).toBe(false);
    expect(at()).toBe(body);
    expect(tab()).toBe(true);
    expect(tab(true)).toBe(false);
    expect(at()).toBe(blank);
    tab(true);
    expect(at()).toBeLessThan(blank);
  });

  it('writes on the line of an empty slot', async () => {
    const { ref, edits } = setup(blank);
    expect(ref.current!.selection()).toMatchObject({ from: blank, to: blank });
    await act(async () => {
      await ref.current!.apply({ op: 'insertText', at: blank, text: 'It is safe.' });
    });
    expect(edits).toEqual([{ op: 'insertText', at: blank, text: 'It is safe.' }]);
  });

  it.each(['Backspace', 'Delete'])('takes away a heading with no words between a slot and a chapter with %s', async (key) => {
    const { box, edits } = setup(bare.source.indexOf('= ') + 1, bare);
    fireEvent.keyDown(box, { key });
    await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKind', block: bare.blocks.find((b) => b.kind.type === 'heading')!.index, kind: { type: 'paragraph' } }]));
  });
});
