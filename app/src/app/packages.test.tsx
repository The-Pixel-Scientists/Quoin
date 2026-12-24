// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Fetching packages from Typst Universe (issue #190): Quoin asks first, by
// name, and draws the pages again once they are here.

import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, expect, it, vi } from 'vitest';

import { App } from './App.tsx';
import { sampleBackend } from './backend.ts';
import type { Backend } from './backend.ts';

const CETZ = '@preview/cetz:0.4.0';

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('quoin.mode', 'basic');
});

async function setup(fetch: (names: string[]) => Promise<string[]>) {
  let here = false;
  const compile = vi.fn(async () =>
    here ? { diagnostics: [], millis: 1, pages: [] } : { diagnostics: [{ severity: 'error' as const, message: `package not found (searched for ${CETZ})`, file: 'main.typ', range: [0, 5] as [number, number], package: CETZ }], millis: 1 },
  );
  const packages = {
    needed: vi.fn(async () => [CETZ, '@preview/fletcher:0.5.8']),
    fetch: vi.fn(async (names: string[]) => {
      const came = await fetch(names);
      here = true;
      return came;
    }),
  };
  const backend: Backend = { ...sampleBackend(), compile, packages };
  render(<App backend={backend} />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole('button', { name: 'Get the package' }));
  return { packages: { ...packages, compile }, user, dialog: await screen.findByRole('dialog', { name: 'Get packages from Typst Universe?' }) };
}

it('names every package and fetches none without a yes', async () => {
  const { packages, user, dialog } = await setup(async (names) => names);
  expect(within(dialog).getAllByRole('listitem').map((l) => l.textContent)).toEqual([CETZ, '@preview/fletcher:0.5.8']);
  const { violations } = await axe.run(dialog, { rules: { 'color-contrast': { enabled: false } } });
  expect(violations.map((v) => v.id)).toEqual([]);
  await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(packages.fetch).not.toHaveBeenCalled();
});

it('draws the pages again with what came, and says what that was', async () => {
  const { packages, user, dialog } = await setup(async (names) => [...names, '@preview/oxifmt:1.0.0']);
  await user.click(within(dialog).getByRole('button', { name: 'Get packages' }));
  expect(await screen.findByText(`Added ${CETZ}, @preview/fletcher:0.5.8 and @preview/oxifmt:1.0.0.`)).toBeTruthy();
  expect(packages.fetch).toHaveBeenCalledWith([CETZ, '@preview/fletcher:0.5.8']);
  await waitFor(() => expect(screen.queryByRole('button', { name: 'Get the package' })).toBeNull());
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('says why nothing came after the question is closed', async () => {
  let refuse = (_: Error) => {};
  const { user, dialog } = await setup(() => new Promise((_, no) => (refuse = no)));
  await user.click(within(dialog).getByRole('button', { name: 'Get packages' }));
  await user.click(within(dialog).getByRole('button', { name: 'Close' }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  refuse(new Error('Typst Universe cannot be reached.'));
  expect(await screen.findByText('Typst Universe cannot be reached.')).toBeTruthy();
});

it('draws the pages with those that came when another did not, and asks for the rest', async () => {
  const { packages, user, dialog } = await setup(async () => {
    throw new Error('Typst Universe has no @preview/fletcher:0.5.8.');
  });
  packages.needed.mockResolvedValue(['@preview/fletcher:0.5.8']);
  const drawn = packages.compile.mock.calls.length;
  await user.click(within(dialog).getByRole('button', { name: 'Get packages' }));
  await within(dialog).findByRole('alert');
  await waitFor(() => expect(within(dialog).getAllByRole('listitem').map((l) => l.textContent)).toEqual(['@preview/fletcher:0.5.8']));
  await waitFor(() => expect(packages.compile.mock.calls.length).toBeGreaterThan(drawn));
});

it('says why nothing came, and lets the person try again', async () => {
  let tries = 0;
  const { user, dialog } = await setup(async (names) => {
    if (tries++ === 0) throw new Error('Typst Universe cannot be reached.');
    return names;
  });
  await user.click(within(dialog).getByRole('button', { name: 'Get packages' }));
  expect((await within(dialog).findByRole('alert')).textContent).toBe('Typst Universe cannot be reached.');
  await user.click(within(dialog).getByRole('button', { name: 'Get packages' }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
});
