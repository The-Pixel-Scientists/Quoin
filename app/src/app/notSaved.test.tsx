// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A save that meets someone else's change, a folder that has gone or a full
// disk loses nobody's words.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { KeptNotice } from '../shell/KeptVersion.tsx';
import { NotSavedAsk } from '../shell/NotSavedAsk.tsx';
import type { Backend } from './backend.ts';
import { sampleBackend } from './backend.ts';
import { NotSaved, besideName, otherOf } from './notSaved.ts';
import { StoreProvider, fileNames, useStore } from './store.tsx';

const pick = vi.hoisted(() => ({ folder: null as string | null }));
vi.mock('../shell/desktop.ts', async (all) => ({
  ...(await all<object>()),
  pickFolder: async () => pick.folder,
  pickNewFolder: async () => pick.folder,
}));

type Store = ReturnType<typeof useStore>;

/** Folders that answer as the shell does. */
async function open(folders: Record<string, Record<string, string>>) {
  let at = '/a';
  let full = false;
  const here = () => {
    const folder = folders[at];
    if (!folder) throw new NotSaved('the document’s folder is not there', 'gone');
    return folder;
  };
  const info = () => ({ root: at, main: 'main.typ', name: at.slice(1), files: Object.keys(here()) });
  const backend: Backend = {
    ...sampleBackend(),
    open: async () => info(),
    files: async () => info().files,
    read: async (f) => {
      const text = here()[f];
      if (text === undefined) throw new Error('not there');
      return text;
    },
    write: async (f, text, seen) => {
      const folder = here();
      if (full) throw new NotSaved('the disk is full', 'disk');
      if (seen !== undefined && folder[f] !== undefined && folder[f] !== seen && folder[f] !== text) throw new NotSaved('changed', 'changed');
      folder[f] = text;
    },
    saveAs: async (path, held) => {
      folders[path] = { ...(folders[at] ?? held) };
      at = path;
      return info();
    },
    findAgain: async (path, seen) => {
      if (!Object.entries(seen).some(([f, t]) => folders[path]?.[f] === t)) throw new Error('not the one in this window');
      at = path;
      return info();
    },
    removeKept: async (f) => {
      delete here()[f];
      return info().files;
    },
    setSource: async () => {},
    compile: async () => ({ diagnostics: [], millis: 1 }),
  };
  let store!: Store;
  const Probe = () => {
    store = useStore();
    return (
      <>
        <NotSavedAsk />
        <KeptNotice />
      </>
    );
  };
  render(
    <StoreProvider backend={backend}>
      <Probe />
    </StoreProvider>,
  );
  await act(() => store.openPath('/a'));
  /** Presses Save and waits for the question. */
  const save = async () => {
    let saved!: Promise<boolean>;
    act(() => void (saved = store.save()));
    await screen.findByRole('dialog');
    return saved;
  };
  return { folders, backend, store: () => store, save, fill: (on: boolean) => (full = on) };
}

const press = (name: string) => act(async () => void fireEvent.click(screen.getByRole('button', { name })));
const says = (s: Store) => s.toasts.map((t) => t.text).join('\n');

describe('a file changed by someone else', () => {
  async function changed() {
    const it = await open({ '/a': { 'main.typ': 'One' } });
    act(() => it.store().edit('One, mine'));
    it.folders['/a']!['main.typ'] = 'One, theirs';
    return it;
  }

  it('is kept beside the person’s own', async () => {
    const { folders, store, save } = await changed();
    const saved = save();
    await screen.findByText(/changed outside Quoin/);
    await press('Keep both');
    expect(await saved).toBe(true);
    expect(folders['/a']).toEqual({ 'main.typ': 'One, mine', 'main (other version).typ': 'One, theirs' });
    expect(store().unsaved).toEqual([]);
    expect(store().doc?.files).toContain('main (other version).typ');
    // By the name the list of files has for it.
    expect(says(store())).toContain('The other version is kept as a (other version).');
  });

  it('is told from the person’s own by name, and can be removed', async () => {
    // Issue #266.
    const files = ['main.typ', 'main (other version).typ', 'two.typ', 'two (other version 2).typ'];
    const nameOf = fileNames({ root: '/a', main: 'main.typ', name: 'Minutes', files }, files.map((file) => ({ file, title: 'The same heading' })));
    expect(files.map(nameOf)).toEqual(['Minutes', 'Minutes (other version)', 'The same heading', 'The same heading (other version 2)']);
    expect([otherOf('two.typ'), otherOf('a/b (other version).bib')]).toEqual([null, { of: 'a/b.bib', which: '(other version)' }]);

    const { folders, store } = await open({ '/a': { 'main.typ': 'Mine', 'main (other version).typ': 'Theirs' } });
    await act(async () => void (await store().openFile('main (other version).typ')));
    await press('Remove it');
    const asked = await screen.findByRole('dialog');
    await act(async () => fireEvent.click(within(asked).getByRole('button', { name: 'Remove it' })));
    await waitFor(() => expect(store().file).toBe('main.typ'));
    expect(folders['/a']).toEqual({ 'main.typ': 'Mine' });
    expect(says(store())).toContain('Removed a (other version).');
    expect(screen.queryByText(/This is the other version/)).toBeNull();
  });

  it('is asked about even when Quoin had noticed the change', async () => {
    const { folders, store, save } = await changed();
    await act(() => store().changedOnDisk(['main.typ']));
    expect(says(store())).toContain('will ask');
    const saved = save();
    await screen.findByRole('dialog');
    await press('Cancel');
    expect(await saved).toBe(false);
    expect(folders['/a']!['main.typ']).toBe('One, theirs');
    expect(store().unsaved).toEqual(['main.typ']);
    const again = save();
    await screen.findByRole('dialog');
    await press('Replace it');
    expect(await again).toBe(true);
    expect(folders['/a']).toEqual({ 'main.typ': 'One, mine' });
  });

  it('is seen when the window is come back to', async () => {
    const { folders, store } = await open({ '/a': { 'main.typ': 'One' } });
    folders['/a']!['main.typ'] = 'One, from the shared folder';
    act(() => void window.dispatchEvent(new Event('focus')));
    await waitFor(() => expect(store().text).toBe('One, from the shared folder'));
    expect(store().unsaved).toEqual([]);
  });
});

describe('a document whose folder has gone', () => {
  it('holds still, and unsaved, until it is open where it was moved to', async () => {
    const { folders, store, save, backend } = await open({ '/a': { 'main.typ': 'One' } });
    act(() => store().edit('One, mine'));
    folders['/b'] = folders['/a']!;
    delete folders['/a'];
    pick.folder = '/b';
    const seen: [string[], string][] = [];
    const { compile, findAgain } = backend;
    let still = false;
    backend.findAgain = async (path, was) => {
      still = store().changing;
      return findAgain!(path, was);
    };
    backend.compile = async (known) => {
      seen.push([store().unsaved, store().text]);
      return compile(known);
    };
    const saved = save();
    await screen.findByRole('dialog');
    await press('Find it');
    expect(await saved).toBe(true);
    expect(still).toBe(true);
    expect(seen[0]).toEqual([['main.typ'], 'One, mine']);
    expect(store().changing).toBe(false);
  });

  it('goes on where it was moved to', async () => {
    const { folders, store, save } = await open({ '/a': { 'main.typ': 'One' }, '/other': { 'main.typ': 'Not this' } });
    act(() => store().edit('One, mine'));
    folders['/b'] = folders['/a']!;
    delete folders['/a'];
    // Another document is not taken for it.
    pick.folder = '/other';
    let saved = save();
    await screen.findByText(/cannot find \/a/);
    await press('Find it');
    expect(await saved).toBe(false);
    expect(says(store())).toContain('not the one in this window');
    expect(store().text).toBe('One, mine');
    pick.folder = '/b';
    saved = save();
    await screen.findByRole('dialog');
    await press('Find it');
    expect(await saved).toBe(true);
    expect(folders).toEqual({ '/b': { 'main.typ': 'One, mine' }, '/other': { 'main.typ': 'Not this' } });
    expect(store().doc?.root).toBe('/b');
    expect(store().text).toBe('One, mine');
  });

  it('can be saved in a new place', async () => {
    const { folders, store, save } = await open({ '/a': { 'main.typ': 'One', 'pier.png': '' } });
    act(() => store().edit('One, mine'));
    delete folders['/a'];
    // The watch on the folder sees every file go; what is held of them stays.
    await act(() => store().changedOnDisk(['main.typ', 'pier.png']));
    pick.folder = '/new';
    const saved = save();
    await screen.findByRole('dialog');
    await press('Save elsewhere');
    expect(await saved).toBe(true);
    expect(folders).toEqual({ '/new': { 'main.typ': 'One, mine' } });
    expect(says(store())).toContain('pier.png went with the old folder and is not in it.');
  });
});

it('a full disk is said in plain words, and the save can be tried again', async () => {
  const { folders, store, save, fill } = await open({ '/a': { 'main.typ': 'One' } });
  act(() => store().edit('One, mine'));
  fill(true);
  const saved = save();
  await screen.findByText(/because the disk is full/);
  fill(false);
  await press('Try again');
  expect(await saved).toBe(true);
  expect(folders['/a']!['main.typ']).toBe('One, mine');
});

it('the other version gets a name nothing has', () => {
  expect(besideName('chapters/one.typ', [])).toBe('chapters/one (other version).typ');
  expect(besideName('main.typ', ['Main (other version).typ'])).toBe('main (other version 2).typ');
  expect(besideName('a.b/notes', [])).toBe('a.b/notes (other version)');
});
