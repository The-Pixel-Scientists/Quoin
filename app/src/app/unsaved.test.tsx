// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { BringBack } from '../shell/BringBack.tsx';
import type { Backend } from './backend.ts';
import { sampleBackend } from './backend.ts';
import { StoreProvider, useStore } from './store.tsx';
import { LAG } from './unsaved.ts';
import type { Left } from './unsaved.ts';

type Store = ReturnType<typeof useStore>;

/** A shell that keeps copies, and the one left from last time. */
function shell(left: Left | null = null) {
  const files: Record<string, string> = { 'main.typ': 'Saved', 'two.typ': 'Two' };
  let root = '/a';
  const kept: { root: string; files: Record<string, string> }[] = [];
  const done: string[] = [];
  const sent: [string, string][] = [];
  const backend: Backend = {
    ...sampleBackend(),
    open: async (path) => {
      root = path;
      return { root, main: 'main.typ', name: 'Doc', files: Object.keys(files) };
    },
    read: async (f) => files[f]!,
    write: async (f, t) => void (files[f] = t),
    setSource: async (f, t) => void sent.push([f, t]),
    compile: async () => ({ diagnostics: [], millis: 1 }),
    unsaved: {
      keep: async (at, now) => void kept.push({ root: at, files: now }),
      left: async () => left,
      done: async (id) => void done.push(id),
    },
  };
  return { backend, files, kept, done, sent };
}

async function open(backend: Backend) {
  let store!: Store;
  function Probe() {
    store = useStore();
    return null;
  }
  render(
    <StoreProvider backend={backend}>
      <Probe />
      <BringBack />
    </StoreProvider>,
  );
  await act(() => store.openPath('/a'));
  return () => store;
}

beforeEach(() => localStorage.clear());
afterEach(() => vi.useRealTimers());

describe('a copy of unsaved writing (#165)', () => {
  it('follows the typing, and goes when it is saved', async () => {
    const { backend, kept } = shell();
    const store = await open(backend);
    vi.useFakeTimers();
    act(() => store().edit('Saved o'));
    await act(() => vi.advanceTimersByTimeAsync(LAG - 100));
    expect(kept).toEqual([]);
    // More typing does not put it off.
    act(() => store().edit('Saved on'));
    await act(() => vi.advanceTimersByTimeAsync(100));
    expect(kept).toEqual([{ root: '/a', files: { 'main.typ': 'Saved on' } }]);
    await act(() => store().save());
    expect(kept.at(-1)).toEqual({ root: '/a', files: {} });
    await act(() => vi.advanceTimersByTimeAsync(LAG * 2));
    expect(kept).toHaveLength(2);
  });

  it('goes when another document takes the place of the writing', async () => {
    const { backend, kept } = shell();
    const store = await open(backend);
    vi.useFakeTimers();
    act(() => store().askBeforeReplacing(async () => true));
    act(() => store().edit('Not wanted'));
    await act(() => vi.advanceTimersByTimeAsync(LAG));
    await act(() => store().openPath('/b'));
    expect(kept.at(-1)!.files).toEqual({});
    await act(() => vi.advanceTimersByTimeAsync(LAG));
    expect(kept).toHaveLength(2);
  });

  it('says once when it cannot be kept', async () => {
    const { backend } = shell();
    backend.unsaved!.keep = async () => Promise.reject(new Error('The disk is full'));
    const store = await open(backend);
    vi.useFakeTimers();
    for (const text of ['a', 'b']) {
      act(() => store().edit(text));
      await act(() => vi.advanceTimersByTimeAsync(LAG));
    }
    expect(store().toasts.filter((t) => t.text.includes('The disk is full'))).toHaveLength(1);
  });
});

describe('writing left behind (#165)', () => {
  const left = (changed = false): Left => ({ id: 'x', at: 1_798_000_000, files: [{ file: 'two.typ', text: 'Two and more', changed }] });

  it('comes back unsaved, and the old copy goes once there is a new one', async () => {
    const user = userEvent.setup();
    const { backend, files, kept, done, sent } = shell(left());
    const store = await open(backend);
    const dialog = await screen.findByRole('dialog');
    // By the names Basic gives files, not the ones on disk.
    expect(dialog.textContent).toMatch(/before two could be saved/);
    expect(dialog.textContent).not.toMatch(/has changed/);
    expect((await axe.run(dialog, { rules: { 'color-contrast': { enabled: false } } })).violations).toEqual([]);
    backend.unsaved!.done = async (id) => {
      expect(kept.at(-1)!.files).toEqual({ 'two.typ': 'Two and more' });
      done.push(id);
    };
    await user.keyboard('{Enter}');
    await vi.waitFor(() => expect(done).toEqual(['x']));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(store().file).toBe('two.typ');
    expect(store().text).toBe('Two and more');
    expect(store().unsaved).toEqual(['two.typ']);
    expect(sent).toContainEqual(['two.typ', 'Two and more']);
    expect(files['two.typ']).toBe('Two');
  });

  it('is kept when the new copy could not be made', async () => {
    const user = userEvent.setup();
    const { backend, done } = shell(left());
    backend.unsaved!.keep = async () => Promise.reject(new Error('The disk is full'));
    const store = await open(backend);
    await user.click(await screen.findByRole('button', { name: 'Bring it back' }));
    await vi.waitFor(() => expect(store().toasts.at(-1)!.text).toMatch(/disk is full/));
    expect(store().text).toBe('Two and more');
    expect(done).toEqual([]);
  });

  it('is deleted, or left for next time, as the person says', async () => {
    const user = userEvent.setup();
    const { backend, done } = shell(left(true));
    const store = await open(backend);
    expect((await screen.findByRole('dialog')).textContent).toMatch(/saved version of two has changed/);
    // Enter leaves the newer version as it is.
    await user.keyboard('{Enter}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(store().unsaved).toEqual([]);
    expect(done).toEqual([]);
    await act(() => store().openPath('/a'));
    await screen.findByRole('dialog');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(done).toEqual([]);
    await act(() => store().openPath('/a'));
    await user.click(await screen.findByRole('button', { name: 'Delete the copy' }));
    await vi.waitFor(() => expect(done).toEqual(['x']));
    expect(store().unsaved).toEqual([]);
  });
});
