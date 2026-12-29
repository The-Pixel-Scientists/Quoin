// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Code among the words and on lines of its own (issue #506).
// code-view.json is what the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { NodeSelection, TextSelection } from 'prosemirror-state';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { afterEach, expect, it, vi } from 'vitest';

import { readClipboard } from './clipboard.ts';
import code from './code-view.json';
import { CodeDialog } from './CodeDialog.tsx';
import type { Edit, EditorView } from './model.ts';
import { build, codeBefore } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const view = code as EditorView;
const at = (piece: string) => view.source.indexOf(piece);

afterEach(() => void vi.restoreAllMocks());

function open() {
  let pm!: PMView;
  // The editor keeps its view to itself.
  const { updateState } = PMView.prototype;
  vi.spyOn(PMView.prototype, 'updateState').mockImplementation(function (this: PMView, state) {
    pm = this;
    updateState.call(this, state);
  });
  const edits: Edit[] = [];
  const onCode = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  const send = async (edit: Edit) => (edits.push(edit), view);
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={() => {}} onRefused={() => {}} onCode={onCode} />);
  act(() => ref.current!.reveal(0));
  /** Selects from the words `first` up to `last`, or what is `more` after its start. */
  const select = (first: string, last: string, more = last.length) => {
    const { doc } = pm.state;
    const find = (words: string) => {
      let found = -1;
      doc.descendants((n, pos) => {
        const i = n.text?.indexOf(words) ?? -1;
        if (found < 0 && i >= 0) found = pos + i;
      });
      return found;
    };
    act(() => pm.dispatch(pm.state.tr.setSelection(TextSelection.create(doc, find(first), find(last) + more))));
  };
  /** Selects the `nth` piece of code, or Typst in a cell. */
  const choose = (nth: number) => {
    const all: number[] = [];
    pm.state.doc.descendants((n, pos) => void (n.attrs['kind'] === 'raw' && all.push(pos)));
    act(() => pm.dispatch(pm.state.tr.setSelection(NodeSelection.create(pm.state.doc, all[nth]!))));
  };
  return { box: screen.getByRole('textbox'), editor: ref.current!, edits, onCode, select, choose };
}

it('shows the lines of code, and opens it to change', () => {
  const { box, onCode, choose } = open();
  const lines = box.querySelector<HTMLElement>('.q-code-lines')!;
  expect(lines.textContent).toBe('ls -l\n  cd ..');
  const among = [...box.querySelectorAll<HTMLElement>('.q-chip-raw:not(.q-code-lines)')];
  expect(among.map((el) => el.textContent)).toEqual(['ls -l', 'Typst', 'b']);
  const { doc } = build(view);
  const kinds: unknown[] = [];
  doc.descendants((n) => void (n.attrs['kind'] === 'raw' && kinds.push([n.attrs['target'], n.attrs['note']])));
  // The Typst of a cell is none that is written here.
  expect(kinds).toEqual([['', null], ['sh', 'lines'], ['python', 'lines'], [null, null], ['', null]]);
  choose(1);
  fireEvent.keyDown(box, { key: 'Enter' });
  const start = at('```sh');
  expect(onCode).toHaveBeenCalledWith({ range: { start, end: at('x = 1') - 2 }, text: 'ls -l\n  cd ..', language: 'sh', lines: true });
});

it('makes code of the words that are selected', async () => {
  const { editor, edits, select } = open();
  expect(editor.makeCode()).toBe(false);
  select('now', 'now');
  await act(async () => void (await editor.makeCode()));
  expect(edits.splice(0)).toMatchObject([
    { op: 'deleteRange', from: at('now'), to: at('now') + 3 },
    { op: 'insertCode', at: at('now'), text: 'now', lines: false },
  ]);
  // All of a paragraph goes on lines of its own.
  select('x = 1', 'x = 1');
  await act(async () => void (await editor.makeCode()));
  expect(edits.splice(0)[1]).toMatchObject({ op: 'insertCode', at: at('x = 1'), text: 'x = 1', lines: true });
  // An equation is no plain words.
  // It comes after the space.
  select('y = 2', 'y = 2', 7);
  expect(await editor.makeCode()).toMatch(/^Only plain words/);
  expect(edits).toEqual([]);
});

it('knows what two backticks are round', () => {
  const found = (words: string) => {
    const { doc } = build({ ...view, source: words, blocks: [{ index: 0, kind: { type: 'paragraph' }, depth: 0, range: { start: 0, end: words.length }, inlines: [{ type: 'text', text: words, exact: true, marks: [], range: { start: 0, end: words.length } }] }] } as unknown as EditorView);
    return codeBefore(doc, 1 + words.length)?.text;
  };
  expect(found('Use `ls -l`')).toBe('ls -l');
  expect(found('`a`')).toBe('a');
  for (const none of ['Use ``', 'Use ` a `', '```', 'a`', '``a`']) expect(found(none)).toBeUndefined();
});

// Alone in a paragraph, in an item, and on a new line in one.
it.each(['para', 'item', 'line'])('asks for the code after a fence for %s and Enter', async (language) => {
  const { box, editor, edits, onCode } = open();
  const end = at('`' + language) + 1 + language.length;
  const from = language === 'line' ? at('\\\n') : at('\\`\\`\\`' + language);
  act(() => editor.reveal(end));
  fireEvent.keyDown(box, { key: 'Enter' });
  await waitFor(() => expect(onCode).toHaveBeenCalledWith({ fence: { from, to: end }, language }));
  expect(edits).toEqual([]);
});

it('copies as code', () => {
  const { box } = open();
  const [one] = [...box.querySelectorAll('.q-paragraph')].filter((p) => p.querySelector('.q-code-lines'));
  expect(readClipboard(one!.outerHTML)).toEqual([{ type: 'code', text: 'ls -l\n  cd ..' }]);
});

it('writes and changes code in a window', async () => {
  const user = userEvent.setup();
  const apply = vi.fn(async (): Promise<string | null> => null);
  const onClose = vi.fn();
  const dialog = (target: Parameters<typeof CodeDialog>[0]['target']) => <CodeDialog target={target} apply={apply} onClose={onClose} />;
  const { rerender } = render(dialog({ at: 4, lines: false }));
  const box = () => screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Code' });
  const own = () => screen.getByRole<HTMLInputElement>('checkbox');
  expect(screen.queryByRole('combobox')).toBeNull();
  await user.type(box(), 'ls');
  await user.keyboard('{Control>}{Enter}{/Control}');
  expect(apply).toHaveBeenLastCalledWith({ op: 'insertCode', at: 4, text: 'ls', lines: false, language: null });
  expect(onClose).toHaveBeenCalledTimes(1);
  // Two lines are always on their own.
  await user.type(box(), '{Enter}cd');
  expect([own().checked, own().disabled]).toEqual([true, true]);

  rerender(dialog({ fence: { from: 1, to: 6 }, language: 'py' }));
  expect(screen.getByRole<HTMLSelectElement>('combobox', { name: 'Language' }).value).toBe('python');
  await user.type(box(), 'x');
  await user.click(screen.getByRole('button', { name: 'Add' }));
  expect(apply).toHaveBeenLastCalledWith({ op: 'insertCode', at: 1, text: 'x', lines: true, language: 'python' }, { from: 1, to: 6 });

  apply.mockResolvedValue('No.');
  rerender(dialog({ range: { start: 3, end: 9 }, text: 'old', language: 'zig', lines: true }));
  expect([box().value, screen.getByRole<HTMLSelectElement>('combobox').value]).toEqual(['old', 'zig']);
  await user.click(own());
  await user.click(screen.getByRole('button', { name: 'Save' }));
  expect(apply).toHaveBeenLastCalledWith({ op: 'changeCode', from: 3, to: 9, text: 'old', lines: false, language: null });
  expect(screen.getByRole('alert').textContent).toBe('No.');
});
