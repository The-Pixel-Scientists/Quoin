// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A copy of the document for each row of a data file: choosing the row for
// the pages, taking a cell from it, and exporting them all.

import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';

import { DataDialog, choiceOf, itemOf } from '../editor/visual/DataDialog.tsx';
import type { DataItem, Edit } from '../editor/visual/model.ts';
import { CopyBar } from '../preview/CopyBar.tsx';
import { ExportDialog } from '../shell/ExportDialog.tsx';
import type { Backend, Copies, DataFile } from './backend.ts';
import { useCopies } from './useCopies.ts';

const people: Copies = { file: 'people.csv', at: [], columns: ['name', 'street'], count: 3, shown: 1 };
const file: DataFile = { file: 'people.csv', tables: [{ at: [], columns: [{ name: 'name', numeric: false }, { name: 'street', numeric: false }], rows: [['Ann', '1 High Street'], ['Bo', ''], ['Cy', '2 Low Road']], count: 3 }], values: [] };

interface Shown { text: string; diskChanges?: number; doc?: 'one' | 'two' }
/** Two times that a document is opened. */
const docs = { one: {}, two: {} };

function shown(find: (row: number) => Copies | null, drawn = async () => {}) {
  const asked: number[] = [];
  const redraw = vi.fn(async () => {});
  const backend = { copies: { find: async () => find(asked.at(-1) ?? 1), show: async (row: number) => void asked.push(row), export: async () => [] } } as unknown as Backend;
  function Probe({ text, diskChanges = 0, doc = 'one' }: Shown) {
    const copy = useCopies({ backend, doc: docs[doc]!, text, diskChanges, drawn, redraw, failed: () => {} });
    return copy && <CopyBar {...copy} />;
  }
  const { rerender } = render(<Probe text="Dear" />);
  return { asked, redraw, now: (text: string, diskChanges = 0, doc?: 'one' | 'two') => act(async () => rerender(<Probe text={text} diskChanges={diskChanges} {...(doc ? { doc } : {})} />)) };
}

it('shows which copy is on the pages, and goes to another', async () => {
  let found: Copies | null = null;
  const { asked, redraw, now } = shown((row) => found && { ...found, shown: row });
  await act(async () => {});
  expect(screen.queryByRole('group')).toBeNull();

  // It comes with the first thing taken from each copy's row.
  found = people;
  await now('Dear #data-each("/people.csv", "name")');
  const user = userEvent.setup();
  const row = () => screen.getByRole<HTMLInputElement>('textbox', { name: 'Copy for row' });
  expect(row().value).toBe('1');
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'The copy before' }).disabled).toBe(true);
  await user.click(screen.getByRole('button', { name: 'The copy after' }));
  await user.clear(row());
  await user.type(row(), '12{Enter}');
  // No more than there are.
  expect(row().value).toBe('3');
  expect(asked).toEqual([2, 3]);
  expect(redraw).toHaveBeenCalledTimes(2);
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'The copy after' }).disabled).toBe(true);

  // The file has lost a row.
  found = { ...people, count: 2 };
  await now('Dear #data-each("/people.csv", "name")', 1);
  await waitFor(() => expect(asked).toEqual([2, 3, 2]));
  expect(row().value).toBe('2');
});

it('says which copy the pages show once the document is opened again', async () => {
  let row = 1;
  const { now } = shown(() => ({ ...people, shown: row }));
  const text = 'Dear #data-each("/people.csv", "name")';
  await now(text);
  const user = userEvent.setup();
  row = 2;
  await user.click(screen.getByRole('button', { name: 'The copy after' }));
  expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Copy for row' }).value).toBe('2');
  // The shell starts it from the first again.
  row = 1;
  await now(text, 0, 'two');
  expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Copy for row' }).value).toBe('1');
});

it('comes with a call typed by hand, once the shell has it', async () => {
  const call = '#data-each("/people (2).csv", "name")';
  let sent = '';
  let typed = '';
  const { now } = shown(() => (sent.includes(call) ? people : null), async () => {
    await Promise.resolve();
    sent = typed;
  });
  for (let i = 1; i <= call.length; i++) await now((typed = `Dear ${call.slice(0, i)}`));
  expect(screen.getByRole('group', { name: 'Which copy' })).toBeTruthy();
});

it('takes a cell from each copy’s own row', async () => {
  const edits: Edit[] = [];
  const drawn: unknown[] = [];
  const data = { files: async () => [file], draw: async (items: unknown[]) => (drawn.push(...items), items.map(() => ({ text: 'Ann', width: 20, height: 10 }))), add: async () => null };
  render(<DataDialog open at={5} use={null} data={data} apply={async (e) => (edits.push(e), null)} onClose={() => {}} />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole('radio', { name: 'A copy for each row' }));
  expect(screen.getByText(/Export makes one for each of the 3 rows/)).toBeTruthy();
  await user.selectOptions(screen.getByRole('combobox', { name: 'Column' }), 'name');
  await screen.findByText('Ann', { selector: 'strong' });
  await user.click(screen.getByRole('button', { name: 'Add to each copy' }));
  const item: DataItem = { type: 'each', file: 'people.csv', at: [], column: 'name' };
  expect(edits).toEqual([{ op: 'insertData', at: 5, item }]);
  expect(itemOf(choiceOf(item, [file]), file)).toEqual(item);
  cleanup();

  // The next one starts from there, and can be any other thing.
  render(<DataDialog open at={5} use={null} copies="people.csv" data={data} apply={async () => null} onClose={() => {}} />);
  expect((await screen.findByRole<HTMLInputElement>('radio', { name: 'A copy for each row' })).checked).toBe(true);
  expect(screen.queryByRole('combobox', { name: 'Row' })).toBeNull();
  await user.click(screen.getByRole('radio', { name: 'One number or word' }));
  expect(screen.getByRole<HTMLSelectElement>('combobox', { name: 'Row' }).value).toMatch(/^(=|\d)/);
});

it('exports a PDF for each row, one with them all, or the one on the pages', async () => {
  const onChoose = vi.fn();
  const user = userEvent.setup();
  const copies = async () => people;
  const open = () => render(<ExportDialog open onClose={() => {}} onChoose={onChoose} copies={copies} />);
  const chosen = () => (onChoose.mock.calls.at(-1)![0] as { format: unknown }).format;
  const { unmount } = open();
  await user.selectOptions(await screen.findByRole('combobox', { name: /^Name each one by/ }), 'street');
  await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
  expect(chosen()).toEqual({ kind: 'pdf', copies: { by: 'street' } });
  await user.click(screen.getByRole('radio', { name: 'All 3 in one PDF, to print' }));
  await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
  expect(chosen()).toEqual({ kind: 'pdf', copies: { by: null } });
  await user.click(screen.getByRole('radio', { name: 'Only the copy on the pages' }));
  await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
  expect(chosen()).toEqual({ kind: 'pdf' });
  // A Word document is the one on the pages.
  await user.click(screen.getByRole('radio', { name: /^Word document/ }));
  expect(screen.queryByRole('radio', { name: /in one PDF/ })).toBeNull();
  // A label for each row, or one all over the sheet (issue #450).
  await user.click(screen.getByRole('radio', { name: /^Labels or cards on sheets/ }));
  await user.click(screen.getByRole('radio', { name: 'A label or card for each of the 3 rows in people.csv' }));
  await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
  expect(chosen()).toEqual({ kind: 'labels', first: 1, copies: { by: null } });
  await user.click(screen.getByRole('radio', { name: 'The one on the pages, all over the sheet' }));
  await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
  expect(chosen()).toEqual({ kind: 'labels', first: 1 });
  unmount();

  render(<ExportDialog open onClose={() => {}} onChoose={onChoose} copies={async () => ({ ...people, count: 0, problem: 'people.csv has no rows yet.' })} />);
  expect(await screen.findByText('people.csv has no rows yet.')).toBeTruthy();
  localStorage.clear();
});
