// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { anchor, readComments, reanchor, remarksOf, selectorFor, writeComments } from './comments.ts';
import type { CommentThread } from './comments.ts';

const thread = (text: string, quote: string, nth = 0): CommentThread => {
  let at = -1;
  for (let i = 0; i <= nth; i++) at = text.indexOf(quote, at + 1);
  return { id: 'c-1', file: 'main.typ', ...selectorFor(text, at, at + quote.length), messages: [{ author: 'Ann', text: 'Check this', at: '2026-12-21T19:00:00.000Z' }] };
};

describe('anchoring comments (issue #28)', () => {
  const text = 'The cat sat on the mat. Later the cat sat on the hat.\n';

  it('finds its words again after edits around them', () => {
    const t = thread(text, 'cat sat', 1);
    const edited = `= A heading added above\n\n${text.replace('Later', 'Much later, after tea,')}`;
    const at = anchor(edited, t)!;
    expect(edited.slice(at.from, at.to)).toBe('cat sat');
    // The second copy, not the first, because its surroundings match.
    expect(edited.slice(at.from - 4, at.to + 11)).toBe('the cat sat on the hat');
  });

  it('chooses the copy nearest where it was when the surroundings say nothing', () => {
    const plain = 'word word word word';
    const t = { ...thread(plain, 'word', 2), prefix: '', suffix: '' };
    expect(anchor(plain, t)).toEqual({ from: 10, to: 14 });
  });

  it('stays where its words were when only they were changed', () => {
    const was = 'What we found\n\nOf the crews who answered, what we asked is on the last page.\n';
    const now = (source: string, t: CommentThread) => {
      const at = anchor(source, t);
      return at && source.slice(at.from, at.to);
    };
    expect(now(was.replace('found', 'learnt'), thread(was, 'What we found'))).toBe('What we learnt');
    // Not on the same word somewhere else.
    const t = thread(was, 'we', 2);
    expect(now(was.replace('what we asked', 'what they asked'), t)).toBe('they');
    // Nor on whatever comes next, once its words are taken out.
    expect(now(was.replace('Of the crews who answered', ''), thread(was, 'Of the crews who answered'))).toBeNull();
    expect(now(was.replace('answered, ', 'answered.\n\nThe rest: '), thread(was, 'answered, '))).toBeNull();
  });

  it('is detached when its words have gone', () => {
    expect(anchor('Something else entirely.', thread(text, 'cat sat'))).toBeNull();
    expect(anchor(text, { ...thread(text, 'cat'), quote: '' })).toBeNull();
  });

  it('moves the hint and context with the text when written', () => {
    const t = thread(text, 'mat');
    const edited = `Intro.\n${text}`;
    const [moved] = reanchor([t, { ...t, id: 'c-2', file: 'other.typ' }], 'main.typ', edited);
    expect(moved!.near).toBe(edited.indexOf('mat'));
    expect(moved!.prefix.endsWith('on the ')).toBe(true);
  });
});

describe('the comments file (issue #28)', () => {
  it('round-trips, with resolved threads marked', () => {
    const threads = [thread('Hello there, world.', 'there'), { ...thread('Hello there, world.', 'world'), id: 'c-2', resolved: true as const }];
    const json = writeComments(threads);
    expect(json).toContain('"format": 1');
    expect(readComments(json)).toEqual({ threads, warnings: [] });
  });

  it('reads nothing from an empty file, and skips what it cannot use', () => {
    expect(readComments('')).toEqual({ threads: [], warnings: [] });
    expect(readComments('{oops').warnings).toEqual(['.quoin/comments.json is not JSON Quoin can read, so no comments are shown. It is left as it is.']);
    const got = readComments(JSON.stringify({ threads: [{ id: 'x', file: 'a.typ', quote: 'q', messages: [] }, { id: 'y', file: 'a.typ', quote: 'q', messages: [{ text: 'hi' }] }] }));
    expect(got.threads.map((t) => t.id)).toEqual(['y']);
    expect(got.threads[0]!.messages[0]).toEqual({ author: '', text: 'hi', at: '' });
    expect(got.warnings).toEqual(['Skipped a comment that was missing its file, text or messages.']);
  });

  it('go to a Word file with where their words are, in bytes (issue #278)', async () => {
    const text = 'Café and quay.';
    const thread = (file: string, quote: string): CommentThread => ({ id: quote, file, quote, prefix: '', suffix: '', near: 0, messages: [{ author: 'Ada', at: '', text: 'So' }] });
    const got = await remarksOf([{ ...thread('main.typ', 'quay'), resolved: true }, thread('main.typ', 'gone'), thread('lost.typ', 'quay')], async (file) => {
      if (file !== 'main.typ') throw new Error('No such file');
      return text;
    });
    expect(got.map((r) => [r.at, r.quote, r.resolved])).toEqual([
      [[10, 14], 'quay', true],
      [null, 'gone', false],
      [null, 'quay', false],
    ]);
  });
});
