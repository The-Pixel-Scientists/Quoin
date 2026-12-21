// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Shortcuts you learn as you go (docs/INTERFACE-PRINCIPLES.md, principle 3):
// when the person takes the slower route, clicking a button that has a
// shortcut, a quiet line names the shortcut. It never takes focus and fades
// on its own (principle 8). A command stops hinting once its shortcut has
// been used, after a few showings, and never more than once in ten minutes.
// The person can turn hints off in Preferences. Our other desktop apps
// share this behaviour.

import { useSyncExternalStore } from 'react';
import type { MouseEvent } from 'react';

import { SHORTCUTS, keysOf } from '../shell/shortcuts.ts';
import type { ShortcutCommand } from '../shell/shortcuts.ts';

/** How often each command may hint: then the person has seen it enough. */
export const MOST_SHOWINGS = 5;
export const QUIET_MS = 10 * 60 * 1000;
/** How long a hint stays before it fades. */
export const HINT_MS = 6000;

const KEY = 'quoin.hints';

interface Kept {
  off?: boolean;
  learnt?: ShortcutCommand[];
  shown?: Partial<Record<ShortcutCommand, number>>;
}

export interface Hint {
  command: ShortcutCommand;
  keys: string[];
  does: string;
  /** Changes with every showing, so the same hint shown again starts afresh. */
  at: number;
}

const listeners = new Set<() => void>();
const lastShown = new Map<ShortcutCommand, number>();
let current: Hint | null = null;
let kept: Kept = load();
let fade: ReturnType<typeof setTimeout> | undefined;

function load(): Kept {
  try {
    const value = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Kept;
    return value && typeof value === 'object' ? value : {};
  } catch {
    return {};
  }
}

function keep() {
  try {
    localStorage.setItem(KEY, JSON.stringify(kept));
  } catch {
    // Kept for this session only.
  }
}

function tell() {
  for (const listener of listeners) listener();
}

/** Call from a button's onClick. Keyboard presses (event.detail 0) never hint. */
export function hintAfterClick(command: ShortcutCommand, event?: Pick<MouseEvent, 'detail'>, now = Date.now()) {
  if (event && event.detail === 0) return;
  if (kept.off || kept.learnt?.includes(command)) return;
  const shown = kept.shown?.[command] ?? 0;
  if (shown >= MOST_SHOWINGS) return;
  const last = lastShown.get(command);
  if (last !== undefined && now - last < QUIET_MS) return;
  lastShown.set(command, now);
  kept = { ...kept, shown: { ...kept.shown, [command]: shown + 1 } };
  keep();
  const { does } = SHORTCUTS[command];
  const keys = keysOf(command);
  current = { command, keys, does: does.charAt(0).toLowerCase() + does.slice(1), at: now };
  clearTimeout(fade);
  fade = setTimeout(dismissHint, HINT_MS);
  tell();
}

/** Call when the person uses the shortcut itself: that command hints no more. */
export function learnt(command: ShortcutCommand) {
  if (current?.command === command) dismissHint();
  if (kept.learnt?.includes(command)) return;
  kept = { ...kept, learnt: [...(kept.learnt ?? []), command] };
  keep();
}

export function dismissHint() {
  clearTimeout(fade);
  if (!current) return;
  current = null;
  tell();
}

export function setHintsOn(on: boolean) {
  kept = { ...kept, off: !on };
  keep();
  if (!on) dismissHint();
  tell();
}

/** Reads the kept settings again, as after storage was cleared in a test. */
export function reloadHints() {
  kept = load();
  lastShown.clear();
  dismissHint();
  tell();
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

export const useHint = () => useSyncExternalStore(subscribe, () => current);
export const useHintsOn = () => useSyncExternalStore(subscribe, () => !kept.off);
