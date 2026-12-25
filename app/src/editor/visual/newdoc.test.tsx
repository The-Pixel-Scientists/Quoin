// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The keys a person tries first, on a brand new document (as the shell's
// starter makes it), at the end of its "Untitled" title.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import type { Edit, EditorView } from './model.ts';
import emptyTitle from './empty-title-view.json';
import enter from './enter-view.json';
import fresh from './new-view.json';

const view = fresh as EditorView;
const end = view.source.lastIndexOf('Untitled') + 'Untitled'.length;

function setup() {
  const edits: Edit[] = [];
  const send = vi.fn(async (edit: Edit) => {
    edits.push(edit);
    return view;
  });
  const onRefused = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={() => {}} onRefused={onRefused} onCaret={() => {}} onPlace={() => {}} />);
  const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
  act(() => ref.current!.reveal(end));
  return { box, edits, onRefused };
}

describe('a new document', () => {
  it('names its settings in plain words, not "set"', () => {
    setup();
    const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
    expect([...box.querySelectorAll('.q-fixed')].map((c) => c.textContent)).toEqual([
      'Document settings: title: "Untitled"',
      'Page settings: paper: "a4"',
      'Text settings: lang: "en", region: "gb"',
    ]);
  });

  it.each([
    ['settings', view],
    ['a comment and settings', { ...view, blocks: view.blocks.map((b, i) => (i === 0 ? { ...b, kind: { type: 'comment' } } : b)) } as EditorView],
  ])('starts with the cursor in the writing, not on %s above it', (_name, view) => {
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onCaret={() => {}} onPlace={() => {}} />);
    const start = view.source.lastIndexOf('Untitled');
    expect(ref.current!.selection()).toMatchObject({ from: start, to: start });
  });

  it.each([
    ['Enter', { key: 'Enter' }, { op: 'splitBlock', at: end }],
    ['Backspace', { key: 'Backspace' }, { op: 'deleteRange', from: end - 1, to: end }],
    ['Ctrl+Z', { key: 'z', ctrlKey: true }, { op: 'undo' }],
    ['Ctrl+Y', { key: 'y', ctrlKey: true }, { op: 'redo' }],
  ])('sends %s to the shell at the end of the title', async (_name, key, edit) => {
    const { box, edits, onRefused } = setup();
    fireEvent.keyDown(box, key);
    await waitFor(() => expect(edits).toEqual([edit]));
    expect(onRefused).not.toHaveBeenCalled();
  });
});

describe('the title of the document (#329)', () => {
  it('shows its words as the title, and to a screen reader as the top heading', () => {
    setup();
    const title = screen.getByRole('heading', { name: 'Untitled', level: 1 });
    expect(title.classList.contains('q-title')).toBe(true);
  });

  it('becomes a paragraph with Backspace once it has no words', async () => {
    const empty = emptyTitle as EditorView;
    const edits: Edit[] = [];
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={empty} send={async (e) => (edits.push(e), empty)} onView={() => {}} onRefused={() => {}} onCaret={() => {}} onPlace={() => {}} />);
    act(() => ref.current!.reveal('#title['.length));
    fireEvent.keyDown(screen.getByRole('textbox', { name: 'Visual editor for main.typ' }), { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKind', block: 0, kind: { type: 'paragraph' } }]));
  });
});

describe('Enter at the end of a block (Aaron, Windows test)', () => {
  const after = enter as EditorView;
  // Past the bracket that closes the title, and a blank line.
  const caret = end + 3;

  it('shows the blank line Enter leaves as an empty paragraph with the cursor in it', async () => {
    const onCaret = vi.fn();
    const onPlace = vi.fn();
    const send = vi.fn(async () => ({ ...after, caret }));
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={() => {}} onRefused={() => {}} onCaret={onCaret} onPlace={onPlace} />);
    const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => ref.current!.reveal(end));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(box.querySelectorAll('p:not(.q-title)')).toHaveLength(1));
    expect(box.querySelector('p:not(.q-title)')?.textContent).toBe('');
    expect(onCaret).toHaveBeenLastCalledWith(caret);
    // The line is under the same heading as what it comes after.
    const above = after.blocks.find((b) => b.range.start < end && end < b.range.end)!.index;
    expect(onPlace).toHaveBeenLastCalledWith(expect.objectContaining({ index: -1, after: above }));
  });

  it('types into the empty paragraph and deletes it whole with Backspace', async () => {
    const edits: Edit[] = [];
    const send = vi.fn(async (edit: Edit) => {
      edits.push(edit);
      return after;
    });
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={after} send={send} onView={() => {}} onRefused={() => {}} onCaret={() => {}} onPlace={() => {}} />);
    const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => ref.current!.reveal(caret));
    expect(ref.current!.selection()?.from).toBe(caret);
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([{ op: 'deleteRange', from: caret, to: after.source.length }]));
  });
});
