// SPDX-License-Identifier: AGPL-3.0-or-later
//
// File, Print (issue #208): what goes to the printer, and when nothing does.
// Then a booklet to fold (issue #443).

import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it, vi } from 'vitest';

import type * as Desktop from '../shell/desktop.ts';
import { App } from './App.tsx';
import { sampleBackend } from './backend.ts';
import type { Backend, Compiled } from './backend.ts';

const shell = vi.hoisted(() => ({ menu: (_: string) => {}, changed: (_: string[]) => {}, printed: [] as [number, number][], pending: [] as string[] }));

vi.mock('../shell/desktop.ts', async (original) => ({
  ...(await original<typeof Desktop>()),
  listenToShell: async (on: { menu: (action: string) => void; changed: (files: string[]) => void }) => {
    Object.assign(shell, { menu: on.menu, changed: on.changed });
    return () => {};
  },
  takePendingOpens: async () => shell.pending.splice(0),
  recentDocuments: async () => [],
  setWindowUnsaved: async () => {},
  pickSavePath: async (_: string, name: string) => `/out/${name}`,
  printPages: async (width: number, height: number) => void shell.printed.push([width, height]),
}));

beforeEach(() => {
  localStorage.clear();
  // As after the first time, when it asks how much to show.
  localStorage.setItem('quoin.mode', 'expert');
  shell.printed = [];
  shell.pending = ['/docs/report'];
});

const drawing = (name: string): Compiled => ({ pages: [{ hash: name, width: 600, height: 800, svg: `<svg data-drawing="${name}"></svg>` }], diagnostics: [], millis: 1 });

async function open(first: Compiled, more: Partial<Backend> = {}) {
  const next = { answer: Promise.resolve(first) };
  const compile = vi.fn(more.compile ?? (() => next.answer));
  const backend: Backend = { ...sampleBackend(), ...more, kind: 'desktop', compile };
  render(<App backend={backend} />);
  await waitFor(() => expect(compile).toHaveBeenCalledTimes(1));
  await act(async () => {});
  return { next, compile };
}
const print = () => act(async () => shell.menu('print'));
const onPaper = () => [...document.querySelectorAll<SVGElement>('.print-page > svg')].map((s) => s.dataset['drawing']);

it('says so when there are no pages, or older ones than the writing', async () => {
  const { next } = await open({ pages: [], diagnostics: [], millis: 1 });
  await print();
  expect(await screen.findByText('There are no pages to print yet.')).toBeTruthy();

  next.answer = Promise.resolve(drawing('one'));
  await act(async () => shell.changed([]));
  next.answer = Promise.resolve({ diagnostics: [{ severity: 'error', message: 'unclosed delimiter' }] as Compiled['diagnostics'], millis: 1 });
  await act(async () => shell.changed([]));
  await print();
  expect(await screen.findByText(/^Nothing was printed, because the pages are older than the writing\..*unclosed delimiter\.$/)).toBeTruthy();
  expect(onPaper()).toEqual([]);
  expect(shell.printed).toEqual([]);
});

it('waits for the drawing under way, and keeps what it prints while the pages change', async () => {
  const { next, compile } = await open(drawing('one'));
  let drawn!: (out: Compiled) => void;
  next.answer = new Promise((done) => (drawn = done));
  await act(async () => shell.changed([]));
  await waitFor(() => expect(compile).toHaveBeenCalledTimes(2));
  // Asked twice, it opens one dialog.
  await print();
  await print();
  expect(onPaper()).toEqual([]);
  await act(async () => drawn(drawing('two')));
  await waitFor(() => expect(shell.printed).toEqual([[600, 800]]));
  expect(onPaper()).toEqual(['two']);

  next.answer = Promise.resolve(drawing('three'));
  await act(async () => shell.changed([]));
  await waitFor(() => expect(compile).toHaveBeenCalledTimes(3));
  expect(onPaper()).toEqual(['two']);
  await print();
  await waitFor(() => expect(shell.printed).toHaveLength(2));
  expect(onPaper()).toEqual(['three']);
});

it('waits for the pictures on the pages, which are read apart from them (#314)', async () => {
  let n = 0;
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL: () => `blob:${++n}`, revokeObjectURL: () => {} }));
  const names = ['1', '2'].map((x) => x.padStart(32, '0'));
  const svg = `<svg data-drawing="one">${names.map((x) => `<image xlink:href="quoin-picture:${x}"/>`).join('')}</svg>`;
  await open({ pages: [{ hash: 'one', width: 600, height: 800, svg }], pictures: names.map((name) => ({ name, data: 'data:image/png;base64,AAEC' })), diagnostics: [], millis: 1 });
  await print();
  const pictures = [...document.querySelectorAll('.print-page image')];
  expect(pictures.map((i) => i.getAttribute('xlink:href'))).toEqual(['blob:1', 'blob:2']);
  const frame = () => act(() => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
  pictures[0]!.dispatchEvent(new Event('load'));
  await frame();
  expect(shell.printed).toEqual([]);
  // One that cannot be read holds nothing up.
  pictures[1]!.dispatchEvent(new Event('error'));
  await frame();
  expect(shell.printed).toEqual([[600, 800]]);
  vi.unstubAllGlobals();
});

it('makes a booklet, and says how to print it', async () => {
  const exportDocument = vi.fn(async (path: string) => [path]);
  await open(drawing('one'), { exportDocument });
  const user = userEvent.setup();
  await user.keyboard('{Control>}k{/Control}');
  await user.keyboard('order of service');
  await user.click(await screen.findByRole('option', { name: /Print as a booklet to fold/ }));
  await user.click(await screen.findByRole('button', { name: 'Choose where to save' }));
  expect(await screen.findByText(/^Exported Sample document booklet\.pdf\. Print it on both sides, turned over the short edge/)).toBeTruthy();
  expect(exportDocument).toHaveBeenCalledWith('/out/Sample document booklet.pdf', { kind: 'booklet' });
});

/** A backend with a copy for each of `count` rows, whose pages say which they are. */
function merged(count: number, wrong?: number) {
  let row = 2;
  const copies = {
    find: async () => ({ file: 'people.csv', at: [], columns: ['Name'], count, shown: row }),
    show: async (wanted: number) => void (row = wanted),
    export: vi.fn(async (path: string) => [path]),
  };
  const compile = async (): Promise<Compiled> => (row === wrong ? ({ diagnostics: [{ severity: 'error', message: 'no such column' }], millis: 1 } as unknown as Compiled) : drawing(`copy ${row}`));
  return { copies, compile, shown: () => row };
}

it('asks which copies of a mail merge to print, and prints the one on the pages (#476)', async () => {
  await open(drawing('one'), merged(3));
  await print();
  expect(await screen.findByText(/a copy for each of the 3 rows in people\.csv\. The pages show the one for row 2\./)).toBeTruthy();
  expect(shell.printed).toEqual([]);
  await userEvent.click(screen.getByRole('button', { name: 'Only this one' }));
  await waitFor(() => expect(shell.printed).toHaveLength(1));
  expect(onPaper()).toEqual(['copy 2']);
});

it('prints every copy, and has the pages show the one they did', async () => {
  const { shown, ...backend } = merged(3);
  await open(drawing('one'), backend);
  await print();
  await userEvent.click(await screen.findByRole('button', { name: 'All 3' }));
  await waitFor(() => expect(shell.printed).toHaveLength(1));
  expect(onPaper()).toEqual(['copy 1', 'copy 2', 'copy 3']);
  expect(shown()).toBe(2);
});

it('prints none when one has an error, and says which', async () => {
  const { shown, ...backend } = merged(3, 3);
  await open(drawing('one'), backend);
  await print();
  await userEvent.click(await screen.findByRole('button', { name: 'All 3' }));
  expect(await screen.findByText('Nothing was printed. The copy for row 3 has an error: no such column')).toBeTruthy();
  expect(shell.printed).toEqual([]);
  expect(shown()).toBe(2);
});

it('makes a PDF of more than a printer is given at once', async () => {
  const { shown: _, ...backend } = merged(201);
  await open(drawing('one'), backend);
  await print();
  await userEvent.click(await screen.findByRole('button', { name: 'Make one PDF' }));
  await waitFor(() => expect(backend.copies.export).toHaveBeenCalledWith('/out/Sample document.pdf', null));
  expect(shell.printed).toEqual([]);
});
