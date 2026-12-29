// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A Word copy that came back with comments and changes (issue #278). The
// shell finds where each belongs. Here its comments are joined to the ones
// the document has, and a change that Quoin cannot make becomes a comment
// too, so that it waits in the panel to be made by hand.

import { newThreadId } from './comments.ts';
import type { CommentMessage, CommentThread, Selector } from './comments.ts';

export type Why = 'noParagraph' | 'changed' | 'structure' | 'made';

export interface ReviewedChange {
  /** Empty when Word did not keep track of it. */
  by: string;
  at: string;
  before: string;
  removed: string;
  added: string;
  after: string;
  /** Runs a paragraph on into the next. */
  joins: boolean;
  /** What it adds is rows of a table, a line for each with a bar between the cells. */
  row?: boolean;
  file: string | null;
  /** What the shell needs to make it, handed back as it came. */
  take: unknown;
  why: Why | null;
}

type On = Selector & { file: string };

export interface ReviewedComment {
  on: On;
  resolved: boolean;
  messages: CommentMessage[];
}

export interface Reviewed {
  changes: { change: ReviewedChange; on: On }[];
  comments: ReviewedComment[];
  /** Changes the document has already. */
  had: number;
  /** Changes to how words look that Word kept track of, which are only counted. */
  looks: number;
  /** Words that look different without Word keeping track of it. */
  lookedAt?: string[];
  /** Whether changes made without tracking could be looked for. */
  compared: boolean;
}

/** Words as they read, with a name for what stands in them and is not words. */
export const plain = (s: string) => s.replace(/\ufffc/g, '[picture, equation or note]').replace(/\s+/g, ' ').trim();
const same = (a: CommentMessage, b: CommentMessage) => plain(a.text) === plain(b.text) && (a.author.trim() || 'Someone') === (b.author.trim() || 'Someone');

export interface Joined {
  threads: CommentThread[];
  comments: number;
  answers: number;
  settled: number;
}

/** The document's threads with what came: new ones, new answers, and any that were settled. */
export function joinComments(threads: readonly CommentThread[], came: readonly ReviewedComment[]): Joined {
  const out = threads.map((t) => ({ ...t }));
  const met = new Set<string>();
  const joined: Joined = { threads: out, comments: 0, answers: 0, settled: 0 };
  for (const c of came) {
    const [first, ...rest] = c.messages;
    if (!first) continue;
    const mine = out.find((t) => !met.has(t.id) && t.messages[0] && same(t.messages[0], first));
    if (!mine) {
      const id = newThreadId();
      met.add(id);
      out.push({ id, file: c.on.file, quote: c.on.quote, prefix: c.on.prefix, suffix: c.on.suffix, near: c.on.near, ...(c.resolved ? { resolved: true } : {}), messages: c.messages });
      joined.comments++;
      continue;
    }
    met.add(mine.id);
    // Answers may be alike, such as two that say "Yes", so each is met once.
    const left = mine.messages.slice(1);
    const fresh = rest.filter((m) => {
      const i = left.findIndex((l) => same(l, m));
      if (i !== -1) left.splice(i, 1);
      return i === -1;
    });
    if (fresh.length > 0) {
      mine.messages = [...mine.messages, ...fresh];
      joined.answers += fresh.length;
    }
    if (c.resolved && !mine.resolved) {
      mine.resolved = true;
      joined.settled++;
    }
  }
  return joined;
}

const quoted = (s: string) => `“${plain(s)}”`;

/** A change in words, for one to be made by hand. */
export function inWords(c: ReviewedChange): string {
  if (c.joins) return `Join the paragraph that ends ${quoted(c.before)} to the one after it.`;
  if (c.row) return `Add to the table: ${quoted(c.added)}.`;
  const removed = plain(c.removed);
  const added = plain(c.added);
  const near = plain(c.before) ? ` after ${quoted(c.before)}` : plain(c.after) ? ` before ${quoted(c.after)}` : '';
  if (removed && added) return `Change ${quoted(removed)} to ${quoted(added)}${near}.`;
  if (removed) return `Take out ${quoted(removed)}${near}.`;
  return `Add ${quoted(added)}${near}.`;
}

export const WHY: Record<Why, string> = {
  noParagraph: 'No paragraph here reads like the one it is in.',
  changed: 'The words there have changed since the copy was made.',
  structure: 'It is more than a change of words.',
  made: 'The document works those words out itself, such as a figure from its data or the number of a table.',
};

/** Whether a change is a paragraph that only one of the two has. */
export const isWhole = (c: ReviewedChange) => c.why === 'noParagraph' && c.by === '' && c.before === '' && c.after === '';

/** Changes someone tracked that Quoin cannot make. */
export const byHand = (r: Reviewed) => r.changes.filter((c) => c.change.by !== '' && c.change.why !== null);

/** Those as comments, to be made by hand. */
export const asComments = (changes: Reviewed['changes']): ReviewedComment[] =>
  changes.map(({ change, on }) => ({ on, resolved: false, messages: [{ author: change.by, at: change.at, text: inWords(change) }] }));
