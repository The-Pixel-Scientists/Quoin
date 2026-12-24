// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { sampleBackend } from '../app/backend.ts';
import type { Backend, NewVersion, UpdateLink, UpdateStatus } from '../app/backend.ts';
import { StoreProvider } from '../app/store.tsx';
import { LicencesDialog } from './LicencesDialog.tsx';
import { Toasts } from './Toasts.tsx';
import { UpdateDialog, UpdateSettings, useUpdateNotice } from './updates.tsx';

const NEW: NewVersion = { version: '0.2.0', notes: null, date: null };
const status = (more: Partial<UpdateStatus> = {}): UpdateStatus => ({ enabled: true, decided: 'on', currentVersion: '0.1.0', installs: true, ...more });

function shell(more: Partial<UpdateLink> = {}, now = status()) {
  let found: (v: NewVersion) => void = () => undefined;
  const link: UpdateLink = {
    status: async () => now,
    setChecks: async (enabled) => status({ enabled, decided: enabled ? 'on' : 'user' }),
    check: async () => NEW,
    install: vi.fn(async () => undefined),
    onFound: async (then) => {
      found = then;
      return () => undefined;
    },
    ...more,
  };
  const backend: Backend = { ...sampleBackend(), updates: link };
  return { backend, link, find: () => act(async () => found(NEW)) };
}

function App() {
  const [open, setOpen] = useState(false);
  useUpdateNotice(() => setOpen(true));
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Check for updates
      </button>
      <UpdateDialog open={open} onClose={() => setOpen(false)} />
      <Toasts />
    </>
  );
}
const start = (backend: Backend) =>
  render(
    <StoreProvider backend={backend}>
      <App />
    </StoreProvider>,
  );
const dialog = () => screen.getByRole('dialog');

beforeEach(() => localStorage.clear());

describe('updates (issue #35)', () => {
  it('says once that there is a new version, and installs only when told to', async () => {
    const user = userEvent.setup();
    const s = shell();
    start(s.backend);
    await waitFor(() => expect(screen.getByRole('button', { name: 'Check for updates' })).toBeTruthy());
    await s.find();
    await user.click(await screen.findByRole('button', { name: 'See it' }));
    await screen.findByRole('dialog', { name: 'Quoin 0.2.0 is out' });
    expect(dialog().textContent).toContain('You have Quoin 0.1.0. Installing the new one closes Quoin');
    expect(s.link.install).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Install and restart' }));
    expect(s.link.install).toHaveBeenCalledOnce();
    // It answered, so Quoin did not restart: there was writing to save.
    await waitFor(() => expect(dialog().textContent).toContain('You get the new version the next time you open it.'));
    expect(screen.queryByRole('button', { name: 'Install and restart' })).toBeNull();
  });

  it('stays open and says why when it could not install', async () => {
    const user = userEvent.setup();
    const s = shell({ install: () => Promise.reject('Some of your writing is not saved yet.') });
    start(s.backend);
    await user.click(screen.getByRole('button', { name: 'Check for updates' }));
    await user.click(await screen.findByRole('button', { name: 'Install and restart' }));
    expect((await screen.findByText('Some of your writing is not saved yet.')).getAttribute('role')).toBe('alert');
    expect(screen.getByRole('button', { name: 'Install and restart' }).getAttribute('aria-disabled')).toBeNull();
  });

  it.each([
    ['the newest is here', { check: async () => null }, {}, 'That is the newest version.'],
    ['nothing answers', { check: () => Promise.reject('Quoin could not reach the place its updates come from.') }, {}, 'could not reach'],
    ['the package manager has it', {}, { installs: false }, 'Download the new one from github.com'],
    ['an organisation decides', {}, { decided: 'policy', enabled: false }, 'Your organisation manages updates'],
    ['it was built from source', {}, { decided: 'unavailable', enabled: false }, 'built from source'],
  ] as [string, Partial<UpdateLink>, Partial<UpdateStatus>, string][])('says so when %s', async (_, link, now, words) => {
    const user = userEvent.setup();
    start(shell(link, status(now)).backend);
    await user.click(screen.getByRole('button', { name: 'Check for updates' }));
    await waitFor(() => expect(dialog().textContent).toContain(words));
    expect(screen.queryByRole('button', { name: 'Install and restart' })).toBeNull();
  });

  it('has a switch in Preferences, or says who decides', async () => {
    const user = userEvent.setup();
    const s = shell();
    const { unmount } = render(<StoreProvider backend={s.backend}><UpdateSettings /></StoreProvider>);
    const box = (await screen.findByRole('checkbox', { name: /Look for a new version/ })) as HTMLInputElement;
    expect(box.checked).toBe(true);
    await user.click(box);
    await waitFor(() => expect(box.checked).toBe(false));
    unmount();
    render(<StoreProvider backend={shell({}, status({ decided: 'policy' })).backend}><UpdateSettings /></StoreProvider>);
    await screen.findByText(/Your organisation manages updates/);
    expect(screen.queryByRole('checkbox')).toBeNull();
  });
});

describe('licences', () => {
  it('are in a box the keyboard can scroll', async () => {
    const backend: Backend = { ...sampleBackend(), licences: async () => 'typst 0.15.1 (Apache-2.0)' };
    render(<StoreProvider backend={backend}><LicencesDialog open onClose={() => undefined} /></StoreProvider>);
    await screen.findByText('typst 0.15.1 (Apache-2.0)');
    const box = screen.getByRole('region', { name: 'Licence texts' });
    expect(box.tabIndex).toBe(0);
    expect(document.activeElement).toBe(box);
  });
});
