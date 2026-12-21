// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How the person likes to work, kept in this window's storage and applied
// to the page element at once, without a restart (issues #46 and #48).

export type Mode = 'basic' | 'expert';
export type PageColour = 'light' | 'dark';
export type ReadingFont = 'sans' | 'serif' | 'mono';
/** Which dictionary checks spelling, or none (issue #22). */
export type Spelling = 'en-GB' | 'en-US' | 'off';

export interface Prefs {
  /** Null until the person chooses, on first open. */
  mode: Mode | null;
  /** The drawn page: dark ink on light paper unless the person asks. */
  page: PageColour;
  /** The editing view's font, separate from the document's own. */
  reading: ReadingFont;
  /** The editing view's text size in pixels. */
  readingSize: number;
  spelling: Spelling;
}

export const READING_SIZES = [13, 14, 15, 16, 17, 18, 20, 22] as const;

const KEYS = { mode: 'quoin.mode', page: 'quoin.page', reading: 'quoin.reading', readingSize: 'quoin.readingSize', spelling: 'quoin.spelling' } as const;

function get(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    // Private windows may refuse storage; defaults still hold.
    return null;
  }
}

function set(key: string, value: string) {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // As above: the choice holds until the window closes.
  }
}

export function readPrefs(): Prefs {
  const mode = get(KEYS.mode);
  const page = get(KEYS.page);
  const reading = get(KEYS.reading);
  const size = Number(get(KEYS.readingSize));
  const spelling = get(KEYS.spelling);
  return {
    mode: mode === 'basic' || mode === 'expert' ? mode : null,
    page: page === 'dark' ? 'dark' : 'light',
    reading: reading === 'serif' || reading === 'mono' ? reading : 'sans',
    readingSize: (READING_SIZES as readonly number[]).includes(size) ? size : 16,
    spelling: spelling === 'en-US' || spelling === 'off' ? spelling : 'en-GB',
  };
}

export function writePrefs(prefs: Prefs) {
  if (prefs.mode) set(KEYS.mode, prefs.mode);
  set(KEYS.page, prefs.page);
  set(KEYS.reading, prefs.reading);
  set(KEYS.readingSize, String(prefs.readingSize));
  set(KEYS.spelling, prefs.spelling);
}

/** Puts the preferences on the page element, where quoin.css reads them. */
export function applyPrefs(prefs: Prefs, root: HTMLElement = document.documentElement) {
  root.dataset['page'] = prefs.page;
  root.dataset['reading'] = prefs.reading;
  root.dataset['mode'] = prefs.mode ?? 'basic';
  root.style.setProperty('--reading-size', `${prefs.readingSize}px`);
}
