// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Paragraphs in the middle or on the right (issue #226). sides-view.json is
// what the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import middle from './middle-view.json';
import { build } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import sides from './sides-view.json';
import styles from './styles-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const view = sides as EditorView;
const at = (words: string) => view.source.indexOf(words);
const blockOf = (words: string) => view.blocks.find((b) => b.range.start <= at(words) && at(words) < b.range.end)!.index;

function open(view = sides as EditorView) {
  const edits: Edit[] = [];
  const onRefused = vi.fn();
  const things: string[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(
    <VisualEditor
      ref={ref}
      file="sides.typ"
      view={view}
      send={async (e) => {
        edits.push(e);
        return view;
      }}
      onView={() => {}}
      onRefused={onRefused}
      onThing={(t) => things.push(t)}
    />,
  );
  return { edits, onRefused, things, editor: ref.current!, box: screen.getByRole('textbox') };
}

describe('paragraphs in the middle or on the right (issue #226)', () => {
  it('draws them as paragraphs, and leaves an align that says more a frame', () => {
    const parts = build(view).blocks.filter((b) => b.role === 'part');
    expect(parts.map((b) => b.frame?.side)).toEqual(['center', 'center', 'right', undefined]);
    const { box } = open();
    expect([...box.querySelectorAll('.q-side-center .q-part')].map((p) => p.textContent)).toEqual(['For my mother.', 'And father.']);
  });

  it('takes only the paragraphs that are selected, not the one after them', async () => {
    const { edits, editor, box } = open();
    act(() => box.focus());
    act(() => editor.reveal(view.blocks[0]!.range.start));
    // To the start of the next paragraph, as Ctrl+Shift+Down and three clicks select.
    fireEvent.keyDown(box, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    const { start, end } = view.blocks[0]!.range;
    act(() => editor.toggleSide('center'));
    act(() => editor.toggleQuotation());
    const kept = { first: 0, last: 0, at: end, selected: [start, end] };
    await waitFor(() => expect(edits).toEqual([{ op: 'setSide', side: 'center', ...kept }, { op: 'setQuotation', on: true, ...kept }]));
  });

  it('puts a style on each paragraph that is selected, and leaves them selected (#435)', async () => {
    const styled = styles as EditorView;
    const { edits, editor, box } = open(styled);
    const { start } = styled.blocks[4]!.range;
    act(() => box.focus());
    act(() => editor.reveal(start));
    await act(async () => expect(await editor.setStyle('note')).toBeNull());
    fireEvent.keyDown(box, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    fireEvent.keyDown(box, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    await act(async () => expect(await editor.setStyle(null)).toBeNull());
    const end = styled.source.indexOf('.]') + 1;
    expect(edits).toEqual([
      { op: 'setParagraphStyle', block: 4, style: 'note' },
      { op: 'setParagraphStyle', block: 4, last: 6, style: null, selected: [start, end] },
    ]);
  });

  it('sets a paragraph in the middle, on the other side, and back', async () => {
    const { edits, editor, things } = open();
    act(() => editor.reveal(at('it.')));
    act(() => editor.toggleSide('center'));
    await waitFor(() => expect(edits).toEqual([{ op: 'setSide', first: 0, last: 0, side: 'center', at: at('it.') }]));
    act(() => editor.reveal(at('father')));
    expect(things.at(-1)).toBe('Centred');
    const block = blockOf('father');
    act(() => editor.toggleSide('right'));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setSide', first: block, last: block, side: 'right', at: at('father') }));
    act(() => editor.reveal(at('father')));
    act(() => editor.toggleSide('center'));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setSide', first: block, last: block, side: null, at: at('father') }));
  });

  it('goes on in the middle, and leaves it with Enter after the last word', async () => {
    const { edits, editor, box, onRefused } = open();
    act(() => editor.reveal(at('mother')));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'splitBlock', at: at('mother') }));
    act(() => editor.reveal(at('father.') + 7));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'startAfter', block: blockOf('father') }));
    act(() => editor.reveal(at('For')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'setSide', side: null, at: at('For') }));
    expect(onRefused).not.toHaveBeenCalled();
  });

  it('has the title in the middle by a rule, so that it can still be written in (issue #430)', async () => {
    const view = middle as EditorView;
    const { edits, editor, box } = open(view);
    const title = box.querySelector<HTMLElement>('.q-title')!;
    expect(title.textContent).toBe('Menu');
    expect(title.style.textAlign).toBe('center');
    act(() => editor.reveal(view.source.indexOf('Menu')));
    act(() => editor.toggleSide('center'));
    await waitFor(() => expect(edits).toEqual([{ op: 'setDocSetting', rule: 'title', name: 'align', value: null }]));
    act(() => editor.toggleSide('right'));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setDocSetting', rule: 'title', name: 'align', value: 'right' }));
  });
});
