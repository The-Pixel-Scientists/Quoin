// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Pictures side by side (issue #370). rows-view.json is what the shell's
// mapper answers.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { build } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import rows from './rows-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const view = rows as EditorView;
const at = (words: string) => view.source.indexOf(words);
/** Where the call that shows `file` is. */
const call = (file: string) => ({ from: at(`image("${file}"`), to: view.source.indexOf(')', at(`image("${file}"`)) + 1 });
const blockOf = (words: string) => view.blocks.find((b) => b.range.start <= at(words) && at(words) < b.range.end)!.index;

function open() {
  const edits: Edit[] = [];
  const onRefused = vi.fn();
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
      onRefused={onRefused}
    />,
  );
  const box = screen.getByRole('textbox');
  const picture = (file: string) => [...box.querySelectorAll<HTMLElement>('.q-picture')].find((p) => p.textContent.includes(file))!;
  const buttons = (file: string) => within(picture(file)).getAllByRole('button').map((b) => b.textContent);
  const press = (file: string, words: string) => fireEvent.click(within(picture(file)).getByText(words));
  return { edits, onRefused, editor: ref.current!, box, picture, buttons, press };
}

describe('pictures side by side (issue #370)', () => {
  it('stand next to each other, each with its own caption to write in', async () => {
    const { box, editor, edits } = open();
    const row = screen.getByRole('group', { name: 'Pictures side by side' });
    expect(row.style.gridTemplateColumns).toContain('repeat(2,');
    expect([...row.querySelectorAll('figcaption')].map((c) => c.textContent)).toEqual(['Low water', 'High water']);
    act(() => editor.reveal(at('water*')));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits).toEqual([{ op: 'startAfter', block: blockOf('#grid') }]));
    expect(build(view).pictures.map((p) => p.look?.beside ?? false)).toEqual([false, true, true, false]);
  });

  it('has the last row of several look like the others with one picture in it', () => {
    const last = structuredClone(view);
    const [grid] = last.blocks[blockOf('#grid')]!.inlines;
    if (grid?.type !== 'call') throw new Error('no grid');
    const pictures = grid.args!.filter((a) => a.name === null);
    grid.args = grid.args!.filter((a) => a !== pictures[1]);
    const rows: string[] = [];
    build(last).doc.descendants((n) => {
      if (n.type.name === 'pictures') rows.push(`${n.childCount} of ${n.attrs['columns']}`);
    });
    expect(rows).toEqual(['1 of 2']);
  });

  it('offer what can be done with those next to them', () => {
    const { buttons } = open();
    expect(buttons('quay.png')).toEqual(['Change alt text', 'Size', 'Replace', 'Add a caption']);
    expect(buttons('low.png')).toEqual(['Change alt text', 'Replace', 'Put beside the one above', 'Take out of the row']);
    expect(buttons('high.png')).toEqual(['Add alt text', 'Replace', 'Move left', 'Take out of the row']);
    expect(buttons('tide.png')).toEqual(['Add alt text', 'Size', 'Replace', 'Put beside the one above']);
  });

  it('go together, change places and come apart', async () => {
    const { edits, press } = open();
    press('tide.png', 'Put beside the one above');
    press('high.png', 'Move left');
    press('low.png', 'Take out of the row');
    press('low.png', 'Put beside the one above');
    await waitFor(() =>
      expect(edits).toEqual([
        { op: 'putBeside', block: blockOf('#figure(image("tide') },
        { op: 'changeRow', ...call('high.png'), change: 'left' },
        { op: 'changeRow', ...call('low.png'), change: 'out' },
        { op: 'putBeside', block: blockOf('#grid') },
      ]),
    );
  });
});
