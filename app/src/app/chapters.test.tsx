// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Going into a chapter and back out (issue #207).

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { EditorView as Writing } from 'prosemirror-view';
import { beforeEach, expect, it, vi } from 'vitest';

import { App } from './App.tsx';
import { sampleBackend } from './backend.ts';
import type { Backend } from './backend.ts';
import type { Edit, EditorView } from '../editor/visual/model.ts';

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('quoin.mode', 'basic');
});

/** What the shell answers for text made of plain paragraphs, headings and chapters. */
function view(source: string): EditorView {
  const blocks = [];
  for (const m of source.matchAll(/[^\n]+/g)) {
    const range = { start: m.index, end: m.index + m[0].length };
    const mark = m[0].startsWith('= ') ? 2 : 0;
    const kind = mark ? { type: 'heading', level: 1 } : { type: m[0].startsWith('#include') ? 'locked' : 'paragraph' };
    blocks.push({ index: blocks.length, kind, range, inlines: kind.type === 'locked' ? [] : [{ type: 'text', text: m[0].slice(mark), exact: true, marks: [], range: { start: range.start + mark, end: range.end } }] });
  }
  return { source, blocks } as unknown as EditorView;
}

function shell(texts: Record<string, string>) {
  const edits: [string, Edit][] = [];
  /** What an edit waits for, as on a long document. */
  const slow = { until: Promise.resolve() };
  const names = () => Object.keys(texts).sort();
  const info = () => ({ root: '/docs/book', main: 'main.typ', name: 'Book', files: names() });
  const backend: Backend = {
    ...sampleBackend(),
    visual: true,
    open: async () => info(),
    files: async () => names(),
    read: async (f) => {
      if (texts[f] === undefined) throw new Error('There is no such file.');
      return texts[f];
    },
    setSource: async (f, t) => void (texts[f] = t),
    editorView: async (f, text) => view((texts[f] = text)),
    editorEdit: async (f, edit) => {
      edits.push([f, edit]);
      await slow.until;
      if (edit.op !== 'addChapter') throw new Error('Not here.');
      if (edit.chapter === 'No') throw new Error('It cannot go there.');
      texts['chapters/tides.typ'] = `= ${edit.chapter}\n\n\n`;
      return view((texts[f] += '\n#include "chapters/tides.typ"\n'));
    },
    chapters: async () => names().map((file) => ({ file, title: /^= (.*)$/m.exec(texts[file]!)?.[1] ?? null })),
  };
  return { backend, edits, slow };
}

const editor = (file: string) => screen.findByRole('textbox', { name: `Visual editor for ${file}` });
const boxes = () => [...document.querySelectorAll('.q-piece-chapter .q-piece-detail')].map((n) => n.textContent);

it('adds a chapter, names it by its heading, opens it and comes back', async () => {
  const { backend, edits } = shell({ 'main.typ': 'Start.\n\n#include "chapters/one.typ"\n\n#include "gone.typ"\n', 'chapters/one.typ': '= The old harbour\n\nWords.\n' });
  render(<App backend={backend} />);
  const user = userEvent.setup();
  await editor('main.typ');
  await waitFor(() => expect(boxes()).toEqual(['The old harbour', 'gone.typ']));

  await user.click(screen.getByRole('button', { name: 'Chapter' }));
  // A file that is in the document already is not offered again.
  expect(screen.queryByRole('combobox', { name: 'Which chapter' })).toBeNull();
  await user.type(screen.getByRole('textbox', { name: /^Name/ }), 'No{Enter}');
  expect((await screen.findByRole('alert')).textContent).toBe('It cannot go there.');
  await user.clear(screen.getByRole('textbox', { name: /^Name/ }));
  await user.type(screen.getByRole('textbox', { name: /^Name/ }), 'Tides{Enter}');
  await waitFor(() => expect(boxes()).toEqual(['The old harbour', 'gone.typ', 'Tides']));
  expect(edits.at(-1)).toMatchObject(['main.typ', { op: 'addChapter', chapter: 'Tides', new: true }]);
  expect(await screen.findByRole('button', { name: /chapters\/tides\.typ/ })).toBeTruthy();

  // jsdom has no layout, so it is told what is under the pointer.
  const under = vi.spyOn(Writing.prototype, 'posAtCoords');
  const click = (pos: number) => {
    under.mockReturnValue({ pos, inside: pos, affinity: 1 });
    const chapter = document.querySelector('.q-piece-chapter')!;
    fireEvent.mouseDown(chapter);
    fireEvent.mouseUp(chapter);
  };
  // The first paragraph takes up the eight places before the first chapter.
  click(8);
  expect(await editor('chapters/one.typ')).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Back to Book' }));
  expect(await editor('main.typ')).toBeTruthy();
  expect(boxes()[0]).toBe('The old harbour');
  // One whose file is gone says so and stays here.
  click(9);
  expect(await screen.findByText(/gone.typ could not be opened/)).toBeTruthy();
  expect(await editor('main.typ')).toBeTruthy();
  under.mockRestore();
});

it('adds one chapter however often Enter is pressed, and holds an assistant’s change meanwhile', async () => {
  const { backend, edits, slow } = shell({ 'main.typ': 'Start.\n' });
  let ask!: (asked: { id: number; file: string }) => void;
  const answers: unknown[][] = [];
  backend.assistant = {
    status: async () => ({ enabled: true, changes: true, config: {}, calls: [] }),
    set: async () => ({ enabled: true, changes: true, config: {}, calls: [] }),
    kept: async (...answer) => void answers.push(answer),
    onEdit: async (then) => ((ask = then), () => {}),
    onCalled: async () => () => {},
  };
  render(<App backend={backend} />);
  const user = userEvent.setup();
  await editor('main.typ');
  await user.click(screen.getByRole('button', { name: 'Chapter' }));
  ask({ id: 5, file: 'main.typ' });
  await waitFor(() => expect(answers).toEqual([[5, false, true]]));

  let answer!: () => void;
  slow.until = new Promise((done) => (answer = done));
  await user.type(screen.getByRole('textbox', { name: /^Name/ }), 'Tides{Enter}{Enter}');
  await user.click(screen.getByRole('button', { name: 'Add chapter' }));
  answer();
  await waitFor(() => expect(boxes()).toEqual(['Tides']));
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(edits).toHaveLength(1);
});
