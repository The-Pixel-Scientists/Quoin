// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Comments (issue #28) live beside the source, in .quoin/comments.json, so
// the Typst stays clean and anyone can read or merge them with git. Each
// thread is anchored by the text it is on and a little either side, as the
// W3C web annotation "text quote" selector does, plus where it last was.
// Edits around the text, in Quoin or anywhere else, leave the quote to find
// again; a thread whose text has gone is kept and shown as detached.
//
// Positions here are UTF-16 indices into the file's text. The sidecar keeps
// no positions people would have to fix by hand: `near` is only a hint.

import type { Remark } from '../app/backend.ts';
import { byteOffset } from '../editor/SourceEditor.tsx';

/** The file's place in the document folder. */
export const COMMENTS_FILE = '.quoin/comments.json';

export const FORMAT = 1;

/** Characters either side kept to tell two copies of the same words apart. */
const CONTEXT = 32;

export interface CommentMessage {
  author: string;
  text: string;
  /** When it was written, as an ISO 8601 time. */
  at: string;
}

export interface CommentThread {
  id: string;
  /** The document file it is in, relative to the folder. */
  file: string;
  quote: string;
  prefix: string;
  suffix: string;
  /** Where the quote last began, to choose between copies. */
  near: number;
  resolved?: boolean;
  messages: CommentMessage[];
}

export interface Selector {
  quote: string;
  prefix: string;
  suffix: string;
  near: number;
}

/** The selector for text[from, to). */
export function selectorFor(text: string, from: number, to: number): Selector {
  return { quote: text.slice(from, to), prefix: text.slice(Math.max(0, from - CONTEXT), from), suffix: text.slice(to, to + CONTEXT), near: from };
}

/** How many characters match, reading back from the end of each. */
function backMatch(a: string, b: string): number {
  let n = 0;
  while (n < a.length && n < b.length && a[a.length - 1 - n] === b[b.length - 1 - n]) n++;
  return n;
}

function frontMatch(a: string, b: string): number {
  let n = 0;
  while (n < a.length && n < b.length && a[n] === b[n]) n++;
  return n;
}

/** Characters that must match on each side, and in all, before words that have changed count as the same place. */
const LEAST_SIDE = 8;
const LEAST_BOTH = 24;

/** Every place `part` begins in `text`. */
function places(text: string, part: string): number[] {
  const out: number[] = [];
  for (let at = text.indexOf(part); at !== -1; at = text.indexOf(part, at + 1)) out.push(at);
  return out;
}

/**
 * Where the quote was, when its words have been changed and what is around
 * them has not: whatever now stands between the two.
 */
function changed(text: string, s: Selector): { from: number; to: number; score: number } | null {
  // A side cut short was the start or the end of the file, and says too little anywhere else.
  const starts = s.prefix.length < LEAST_SIDE ? (text.startsWith(s.prefix) ? [s.prefix.length] : []) : places(text, s.prefix.slice(-LEAST_SIDE)).map((at) => at + LEAST_SIDE);
  const ends = s.suffix.length < LEAST_SIDE ? (text.endsWith(s.suffix) ? [text.length - s.suffix.length] : []) : places(text, s.suffix.slice(0, LEAST_SIDE));
  let best: { from: number; to: number; score: number } | null = null;
  for (const from of starts) {
    for (const to of ends) {
      if (to <= from || to - from > 2 * s.quote.length + 120) continue;
      const score = backMatch(text.slice(Math.max(0, from - CONTEXT), from), s.prefix) + frontMatch(text.slice(to, to + CONTEXT), s.suffix);
      const between = text.slice(from, to);
      if (score < LEAST_BOTH || !between.trim() || (/\n\s*\n/.test(between) && !/\n\s*\n/.test(s.quote))) continue;
      if (!best || score > best.score || (score === best.score && Math.abs(from - s.near) < Math.abs(best.from - s.near))) best = { from, to, score };
    }
  }
  return best;
}

/**
 * Where the selector's quote is now: the copy whose surroundings match best,
 * and of equals the one nearest where it was. When its words were changed,
 * it is what stands in their place. Null when they have gone.
 */
export function anchor(text: string, s: Selector): { from: number; to: number } | null {
  if (!s.quote) return null;
  let best: { at: number; score: number; distance: number } | null = null;
  for (let at = text.indexOf(s.quote); at !== -1; at = text.indexOf(s.quote, at + 1)) {
    const score = backMatch(text.slice(Math.max(0, at - CONTEXT), at), s.prefix) + frontMatch(text.slice(at + s.quote.length, at + s.quote.length + CONTEXT), s.suffix);
    const distance = Math.abs(at - s.near);
    if (!best || score > best.score || (score === best.score && distance < best.distance)) best = { at, score, distance };
  }
  if (!best || best.score < CONTEXT) {
    // The same words somewhere else are not the ones it was on.
    const now = changed(text, s);
    if (now && (!best || now.score >= best.score + CONTEXT / 2)) return { from: now.from, to: now.to };
  }
  return best ? { from: best.at, to: best.at + s.quote.length } : null;
}

/**
 * Follows a stretch of `was` into `now`, through the one stretch that
 * differs; null when nothing is left of it. With `grows`, what is typed
 * straight after it is part of it, as when its words are typed anew.
 */
export function changeBetween(was: string, now: string): (at: { from: number; to: number }, grows?: boolean) => { from: number; to: number } | null {
  const start = frontMatch(was, now);
  const end = Math.min(backMatch(was, now), Math.min(was.length, now.length) - start);
  const [oldEnd, newEnd] = [was.length - end, now.length - end];
  return ({ from, to }, grows = false) => {
    // Typing " on" before " the" looks the same as typing "on " after its space.
    const slid = start - to;
    if (grows && slid > 0 && start === oldEnd && slid <= newEnd - start && was.slice(to, start) === now.slice(newEnd - slid, newEnd)) return { from, to: newEnd - slid };
    const at = {
      from: from < start ? from : from >= oldEnd ? from - oldEnd + newEnd : start,
      to: to < start || (to === start && !grows) ? to : to >= oldEnd ? to - oldEnd + newEnd : newEnd,
    };
    return at.to > at.from && now.slice(at.from, at.to).trim() ? at : null;
  };
}

export type ReadComments = { threads: CommentThread[]; warnings: string[] };

const isString = (v: unknown): v is string => typeof v === 'string';

/** Reads the sidecar. Anything unreadable is skipped with a warning; a missing or empty file has no threads. */
export function readComments(json: string): ReadComments {
  if (!json.trim()) return { threads: [], warnings: [] };
  let data: unknown;
  try {
    data = JSON.parse(json);
  } catch {
    return { threads: [], warnings: [`${COMMENTS_FILE} is not JSON Quoin can read, so no comments are shown. It is left as it is.`] };
  }
  const raw = data && typeof data === 'object' && Array.isArray((data as { threads?: unknown }).threads) ? (data as { threads: unknown[] }).threads : null;
  if (!raw) return { threads: [], warnings: [`${COMMENTS_FILE} has no list of threads.`] };
  const warnings: string[] = [];
  const threads: CommentThread[] = [];
  for (const t of raw) {
    const o = (t ?? {}) as Record<string, unknown>;
    const messages = Array.isArray(o.messages)
      ? (o.messages as Record<string, unknown>[]).filter((m) => m && isString(m.text)).map((m) => ({ author: isString(m.author) ? m.author : '', text: m.text as string, at: isString(m.at) ? m.at : '' }))
      : [];
    if (!isString(o.id) || !isString(o.file) || !isString(o.quote) || messages.length === 0) {
      warnings.push('Skipped a comment that was missing its file, text or messages.');
      continue;
    }
    threads.push({
      id: o.id,
      file: o.file,
      quote: o.quote,
      prefix: isString(o.prefix) ? o.prefix : '',
      suffix: isString(o.suffix) ? o.suffix : '',
      near: typeof o.near === 'number' ? o.near : 0,
      ...(o.resolved === true ? { resolved: true as const } : {}),
      messages,
    });
  }
  return { threads, warnings };
}

/** The sidecar's text: stable key order and one thread per block, so git diffs read well. */
export function writeComments(threads: readonly CommentThread[]): string {
  const tidy = threads.map((t) => ({
    id: t.id,
    file: t.file,
    quote: t.quote,
    prefix: t.prefix,
    suffix: t.suffix,
    near: t.near,
    ...(t.resolved ? { resolved: true } : {}),
    messages: t.messages.map((m) => ({ author: m.author, at: m.at, text: m.text })),
  }));
  return `${JSON.stringify({ format: FORMAT, threads: tidy }, null, 2)}\n`;
}

/**
 * Moves each of a file's threads to where its quote is now, so the next save
 * keeps up with edits. The quote stays the words it was written about.
 */
export function reanchor(threads: readonly CommentThread[], file: string, text: string): CommentThread[] {
  return threads.map((t) => {
    if (t.file !== file) return t;
    const at = anchor(text, t);
    return at ? { ...t, ...selectorFor(text, at.from, at.to), quote: t.quote } : t;
  });
}

export const newThreadId = () => `c-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

/** Every thread with where its words are now, for a Word file. */
export async function remarksOf(threads: readonly CommentThread[], textOf: (file: string) => Promise<string>): Promise<Remark[]> {
  const texts = new Map<string, Promise<string>>();
  return Promise.all(
    threads.map(async (t) => {
      // A file that has gone takes its words with it.
      if (!texts.has(t.file)) texts.set(t.file, textOf(t.file).catch(() => ''));
      const text = await texts.get(t.file)!;
      const at = anchor(text, t);
      return { file: t.file, at: at ? [byteOffset(text, at.from), byteOffset(text, at.to)] : null, quote: t.quote, resolved: t.resolved === true, messages: t.messages };
    }),
  );
}
