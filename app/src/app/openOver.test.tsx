// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';

import type * as Desktop from '../shell/desktop.ts';
import { App } from './App.tsx';
import { sampleBackend } from './backend.ts';

const shell = vi.hoisted(() => ({ open: (_path: string): void => {}, pending: ['/docs/first'] }));

vi.mock('../shell/desktop.ts', async (original) => ({
  ...(await original<typeof Desktop>()),
  listenToShell: async (on: { open: (path: string) => void }) => {
    shell.open = on.open;
    return () => {};
  },
  takePendingOpens: async () => shell.pending.splice(0),
  recentDocuments: async () => [],
  setWindowUnsaved: async () => {},
}));

it('can still open a document whose question gave way to another’s', async () => {
  localStorage.setItem('quoin.mode', 'expert');
  const backend = sampleBackend();
  const opened: string[] = [];
  render(<App backend={{ ...backend, kind: 'desktop', open: async (path) => (opened.push(path), backend.open(path)) }} />);
  const user = userEvent.setup();
  await user.type(await screen.findByRole('textbox', { name: 'Text of main.typ' }), '!');
  await screen.findByText('Not saved');

  // The question about A is still there when B is opened from the menu.
  act(() => shell.open('/docs/a'));
  await screen.findByRole('dialog', { name: /Save the changes/ });
  act(() => shell.open('/docs/b'));
  await user.click(within(screen.getByRole('dialog', { name: /Save the changes/ })).getByRole('button', { name: 'Cancel' }));
  await waitFor(() => expect(screen.queryByRole('dialog', { name: /Save the changes/ })).toBeNull());
  expect(opened).toEqual(['/docs/first']);

  act(() => shell.open('/docs/a'));
  await user.click(within(await screen.findByRole('dialog', { name: /Save the changes/ })).getByRole('button', { name: 'Don’t save' }));
  await waitFor(() => expect(opened).toEqual(['/docs/first', '/docs/a']));
});

it('asks about a document by the name it goes by in Basic, not by its file', async () => {
  localStorage.setItem('quoin.mode', 'basic');
  shell.pending = ['/docs/first'];
  const backend = sampleBackend();
  render(<App backend={{ ...backend, kind: 'desktop' }} />);
  const user = userEvent.setup();
  await user.type(await screen.findByRole('textbox', { name: 'Text of main.typ' }), '!');
  await screen.findByText('Not saved');
  act(() => shell.open('/docs/a'));
  const ask = await screen.findByRole('dialog', { name: /Save the changes/ });
  expect(ask.textContent).not.toContain('main.typ');
});
