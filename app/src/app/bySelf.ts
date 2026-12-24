// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Saving by itself (issue #282), for those who ask for it in Preferences: a
// few seconds after the typing stops, and when the window is left or closed.
// It asks nothing. What would need an answer, such as a file that has changed
// elsewhere, stops it, and it says so once. It goes on after the next save by
// hand.

import { useCallback, useEffect, useRef } from 'react';
import type { RefObject } from 'react';

import { shortcut } from '../ui/icons.tsx';
import type { Prefs } from './prefs.ts';

/** How long after the last change. */
export const PAUSE = 3000;

const sentence = (words: string) => (/[.!?]$/.test(words) ? words : `${words}.`);

export function useSavingByItself({ prefs, root, unsaved, texts, busy, write, onLeft, say }: {
  prefs: Prefs;
  root: string | undefined;
  /** A new list each time something unsaved changes. */
  unsaved: string[];
  texts: RefObject<Map<string, { saved: boolean; told?: string }>>;
  /** Another document is on its way, or a save by hand is asking something. */
  busy: boolean;
  /** Writes everything unsaved, or says why not by throwing. */
  write: () => Promise<unknown>;
  /** The window was left and what it holds is saved. */
  onLeft: () => void;
  say: (text: string, tone?: 'neutral', urgent?: boolean) => void;
}) {
  const on = prefs.bySelf;
  const stopped = useRef(false);
  /** Something was saved since the window was last left. */
  const wrote = useRef(false);
  const latest = useRef({ on, busy, write, onLeft, say });
  latest.current = { on, busy, write, onLeft, say };

  /** Saves without a question. True when nothing is left unsaved. */
  const saveQuietly = useCallback(async (): Promise<boolean> => {
    const waiting = () => [...texts.current.values()].filter((t) => !t.saved);
    if (waiting().length === 0) return true;
    const { on, busy, write, say } = latest.current;
    if (!on || busy || stopped.current) return false;
    // The person has been told that this one changed elsewhere, and that saving will ask.
    if (waiting().some((t) => t.told !== undefined)) {
      stopped.current = true;
      return false;
    }
    try {
      await write();
      wrote.current = true;
    } catch (e) {
      if (!stopped.current) say(`Quoin has stopped saving by itself: ${sentence(e instanceof Error ? e.message : String(e))} Press ${shortcut('S')} to choose what to do.`, 'neutral', true);
      stopped.current = true;
    }
    return waiting().length === 0;
  }, [texts]);

  useEffect(() => {
    if (unsaved.length === 0) {
      stopped.current = false;
      return;
    }
    if (!on || busy) return;
    const timer = setTimeout(() => void saveQuietly(), PAUSE);
    return () => clearTimeout(timer);
  }, [unsaved, on, busy, saveQuietly]);
  useEffect(() => void (stopped.current = false), [root, on]);

  useEffect(() => {
    const left = () => {
      if (!latest.current.on) return;
      void saveQuietly().then((all) => {
        if (!all || !wrote.current) return;
        wrote.current = false;
        latest.current.onLeft();
      });
    };
    window.addEventListener('blur', left);
    return () => window.removeEventListener('blur', left);
  }, [saveQuietly]);

  return saveQuietly;
}
