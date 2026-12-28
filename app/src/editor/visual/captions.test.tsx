// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A caption for what has none, and one taken off (issue #372).
// captions-view.json is what the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import captions from './captions-view.json';
import { TableTools } from './FigureTools.tsx';
import { build } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const view = captions as EditorView;
/** Where the call that starts with `words` is. */
const call = (words: string) => {
  const from = view.source.indexOf(words);
  let deep = 0;
  for (let to = from; ; to += 1) {
    if (view.source[to] === '(') deep += 1;
    if (view.source[to] === ')' && (deep -= 1) === 0) return { from, to: to + 1 };
  }
};

function open() {
  const edits: Edit[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(
    <VisualEditor
      ref={ref}
      file="main.typ"
      view={view}
      send={async (e) => {
        edits.push(e);
        return view;
      }}
      onView={() => {}}
      onRefused={vi.fn()}
    />,
  );
  const box = screen.getByRole('textbox');
  const picture = (file: string) => within([...box.querySelectorAll<HTMLElement>('.q-picture')].find((p) => p.textContent.includes(file))!);
  return { edits, editor: ref.current!, box, picture };
}

describe('captions (issue #372)', () => {
  it('can be added to a picture that has none, and only then', async () => {
    const { edits, picture } = open();
    expect(picture('low.png').queryByText('Add a caption')).toBeNull();
    fireEvent.click(picture('quay.png').getByText('Add a caption'));
    fireEvent.click(picture('hull.png').getByText('Add a caption'));
    await waitFor(() =>
      expect(edits).toEqual([
        { op: 'addCaption', ...call('image("quay.png"') },
        { op: 'addCaption', ...call('image("hull.png"') },
      ]),
    );
  });

  it('leave a picture that has no number free to stand at a side', () => {
    expect(build(view).pictures.map((p) => p.look?.fixed)).toEqual([false, true, false, true, true]);
  });

  it('can be added to a table from its tools', async () => {
    const cells = build(view).blocks.filter((b) => b.cell);
    const [port, tide] = [cells[0]!.cell!, cells.at(-1)!.cell!];
    const apply = vi.fn(async () => null);
    const { rerender } = render(<TableTools cell={port} apply={apply} addUp={vi.fn()} multiply={vi.fn()} ask={vi.fn()} />);
    fireEvent.click(screen.getByText('Add a caption'));
    await waitFor(() => expect(apply).toHaveBeenCalledWith({ op: 'addCaption', ...call('table(columns: 2') }));
    rerender(<TableTools cell={tide} apply={apply} addUp={vi.fn()} multiply={vi.fn()} ask={vi.fn()} />);
    expect(screen.queryByText('Add a caption')).toBeNull();
  });

  it('go with Backspace once they are empty, and leave the picture selected', async () => {
    const { box, editor, edits } = open();
    act(() => editor.reveal(view.source.indexOf('caption: []') + 'caption: ['.length));
    // Held down to take the words out, it stops there.
    fireEvent.keyDown(box, { key: 'Backspace', repeat: true });
    await act(async () => {});
    expect(edits).toEqual([]);
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([{ op: 'takeCaption', ...call('image("low.png"') }]));
    await waitFor(() => expect(box.querySelector('.ProseMirror-selectednode')?.textContent).toContain('low.png'));
    // And it does not go on to the picture.
    fireEvent.keyDown(box, { key: 'Backspace', repeat: true });
    await act(async () => {});
    expect(edits).toHaveLength(1);
    // One with words in it stays.
    act(() => editor.reveal(view.source.indexOf('Tides')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await act(async () => {});
    expect(edits).toHaveLength(1);
  });

  it('are written once under several pictures (issue #373)', async () => {
    const { box, editor, edits, picture } = open();
    const group = screen.getByRole('group', { name: 'Pictures under one caption' });
    expect(group.style.gridTemplateColumns).toContain('repeat(2,');
    expect(group.closest('figure')!.querySelector('figcaption')!.textContent).toBe('A day');
    expect(picture('dawn.png').getAllByRole('button').map((b) => b.textContent)).toEqual(['Change alt text', 'Replace']);
    expect(build(view).blocks.find((b) => b.shared)?.captions).toEqual({ start: call('grid(').from, end: call('grid(').to });
    // It goes as one thing.
    act(() => editor.reveal(view.source.indexOf('A day')));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits).toHaveLength(1));
    expect(edits[0]).toMatchObject({ op: 'startAfter' });
  });
});
