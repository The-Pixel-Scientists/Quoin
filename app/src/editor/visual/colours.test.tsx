// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Highlighted, struck through and coloured words (issue #281).
// colours-view.json is what the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { expect, it, vi } from 'vitest';

import { ColourDialog } from './ColourDialog.tsx';
import { readClipboard } from './clipboard.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { Place, VisualEditorHandle } from './VisualEditor.tsx';
import colours from './colours-view.json';

const view = colours as EditorView;
const at = (piece: string) => view.source.indexOf(piece);

function open() {
  const edits: Edit[] = [];
  const places: (Place | null)[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(
    <VisualEditor
      ref={ref}
      file="colours.typ"
      view={view}
      send={async (e) => {
        edits.push(e);
        return view;
      }}
      onView={() => {}}
      onRefused={() => {}}
      onPlace={(p) => places.push(p)}
    />,
  );
  return { edits, places, editor: ref.current!, box: screen.getByRole('textbox') };
}

it('shows the words as they are dressed, and says what they have', () => {
  const { box, places, editor } = open();
  expect(box.querySelector('mark')?.textContent).toBe('marked');
  expect(box.querySelector('s')?.textContent).toBe('gone');
  const coloured = [...box.querySelectorAll<HTMLElement>('.q-dress-text')].map((el) => [el.textContent, el.style.color]);
  expect(coloured).toEqual([
    ['red ', 'rgb(176, 0, 32)'],
    ['bold', 'rgb(176, 0, 32)'],
    ['named', 'rgb(0, 31, 63)'],
    ['worked out', ''],
    ['Small.', ''],
  ]);
  act(() => editor.reveal(at('arked]')));
  expect(places.at(-1)).toMatchObject({ marks: ['highlight'], colour: null });
  act(() => editor.reveal(at('old*]')));
  expect(places.at(-1)).toMatchObject({ marks: ['strong'], colour: '#b00020' });
});

it('puts them on by their keys', () => {
  const { box, places, editor } = open();
  act(() => editor.reveal(at('ords')));
  fireEvent.keyDown(box, { key: 'H', code: 'KeyH', ctrlKey: true, shiftKey: true });
  expect(places.at(-1)?.marks).toEqual(['highlight']);
  fireEvent.keyDown(box, { key: 'H', code: 'KeyH', ctrlKey: true, shiftKey: true });
  fireEvent.keyDown(box, { key: 'X', code: 'KeyX', ctrlKey: true, shiftKey: true });
  expect(places.at(-1)?.marks).toEqual(['strike']);
});

it('asks for a colour, the ones of the template first, and warns of one that is hard to read', async () => {
  const user = userEvent.setup();
  const edits: Edit[] = [];
  const spot = { from: 3, to: 9, block: null };
  const onClose = vi.fn();
  const dialog = (now: string | null) => <ColourDialog open at={spot} now={now} template={{ text: '#111111', headings: '#111111', accent: '#B00020', tint: '#eeeeee', other: 'x' }} apply={async (e) => (edits.push(e), null)} onClose={onClose} />;
  const { rerender } = render(dialog(null));
  // The same colour twice is offered once.
  expect(screen.getAllByRole('button', { pressed: false }).map((b) => b.textContent)).toEqual(['Text', 'Links and highlights', 'Panels', 'Red', 'Orange', 'Green', 'Blue', 'Purple', 'Grey']);
  expect(screen.queryByRole('button', { name: 'Take the colour off' })).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Panels' }));
  expect(screen.getByText(/^Hard to read on white paper: 1\.1 to 1/)).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Links and highlights' }));
  expect(screen.queryByText(/Hard to read/)).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Use this colour' }));
  await waitFor(() => expect(edits).toEqual([{ op: 'colour', from: 3, to: 9, colour: [176, 0, 32] }]));
  expect(onClose).toHaveBeenCalledTimes(1);

  rerender(dialog('#b00020'));
  const box = screen.getByRole('textbox', { name: 'Another colour' });
  expect((box as HTMLInputElement).value).toBe('#b00020');
  await user.clear(box);
  await user.type(box, 'reddish{Enter}');
  expect(screen.getByRole('alert').textContent).toMatch(/^Use six digits/);
  expect(edits).toHaveLength(1);
  await user.click(screen.getByRole('button', { name: 'Take the colour off' }));
  await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'colour', from: 3, to: 9, colour: null }));
});

it('names colours that can be read, for words and behind cells', async () => {
  const user = userEvent.setup();
  const dialog = (behind: boolean) => <ColourDialog open at={{ from: 3, to: 9, block: null }} behind={behind ? { rows: [0, 0], columns: [0, 0] } : null} now={null} template={{}} apply={async () => null} onClose={() => {}} />;
  const { rerender } = render(dialog(false));
  for (const behind of [false, true]) {
    rerender(dialog(behind));
    const names = within(screen.getByRole('group', { name: 'Colours' })).getAllByRole('button');
    expect(names.length).toBeGreaterThan(5);
    for (const name of names) {
      await user.click(name);
      expect(screen.queryByText(/hard to read/i)).toBeNull();
    }
  }
});

it('keeps them in a paste, but no colour or ground from elsewhere', () => {
  const runs = (html: string) => readClipboard(`<p>${html}</p>`)?.flatMap((b) => (b.type === 'paragraph' ? b.runs : []));
  expect(runs('a <span style="background:yellow;mso-highlight:yellow">b</span> <del>c</del>')).toEqual([{ text: 'a ' }, { text: 'b', marks: ['highlight'] }, { text: ' ' }, { text: 'c', marks: ['strike'] }]);
  expect(runs('<span style="background-color:#fff2cc">pale</span> <span style="background-color:#ffff00">b</span> <mark>c</mark>')).toEqual([{ text: 'pale ' }, { text: 'b', marks: ['highlight'] }, { text: ' ' }, { text: 'c', marks: ['highlight'] }]);
  expect(runs('<span style="color:#ff0000">elsewhere</span>')).toBeUndefined();
  expect(runs('<span class="q-dress-text" style="color: rgb(176, 0, 32)">ours</span>')).toEqual([{ text: 'ours', colour: '#b00020' }]);
});
