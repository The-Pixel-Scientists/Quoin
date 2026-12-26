// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A template's slots in the visual editor (issue #30): each marker reads as
// the slot's name, and an empty slot keeps a line to write on.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { EditorState, TextSelection } from 'prosemirror-state';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { VisualEditor, pastLine } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import { describeLocked, schema } from './model.ts';
import type { BlockMap, Edit, EditorView, Slot } from './model.ts';
import bareSample from './bare-heading-view.json';
import sample from './slots-view.json';

const view = sample as EditorView;
const bare = bareSample as EditorView;
const blank = view.source.indexOf('#slot("summary")') + '#slot("summary")'.length + 2;

function setup(at: number, view = sample as EditorView, onAddPicture = () => {}) {
  const edits: Edit[] = [];
  const send = vi.fn(async (edit: Edit) => {
    edits.push(edit);
    return view;
  });
  const onRefused = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={() => {}} onRefused={onRefused} onCaret={() => {}} onPlace={() => {}} onAddPicture={onAddPicture} />);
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
    // From the middle of the words it leaves them after Escape, as it does elsewhere.
    act(() => ref.current!.reveal(view.source.indexOf('Harbour') + 3));
    fireEvent.keyDown(box, { key: 'Escape' });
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

  it('makes a line in the last slot, which may have none, when Tab gets there (#365)', async () => {
    // The document ends at the summary's marker.
    const end = view.source.indexOf('#slot("summary")') + '#slot("summary")'.length;
    const short = { ...view, source: view.source.slice(0, end), blocks: view.blocks.filter((b) => b.range.end <= end) };
    const { box, edits } = setup(view.source.indexOf('Harbour') + 'Harbour safety'.length, short);
    expect(fireEvent.keyDown(box, { key: 'Tab' })).toBe(false);
    await waitFor(() => expect(edits).toEqual([{ op: 'openSlot', name: 'summary' }]));
  });

  it('goes past a slot for a picture with Tab, and has a button there that asks for one (#365)', async () => {
    const photo = { ...view, slots: view.slots?.map((s) => (s.name === 'summary' ? { ...s, kind: 'picture' as const } : s)) };
    const onAddPicture = vi.fn();
    const { box, edits, ref } = setup(view.source.indexOf('Harbour') + 'Harbour safety'.length, photo, onAddPicture);
    fireEvent.keyDown(box, { key: 'Tab' });
    expect(ref.current!.selection()!.from).toBe(view.source.indexOf('Background'));
    fireEvent.keyDown(box, { key: 'Tab', shiftKey: true });
    expect(ref.current!.selection()!.from).toBeLessThan(blank);
    fireEvent.click(screen.getByRole('button', { name: 'Add a picture' }));
    await waitFor(() => expect(onAddPicture).toHaveBeenCalledOnce());
    expect(edits).toEqual([{ op: 'openSlot', name: 'summary' }]);
  });

  it('goes on to the next slot with Enter at the end of a title (#362)', async () => {
    const title = view.source.indexOf('Harbour');
    const { box, edits, ref } = setup(title);
    // In the middle of it, Enter is what it always was.
    act(() => ref.current!.reveal(title + 3));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits).toEqual([{ op: 'splitBlock', at: title + 3 }]));
    act(() => ref.current!.reveal(title + 'Harbour safety'.length));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits[1]).toEqual({ op: 'openSlot', name: 'summary' }));
  });

  it('gives an address its lines, and goes on from an empty one', () => {
    const state = (name: string, words: string[], kind: Slot['kind'] = 'line') => {
      const text = (w: string) => (w ? [schema.text(w)] : []);
      const slot = (n: string) => schema.nodes['slot']!.create({ name: n });
      const lines = words.map((w) => schema.nodes['paragraph']!.create(null, text(w)));
      const doc = schema.nodes['doc']!.create(null, [slot(name), ...lines, slot('photo'), schema.nodes['paragraph']!.create(), slot('body'), schema.nodes['paragraph']!.create()]);
      const at = 1 + lines.reduce((n, l) => n + l.nodeSize, 0) - 1;
      const blank = words[words.length - 1] === '';
      const here = { index: 0, kind: { type: 'paragraph' }, role: 'block', pmFrom: blank ? at : at - 1, pmTo: at, runs: [], editable: true, ...(blank ? { blank: { start: 7, end: 9 }, keep: words.length === 1 } : {}) } as unknown as BlockMap;
      const slots = [{ name, kind }, { name: 'photo', kind: 'picture' }, { name: 'body', kind: 'text' }] as Slot[];
      return pastLine(EditorState.create({ doc, selection: TextSelection.create(doc, at) }), { doc, blocks: [here], pictures: [], slots, headingSides: {} });
    };
    const body = { op: 'openSlot', name: 'body' };
    // A slot for a picture is no place to write.
    expect(state('title', ['Tides'])).toEqual([body]);
    expect(state('title', [''])).toEqual([body]);
    expect(state('sender', ['1 Quay Street'])).toBeNull();
    expect(state('sender', [''])).toBeNull();
    expect(state('sender', ['1 Quay Street', ''])).toEqual([{ op: 'deleteRange', from: 7, to: 9 }, body]);
    expect(state('summary', ['Words', ''], 'text')).toBeNull();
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
