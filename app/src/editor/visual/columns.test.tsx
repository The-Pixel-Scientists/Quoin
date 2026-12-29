// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How wide the columns of a table are (issue #431): what is drawn, what a drag
// makes of it, and the dialog. looks-view.json is what the shell's mapper answers.

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';

import { ColumnWidthsDialog } from './ColumnWidthsDialog.tsx';
import { tableChanges } from './FigureTools.tsx';
import { VisualEditor } from './VisualEditor.tsx';
import { columnsStyle, measured, pulled, sharesAsPart, wholeAsShares, widthsOf, written } from './columns.ts';
import type { CellPlace, Edit, EditorView } from './model.ts';
import { build, caretAt, toPm } from './model.ts';
import looks from './looks-view.json';

const view = looks as EditorView;
const built = build(view);
const cells = built.blocks.filter((b) => b.role === 'cell');
afterEach(() => vi.restoreAllMocks());

it('draws a table as wide as it is on the pages', () => {
  expect(columnsStyle(['1fr', '2fr'], 'middle')).toBe('grid-template-columns: minmax(2em, 1fr) minmax(2em, 2fr); width: 100%; max-width: 100%; margin-inline: auto');
  expect(columnsStyle(['30%', '20%'], 'left')).toBe('grid-template-columns: minmax(2em, 30fr) minmax(2em, 20fr); width: 50%; max-width: 100%');
  expect(columnsStyle(['auto', '3cm'], 'right')).toBe('grid-template-columns: minmax(4em, auto) 3cm; width: fit-content; max-width: 100%; margin-inline-start: auto');
  // What only Typst can work out gets the room of its words.
  expect(columnsStyle(['1fr + 2pt', '40%'], 'left')).toContain('minmax(4em, auto) minmax(4em, auto); width: fit-content');
});

it('writes widths that Typst reads as a list', () => {
  expect(written(['auto', 'auto'])).toBe('2');
  expect(written(['1fr'])).toBe('(1fr,)');
  expect(widthsOf({ widths: '(1fr,)', columns: 1 })).toEqual(['1fr']);
  expect(widthsOf({ widths: 'n * 2', columns: 2 })).toEqual(['auto', 'auto']);
});

it('says shares of the text in per cent and back', () => {
  expect(sharesAsPart(['1fr', '1fr', '1fr'])).toEqual(['33.3%', '33.3%', '33.3%']);
  expect(wholeAsShares(['33.3%', '33.3%', '33.3%'])).toEqual(['1fr', '1fr', '1fr']);
  expect(sharesAsPart(['auto', '1fr'])).toEqual(['auto', '1fr']);
  expect(wholeAsShares(['30%', '20%'])).toEqual(['30%', '20%']);
});

it('moves an edge between two columns, and the last one for all of them', () => {
  expect(pulled([100, 100, 100], 0, 30, 400)).toEqual([130, 70, 100]);
  // No column goes away altogether.
  expect(pulled([100, 100, 100], 0, 300, 400)).toEqual([172, 28, 100]);
  expect(pulled([100, 100, 100], 1, -300, 400)).toEqual([100, 28, 172]);
  expect(pulled([20, 100], 0, -10, 400)).toEqual([20, 100]);
  expect(pulled([100, 50], 1, 30, 400)).toEqual([120, 60]);
  expect(pulled([100, 50], 1, 900, 300)).toEqual([200, 100]);
  expect(pulled([100, 50], 1, -900, 300)[0]! + pulled([100, 50], 1, -900, 300)[1]!).toBeCloseTo(56);
});

it('writes shares for a table as wide as the text and per cent for one that is not', () => {
  expect(measured(['1fr', '1fr', '1fr'], [100, 100, 100], [150, 50, 100], 300)).toEqual(['1.5fr', '0.5fr', '1fr']);
  expect(measured(['1fr', '3fr'], [100, 300], [200, 200], 400)).toEqual(['2fr', '2fr']);
  expect(measured(['auto', 'auto'], [60, 40], [50, 50], 400)).toEqual(['12.5%', '12.5%']);
  expect(measured(['20%', '20%', '10%'], [80, 80, 40], [60, 100, 40], 400)).toEqual(['15%', '25%', '10%']);
  expect(measured(['20%', '20%'], [80, 80], [199, 199], 400)).toEqual(['1fr', '1fr']);
});

it('sends one edit for a drag, and none for a click', async () => {
  const sent: Edit[] = [];
  render(<VisualEditor file="a.typ" view={view} send={async (e) => (sent.push(e), view)} onView={() => {}} onRefused={() => {}} onPlace={() => {}} />);
  const table = screen.getByRole('textbox').querySelector<HTMLElement>('.q-table')!;
  const [first] = [...table.querySelectorAll<HTMLElement>('.q-cell')];
  const real = window.getComputedStyle.bind(window);
  vi.spyOn(window, 'getComputedStyle').mockImplementation((el) => (el === table ? ({ direction: 'ltr', gridTemplateColumns: '100px 200px' } as CSSStyleDeclaration) : el === table.parentElement ? ({ paddingLeft: '0px', paddingRight: '0px' } as CSSStyleDeclaration) : real(el)));
  vi.spyOn(table.parentElement!, 'clientWidth', 'get').mockReturnValue(300);
  vi.spyOn(first!, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 0, 100, 20));
  const style = table.getAttribute('style');
  const drag = (to: number, end: () => void = () => fireEvent.mouseUp(window, { clientX: to })) => {
    fireEvent.mouseDown(first!, { clientX: 99, clientY: 5, button: 0 });
    fireEvent.mouseMove(window, { clientX: to });
    end();
  };
  drag(149, () => {
    expect(table.style.gridTemplateColumns).toBe('150px 150px');
    fireEvent.keyDown(window, { key: 'Escape' });
  });
  await waitFor(() => expect(table.getAttribute('style')).toBe(style));
  expect(sent).toEqual([]);
  drag(149);
  const cell = cells[0]!.cell!;
  await waitFor(() => expect(sent).toMatchObject([{ op: 'setArg', from: cell.table.start, to: cell.table.end, name: 'columns', value: '(1fr, 1fr)' }]));
});

const cell = (over: Partial<CellPlace>): CellPlace => ({ ...cells[0]!.cell!, ...over });

it('offers only what would change the width of the table', () => {
  const offered = (widths: string | null) => tableChanges(cell({ widths, columns: 2 })).filter((c) => ['wide', 'fit'].includes(c.id) && !c.not).map((c) => c.name);
  expect(offered('2')).toEqual(['Table as wide as the text']);
  expect(offered('(1fr, auto)')).toEqual(['Table as wide as its words']);
  expect(offered('(20%, 20%)')).toEqual(['Table as wide as the text', 'Table as wide as its words']);
});

it('offers widths that suit the words, and the same for all (#517)', () => {
  const offered = (widths: string | null, columns = 2) => tableChanges(cell({ widths, columns })).filter((c) => ['suit', 'even'].includes(c.id) && !c.not).map((c) => c.id);
  expect(offered('2')).toEqual(['suit', 'even']);
  expect(offered('(1.2fr, 0.8fr)')).toEqual(['suit', 'even']);
  expect(offered('(1fr, 1fr)')).toEqual(['suit']);
  expect(offered('(1fr,)', 1)).toEqual([]);
});

it('sets widths in numbers', async () => {
  const user = userEvent.setup();
  const apply = vi.fn(async (_: Edit) => null);
  const onClose = vi.fn();
  const { rerender } = render(<ColumnWidthsDialog cell={cell({ widths: '(30%, 20mm)', columns: 2 })} apply={apply} onClose={onClose} />);
  const box = (n: number) => screen.getByLabelText(`Width of column ${n}`) as HTMLInputElement;
  const save = () => screen.getByRole('button', { name: 'Set widths' }) as HTMLButtonElement;
  expect([box(1).value, box(2).value]).toEqual(['30', '2']);
  await user.clear(box(2));
  expect(save().disabled).toBe(true);
  await user.type(box(2), '4,5');
  await user.selectOptions(screen.getByLabelText('How column 1 gets its width'), 'auto');
  await user.click(save());
  expect(apply.mock.calls[0]![0]).toMatchObject({ op: 'setArg', name: 'columns', value: '(auto, 4.5cm)' });
  await waitFor(() => expect(onClose).toHaveBeenCalled());

  // Columns that share all of the text are in per cent of it, both ways.
  rerender(<ColumnWidthsDialog cell={cell({ widths: '(1.5fr, 0.5fr)', columns: 2 })} apply={apply} onClose={onClose} />);
  expect([box(1).value, box(2).value]).toEqual(['75', '25']);
  await user.clear(box(1));
  await user.type(box(1), '90');
  expect(save().disabled).toBe(true);
  await user.clear(box(2));
  await user.type(box(2), '10{Enter}');
  expect(apply.mock.calls[1]![0]).toMatchObject({ value: '(1.8fr, 0.2fr)' });
});

it('leaves the cursor in its cell when a setting of the table is undone', () => {
  const [first, , third] = cells;
  const settings = first!.cell!.table.start + 6;
  expect(toPm(built, settings)).toBe(first!.pmFrom);
  expect(caretAt(built, settings, third!.src.start + 1)).toBe(third!.src.start + 1);
  expect(caretAt(built, settings, 0)).toBe(settings);
  expect(caretAt(built, first!.src.start + 1, third!.src.start + 1)).toBe(first!.src.start + 1);
});
