// SPDX-License-Identifier: AGPL-3.0-or-later

import { renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { MOST_SHOWINGS, QUIET_MS, dismissHint, hintAfterClick, learnt, reloadHints, useHint } from './hints.ts';
import { SHORTCUTS, keysFor, shortcutGroups } from '../shell/shortcuts.ts';
import type { ShortcutCommand } from '../shell/shortcuts.ts';

const click = { detail: 1 };
const shown = () => renderHook(() => useHint()).result.current;

describe('shortcut hints (issue #44)', () => {
  beforeEach(() => {
    localStorage.clear();
    reloadHints();
  });
  afterEach(() => dismissHint());

  it('hints after a click, but not after a key press on the button', () => {
    hintAfterClick('save', { detail: 0 }, 0);
    expect(shown()).toBeNull();
    hintAfterClick('save', click, 0);
    expect(shown()?.does).toBe('save');
  });

  it('waits ten minutes before the same hint again', () => {
    hintAfterClick('open', click, 0);
    dismissHint();
    hintAfterClick('open', click, QUIET_MS - 1);
    expect(shown()).toBeNull();
    hintAfterClick('open', click, QUIET_MS);
    expect(shown()?.command).toBe('open');
  });

  it('stops after a few showings, and for good once the shortcut is used', () => {
    for (let i = 0; i < MOST_SHOWINGS; i++) hintAfterClick('find', click, i * QUIET_MS);
    dismissHint();
    hintAfterClick('find', click, 99 * QUIET_MS);
    expect(shown()).toBeNull();
    learnt('focus');
    reloadHints();
    hintAfterClick('focus', click, 0);
    expect(shown()).toBeNull();
  });
});

describe('one list of shortcuts', () => {
  it('lists every shortcut in the shortcuts dialog, on the desktop and in a browser', () => {
    for (const desktop of [true, false]) {
      const listed = shortcutGroups(desktop).flatMap((g) => g.shortcuts.map((s) => s.does));
      for (const [id, s] of Object.entries(SHORTCUTS)) {
        const here = keysFor(id, desktop) !== undefined;
        expect(listed.includes(s.does), `${id} on ${desktop ? 'desktop' : 'browser'}`).toBe(here);
      }
    }
  });

  it('gives no two commands the same keys', () => {
    const keys = (Object.keys(SHORTCUTS) as ShortcutCommand[]).map((c) => SHORTCUTS[c].keys.join('+'));
    expect(new Set(keys).size).toBe(keys.length);
  });
});
