// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, waitFor } from '@testing-library/react';
import { expect, it, vi } from 'vitest';

import { sampleBackend } from './backend.ts';
import type { Backend, DocumentInfo } from './backend.ts';
import { StoreProvider, useStore } from './store.tsx';

const info = (name: string): DocumentInfo => ({ root: `/home/${name}`, main: 'main.typ', name, files: ['main.typ', 'one.typ'] });

function open() {
  const written: string[] = [];
  const files: Record<string, string> = { 'main.typ': '= A\n', 'one.typ': '= One\n' };
  const rename = vi.fn(async (name: string) => {
    if (name === 'Taken') throw new Error('There is something called Taken beside it already.');
    return info(name);
  });
  const backend: Backend = {
    ...sampleBackend(),
    open: async () => info('Report'),
    files: async () => Object.keys(files),
    read: async (f) => files[f]!,
    write: async (f, text) => {
      written.push(f);
      files[f] = text;
    },
    rename,
  };
  let store!: ReturnType<typeof useStore>;
  const Look = () => {
    store = useStore();
    return null;
  };
  render(
    <StoreProvider backend={backend}>
      <Look />
    </StoreProvider>,
  );
  return { store: () => store, rename, written };
}

it('saves first, and goes on in the same file under the new name (#465)', async () => {
  const { store, rename, written } = open();
  await store().openPath('/home/Report');
  await waitFor(() => expect(store().doc?.name).toBe('Report'));
  await store().openFile('one.typ');
  await waitFor(() => expect(store().file).toBe('one.typ'));
  store().edit('= One more\n');
  expect(await store().rename('Taken')).toBe('There is something called Taken beside it already.');
  await waitFor(() => expect(store().doc?.name).toBe('Report'));
  expect(written).toEqual(['one.typ']);
  expect(await store().rename('Final')).toBeNull();
  expect(rename).toHaveBeenLastCalledWith('Final');
  await waitFor(() => expect([store().doc?.root, store().file, store().text]).toEqual(['/home/Final', 'one.typ', '= One more\n']));
  expect(store().unsaved).toEqual([]);
  expect(store().changing).toBe(false);
});
