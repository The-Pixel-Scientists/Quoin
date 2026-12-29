// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Which page of the guide is open, and the ones before it to go back to.
// It opens again where it was closed.

import { useCallback, useMemo, useRef, useState } from 'react';

export interface Place {
  page: string;
  /** A heading or a passage on it. */
  at?: string;
  /** What is typed in its search, shown in place of the page. */
  query?: string;
  /** How far down it was read. */
  scroll?: number;
}

export interface Guide {
  shown: boolean;
  place: Place;
  /** Whether there is a page before this one. */
  before: boolean;
  /** Opens the guide, at `place` where one is given. */
  open: (place?: Place) => void;
  /** Goes on to another page. `scroll` is how far down this one was. */
  go: (place: Place, scroll?: number) => void;
  back: () => void;
  search: (query: string) => void;
  close: () => void;
  /** What F1 does: opens it, goes to it, and closes it from inside. */
  toggle: () => void;
}

/** What it opens at the first time. */
const FIRST: Place = { page: 'README' };

export function useGuide(): Guide {
  const [shown, setShown] = useState(false);
  const [places, setPlaces] = useState<readonly Place[]>([FIRST]);
  const from = useRef<Element | null>(null);
  const go = useCallback((place: Place, scroll = 0) => setPlaces((all) => [...all.slice(-50, -1), { ...all.at(-1)!, scroll }, place]), []);
  const open = useCallback(
    (place?: Place) => {
      const on = document.activeElement;
      if (on && !on.closest('[data-part="guide"], [role="dialog"]')) from.current = on;
      setShown(true);
      if (place) go(place);
    },
    [go],
  );
  const back = useCallback(() => setPlaces((all) => (all.length > 1 ? all.slice(0, -1) : all)), []);
  const search = useCallback((query: string) => setPlaces((all) => [...all.slice(0, -1), { ...all.at(-1)!, query }]), []);
  const close = useCallback(() => {
    setShown(false);
    const to = from.current;
    if (to instanceof HTMLElement && to.isConnected) to.focus({ preventScroll: true });
  }, []);
  const toggle = useCallback(() => {
    // A dialog keeps the keyboard, and the guide could not be read behind it.
    if (document.querySelector('[role="dialog"], [role="alertdialog"]')) return;
    const panel = document.querySelector('[data-part="guide"]');
    if (panel?.contains(document.activeElement)) return close();
    open();
    panel?.querySelector('input')?.focus();
  }, [open, close]);
  return useMemo(() => ({ shown, place: places.at(-1)!, before: places.length > 1, open, go, back, search, close, toggle }), [shown, places, open, go, back, search, close, toggle]);
}
