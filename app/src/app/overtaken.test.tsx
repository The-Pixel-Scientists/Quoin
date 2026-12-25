// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, render } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import type { Backend } from './backend.ts';
import { sampleBackend } from './backend.ts';
import { StoreProvider, useStore } from './store.tsx';
import { LONG_MS, SLOW_MS, unlessOvertaken } from './overtaken.ts';

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

it('waits for pages that take long, and says so', async () => {
  const slow = vi.fn();
  let finish!: (pages: string) => void;
  const answer = unlessOvertaken(new Promise<string>((r) => (finish = r)), () => false, slow);
  await vi.advanceTimersByTimeAsync(SLOW_MS - 1);
  expect(slow).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(LONG_MS);
  expect(slow.mock.calls).toEqual([[true]]);
  finish('pages');
  expect(await answer).toBe('pages');
  expect(slow).toHaveBeenLastCalledWith(false);
  expect(vi.getTimerCount()).toBe(0);
});

it('stops waiting for pages that are long out of date, but not at once', async () => {
  let changed = false;
  const done = vi.fn();
  void unlessOvertaken(new Promise<string>(() => {}), () => changed, () => {}).then(done);
  await vi.advanceTimersByTimeAsync(1000);
  changed = true;
  await vi.advanceTimersByTimeAsync(LONG_MS - 2000);
  expect(done).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1500);
  expect(done).toHaveBeenCalledWith(null);
  expect(vi.getTimerCount()).toBe(0);
});

it('takes the next edit, saves and draws again while a loop typed in never ends', async () => {
  let source = '';
  let written = '';
  const exportTo = vi.fn();
  const backend: Backend = {
    ...sampleBackend(),
    open: async () => ({ root: '/a', main: 'main.typ', name: 'a', files: ['main.typ'] }),
    files: async () => ['main.typ'],
    read: async () => 'One',
    write: async (_, text) => void (written = text),
    setSource: async (_, text) => void (source = text),
    compile: () => (source.includes('while') ? new Promise(() => {}) : Promise.resolve({ diagnostics: [], millis: 1, pages: [{ hash: source, width: 1, height: 1, svg: '' }] })),
    exportDocument: exportTo,
  };
  let store!: ReturnType<typeof useStore>;
  const Probe = () => ((store = useStore()), null);
  render(
    <StoreProvider backend={backend}>
      <Probe />
    </StoreProvider>,
  );
  await act(() => store.openPath('/a'));
  await act(async () => store.edit('#while true {}'));
  await act(() => store.save());
  expect(written).toBe('#while true {}');
  // Nothing goes out with pages that are not there.
  act(() => void store.exportAs('/a.pdf', { kind: 'pdf' }));
  await act(() => vi.advanceTimersByTimeAsync(LONG_MS));
  expect(store.toasts.map((t) => t.text).join()).toContain('still being drawn');
  expect(exportTo).not.toHaveBeenCalled();
  await act(async () => store.edit('Two'));
  expect(source).toBe('Two');
  await act(() => vi.advanceTimersByTimeAsync(LONG_MS + 500));
  expect(store.pages.map((p) => p.hash)).toEqual(['Two']);
});
