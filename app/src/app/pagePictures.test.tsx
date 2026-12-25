// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Pictures on the pages cross from the shell once (issue #314), and what
// happens when the document is written in while its pages are being set.

import { act, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { sampleBackend } from './backend.ts';
import type { Backend, Compiled } from './backend.ts';
import { PagePictures } from './pagePictures.ts';
import { StoreProvider, useStore } from './store.tsx';

type Store = ReturnType<typeof useStore>;

const RED = '0'.repeat(31) + '1';
const BLUE = '0'.repeat(31) + '2';
const picture = (name: string) => ({ name, data: 'data:image/png;base64,AAEC' });
const showing = (name: string) => `<svg><image href="quoin-picture:${name}"/></svg>`;

let made: Blob[];
let freed: string[];
beforeEach(() => {
  made = [];
  freed = [];
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL: (b: Blob) => `blob:${made.push(b)}`, revokeObjectURL: (u: string) => freed.push(u) }));
});
afterEach(() => vi.unstubAllGlobals());

it('gives each picture an address once, and lets go of it with the last page that shows it', () => {
  const held = new PagePictures();
  held.add([picture(RED), picture(BLUE)]);
  held.add([picture(RED)]);
  expect(made.map((b) => [b.type, b.size])).toEqual([
    ['image/png', 3],
    ['image/png', 3],
  ]);
  expect(held.drawn('one', showing(RED))).toBe('<svg><image href="blob:1"/></svg>');
  expect(held.drawn('two', showing(RED) + showing(BLUE))).toContain('blob:2');
  // One that never came is left as it was.
  expect(held.drawn('three', showing('f'.repeat(32)))).toBe(showing('f'.repeat(32)));

  held.keepOnly(new Set(['one']));
  expect(freed).toEqual(['blob:2']);
  expect(held.names()).toEqual([RED]);
  held.keepOnly(new Set());
  expect(freed).toEqual(['blob:2', 'blob:1']);
});

async function storeOn(answers: (Compiled | Promise<Compiled>)[]) {
  const asked: string[][] = [];
  const compile = vi.fn(async (known: string[]) => {
    asked.push(known);
    return answers.shift() ?? { diagnostics: [], millis: 1 };
  });
  const backend: Backend = { ...sampleBackend(), compile };
  let store!: Store;
  function Probe() {
    store = useStore();
    return null;
  }
  render(
    <StoreProvider backend={backend}>
      <Probe />
    </StoreProvider>,
  );
  await act(() => store.openPath('/a'));
  return { asked, store: () => store, answers };
}
const page = (hash: string, svg?: string) => ({ hash, width: 600, height: 800, ...(svg ? { svg } : {}) });

it('names what it holds, and keeps an unchanged page as it is', async () => {
  const { asked, store, answers } = await storeOn([{ pages: [page('one', showing(RED)), page('two', '<svg/>')], pictures: [picture(RED)], diagnostics: [], millis: 1 }]);
  await waitFor(() => expect(store().pages).toHaveLength(2));
  const [first] = store().pages;
  expect(first!.svg).toContain('blob:1');

  answers.push({ pages: [page('one'), page('three', '<svg/>')], pictures: [], diagnostics: [], millis: 1 });
  await act(async () => store().edit('Two'));
  await waitFor(() => expect(store().pages[1]!.hash).toBe('three'));
  expect(asked[1]).toEqual(['one', 'two', RED]);
  expect(store().pages[0]).toBe(first);
  expect(freed).toEqual([]);
});

it('sets the pages again when they are behind the writing, and keeps the frames until then', async () => {
  const frame = { file: 'main.typ', from: 0, to: 4 } as unknown as NonNullable<Compiled['frames']>[number];
  const { asked, store, answers } = await storeOn([{ pages: [page('one', '<svg/>')], frames: [frame], findings: [], diagnostics: [], millis: 1 }]);
  await waitFor(() => expect(store().frames).toEqual([frame]));

  let set!: (out: Compiled) => void;
  answers.push({ pages: [page('two', '<svg/>')], behind: true, diagnostics: [], millis: 1 }, new Promise((done) => (set = done)));
  await act(async () => store().edit('Two'));
  await waitFor(() => expect(asked).toHaveLength(3));
  expect(store().pages[0]!.hash).toBe('two');
  expect(store().frames).toEqual([frame]);
  await act(async () => set({ pages: [page('three', '<svg/>')], frames: [], findings: [], diagnostics: [], millis: 1 }));
  await waitFor(() => expect(store().pages[0]!.hash).toBe('three'));
  expect(store().frames).toEqual([]);
});
