// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it, vi } from 'vitest';

import { listenToShell } from './desktop.ts';

const own = vi.hoisted(() => new Map<string, (e: { payload: unknown }) => void>());
vi.mock('@tauri-apps/api/webviewWindow', () => ({
  getCurrentWebviewWindow: () => ({
    listen: async (event: string, then: (e: { payload: unknown }) => void) => {
      own.set(event, then);
      return () => own.delete(event);
    },
  }),
}));
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (event: string) => {
    throw new Error(`${event} would be heard from every window`);
  },
}));

describe('what the shell says', () => {
  it('is heard by the window it is said to and no other', async () => {
    const heard: string[] = [];
    const stop = await listenToShell({
      open: (path) => heard.push(`open ${path}`),
      create: () => {},
      saveAs: () => {},
      pending: () => {},
      menu: (action) => heard.push(action),
      changed: () => {},
      closeRequested: (quitting) => heard.push(`close ${quitting}`),
    });
    expect([...own.keys()].sort()).toEqual(['document://changed', 'file://new', 'file://open', 'file://pending', 'file://save-as', 'menu', 'window://close-requested']);
    own.get('menu')!({ payload: { action: 'save' } });
    own.get('file://open')!({ payload: { path: '/a' } });
    own.get('window://close-requested')!({ payload: { quitting: false } });
    expect(heard).toEqual(['save', 'open /a', 'close false']);
    stop();
    expect(own.size).toBe(0);
  });
});
