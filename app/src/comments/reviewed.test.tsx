// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { ReviewedDialog } from './ReviewedDialog.tsx';
import type { CommentThread } from './comments.ts';
import { asComments, inWords, joinComments } from './reviewed.ts';
import type { Reviewed, ReviewedChange } from './reviewed.ts';

const on = (quote: string, file = 'main.typ') => ({ file, quote, prefix: '', suffix: '', near: 0 });
const says = (author: string, text: string, at = '2026-12-24T10:00:00Z') => ({ author, text, at });
const thread = (id: string, ...messages: ReturnType<typeof says>[]): CommentThread => ({ id, ...on('quay'), messages });
const change = (c: Partial<ReviewedChange>): Reviewed['changes'][number] => ({
  change: { by: 'Ada', at: '2026-12-24T10:00:00Z', before: 'The ', removed: 'old', added: 'new', after: ' quay', joins: false, file: 'main.typ', take: { n: 1 }, why: null, ...c },
  on: on('quay'),
});

describe('joining the comments of a reviewed copy', () => {
  it('adds what is new and nothing twice', () => {
    const mine = [thread('a', says('Aaron', 'Which quay?')), thread('b', says('', 'Yes'), says('Ben', 'Yes'))];
    const came = [
      { on: on('quay'), resolved: true, messages: [says('Aaron', 'Which  quay? ', '0-00-00T00:00:00Z'), says('Ada', 'The old one')] },
      { on: on('quay'), resolved: false, messages: [says('Someone', 'Yes'), says('Ben', 'Yes'), says('Ben', 'Yes')] },
      { on: on('edge', 'two.typ'), resolved: false, messages: [says('Ada', 'Mind it')] },
    ];
    const once = joinComments(mine, came);
    expect([once.comments, once.answers, once.settled]).toEqual([1, 2, 1]);
    expect(once.threads.map((t) => t.messages.length)).toEqual([2, 3, 1]);
    expect(once.threads[0]!.resolved).toBe(true);
    expect(once.threads[2]).toMatchObject({ file: 'two.typ', quote: 'edge' });
    expect(mine[0]!.messages).toHaveLength(1);
    const twice = joinComments(once.threads, came);
    expect([twice.comments, twice.answers, twice.settled]).toEqual([0, 0, 0]);
  });

  it('says a change in words', () => {
    const said = (c: Partial<ReviewedChange>) => inWords(change(c).change);
    expect(said({})).toBe('Change “old” to “new” after “The”.');
    expect(said({ added: '' })).toBe('Take out “old” after “The”.');
    expect(said({ removed: '', before: '' })).toBe('Add “new” before “quay”.');
    expect(said({ joins: true, before: 'the end.' })).toBe('Join the paragraph that ends “the end.” to the one after it.');
  });
});

function setup(came: Reviewed, threads: CommentThread[] = []) {
  let held = threads;
  const read = vi.fn(async () => came);
  const editIn = vi.fn(async () => null as string | null);
  const save = vi.fn(async (how: (all: CommentThread[]) => CommentThread[]) => {
    held = how(held);
    return true;
  });
  const onDone = vi.fn();
  const onClose = vi.fn();
  render(<ReviewedDialog path="/tmp/back.docx" read={read} editIn={editIn} threads={threads} change={save} onClose={onClose} onDone={onDone} />);
  return { user: userEvent.setup(), read, editIn, save, onDone, onClose, held: () => held };
}

const nothing: Reviewed = { changes: [], comments: [], had: 0, looks: 0, compared: true };

describe('the window for a reviewed copy', () => {
  it('makes only the changes that are ticked, and keeps the rest that need a hand', async () => {
    const s = setup({
      ...nothing,
      comments: [{ on: on('quay'), resolved: false, messages: [says('Ada', 'Which?')] }],
      changes: [change({ take: { n: 1 } }), change({ take: { n: 2 }, file: 'two.typ', removed: 'step', added: '' }), change({ take: null, why: 'structure', removed: 'Ten', added: 'Two' }), change({ by: '', take: { n: 3 }, removed: 'now', added: 'then' })],
    });
    const tracked = await screen.findByRole('region', { name: '2 tracked changes' });
    expect(within(tracked).getAllByRole('checkbox').every((c) => !(c as HTMLInputElement).checked)).toBe(true);
    expect(screen.getByText('1 new comment, for the Comments panel.')).toBeTruthy();
    await s.user.click(screen.getByRole('button', { name: 'Tick all' }));
    await s.user.click(within(tracked).getAllByRole('checkbox')[1]!);
    await s.user.click(screen.getByRole('button', { name: 'Make 1 change' }));
    await waitFor(() => expect(s.onDone).toHaveBeenCalled());
    expect(s.editIn.mock.calls).toEqual([['main.typ', { op: 'takeChanges', takes: [{ n: 1 }] }]]);
    // Read a second time, for where the words are by then.
    expect(s.read).toHaveBeenCalledTimes(2);
    expect(s.held().map((t) => t.messages[0]!.text)).toEqual(['Which?', 'Change “Ten” to “Two” after “The”.']);
    expect(s.onDone).toHaveBeenCalledWith('From back.docx, Quoin made 1 change and added 2 comments.', true, false);
  });

  it('names what is not words, and keeps whole paragraphs apart from smaller differences', async () => {
    const alone = { by: '', take: null, file: null, before: '', after: '' };
    setup({
      ...nothing,
      changes: [
        change({ removed: '62%', added: '64%', take: null, why: 'made' }),
        change({ ...alone, removed: '\ufffc', added: '', why: 'noParagraph' }),
        change({ by: '', removed: '62%', added: '64%', take: null, why: 'made' }),
      ],
    });
    expect(await screen.findByText(/^Change “62%” to “64%” after “The”\. *$/, { selector: 'section li' })).toBeTruthy();
    const more = screen.getByText('2 other differences, which cannot be ticked').closest('details')!;
    expect([...more.querySelectorAll('li')].map((l) => l.textContent)).toEqual([
      'Only in the document: “[picture, equation or note]”',
      'Change “62%” to “64%” after “The”. The document works those words out itself, such as a figure from its data or the number of a table.',
    ]);
  });

  it('has new rows to tick, and tells of words that look different (issue #557)', async () => {
    const s = setup({
      ...nothing,
      looks: 1,
      lookedAt: ['speak up'],
      changes: [change({ by: '', before: '', after: '', removed: '', added: 'Goole | 5\nHull | 7', row: true })],
    });
    expect((await screen.findByRole('checkbox')).closest('label')!.textContent).toBe('New rows in a table:  added: Goole | 5 ¶ Hull | 7, ');
    expect(screen.getByText('2 changes to how words look, such as bold, are not brought back: “speak up”.')).toBeTruthy();
    // There are no comments to add.
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Make the changes' }).disabled).toBe(true);
    await s.user.click(screen.getByRole('checkbox'));
    expect(screen.getByRole('button', { name: 'Make 1 change' })).toBeTruthy();
  });

  it('says when there is nothing new', async () => {
    const s = setup({ ...nothing, had: 3 });
    expect(await screen.findByText('Everything in it is in the document already.')).toBeTruthy();
    await s.user.click(screen.getByRole('button', { name: 'Close' }));
    expect(s.onClose).toHaveBeenCalled();
    expect(s.save).not.toHaveBeenCalled();
  });

  it('says why a file could not be changed', async () => {
    const s = setup({ ...nothing, changes: [change({})] });
    s.editIn.mockResolvedValue('It has changed.');
    await s.user.click(await screen.findByRole('checkbox'));
    await s.user.click(screen.getByRole('button', { name: 'Make 1 change' }));
    await waitFor(() => expect(s.onDone).toHaveBeenCalledWith('Nothing was brought in from back.docx. main.typ: It has changed.', false, true));
  });

  it('turns what Quoin cannot do into comments by whoever asked for it', () => {
    expect(asComments([change({ why: 'changed' })])[0]!.messages[0]).toMatchObject({ author: 'Ada', text: 'Change “old” to “new” after “The”.' });
  });
});
