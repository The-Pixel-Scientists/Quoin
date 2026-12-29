// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Live data (issue #27). data-view.json is what the shell's mapper answers
// for a document with a number, a captioned chart, a table, and a number
// written by hand in a way the dialog could not write back.

import { act, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import type { Backend, DataFile } from '../../app/backend.ts';
import { choiceOf, DataDialog, firstChoice, itemOf, onto, rowKey } from './DataDialog.tsx';
import { build } from './model.ts';
import type { DataDrawing, DataItem, DataUse, Edit, EditorView } from './model.ts';
import { DRAWING_WIDTH, useDrawings } from './useDrawings.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import stored from './data-view.json';

const view = stored as EditorView;
const [share, chart, table, byHand] = view.data as [DataUse, DataUse, DataUse, DataUse];

const survey: DataFile = {
  file: 'data/survey.csv',
  tables: [
    {
      at: [],
      columns: [
        { name: 'nation', numeric: false },
        { name: 'share', numeric: true },
        { name: 'people', numeric: true },
      ],
      rows: [
        ['Wales', '0.62', '1200'],
        ['Scotland', '0.58', '1100'],
      ],
      count: 2,
    },
  ],
  values: [],
};
const summary: DataFile = { file: 'data/summary.json', tables: [{ at: ['regions'], columns: [{ name: 'place', numeric: false }], rows: [['North']], count: 1 }], values: [{ at: ['survey', 'mean'], text: '3.7' }] };
const broken: DataFile = { file: 'data/broken.csv', tables: [], values: [], problem: 'Row 3 has 2 cells where the first row has 3.' };

const SVG = '<svg viewBox="0 0 10 10"><path d="M0 0h10v10z"/></svg>';
const drawingOf = (i: DataItem | string): DataDrawing => {
  const block = typeof i === 'string' ? !i.startsWith('data-value') : i.type === 'chart' || i.type === 'table';
  return block ? { text: 'Wales 0.62 Scotland 0.58', svg: SVG, width: 440, height: 200 } : { text: '62%', width: 20, height: 10 };
};

function shell(files: DataFile[] = [survey, summary, broken]) {
  return {
    files: vi.fn(async () => files),
    draw: vi.fn(async (items: (DataItem | string)[], _width: number) => items.map(drawingOf)),
    add: vi.fn(async (): Promise<string | null> => null),
  };
}

function dialog({ use = null, data = shell(), refuse = null }: { use?: DataUse | null; data?: ReturnType<typeof shell>; refuse?: string | null } = {}) {
  const edits: Edit[] = [];
  const onClose = vi.fn();
  const apply = async (e: Edit) => {
    edits.push(e);
    return refuse;
  };
  const utils = render(<DataDialog open at={12} use={use} data={data} apply={apply} onClose={onClose} />);
  return { ...utils, edits, onClose, data, user: userEvent.setup() };
}

const button = (name: string | RegExp) => screen.getByRole<HTMLButtonElement>('button', { name });

describe('what the form asks for', () => {
  it('starts with a chart of the first numbers, or with a single value', () => {
    expect(itemOf(firstChoice(survey), survey)).toMatchObject({ type: 'chart', kind: 'column', x: 'nation', y: ['share'] });
    expect(itemOf(firstChoice(summary), summary)).toEqual({ type: 'value', file: 'data/summary.json', at: ['survey', 'mean'] });
    expect(itemOf(firstChoice(undefined), undefined)).toBeNull();
  });

  it('names a row by its first column only where that finds one row', () => {
    const t = survey.tables[0]!;
    expect(rowKey(t, 1)).toBe('=Scotland');
    expect(rowKey({ ...t, rows: [['A'], ['A']] }, 1)).toBe('2');
    expect(rowKey({ ...t, rows: [['1.50'], ['2']] }, 0)).toBe('1');
    // The rows not sent could hold the same name.
    expect(rowKey({ ...t, count: 900 }, 1)).toBe('2');
  });

  it.each([
    ['a number', share],
    ['a chart', chart],
    ['a table', table],
  ])('reads %s back from the document unchanged', (_, use) => {
    const plain = (i: object | null) => Object.fromEntries(Object.entries(i ?? {}).filter(([, v]) => v !== null && v !== false));
    expect(plain(itemOf(choiceOf(use.item!, [survey]), survey))).toEqual(plain(use.item!));
  });
});

describe('changing what is already there', () => {
  const next: DataFile = { ...survey, file: 'data/survey-2027.csv' };
  const other: DataFile = { file: 'data/other.csv', tables: [{ at: [], columns: [{ name: 'town', numeric: false }, { name: 'cost', numeric: true }], rows: [['Bath', '3']], count: 1 }], values: [] };

  it('keeps every choice when the new file has the same columns', () => {
    const was = { ...choiceOf(chart.item!, [survey]), names: { share: 'Agree' }, yTitle: 'Share', percent: true };
    expect(onto(was, next)).toEqual({ ...was, file: next.file });
    const cell = choiceOf({ type: 'cell', file: summary.file, at: ['survey'], column: 'x', row: 'y' }, [summary]);
    expect(onto({ ...cell, place: 'v["survey","mean"]' }, { ...summary, file: 'b.json' })).toMatchObject({ file: 'b.json', place: 'v["survey","mean"]' });
  });

  it('keeps the shape and how numbers are written for any other file', async () => {
    expect(onto({ ...choiceOf(table.item!, [survey]), digits: '1' }, other)).toMatchObject({ shape: 'table', columns: ['town', 'cost'], digits: '1' });
    // Every column was shown, and the file that says which has gone.
    expect(onto(choiceOf({ ...table.item!, columns: null } as DataItem, []), other)).toMatchObject({ shape: 'table', columns: ['town', 'cost'] });
    // A number in the middle of a sentence stays one.
    const { user } = dialog({ use: share, data: shell([survey, other]) });
    await user.selectOptions(await screen.findByLabelText('File'), 'data/other.csv');
    expect(screen.getByLabelText('One number or word')).toHaveProperty('checked', true);
    expect(screen.getByLabelText('Write 0.5 as 50%')).toHaveProperty('checked', true);
  });

  it('keeps the separator the document has', async () => {
    const spaced: DataUse = { ...table, item: { ...table.item!, thousands: ' ' } };
    const { user, edits } = dialog({ use: spaced });
    const box = await screen.findByLabelText('Write 1000 as 1 000');
    expect(box).toHaveProperty('checked', true);
    await user.click(box);
    await user.click(box);
    await user.click(button('Save changes'));
    await waitFor(() => expect(edits).toEqual([expect.objectContaining({ item: expect.objectContaining({ thousands: ' ' }) })]));
  });
});

describe('the data dialog (issue #27)', () => {
  it('draws the choice and adds a chart with its caption and alt text', async () => {
    const { edits, onClose, user, data } = dialog();
    expect(await screen.findByRole('img', { name: /^Chart: Wales/ })).toBeTruthy();
    expect(document.activeElement).toBe(screen.getByLabelText('File'));
    expect(data.draw).toHaveBeenLastCalledWith([expect.objectContaining({ type: 'chart', file: 'data/survey.csv' })], DRAWING_WIDTH);
    await user.selectOptions(screen.getByLabelText('Kind of chart'), 'Bars');
    await user.click(screen.getByLabelText('people'));
    await user.type(screen.getByLabelText('What to call people'), 'People asked');
    await user.type(screen.getByLabelText('Caption'), 'Trust by nation');
    await user.type(screen.getByLabelText(/^Alt text/), 'Wales leads.');
    // Twice before the first is answered, which adds it once.
    fireEvent.keyDown(screen.getByLabelText('Caption'), { key: 'Enter' });
    fireEvent.keyDown(screen.getByLabelText('Caption'), { key: 'Enter' });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(edits).toEqual([{ op: 'insertData', at: 12, caption: 'Trust by nation', alt: 'Wales leads.', item: { type: 'chart', file: 'data/survey.csv', at: [], kind: 'bar', x: 'nation', y: ['share', 'people'], names: ['share', 'People asked'], xTitle: null, yTitle: null } }]);
  });

  it('asks only about the chart when it is of a table in the writing', async () => {
    const data = shell();
    render(<DataDialog open at={12} use={null} start="data/survey.csv" fromTable data={data} apply={async () => null} onClose={() => {}} />);
    expect(await screen.findByRole('dialog', { name: 'Make a chart of the table' })).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(screen.getByLabelText('Kind of chart')));
    expect(screen.queryByLabelText('File')).toBeNull();
    expect(screen.queryByRole('radio')).toBeNull();
  });

  it('adds one number to the text by its row and column', async () => {
    const { edits, user } = dialog();
    await user.click(await screen.findByLabelText('One number or word'));
    await user.selectOptions(screen.getByLabelText('Row'), 'Scotland');
    await user.click(screen.getByLabelText('Write 0.5 as 50%'));
    expect(await screen.findByText('62%')).toBeTruthy();
    expect(screen.queryByLabelText('Caption')).toBeNull();
    await user.click(button('Add number'));
    await waitFor(() => expect(edits).toEqual([{ op: 'insertData', at: 12, item: { type: 'cell', file: 'data/survey.csv', at: [], column: 'share', row: 'Scotland', percent: true } }]));
  });

  it('changes the one already in the document, and only that', async () => {
    const { edits, user } = dialog({ use: table });
    expect(await screen.findByRole('dialog', { name: 'Change this table' })).toBeTruthy();
    expect(screen.getByLabelText('One number or word')).toHaveProperty('disabled', true);
    await user.type(await screen.findByLabelText('Rows to show'), '1');
    await user.click(button('Save changes'));
    await waitFor(() => expect(edits).toEqual([{ op: 'replaceData', from: table.range.start, to: table.range.end, item: { type: 'table', file: 'data/survey.csv', at: [], columns: ['nation', 'share'], headings: null, rows: 1 } }]));
  });

  it('draws only the first rows of a long table, and says so', async () => {
    const long = { ...survey, tables: [{ ...survey.tables[0]!, count: 900 }] };
    const { user, data, edits } = dialog({ data: shell([long]) });
    await user.click(await screen.findByLabelText('Table'));
    expect(await screen.findByText('These are the first 8 rows. The page will have 900.')).toBeTruthy();
    expect(data.draw).toHaveBeenLastCalledWith([expect.objectContaining({ type: 'table', rows: 8 })], DRAWING_WIDTH);
    await user.click(button('Add table'));
    await waitFor(() => expect(edits).toEqual([expect.objectContaining({ item: expect.objectContaining({ rows: null }) })]));
  });

  it('says what is wrong with a file and adds nothing from it', async () => {
    const { user } = dialog();
    await user.selectOptions(await screen.findByLabelText('File'), 'data/broken.csv');
    expect(screen.getByRole('alert').textContent).toBe('Row 3 has 2 cells where the first row has 3.');
    expect(button(/^Add (chart|number|table)$/).disabled).toBe(true);
  });

  it('adds nothing while Typst cannot draw it, and says why', async () => {
    const data = shell();
    data.draw.mockResolvedValue([{ text: '', width: 0, height: 0, problem: 'There is no column "share".' }]);
    dialog({ data });
    expect((await screen.findByRole('alert')).textContent).toBe('There is no column "share".');
    expect(button('Add chart').disabled).toBe(true);
  });

  it('starts by asking for a file when the folder has none, and uses the one added', async () => {
    const data = shell([]);
    data.add.mockImplementation(async () => {
      data.files.mockResolvedValue([survey, summary]);
      return 'data/summary.json';
    });
    const { user } = dialog({ data });
    expect(await screen.findByText(/There are no CSV or JSON files/)).toBeTruthy();
    await user.click(button('Add a file…'));
    expect(await screen.findByLabelText('File')).toHaveProperty('value', 'data/summary.json');
  });

  it('stays open and says why when the shell refuses', async () => {
    const { onClose, user } = dialog({ refuse: 'That part is outside the file.' });
    await screen.findByRole('img');
    await user.click(button('Add chart'));
    expect((await screen.findByRole('alert')).textContent).toBe('That part is outside the file.');
    expect(onClose).not.toHaveBeenCalled();
  });

  it.each(['One number or word', 'Table', 'Chart'])('has no accessibility violations showing %s', async (shape) => {
    const { user } = dialog();
    await user.click(await screen.findByLabelText(shape));
    await screen.findByRole('region', { name: 'Preview' });
    await waitFor(() => expect(screen.queryByText('Drawing…')).toBeNull());
    const { violations } = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false }, region: { enabled: false } } });
    expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(' ')}`)).toEqual([]);
  });
});

describe('live data in the text', () => {
  const drawings = new Map([share, chart, table].map((u) => [u.source, drawingOf(u.source)]));

  it('reads as what the file says, and asks for a chart’s alt text', () => {
    const built = build(view, [], drawings);
    const chips: string[] = [];
    built.doc.descendants((n) => void (n.type.name === 'chip' && String(n.attrs['kind']).startsWith('data') && chips.push(`${n.attrs['kind'] as string}:${n.attrs['label'] as string}`)));
    expect(chips).toEqual(['data:62%', 'data:…']);
    expect(built.pictures).toEqual([expect.objectContaining({ alt: 'Wales leads.' })]);
  });

  it('marks the import Quoin added as a setting, which Basic hides', () => {
    const first = build(view, [], drawings).doc.firstChild!;
    expect([first.type.name, first.attrs['label'], first.attrs['setting']]).toEqual(['fixed', 'Uses /quoin-data.typ', true]);
  });

  it('says so where the file no longer has it', () => {
    const built = build(view, [], new Map([[share.source, { text: '', width: 0, height: 0, problem: 'There is no column "share".' }]]));
    const found: string[] = [];
    built.doc.descendants((n) => void (n.attrs['kind'] === 'data-problem' && found.push(n.attrs['label'] as string)));
    expect(found).toEqual(['Not found']);
  });

  it('does not call one written by hand missing, since only the page knows its names', () => {
    const problem = { text: '', width: 0, height: 0, problem: 'unknown variable: folder' };
    const built = build(view, [], new Map([[byHand.source, problem]]));
    const chips: string[] = [];
    built.doc.descendants((n) => void (n.type.name === 'chip' && String(n.attrs['kind']).startsWith('data') && chips.push(`${n.attrs['kind'] as string}:${n.attrs['label'] as string}`)));
    expect(chips).toEqual(['data:…', 'data:Live data']);
    // The same for a table, which has a card of its own.
    const uses = view.data!.map((u) => (u.source === table.source ? { range: u.range, source: u.source } : u));
    const card: unknown[] = [];
    build({ ...view, data: uses }, [], new Map([[table.source, problem]])).doc.descendants((n) => void (n.type.name === 'data' && n.attrs['problem'] && card.push(n.attrs['problem'])));
    expect(card).toEqual(['Live data written by hand in Typst. The pages show it.']);
  });

  function editor(shown: ReadonlyMap<string, DataDrawing>) {
    const onData = vi.fn();
    const onAlt = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    const pane = (d: ReadonlyMap<string, DataDrawing>) => <VisualEditor ref={ref} file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} drawings={d} onData={onData} onAlt={onAlt} />;
    const utils = render(pane(shown));
    return { onData, onAlt, ref, redraw: (d: ReadonlyMap<string, DataDrawing>) => utils.rerender(pane(d)), box: screen.getByRole('textbox', { name: 'Visual editor for main.typ' }) };
  }

  it('shows a chart and a table as drawn, with buttons to change them', async () => {
    const { onData, onAlt, box } = editor(drawings);
    expect(box.querySelectorAll('.q-data svg')).toHaveLength(2);
    expect(screen.getByRole('img', { name: 'Chart from data/survey.csv. Wales leads.' })).toBeTruthy();
    expect(box.querySelector('figcaption')?.textContent).toBe('Trust by nation');
    fireEvent.click(button('Change chart: data/survey.csv'));
    expect(onData).toHaveBeenLastCalledWith(chart);
    fireEvent.click(button(/^Change table: /));
    expect(onData).toHaveBeenLastCalledWith(table);
    fireEvent.click(button('Change alt text: data/survey.csv'));
    expect(onAlt).toHaveBeenCalledWith(expect.objectContaining({ alt: 'Wales leads.' }));
  });

  it('opens a number with the keyboard', () => {
    const { onData, ref, box } = editor(drawings);
    // Just before the number, the arrow selects it and Enter opens it.
    act(() => ref.current!.reveal(share.range.start - 1));
    fireEvent.keyDown(box, { key: 'ArrowRight', keyCode: 39 });
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onData).toHaveBeenCalledWith(share);
    expect(byHand.item).toBeUndefined();
  });

  it('follows the file without losing the cursor', () => {
    const { ref, redraw, box } = editor(drawings);
    act(() => ref.current!.reveal(30));
    expect(box.textContent).toContain('62%');
    redraw(new Map([...drawings, [share.source, { text: '71%', width: 20, height: 10 }]]));
    expect(box.textContent).toContain('71%');
    expect(box.textContent).not.toContain('62%');
  });
});

describe('keeping the drawings current', () => {
  it('asks once for each call, again when a file changes, and not for other edits', async () => {
    const data = shell();
    const backend = { data } as unknown as Backend;
    const { result, rerender } = renderHook(({ uses, disk }: { uses: DataUse[]; disk: number }) => useDrawings(backend, 'main.typ', uses, disk), { initialProps: { uses: [share, share, chart], disk: 0 } });
    await waitFor(() => expect(result.current.size).toBe(2));
    expect(data.draw).toHaveBeenCalledTimes(1);
    expect(data.draw).toHaveBeenLastCalledWith([share.source, chart.source], DRAWING_WIDTH);

    // Typing elsewhere moves the calls but does not change them.
    rerender({ uses: [{ ...share, range: { start: 95, end: 171 } }, chart], disk: 0 });
    expect(data.draw).toHaveBeenCalledTimes(1);

    rerender({ uses: [share, chart, table], disk: 0 });
    await waitFor(() => expect(result.current.size).toBe(3));
    expect(data.draw).toHaveBeenLastCalledWith([table.source], DRAWING_WIDTH);

    data.draw.mockImplementation(async (items) => items.map(() => ({ text: '71%', width: 20, height: 10 })));
    rerender({ uses: [share, chart, table], disk: 1 });
    expect(result.current.get(share.source)?.text).toBe('62%');
    await waitFor(() => expect(result.current.get(share.source)?.text).toBe('71%'));
    expect(data.draw).toHaveBeenCalledTimes(3);
  });
});
