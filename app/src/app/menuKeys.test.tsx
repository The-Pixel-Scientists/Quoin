// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';

import type * as Icons from '../ui/icons.tsx';
import type * as Desktop from '../shell/desktop.ts';
import { App } from './App.tsx';
import { sampleBackend } from './backend.ts';

const shell = vi.hoisted(() => ({ windows: true, pressed: [] as string[] }));

vi.mock('../ui/icons.tsx', async (original) => ({
  ...(await original<typeof Icons>()),
  get isWindows() {
    return shell.windows;
  },
}));
vi.mock('../shell/desktop.ts', async (original) => ({
  ...(await original<typeof Desktop>()),
  pressMenuKey: async (id: string) => void shell.pressed.push(id),
  listenToShell: async () => () => {},
  takePendingOpens: async () => [],
  recentDocuments: async () => [],
  setWindowUnsaved: async () => {},
}));

const ctrl = (key: string, code: string, more: KeyboardEventInit = {}) => fireEvent.keyDown(document.activeElement ?? document.body, { key, code, ctrlKey: true, ...more });

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('quoin.mode', 'basic');
  shell.windows = true;
  shell.pressed = [];
});

it('hands the menus’ keys to the menus on Windows, where they never hear them (issue #177)', async () => {
  render(<App backend={{ ...sampleBackend(), kind: 'desktop' }} />);
  await screen.findAllByRole('button', { name: /New document/ });
  expect(ctrl('s', 'KeyS')).toBe(false); // kept from the page and the browser
  ctrl('N', 'KeyN', { shiftKey: true });
  ctrl('/', 'Slash');
  ctrl(',', 'Comma');
  ctrl('w', 'KeyW');
  expect(shell.pressed).toEqual(['save', 'new-window', 'shortcuts', 'preferences', 'close-window']);
  // A key held down chooses its item once, and other keys stay the page's.
  ctrl('s', 'KeyS', { repeat: true });
  ctrl('s', 'KeyS', { altKey: true });
  ctrl('b', 'KeyB');
  expect(shell.pressed).toHaveLength(5);
});

it('leaves them to the menus elsewhere', async () => {
  shell.windows = false;
  render(<App backend={{ ...sampleBackend(), kind: 'desktop' }} />);
  await screen.findAllByRole('button', { name: /New document/ });
  expect(ctrl('s', 'KeyS')).toBe(true);
  expect(shell.pressed).toEqual([]);
});
