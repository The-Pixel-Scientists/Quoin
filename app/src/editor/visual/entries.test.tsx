// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Words marked for the index and the glossary (issue #307).

import { cleanup, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { afterEach, expect, it, vi } from 'vitest';

import { EntryDialog } from './EntryDialog.tsx';
import type { Arg, BlockView, Edit, EntryUse } from './model.ts';
import { pieceOf } from './model.ts';
import { PieceDialog } from './PageTools.tsx';

afterEach(cleanup);

const range = { start: 4, end: 30 };
const there: EntryUse[] = [
  { range: { start: 90, end: 99 }, entry: { type: 'index', word: 'north wall', under: 'harbour' } },
  { range: { start: 190, end: 199 }, entry: { type: 'glossary', word: 'WRP', meaning: 'World Risk Poll' } },
];

function open(use: EntryUse | null = null, words = 'south wall') {
  const apply = vi.fn(async (_: Edit): Promise<string | null> => null);
  const [onMade, onClose] = [vi.fn(), vi.fn()];
  const { baseElement } = render(<EntryDialog at={40} words={words} use={use} there={use ? [use, ...there] : there} apply={apply} onMade={onMade} onClose={onClose} />);
  return { apply, onMade, onClose, baseElement, user: userEvent.setup() };
}

it('marks the selected words for the index, under another that is there', async () => {
  const { apply, onMade, onClose, baseElement, user } = open();
  expect((await axe.run(baseElement, { rules: { region: { enabled: false } } })).violations.map((v) => v.id)).toEqual([]);
  const under = screen.getByRole<HTMLInputElement>('combobox', { name: /^Under another word/ });
  expect([...under.list!.options].map((o) => o.value)).toEqual(['harbour']);
  await user.type(under, 'harbour');
  apply.mockResolvedValueOnce('Not there.');
  await user.click(screen.getByRole('button', { name: 'Mark it' }));
  expect((await screen.findByRole('alert')).textContent).toBe('Not there.');
  expect(onMade).not.toHaveBeenCalled();
  await user.type(under, '{Enter}');
  expect(apply).toHaveBeenLastCalledWith({ op: 'insertEntry', at: 40, entry: { type: 'index', word: 'south wall', under: 'harbour' } });
  expect(onMade).toHaveBeenCalledWith('index');
  expect(onClose).toHaveBeenCalled();
});

it('says what a word means in the glossary', async () => {
  const { apply, user } = open(null, 'WRP');
  await user.click(screen.getByRole('radio', { name: 'The glossary' }));
  const ready = () => !screen.getByRole<HTMLButtonElement>('button', { name: 'Mark it' }).disabled;
  expect(ready()).toBe(false);
  expect(screen.getByText(/explained at another place/)).toBeTruthy();
  await user.type(screen.getByRole('textbox', { name: 'What it means' }), 'A poll');
  await user.click(screen.getByRole('button', { name: 'Mark it' }));
  expect(apply).toHaveBeenCalledWith({ op: 'insertEntry', at: 40, entry: { type: 'glossary', word: 'WRP', meaning: 'A poll' } });
});

it('changes a mark and takes it away', async () => {
  const use: EntryUse = { range, entry: { type: 'index', word: 'wall', under: 'harbour' } };
  const { apply, onMade, user } = open(use);
  await user.type(screen.getByRole('textbox', { name: 'What the index calls it' }), 's');
  await user.clear(screen.getByRole('combobox', { name: /^Under another word/ }));
  await user.click(screen.getByRole('button', { name: 'Save' }));
  expect(apply).toHaveBeenLastCalledWith({ op: 'setEntry', from: 4, to: 30, entry: { type: 'index', word: 'walls' } });
  await user.click(screen.getByRole('button', { name: 'Remove the mark' }));
  expect(apply).toHaveBeenLastCalledWith({ op: 'deleteRange', from: 4, to: 40 });
  expect(onMade).not.toHaveBeenCalled();
});

const block = (name: string, args: Arg[]): BlockView => ({ index: 3, depth: 0, range, exact: true, kind: { type: 'paragraph' }, inlines: [{ type: 'call', name, args, marks: [], range }] }) as unknown as BlockView;

it('adds the lists with Contents, in Expert', async () => {
  const send = vi.fn(async (_: Edit) => {});
  const drawn = render(<PieceDialog piece={null} at={7} refused={null} send={send} onClose={() => {}} />);
  const lists = () => [...screen.getByRole<HTMLSelectElement>('combobox', { name: 'What to list' }).options].map((o) => o.value);
  expect(lists()).toEqual(['headings', 'figures', 'tables']);
  drawn.rerender(<PieceDialog expert piece={null} at={7} refused={null} send={send} onClose={() => {}} />);
  const user = userEvent.setup();
  await user.selectOptions(screen.getByRole('combobox', { name: 'What to list' }), 'glossary');
  expect(screen.queryByRole('combobox', { name: 'Headings to list' })).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Add glossary' }));
  expect(send).toHaveBeenLastCalledWith({ op: 'insertContents', at: 7, of: 'glossary', title: 'Glossary' });
});

it('starts at the index when that is what was asked for, in Basic too', async () => {
  const send = vi.fn(async (_: Edit) => {});
  render(<PieceDialog first="index" piece={null} at={7} refused={null} send={send} onClose={() => {}} />);
  await userEvent.setup().click(screen.getByRole('button', { name: 'Add index' }));
  expect(send).toHaveBeenCalledWith({ op: 'insertContents', at: 7, of: 'index', title: 'Index' });
});

it('changes the title of an index that is there, and nothing else', async () => {
  const args = [{ type: 'content', name: 'title', inlines: [{ type: 'text', text: 'Index', marks: [], range }], range }, { type: 'value', name: 'columns', source: '3', range }] as unknown as Arg[];
  const piece = pieceOf(block('index-list', args));
  expect(piece).toEqual({ name: 'outline', block: 3, of: 'index', title: 'Index', depth: null, plain: true });
  const send = vi.fn(async (_: Edit) => {});
  render(<PieceDialog piece={piece} at={0} refused={null} send={send} onClose={() => {}} />);
  expect(screen.getByRole('dialog', { name: 'Index' })).toBeTruthy();
  expect(screen.queryByRole('combobox')).toBeNull();
  const user = userEvent.setup();
  await user.type(screen.getByRole('textbox', { name: /^Title/ }), ' of ships');
  await user.click(screen.getByRole('button', { name: 'Save' }));
  expect(send).toHaveBeenCalledWith({ op: 'setContents', block: 3, title: 'Index of ships' });
});
