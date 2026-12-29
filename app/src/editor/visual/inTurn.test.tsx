// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { TextSelection } from 'prosemirror-state';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { afterEach, expect, it, vi } from 'vitest';

import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import type { Edit, EditorView } from './model.ts';

afterEach(() => vi.restoreAllMocks());

/** Paragraphs of plain letters, an empty line between them, as the shell reads them. */
function read(source: string): EditorView {
  const blocks: EditorView['blocks'] = [];
  let at = 0;
  for (const [n, words] of source.split('\n\n').entries()) {
    if (n > 0) blocks.push({ index: blocks.length, kind: { type: 'break' }, range: { start: at - 2, end: at }, depth: 0, inlines: [] });
    const range = { start: at, end: at + words.length };
    blocks.push({ index: blocks.length, kind: { type: 'paragraph' }, range, depth: 0, inlines: words ? [{ type: 'text', text: words, range, exact: true, marks: [] }] : [] });
    at = range.end + 2;
  }
  return { source, blocks };
}

/** The page over a shell that answers nothing until `answer` is called. */
function slow(source: string) {
  let text = source;
  const edits: Edit[] = [];
  let answer!: () => void;
  const ready = new Promise<void>((done) => (answer = done));
  const put = (from: number, to: number, words: string): EditorView => {
    text = text.slice(0, from) + words + text.slice(to);
    return { ...read(text), caret: from + words.length };
  };
  const send = async (edit: Edit) => {
    edits.push(edit);
    await ready;
    if (edit.op === 'insertText' || edit.op === 'insertMarked') return put(edit.at, edit.at, edit.text);
    if (edit.op === 'splitBlock') return put(edit.at, edit.at, '\n\n');
    if (edit.op === 'deleteRange') return put(edit.from, edit.to, '');
    throw new Error(edit.op);
  };
  let pane!: PMView;
  const update = PMView.prototype.updateState;
  vi.spyOn(PMView.prototype, 'updateState').mockImplementation(function (this: PMView, state) {
    pane = this;
    update.call(this, state);
  });
  // jsdom lays nothing out, so nothing is anywhere.
  document.elementFromPoint = () => null;
  const ref = createRef<VisualEditorHandle>();
  const onView = vi.fn();
  const { unmount } = render(<VisualEditor ref={ref} file="main.typ" view={read(source)} send={send} onView={onView} onRefused={() => {}} />);
  const box = screen.getByRole('textbox');
  act(() => {
    ref.current!.reveal(source.length);
    box.focus();
  });
  return {
    ref,
    box,
    edits,
    onView,
    unmount,
    answer,
    text: () => text,
    // ProseMirror reads typed letters from the page, which jsdom does not write in.
    type: (letters: string) => [...letters].forEach((c) => pane.someProp('handleTextInput', (f) => f(pane, 0, 0, c, () => pane.state.tr))),
    press: (key: string, more: KeyboardEventInit = {}) => fireEvent.keyDown(box, { key, code: key, ...more }),
    click: (from: number, to = from) => {
      fireEvent.mouseDown(box);
      const { doc, tr } = pane.state;
      pane.dispatch(tr.setSelection(TextSelection.create(doc, from + 1, to + 1)).setMeta('pointer', true));
    },
    done: () => act(() => ref.current!.settled()),
  };
}

it('starts a paragraph with Enter after a word that is not on the page yet', async () => {
  const { type, press, answer, done, text } = slow('');
  type('One');
  press('Enter');
  type('two');
  answer();
  await done();
  expect(text()).toBe('One\n\ntwo');
});

it('shows letters at the cursor while they are on their way (issue #526)', async () => {
  const { type, press, answer, done, text, box } = slow('One');
  const coming = () => box.querySelector('.q-coming')?.textContent ?? null;
  type('ab');
  expect(coming()).toBeNull();
  await waitFor(() => expect(coming()).toBe('ab'));
  expect(box.textContent).toBe('Oneab');
  // What comes after a new paragraph is not at the cursor.
  press('Enter');
  type('c');
  await new Promise((resolve) => setTimeout(resolve, 80));
  expect(coming()).toBe('ab');
  answer();
  await done();
  expect(coming()).toBeNull();
  expect(text()).toBe('Oneab\n\nc');
});

it('moves with an arrow key only after the letters typed before it', async () => {
  const { type, press, answer, done, text } = slow('One');
  // What a browser does for an arrow key, which jsdom does not.
  const modify = vi.fn(function (this: Selection) {
    this.collapse(this.focusNode, this.focusOffset - 1);
  });
  Selection.prototype.modify = modify;
  type('ab');
  expect(press('ArrowLeft')).toBe(false);
  type('c');
  expect(modify).not.toHaveBeenCalled();
  answer();
  await done();
  expect(modify).toHaveBeenCalledWith('move', 'left', 'character');
  expect(text()).toBe('Oneacb');
  // With nothing on its way, the browser moves the cursor as always.
  expect(press('ArrowLeft')).toBe(true);
});

it('leaves letters where they were typed when there is a click before they are in', async () => {
  const { type, click, answer, done, text, ref } = slow('One two');
  type('ab');
  click(3);
  type('c');
  // Chosen backwards, as with a drag to the left.
  click(3, 0);
  answer();
  await done();
  expect(text()).toBe('Onec twoab');
  expect(ref.current!.selection()).toMatchObject({ from: 0, to: 3 });
});

it('writes in bold after Ctrl+B, and not before it', async () => {
  const { type, press, answer, done, edits } = slow('One');
  type(' a');
  press('b', { code: 'KeyB', ctrlKey: true });
  type('b');
  answer();
  await done();
  expect(edits.map((e) => ('text' in e ? [e.op, e.text] : e.op))).toEqual([
    ['insertText', ' '],
    ['insertText', 'a'],
    ['insertMarked', 'b'],
  ]);
});

it('selects all with the letters on their way, not instead of them', async () => {
  const { type, press, answer, done, text, ref } = slow('One');
  type('ab');
  press('a', { code: 'KeyA', ctrlKey: true });
  answer();
  await done();
  expect(text()).toBe('Oneab');
  expect(ref.current!.selection()).toMatchObject({ from: 0, to: 5 });
});

it('hands over the last letters when something else takes its place', async () => {
  const { type, answer, onView, unmount } = slow('One');
  type(' two (three)');
  unmount();
  answer();
  await waitFor(() => expect(onView).toHaveBeenLastCalledWith(expect.objectContaining({ source: 'One two (three)' })));
});
