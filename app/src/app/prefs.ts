// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How the person likes to work, kept in this window's storage and applied
// to the page element at once, without a restart (issues #46 and #48).

import type { Swap } from '../editor/visual/model.ts';

export type Mode = 'basic' | 'expert';
export type PageColour = 'light' | 'dark';
export type ReadingFont = 'sans' | 'serif' | 'mono';
/** Which dictionary checks spelling, or none (issue #22). */
export type Spelling = 'en-GB' | 'en-US' | 'off';

/** Who looks for slips of grammar, if anyone (issue #288). */
export type Grammar = 'off' | 'own' | 'languagetool';
/** Where LanguageTool's own server is, unless the person says otherwise. */
export const LANGUAGETOOL = 'http://localhost:8081';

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
  grammar: Grammar;
  /** The address of LanguageTool on this computer. */
  languagetool: string;
  /** The name put on comments (issue #28); empty until the person gives one. */
  author: string;
  /** What a new document starts from: a starter or template id (issue #42). */
  template: string;
  /** Quoin saves a few seconds after the typing stops (issue #282). */
  bySelf: boolean;
  /** What a few letters become as they are typed (issue #510). */
  swaps: Swap[];
}

/** The most of them, and the most letters on each side. */
export const SWAPS = { most: 300, typed: 40, becomes: 400 };

/** Those that can work: something on both sides, and what is typed is one word. */
export function cleanSwaps(raw: unknown): Swap[] {
  if (!Array.isArray(raw)) return [];
  const line = (s: unknown, most: number) => (typeof s === 'string' ? s.replace(/\s+/g, ' ').trim().slice(0, most) : '');
  const all = raw.map((s: Partial<Swap> | null) => ({ typed: line(s?.typed, SWAPS.typed), becomes: line(s?.becomes, SWAPS.becomes) }));
  return all.filter((s, i) => s.typed && s.becomes && s.typed !== s.becomes && !s.typed.includes(' ') && all.findIndex((o) => o.typed === s.typed) === i).slice(0, SWAPS.most);
}

export const READING_SIZES = [13, 14, 15, 16, 17, 18, 20, 22, 25, 28, 32, 40] as const;
/** The size they start at. */
export const READING_SIZE = 16;

const KEYS = { mode: 'quoin.mode', page: 'quoin.page', reading: 'quoin.reading', readingSize: 'quoin.readingSize', spelling: 'quoin.spelling', grammar: 'quoin.grammar', languagetool: 'quoin.languagetool', author: 'quoin.author', template: 'quoin.template', bySelf: 'quoin.saveByItself', swaps: 'quoin.swaps' } as const;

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

/** A starter or template id as the shell makes them: letters, digits and dashes. */
export function cleanTemplateId(raw: unknown): string | undefined {
  return typeof raw === 'string' && /^[A-Za-z0-9-]{1,80}$/.test(raw) ? raw : undefined;
}

function readSwaps(): Swap[] {
  try {
    return cleanSwaps(JSON.parse(get(KEYS.swaps) ?? '[]'));
  } catch {
    return [];
  }
}

export function readPrefs(): Prefs {
  const mode = get(KEYS.mode);
  const page = get(KEYS.page);
  const reading = get(KEYS.reading);
  const size = Number(get(KEYS.readingSize));
  const spelling = get(KEYS.spelling);
  const grammar = get(KEYS.grammar);
  return {
    mode: mode === 'basic' || mode === 'expert' ? mode : null,
    page: page === 'dark' ? 'dark' : 'light',
    reading: reading === 'serif' || reading === 'mono' ? reading : 'sans',
    readingSize: (READING_SIZES as readonly number[]).includes(size) ? size : READING_SIZE,
    spelling: spelling === 'en-US' || spelling === 'off' ? spelling : 'en-GB',
    grammar: grammar === 'own' || grammar === 'languagetool' ? grammar : 'off',
    languagetool: (get(KEYS.languagetool) ?? LANGUAGETOOL).slice(0, 200),
    author: (get(KEYS.author) ?? '').slice(0, 80),
    template: cleanTemplateId(get(KEYS.template)) ?? 'plain',
    bySelf: get(KEYS.bySelf) === 'on',
    swaps: readSwaps(),
  };
}

export function writePrefs(prefs: Prefs) {
  if (prefs.mode) set(KEYS.mode, prefs.mode);
  set(KEYS.page, prefs.page);
  set(KEYS.reading, prefs.reading);
  set(KEYS.readingSize, String(prefs.readingSize));
  set(KEYS.spelling, prefs.spelling);
  set(KEYS.grammar, prefs.grammar);
  set(KEYS.languagetool, prefs.languagetool);
  set(KEYS.author, prefs.author);
  set(KEYS.template, prefs.template);
  set(KEYS.bySelf, prefs.bySelf ? 'on' : 'off');
  set(KEYS.swaps, JSON.stringify(prefs.swaps));
}

/** Puts the preferences on the page element, where quoin.css reads them. */
export function applyPrefs(prefs: Prefs, root: HTMLElement = document.documentElement) {
  root.dataset['page'] = prefs.page;
  root.dataset['reading'] = prefs.reading;
  root.dataset['mode'] = prefs.mode ?? 'basic';
  root.style.setProperty('--reading-size', `${prefs.readingSize}px`);
}
