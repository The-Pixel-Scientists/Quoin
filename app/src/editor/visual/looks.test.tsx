// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The lines of a table, the colours behind its cells (issue #416) and places
// to sign (#417). looks-view.json is what the shell's mapper answers.

import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';

import { BlanksDialog, MonthDialog, monthOf, SigningDialog } from './AddFigure.tsx';
import { ColourDialog } from './ColourDialog.tsx';
import { TableLookDialog } from './TableLookDialog.tsx';
import { VisualEditor } from './VisualEditor.tsx';
import type { CellPlace, Edit, EditorView } from './model.ts';
import { build, shadeBehind } from './model.ts';
import looks from './looks-view.json';

const view = looks as EditorView;
const cells = build(view).blocks.filter((b) => b.role === 'cell').map((b) => b.cell!);
afterEach(() => vi.restoreAllMocks());

const sent = () => {
  const edits: Edit[] = [];
  return { edits, apply: async (e: Edit) => (edits.push(e), null) };
};

it('shows the lines and colours that the page has', () => {
  render(<VisualEditor file="a.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onPlace={() => {}} />);
  const [first, sign, second] = [...screen.getByRole('textbox').querySelectorAll('.q-table')];
  expect(first!.className).toContain('q-lines-across');
  // Every other row under the first is grey, but for a cell with its own.
  const behind = (table: Element) => [...table.querySelectorAll<HTMLElement>('.q-cell')].map((c) => c.style.getPropertyValue('--behind'));
  expect(behind(first!)).toEqual(['', '', '', '', '#fff2b8', '#f2f2f2']);
  // One cell has lines of its own, which came with an imported table.
  expect(sign!.className).toContain('q-lines-none');
  expect([...sign!.querySelectorAll('.q-cell')].map((c) => [...c.classList].filter((name) => name.startsWith('q-edge')))).toEqual([[], ['q-edge-top', 'q-edge-bottom']]);
  expect(cells.at(-3)!.lines).toBe('own');
  // Lines written by hand are left to the page, and a plain grey is not.
  expect(second!.className).toContain('q-lines-own');
  expect(behind(second!)).toEqual(['#e6e6e6', '#e6e6e6']);
});

it('asks for the lines and the shading in one go, and sends only what changed', async () => {
  const user = userEvent.setup();
  const { edits, apply } = sent();
  const cell = cells[0]!;
  expect([cell.lines, cell.shades]).toEqual(['across', 'rows']);
  render(<TableLookDialog cell={cell} apply={apply} onClose={() => {}} />);
  expect(screen.getByRole('radio', { name: 'Across the table only' })).toHaveProperty('checked', true);
  expect(screen.getByRole('button', { name: 'Save' })).toHaveProperty('disabled', true);
  await user.click(screen.getByRole('radio', { name: 'None' }));
  await user.keyboard('{Enter}');
  const range = { from: cell.table.start, to: cell.table.end };
  await waitFor(() => expect(edits).toEqual([{ op: 'setTableLook', ...range, lines: 'none' }]));
});

it('makes the rows high enough to write in by hand (#487)', async () => {
  const user = userEvent.setup();
  const { edits, apply } = sent();
  const cell = cells[0]!;
  expect(cell.room).toBe('document');
  const { rerender } = render(<TableLookDialog cell={cell} apply={apply} onClose={() => {}} />);
  await user.click(screen.getByRole('radio', { name: 'High enough to write in by hand' }));
  await user.click(screen.getByRole('button', { name: 'Save' }));
  const range = { from: cell.table.start, to: cell.table.end };
  await waitFor(() => expect(edits).toEqual([{ op: 'setTableLook', ...range, room: 'write' }]));
  // Room that somebody wrote by hand stays, unless another is chosen.
  rerender(<TableLookDialog key="own" cell={{ ...cell, room: 'own' }} apply={apply} onClose={() => {}} />);
  const heights = within(screen.getByRole('group', { name: 'Row height' }));
  expect(heights.getAllByRole('radio').map((r) => (r as HTMLInputElement).checked)).toEqual([true, false, false, false]);
});

it('says that lines are written by hand, and leaves them unless others are chosen', async () => {
  const user = userEvent.setup();
  const { edits, apply } = sent();
  const cell = cells.at(-1)!;
  render(<TableLookDialog cell={cell} apply={apply} onClose={() => {}} />);
  expect(screen.getAllByRole('radio', { name: 'As it is now', checked: true })).toHaveLength(2);
  await user.click(screen.getByRole('radio', { name: 'Every other row' }));
  await user.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setTableLook', from: cell.table.start, to: cell.table.end, shades: 'rows' }));
});

it('puts a colour behind the cells, with white words on a dark one', async () => {
  const user = userEvent.setup();
  const { edits, apply } = sent();
  const cell = cells.find((c) => c.behind) as CellPlace;
  const block = { rows: [2, 2], columns: [0, 0] } satisfies { rows: [number, number]; columns: [number, number] };
  const at = { from: 5, to: 9, block: null };
  render(<ColourDialog open at={at} behind={block} now={cell.behind} template={{ headings: '#12263a' }} apply={apply} onClose={() => {}} />);
  await user.click(screen.getByRole('button', { name: 'Headings' }));
  expect(screen.getByText('Like this').style.color).toBe('rgb(255, 255, 255)');
  await user.click(screen.getByRole('button', { name: 'Blue' }));
  expect(screen.getByText('Like this').style.color).toBe('rgb(0, 0, 0)');
  expect(screen.queryByText(/easy to read/)).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Use this colour' }));
  await waitFor(() => expect(edits).toEqual([{ op: 'fillCells', from: 5, to: 9, block, colour: [219, 233, 251] }]));
  await user.click(screen.getByRole('button', { name: 'Take the colour off' }));
  await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'fillCells', from: 5, to: 9, block, colour: null }));
});

it('asks who signs, and what each fills in', async () => {
  const user = userEvent.setup();
  const send = vi.fn(async () => {});
  render(<SigningDialog open at={12} refused={null} send={send} onClose={() => {}} />);
  await user.type(screen.getByRole('textbox', { name: /Who signs/ }), 'For the supplier{Enter} {Enter}For the customer');
  await user.click(screen.getByRole('checkbox', { name: 'Position' }));
  await user.click(screen.getByRole('button', { name: 'Add places to sign' }));
  expect(send).toHaveBeenCalledWith({ op: 'insertSigning', at: 12, people: ['For the supplier', 'For the customer'], words: ['Signed', 'Name', 'Date'] });
});

it('works out the days of a month, in the language of the document (#513)', async () => {
  // Friday 1 January 2027, and a leap year's February.
  expect(monthOf(2027, 0, 1, 'en-GB')).toEqual({ title: 'January 2027', days: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'], before: 4, count: 31 });
  expect(monthOf(2028, 1, 0, 'cy')).toMatchObject({ title: 'Chwefror 2028', before: 2, count: 29 });
  const user = userEvent.setup();
  const send = vi.fn(async () => {});
  render(<MonthDialog open at={12} language="en-US" refused={null} send={send} onClose={() => {}} />);
  await user.selectOptions(screen.getByRole('combobox', { name: 'Month' }), 'February');
  const year = screen.getByRole('textbox', { name: 'Year' });
  await user.clear(year);
  await user.type(year, '27{Enter}');
  expect(send).not.toHaveBeenCalled();
  await user.clear(year);
  await user.type(year, '2027{Enter}');
  // America's weeks start on a Sunday, unless told otherwise.
  expect(send).toHaveBeenCalledWith({ op: 'insertMonth', at: 12, title: 'February 2027', days: ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'], before: 1, count: 28 });
});

it('asks how many lines to write on, and not for too many', async () => {
  const user = userEvent.setup();
  const send = vi.fn(async () => {});
  render(<BlanksDialog open at={12} refused={null} send={send} onClose={() => {}} />);
  const lines = screen.getByRole('textbox', { name: 'How many lines' });
  await user.clear(lines);
  await user.type(lines, '31{Enter}');
  expect(screen.getByText('A number from 1 to 30.')).toBeTruthy();
  expect(send).not.toHaveBeenCalled();
  await user.clear(lines);
  await user.type(lines, '4{Enter}');
  expect(send).toHaveBeenCalledWith({ op: 'insertBlanks', at: 12, lines: 4 });
});

it('offers one line after words such as “Name:”, and an empty box in place of lines (#483, #484)', async () => {
  const user = userEvent.setup();
  const send = vi.fn(async () => {});
  render(<BlanksDialog open few at={12} refused={null} send={send} onClose={() => {}} />);
  expect((screen.getByRole('textbox', { name: 'How many lines' }) as HTMLInputElement).value).toBe('1');
  await user.click(screen.getByRole('radio', { name: 'An empty box' }));
  const high = screen.getByRole('textbox', { name: 'How high, in centimetres' });
  await user.clear(high);
  await user.type(high, '26{Enter}');
  expect(screen.getByText('A number from 0.5 to 25.')).toBeTruthy();
  expect(send).not.toHaveBeenCalled();
  await user.clear(high);
  await user.type(high, '2,5{Enter}');
  expect(send).toHaveBeenCalledWith({ op: 'insertEmptyBox', at: 12, high: 2.5 });
});

it('shades the rows in a colour (#564)', async () => {
  const user = userEvent.setup();
  const { edits, apply } = sent();
  const cell = cells[0]!;
  const range = { from: cell.table.start, to: cell.table.end };
  const { rerender } = render(<TableLookDialog cell={cell} apply={apply} onClose={() => {}} />);
  await user.click(screen.getByRole('radio', { name: 'The top row and every other row' }));
  await user.selectOptions(screen.getByRole('combobox', { name: 'Colour of the shading' }), 'Dark blue');
  await user.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setTableLook', ...range, shades: 'both', colour: [31, 58, 95] }));
  // Back to grey says only the rows.
  rerender(<TableLookDialog key="blue" cell={{ ...cell, shades: 'top', tint: '#1f3a5f' }} apply={apply} onClose={() => {}} />);
  expect(screen.getByRole('combobox', { name: 'Colour of the shading' })).toHaveProperty('value', 'rgb("#1f3a5f")');
  await user.selectOptions(screen.getByRole('combobox', { name: 'Colour of the shading' }), 'Grey');
  await user.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setTableLook', ...range, shades: 'top' }));
  await user.click(within(screen.getByRole('group', { name: 'Shading' })).getByRole('radio', { name: 'As in the rest of the document' }));
  expect(screen.queryByRole('combobox', { name: 'Colour of the shading' })).toBeNull();
});

it('reads the colours that the shell writes', () => {
  expect([shadeBehind('both', '#1f3864', 0), shadeBehind('both', '#1f3864', 1), shadeBehind('both', '#1f3864', 2)]).toEqual(['#1f3864', null, '#d2d7e0']);
  expect([shadeBehind('rows', null, 0), shadeBehind('rows', null, 2)]).toEqual([null, '#f2f2f2']);
  const coloured = (fill: string) => {
    const now = JSON.stringify(view).replace(JSON.stringify('(_, y) => if y > 0 and calc.even(y) { luma(242) }').slice(1, -1), JSON.stringify(fill).slice(1, -1));
    const cell = build(JSON.parse(now) as EditorView).blocks.find((b) => b.role === 'cell')!.cell!;
    return [cell.shades, cell.tint];
  };
  const blue = 'rgb("#1f3a5f")';
  expect(coloured(`(_, y) => if y == 0 { ${blue} }`)).toEqual(['top', '#1f3a5f']);
  expect(coloured(`(_, y) => if y > 0 and calc.even(y) { ${blue}.lighten(80%) }`)).toEqual(['rows', '#1f3a5f']);
  expect(coloured(`(_, y) => if y == 0 { ${blue} } else if calc.even(y) { ${blue}.lighten(80%) }`)).toEqual(['both', '#1f3a5f']);
  expect(coloured(`(_, y) => if y == 1 { ${blue} }`)).toEqual(['own', null]);
});
