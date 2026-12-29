// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A line across the page, and paragraphs with an indented first line (issue
// #374). lines-view.json is what the shell's mapper answers.

import { act, fireEvent, render, waitFor, within } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { build, allIndented, isIndented } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import lines from './lines-view.json';

const view = lines as EditorView;
const at = (words: string) => view.source.indexOf(words);

function open() {
  const edits: Edit[] = [];
  const onPiece = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  const { container } = render(
    <VisualEditor
      ref={ref}
      file="lines.typ"
      view={view}
      indented
      send={async (e) => {
        edits.push(e);
        return view;
      }}
      onView={() => {}}
      onRefused={() => {}}
      onPiece={onPiece}
    />,
  );
  return { container, edits, onPiece, editor: ref.current!, box: within(container).getByRole('textbox') };
}

describe('a line across the page (issue #374)', () => {
  it('is drawn as one, and only where it is as wide as the text', () => {
    expect(build(view).blocks.flatMap((b) => b.piece ?? [])).toEqual(['line']);
    const { box } = open();
    expect(within(box).getByRole('separator', { name: 'Line across the page' })).toBeTruthy();
  });

  it.each(['\\-\\-\\-', '\\*\\*\\*'])('comes of %s and Enter', async (signs) => {
    const { box, edits, editor } = open();
    act(() => editor.reveal(at(signs) + signs.length));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits).toEqual([{ op: 'deleteRange', from: at(signs), to: at(signs) + signs.length, then: true }, { op: 'insertLine', at: at(signs) }]));
  });

  it('is not made of them further back or beside words', async () => {
    const { box, edits, editor } = open();
    act(() => editor.reveal(at('\\-\\-\\-') + 2));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits).toEqual([{ op: 'splitBlock', at: at('\\-\\-\\-') + 2 }]));
  });

  it('goes in one press, and has nothing to open', async () => {
    const { box, edits, editor, onPiece } = open();
    const block = view.blocks.find((b) => b.range.start === at('#line(length: 100%)'))!.index;
    act(() => editor.reveal(at('\\-\\-\\-')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([{ op: 'removePiece', block }]));
    act(() => editor.reveal(at('#line(length: 100%)')));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits[1]).toEqual({ op: 'startAfter', block }));
    expect(onPiece).not.toHaveBeenCalled();
  });
});

describe('paragraphs with an indented first line (issue #374)', () => {
  it('shows them so', () => {
    expect(open().container.querySelector('.q-indented .q-visual')).toBeTruthy();
  });

  it('knows those that are in under headings too (issue #551)', () => {
    expect(['1.5em', '(amount: 2em, all: true)', '(amount: 2em, all: false)', undefined].map(allIndented)).toEqual([false, true, false, false]);
  });

  it('knows one from none', () => {
    expect(['1.5em', '(amount: 2em, all: true)', '0.5cm'].map(isIndented)).toEqual([true, true, true]);
    expect([undefined, '0pt', '0em', 'none'].map(isIndented)).toEqual([false, false, false, false]);
  });
});
