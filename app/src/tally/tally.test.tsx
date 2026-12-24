// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Taking figures from Tally, and the newer ones it has (issue #286).

import { useState } from 'react';

import { act, render, renderHook, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { describe, expect, it, vi } from 'vitest';

import type { Backend } from '../app/backend.ts';
import type { DataUse, Edit } from '../editor/visual/model.ts';
import { NewerDialog } from './NewerDialog.tsx';
import { TallyDialog } from './TallyDialog.tsx';
import type { TallyBackend, TallyChange, TallyListed, TallyNewer, TallyNews, TallyProject, TallyResult } from './tally.ts';
import { useTally } from './useTally.ts';

const file = 'tally/clinic.json';
const listed: TallyListed = { id: 'a1', title: 'Frequencies', about: 'Q1. Sex', made: { at: '2026-12-24T09:00:00Z', how: 'weighted by wt' }, outOfDate: null, taken: false, newer: false };
const other: TallyListed = { ...listed, id: 'b2', made: { at: '2026-12-23T09:00:00Z', how: '' } };
const project: TallyProject = { file, name: 'Clinic survey', found: true, problem: null, results: [listed, other] };
const cell = (text: string, named = true) => ({ text, named });
const result: TallyResult = {
  ...listed,
  sentences: [{ name: 'Finding', text: 'Most were women.' }],
  tables: [{ name: 'Q1. Sex', title: 'Sex', headings: [' ', 'Count', 'Per cent'], columns: [null, 'Count', 'Per cent'], rows: [{ name: 'Women', cells: [cell('Women', false), cell('62'), cell('62%')] }, { name: 'Men', cells: [cell('Men', false), cell('', false), cell('38%')] }, { name: 'Other', cells: [cell('Other', false), cell('4'), cell('<1%')] }], notes: [] }],
  charts: [
    { name: 'Sex', title: 'Sex', headline: 'More women than men', description: 'Women 62%.', svg: '<svg xmlns="http://www.w3.org/2000/svg"/>' },
    { name: 'Age', title: 'Age', headline: '', description: 'Ages.', svg: null },
  ],
};

function backend(over: Partial<TallyBackend> = {}): TallyBackend {
  return {
    projects: vi.fn(async () => [project]),
    choose: vi.fn(async () => project),
    result: vi.fn(async (_file, id) => ({ ...result, id })),
    take: vi.fn(async () => ({ Sex: 'tally/clinic-a1-sex.svg' })),
    news: vi.fn(async () => []),
    where: vi.fn(async () => ({ file: 'main.typ', from: 55, to: 75 })),
    accept: vi.fn(async () => {}),
    putBack: vi.fn(async () => {}),
    ...over,
  };
}

function open(over: Partial<TallyBackend> = {}, use: DataUse | null = null, refuse: string | null = null) {
  const tally = backend(over);
  const edits: Edit[] = [];
  const onClose = vi.fn();
  const onNewer = vi.fn();
  const apply = async (e: Edit) => {
    edits.push(e);
    return refuse;
  };
  render(<TallyDialog open at={12} use={use} tally={tally} apply={apply} onNewer={onNewer} onClose={onClose} />);
  return { tally, edits, onClose, onNewer, user: userEvent.setup() };
}

const at = (...rest: string[]) => ['results', 'a1', ...rest];

describe('taking figures from Tally', () => {
  it('asks for a project when the document has none', async () => {
    const { tally, user } = open({ projects: async () => [] });
    await user.click(await screen.findByRole('button', { name: 'Choose a project…' }));
    expect(tally.choose).toHaveBeenCalledWith(undefined);
    expect(await screen.findByRole('combobox', { name: 'Analysis' })).toBeTruthy();
  });

  it('puts the number that is clicked in the text', async () => {
    const { tally, edits, onClose, user } = open();
    const number = await screen.findByRole('button', { name: '62%, Women: Per cent' });
    // Two of the same title and table are told apart by when they were run.
    expect(within(screen.getByRole('combobox', { name: 'Analysis' })).getAllByRole('option').map((o) => o.textContent)).toEqual([expect.stringMatching(/^Frequencies: Q1\. Sex, run 24 December 2026/), expect.stringMatching(/, run 23 December 2026/)]);
    expect(screen.getByText(/Weighted by wt\./)).toBeTruthy();
    const { violations } = await axe.run(screen.getByRole('dialog'));
    expect(violations.map((v) => v.id)).toEqual([]);
    await user.click(number);
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(tally.take).toHaveBeenCalledWith(file, 'a1');
    expect(edits).toEqual([{ op: 'insertData', at: 12, item: { type: 'value', file, at: at('tables', 'Q1. Sex', 'cells', 'Women', 'Per cent') } }]);
  });

  it('is one stop for Tab, and arrows go over what cannot be chosen', async () => {
    const { user } = open();
    const first = await screen.findByRole('button', { name: '62, Women: Count' });
    expect(screen.getAllByRole('button', { name: /: (Count|Per cent)$/ }).filter((b) => b.tabIndex === 0)).toEqual([first]);
    first.focus();
    await user.keyboard('{ArrowDown}');
    expect(document.activeElement).toBe(screen.getByRole('button', { name: '4, Other: Count' }));
    await user.keyboard('{ArrowRight}{ArrowUp}{ArrowLeft}');
    expect(document.activeElement).toBe(screen.getByRole('button', { name: '38%, Men: Per cent' }));
  });

  it('adds a sentence, a table and a chart whose words follow it', async () => {
    const { edits, user } = open();
    await user.click(await screen.findByRole('button', { name: /^Add this sentence/ }));
    await user.click(screen.getByRole('button', { name: 'Add the table Q1. Sex' }));
    await user.click(screen.getByRole('button', { name: 'Add the chart Sex' }));
    expect(edits).toEqual([
      { op: 'insertData', at: 12, item: { type: 'value', file, at: at('sentences', 'Finding') } },
      { op: 'insertData', at: 12, item: { type: 'table', file, at: at('tables', 'Q1. Sex', 'print') }, caption: 'Sex' },
      { op: 'insertPicture', at: 12, path: 'tally/clinic-a1-sex.svg', alt: '', altFrom: { type: 'value', file, at: at('charts', 'Sex', 'description') }, caption: 'Sex' },
    ]);
    expect(screen.queryByRole('button', { name: 'Add the chart Age' })).toBeNull();
    expect(screen.getByText(/has no picture in the project/)).toBeTruthy();
  });

  it('says where a number in the document is from, and takes another in its place', async () => {
    const use: DataUse = { range: { start: 5, end: 9 }, source: 'x', item: { type: 'value', file, at: ['results', 'b2', 'tables', 'Q1. Sex', 'cells', 'Women', 'Per cent'] } };
    const { tally, edits, user } = open({}, use);
    const now = await screen.findByRole('button', { name: '62%, Women: Per cent' });
    expect(now.getAttribute('aria-pressed')).toBe('true');
    expect(tally.result).toHaveBeenLastCalledWith(file, 'b2');
    expect(screen.queryByRole('button', { name: /^Add/ })).toBeNull();
    await user.click(screen.getByRole('button', { name: '38%, Men: Per cent' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'replaceData', from: 5, to: 9, item: { type: 'value', file, at: ['results', 'b2', 'tables', 'Q1. Sex', 'cells', 'Men', 'Per cent'] } }]));
  });

  it('says what is wrong: a project that has gone, a newer run, a refusal', async () => {
    const { tally, onClose, onNewer, user } = open({ projects: async () => [{ ...project, found: false, results: [{ ...listed, taken: true, newer: true, outOfDate: 'The weight changed.' }] }] }, null, 'Put the cursor in some text first.');
    await user.click(await screen.findByRole('button', { name: 'Find it…' }));
    expect(tally.choose).toHaveBeenCalledWith(file);
    expect(onNewer).not.toHaveBeenCalled();
    await user.click(await screen.findByRole('button', { name: '62, Women: Count' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Put the cursor in some text first.');
    expect(onClose).not.toHaveBeenCalled();
  });
});

const change = { kind: 'number' as const, name: 'Women: Per cent', before: '62%', after: '65%' as string | null, cells: null, around: ['Of the patients, ', ' were women.'] as [string, string], place: { file: 'main.typ', from: 40, to: 60 }, figure: { from: file, id: 'a1', at: ['tables'], nth: 0 }, back: false };
const newer: TallyNewer = { id: 'a1', title: 'Frequencies', before: listed.made, after: { at: '2026-12-25T09:00:00Z', how: 'weighted by wt2' }, data: true, choices: false, outOfDate: null, changes: [change, { ...change, kind: 'table', name: 'Q1. Sex', cells: 1, around: ['', ''] }] };
const news = (...results: TallyNewer[]): TallyNews[] => [{ file, name: 'Clinic survey', found: true, problem: null, stamp: 's1', results }];

function review(found: TallyNews[], over: Partial<TallyBackend> = {}) {
  const tally = backend(over);
  const check = vi.fn(async () => found);
  const onGo = vi.fn();
  const onBack = vi.fn();
  const onClose = vi.fn();
  // As the page has it: the window closes, and the changes stay until they are read.
  function Page() {
    const [open, setOpen] = useState(true);
    const [done, setDone] = useState<TallyChange[] | null>(null);
    const close = () => setOpen(false);
    return (
      <>
        <button type="button" onClick={() => setOpen(true)}>
          Again
        </button>
        <NewerDialog open={open} done={done} onDone={setDone} onBack={onBack} tally={tally} check={check} onGo={(at) => (onGo(at), close())} onClose={() => (onClose(), close())} />
      </>
    );
  }
  render(<Page />);
  return { tally, onBack, check, onGo, onClose, user: userEvent.setup() };
}

describe('newer figures', () => {
  it('shows each before and after, takes them, and says where to read again', async () => {
    const quiet: TallyNewer = { ...newer, id: 'b2', title: 'Means', changes: [] };
    const { tally, onGo, onBack, user } = review(news(newer, quiet));
    const section = await screen.findByRole('region', { name: 'Frequencies' });
    expect(section.textContent).toContain('Of the patients,  was 62%  now 65% were women.');
    expect(section.textContent).toContain('The data has changed. Before, it had “weighted by wt”. Now it has “weighted by wt2”.');
    expect(section.textContent).toContain('The table Q1. Sex: 1 cell changed');
    expect(screen.getByText(/^Run again, and nothing on the page reads differently: Means\./)).toBeTruthy();
    const { violations } = await axe.run(screen.getByRole('dialog'));
    expect(violations.map((v) => v.id)).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'Use the newer figures' }));
    // One that says the same goes along, so that both are from one run.
    expect(tally.accept).toHaveBeenCalledWith([{ file, ids: ['a1', 'b2'], stamp: 's1' }]);
    expect(await screen.findByText('The newer figures are in')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Go to Women: Per cent' }));
    // It may have moved since.
    expect(tally.where).toHaveBeenCalledWith(change.figure);
    await waitFor(() => expect(onGo).toHaveBeenCalledWith({ file: 'main.typ', from: 55, to: 75 }));
    // The list is there for the next one.
    await user.click(screen.getByRole('button', { name: 'Again' }));
    expect(screen.getByRole('button', { name: 'Go to Q1. Sex' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Put the old figures back' }));
    expect(tally.putBack).toHaveBeenCalled();
    await waitFor(() => expect(onBack).toHaveBeenCalled());
  });

  it('takes a newer run that reads the same on the page, for what it adds', async () => {
    const { tally, user } = review(news({ ...newer, changes: [] }));
    await user.click(await screen.findByRole('button', { name: 'Use the newer figures' }));
    expect(tally.accept).toHaveBeenCalledWith([{ file, ids: ['a1'], stamp: 's1' }]);
    expect(await screen.findByText('Nothing on the page reads differently.')).toBeTruthy();
  });

  it('says when a figure is back, and when one has left the writing', async () => {
    const { onGo, user } = review(news({ ...newer, changes: [{ ...change, before: '', back: true }] }), { where: async () => null });
    expect((await screen.findByRole('region', { name: 'Frequencies' })).textContent).not.toContain('was');
    await user.click(screen.getByRole('button', { name: 'Use the newer figures' }));
    await user.click(await screen.findByRole('button', { name: 'Go to Women: Per cent' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Women: Per cent is not in the writing any more.');
    expect(onGo).not.toHaveBeenCalled();
  });

  it('leaves an analysis that lost a figure unticked, and changes nothing for Not now', async () => {
    const lost = { ...newer, changes: [{ ...change, after: null }] };
    const { tally, onClose, user } = review(news(lost, { ...newer, id: 'c3', title: 'Crosstabs' }));
    expect((await screen.findByRole<HTMLInputElement>('checkbox', { name: /^Frequencies/ })).checked).toBe(false);
    expect(screen.getByText(/the page stops there/)).toBeTruthy();
    expect(screen.getByRole<HTMLInputElement>('checkbox', { name: /^Crosstabs/ }).checked).toBe(true);
    await user.click(screen.getByRole('button', { name: 'Not now' }));
    expect(onClose).toHaveBeenCalled();
    expect(tally.accept).not.toHaveBeenCalled();
  });

  it('says when there is nothing newer, and when it cannot tell', async () => {
    const { user, tally } = review([{ ...news()[0]!, found: false }, { ...news({ ...newer, after: null, changes: [] })[0]!, file: 'tally/b.json' }]);
    expect(await screen.findByText(/cannot tell if it has newer figures/)).toBeTruthy();
    expect(screen.getByText(/Not in the Report any more: Frequencies/)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Find Clinic survey' }));
    expect(tally.choose).toHaveBeenCalledWith(file);
  });

  it('reads them again when the project was saved meanwhile', async () => {
    const { check, user } = review(news(newer), { accept: () => Promise.reject(new Error('The project was saved again.')) });
    await user.click(await screen.findByRole('button', { name: 'Use the newer figures' }));
    expect((await screen.findByRole('alert')).textContent).toBe('The project was saved again.');
    expect(check).toHaveBeenCalledTimes(2);
  });
});

it('asks when the document opens and the person comes back, and tells them once for each save', async () => {
  let found = news({ ...newer, changes: [] });
  const tally = backend({ news: vi.fn(async () => found) });
  const tell = vi.fn();
  let now = 0;
  vi.spyOn(performance, 'now').mockImplementation(() => now);
  const back = async () => {
    now += 6000;
    await act(async () => window.dispatchEvent(new Event('focus')));
  };
  const { result: hook } = renderHook(() => useTally({ tally } as unknown as Backend, '/doc', tell));
  await waitFor(() => expect(tally.news).toHaveBeenCalledTimes(1));
  // Run again with the same figures: nothing to tell.
  expect(tell).not.toHaveBeenCalled();
  found = news(newer);
  await back();
  expect(tell).toHaveBeenCalledTimes(1);
  expect(hook.current.news).toBe(found);
  await back();
  expect(tell).toHaveBeenCalledTimes(1);
  found = [{ ...found[0]!, stamp: 's2' }];
  await back();
  expect(tell).toHaveBeenCalledTimes(2);
  // Going back and forth asks nothing for a while.
  await act(async () => window.dispatchEvent(new Event('focus')));
  expect(tally.news).toHaveBeenCalledTimes(4);
  vi.restoreAllMocks();
});
