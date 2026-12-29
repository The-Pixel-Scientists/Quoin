// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A template's look (issue #32): `template/look.toml` holds its colours,
// fonts, margins and grid, and the template's Typst reads it. The template
// editor changes one value at a time here and leaves the rest of the file,
// comments and unknown keys included, as it was.

import { parse } from 'smol-toml';

export const LOOK_FILE = 'template/look.toml';

export type LookValue = string | number | boolean;
export type Look = Record<string, Record<string, LookValue>>;

/** The tables of a look file, or null when it cannot be read. */
export function readLook(text: string): Look | null {
  let all: Record<string, unknown>;
  try {
    all = parse(text);
  } catch {
    return null;
  }
  const out: Look = {};
  for (const [name, table] of Object.entries(all)) {
    if (typeof table !== 'object' || table === null || Array.isArray(table)) continue;
    const known = Object.entries(table).filter((e): e is [string, LookValue] => ['string', 'number', 'boolean'].includes(typeof e[1]));
    out[name] = Object.fromEntries(known);
  }
  return out;
}

function written(value: LookValue): string {
  if (typeof value === 'string') return JSON.stringify(value);
  // 0.1 + 0.2 is not worth writing out in full.
  return typeof value === 'number' ? String(Number(value.toFixed(4))) : String(value);
}

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/** A `[table]` line, with its name. */
const TABLE = /^\s*\[\s*([\w-]+)\s*\]\s*(?:#.*)?\r?$/;
/** A `key = value` line: up to the value, the key alone, the value, the rest. */
const ENTRY = /^(\s*([\w-]+)\s*=\s*)("(?:[^"\\]|\\.)*"|'[^']*'|[^\s#"']+)([^\n]*)$/;

/**
 * `text` with `key` of `[table]` set to `value`, or null when the file is
 * written in a way this cannot change safely. Only that value changes: the
 * answer is read back and compared before it is given.
 */
export function setLook(text: string, table: string, key: string, value: LookValue): string | null {
  const lines = text.split('\n');
  const header = lines.findIndex((l) => TABLE.exec(l)?.[1] === table);
  if (header < 0) return null;
  const next = lines.findIndex((l, i) => i > header && /^\s*\[/.test(l));
  const end = next < 0 ? lines.length : next;
  let at = -1;
  for (let i = header + 1; i < end; i++) if (ENTRY.exec(lines[i]!)?.[2] === key) at = i;
  if (at >= 0) {
    lines[at] = lines[at]!.replace(ENTRY, (_all, before: string, _key: string, _old: string, after: string) => `${before}${written(value)}${after}`);
  } else {
    let last = end - 1;
    while (last > header && !lines[last]!.trim()) last--;
    lines.splice(last + 1, 0, `${key} = ${written(value)}${lines[header]!.endsWith('\r') ? '\r' : ''}`);
  }
  const out = lines.join('\n');
  try {
    const want = parse(text) as Record<string, Record<string, unknown>>;
    want[table] = { ...want[table], [key]: typeof value === 'number' ? Number(value.toFixed(4)) : value };
    const got = parse(out) as Record<string, Record<string, unknown>>;
    return Object.keys(want).length === Object.keys(got).length && Object.keys(want).every((k) => same(sorted(want[k]), sorted(got[k]))) ? out : null;
  } catch {
    return null;
  }
}

const sorted = (v: unknown) => (typeof v === 'object' && v !== null && !Array.isArray(v) ? Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1)) : v);

/** A colour as `#rrggbb` in lower case, from `#abc`, `ABCDEF` and the like; null for anything else. */
export function cleanColour(text: string): string | null {
  const t = text.trim().replace(/^#/, '').toLowerCase();
  if (/^[0-9a-f]{6}$/.test(t)) return `#${t}`;
  return /^[0-9a-f]{3}$/.test(t) ? `#${[...t].map((c) => c + c).join('')}` : null;
}

function luminance(colour: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(colour.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG's contrast ratio between two `#rrggbb` colours. */
export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m) as [number, number];
  return (x + 0.05) / (y + 0.05);
}

/** Whether white words are easier to read on a `#rrggbb` colour than black ones. */
export const isDark = (colour: string): boolean => contrast('#ffffff', colour) > contrast('#000000', colour);

/** The colours a look file has, and what people call them. */
export const LOOK_COLOURS = [
  ['text', 'Text'],
  ['headings', 'Headings'],
  // Only a template made from a Word file has these (issue #312).
  ['heading-2', 'Second level of heading'],
  ['heading-3', 'Third level of heading'],
  ['heading-4', 'Fourth level of heading'],
  ['accent', 'Links and highlights'],
  ['tint', 'Panels'],
  ['rule', 'Thin lines'],
] as const;

/** What WCAG AA asks of text. */
export const READABLE = 4.5;

/** Why `colours[name]` is hard to read, for the colours words are set in; null when it is fine. */
export function hardToRead(colours: Record<string, LookValue>, name: string): string | null {
  if (['tint', 'rule'].includes(name)) return null;
  const ink = cleanColour(String(colours[name] ?? ''));
  if (!ink) return null;
  const tint = cleanColour(String(colours['tint'] ?? ''));
  const behind: [string, string][] = [['white paper', '#ffffff'], ...(tint ? [['the panel colour', tint] as [string, string]] : [])];
  for (const [what, colour] of behind) {
    const ratio = contrast(ink, colour);
    // Rounded down, so 4.49 never reads as 4.5.
    if (ratio < READABLE) return `Hard to read on ${what}: ${(Math.floor(ratio * 10) / 10).toFixed(1)} to 1, and text needs ${READABLE} to 1.`;
  }
  return null;
}
