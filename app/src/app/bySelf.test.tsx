// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Saving by itself (issue #282).

import { act, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { NotSavedAsk } from '../shell/NotSavedAsk.tsx';
import type { Backend } from './backend.ts';
import { sampleBackend } from './backend.ts';
import { PAUSE } from './bySelf.ts';
import { NotSaved } from './notSaved.ts';
import { StoreProvider, useStore } from './store.tsx';

type Store = ReturnType<typeof useStore>;

async function open(on: boolean) {
  localStorage.setItem('quoin.saveByItself', on ? 'on' : 'off');
  const disk: Record<string, string> = { 'main.typ': 'Saved' };
  const writes: string[] = [];
  let trouble: NotSaved | null = null;
  const backend: Backend = {
    ...sampleBackend(),
    open: async (path) => ({ root: path, main: 'main.typ', name: 'Doc', files: Object.keys(disk) }),
    read: async (f) => disk[f]!,
    write: async (f, t) => {
      writes.push(t);
      if (trouble) throw trouble;
      disk[f] = t;
    },
    setSource: async () => {},
    compile: async () => ({ diagnostics: [], millis: 1 }),
  };
  let store!: Store;
  function Probe() {
    store = useStore();
    return null;
  }
  const version = vi.fn(async () => {});
  render(
    <StoreProvider backend={backend}>
      <Probe />
      <NotSavedAsk />
    </StoreProvider>,
  );
  await act(() => store.openPath('/a'));
  store.followSaves(version);
  const type = (text: string) => act(async () => store.edit(text));
  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  return { disk, writes, version, type, wait, now: () => store, fail: (why: NotSaved | null) => void (trouble = why) };
}

beforeEach(() => {
  localStorage.clear();
  vi.useFakeTimers();
});
afterEach(() => vi.useRealTimers());

it('is off to start with', async () => {
  localStorage.clear();
  const { writes, type, wait, now } = await open(false);
  expect(now().prefs.bySelf).toBe(false);
  await type('More');
  await wait(PAUSE * 3);
  act(() => void window.dispatchEvent(new Event('blur')));
  await wait(0);
  expect(writes).toEqual([]);
  expect(await act(() => now().saveQuietly())).toBe(false);
});

it('saves once the typing stops, without a word or a version', async () => {
  const { disk, writes, version, type, wait, now } = await open(true);
  await type('O');
  await wait(PAUSE - 100);
  await type('On');
  await wait(PAUSE - 100);
  expect(writes).toEqual([]);
  await wait(200);
  expect(writes).toEqual(['On']);
  expect(disk['main.typ']).toBe('On');
  expect(now().unsaved).toEqual([]);
  expect(now().toasts).toEqual([]);
  expect(version).not.toHaveBeenCalled();
});

it('saves when the window is left, which is when a version may follow', async () => {
  const { writes, version, type, wait } = await open(true);
  const leave = async () => {
    act(() => void window.dispatchEvent(new Event('blur')));
    await wait(0);
  };
  await type('Off to lunch');
  await leave();
  expect(writes).toEqual(['Off to lunch']);
  expect(version).toHaveBeenCalledTimes(1);
  // Nothing was written since.
  await leave();
  expect(version).toHaveBeenCalledTimes(1);
});

it('gives a save by hand its version, though all was saved already', async () => {
  const { version, type, wait, now } = await open(true);
  await type('Done');
  await wait(PAUSE + 100);
  expect(now().owed).toBe(true);
  await act(() => now().save());
  expect(version).toHaveBeenCalledTimes(1);
  expect(now().owed).toBe(false);
  await act(() => now().save());
  expect(version).toHaveBeenCalledTimes(1);
});

it('stops when it cannot, says so once, and goes on after a save by hand', async () => {
  const { disk, writes, type, wait, now, fail } = await open(true);
  fail(new NotSaved('the disk is full', 'disk'));
  await type('One');
  await wait(PAUSE + 100);
  await type('Two');
  await wait(PAUSE + 100);
  act(() => void window.dispatchEvent(new Event('blur')));
  await wait(0);
  expect(writes).toEqual(['One']);
  expect(now().toasts.map((t) => t.text)).toEqual(['Quoin has stopped saving by itself: the disk is full. Press Ctrl+S to choose what to do.']);
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(now().unsaved).toEqual(['main.typ']);
  fail(null);
  await act(() => now().save());
  expect(disk['main.typ']).toBe('Two');
  await type('Three');
  await wait(PAUSE + 100);
  expect(disk['main.typ']).toBe('Three');
});

it('never writes over a change made elsewhere', async () => {
  const { disk, writes, type, wait, now } = await open(true);
  await type('Mine');
  disk['main.typ'] = 'Theirs';
  await act(() => now().changedOnDisk(['main.typ']));
  await wait(PAUSE + 100);
  expect(writes).toEqual([]);
  expect(disk['main.typ']).toBe('Theirs');
  // It was said when the change was found, and not again.
  expect(now().toasts).toHaveLength(1);
});

it('saves before another document takes the place of this one', async () => {
  const { disk, version, type, now } = await open(true);
  const ask = vi.fn(async () => false);
  now().askBeforeReplacing(ask);
  await type('Last words');
  await act(() => now().openPath('/b'));
  expect(ask).not.toHaveBeenCalled();
  expect(disk['main.typ']).toBe('Last words');
  // The version is of the document that is going, so it comes first.
  expect(version).toHaveBeenCalledTimes(1);
  expect(now().doc?.root).toBe('/b');
});
