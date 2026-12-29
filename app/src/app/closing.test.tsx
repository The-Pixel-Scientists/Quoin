// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How a window closes when Quoin saves by itself (issue #282).

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';

import type * as Desktop from '../shell/desktop.ts';
import { App } from './App.tsx';
import type { Backend } from './backend.ts';
import { sampleBackend } from './backend.ts';
import { COMMENTS_FILE } from '../comments/comments.ts';
import { NotSaved } from './notSaved.ts';

type ShellEvents = Parameters<typeof Desktop.listenToShell>[0];

const shell = vi.hoisted(() => ({ on: null as ShellEvents | null, did: [] as string[], unsaved: false, pending: [] as string[] }));

vi.mock('../shell/desktop.ts', async (original) => ({
  ...(await original<typeof Desktop>()),
  listenToShell: async (on: ShellEvents) => ((shell.on = on), () => {}),
  takePendingOpens: async () => shell.pending.splice(0),
  recentDocuments: async () => [],
  setWindowUnsaved: async (unsaved: boolean) => void (shell.unsaved = unsaved),
  closeWindow: async (quitting: boolean) => void shell.did.push(quitting ? 'quit' : 'close'),
}));

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('quoin.mode', 'expert');
  shell.did = [];
  shell.pending = ['/docs/report'];
  shell.unsaved = false;
});

/** A document with a change that is not saved, whose versions follow every save. */
async function changed(bySelf: boolean, trouble?: NotSaved, comments: string | null = null) {
  localStorage.setItem('quoin.saveByItself', bySelf ? 'on' : 'off');
  const sample = sampleBackend();
  const versions: Partial<NonNullable<Backend['versions']>> = {
    status: async () => ({ kept: 'yes', onSave: true }) as Awaited<ReturnType<NonNullable<Backend['versions']>['status']>>,
    save: async () => {
      // The window must still be there when it has been written.
      await new Promise((done) => setTimeout(done, 20));
      shell.did.push('version');
      return null;
    },
  };
  const backend: Backend = {
    ...sample,
    kind: 'desktop',
    open: async (path) => ({ root: path, main: 'main.typ', name: 'report', files: ['main.typ'] }),
    read: async () => 'Saved',
    readIfThere: async () => {
      // Slow once the document is being saved, when nothing may overtake it.
      if (shell.did.length > 0) await new Promise((done) => setTimeout(done, 20));
      return comments;
    },
    write: async (file) => {
      if (trouble) throw trouble;
      shell.did.push(file === COMMENTS_FILE ? 'comments' : 'write');
    },
    setSource: async () => {},
    compile: async () => ({ diagnostics: [], millis: 1 }),
    versions: versions as NonNullable<Backend['versions']>,
  };
  render(<App backend={backend} />);
  const page = await screen.findByRole('textbox', { name: 'Text of main.typ' });
  // Changes are followed for the comments that have been read.
  if (comments) await screen.findByText(/^1 comment/);
  fireEvent.change(page, { target: { value: 'Changed' } });
  await waitFor(() => expect(shell.unsaved).toBe(true));
}

const ask = (quitting: boolean) => act(async () => shell.on!.closeRequested!(quitting));

it('saves, keeps the version, and only then closes', async () => {
  await changed(true);
  await ask(false);
  await waitFor(() => expect(shell.did).toEqual(['write', 'version', 'close']));
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('keeps the place of a comment whose words have changed before it closes', async () => {
  const thread = { id: 'c-1', file: 'main.typ', quote: 'Saved', prefix: '', suffix: '', near: 0, messages: [{ author: 'Ann', at: '', text: 'Is it?' }] };
  await changed(true, undefined, JSON.stringify({ format: 1, threads: [thread] }));
  await ask(false);
  await waitFor(() => expect(shell.did).toEqual(['write', 'comments', 'version', 'close']));
});

it('asks when it could not save, and stays open', async () => {
  await changed(true, new NotSaved('the disk is full', 'disk'));
  await ask(true);
  expect(await screen.findByRole('dialog', { name: /save/i })).toBeTruthy();
  expect(shell.did).toEqual([]);
});

it('asks as it always did for those who save by hand', async () => {
  await changed(false);
  await ask(false);
  expect(await screen.findByRole('dialog', { name: /save/i })).toBeTruthy();
  expect(shell.did).toEqual([]);
});

it('is held for a version of what was saved by itself', async () => {
  await changed(true);
  await waitFor(() => expect(shell.did).toEqual(['write']), { timeout: 5000 });
  expect(shell.unsaved).toBe(true);
  await ask(false);
  await waitFor(() => expect(shell.did).toEqual(['write', 'version', 'close']));
});
