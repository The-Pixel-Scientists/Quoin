// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Grammar in the visual editor (issue #288).

import { act, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { createRef } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type { Backend, GrammarFinding } from '../../app/backend.ts';
import { GRAMMAR_PAUSE_MS, useGrammar } from '../../app/grammar.ts';
import { readPrefs } from '../../app/prefs.ts';
import type { Prefs } from '../../app/prefs.ts';
import { GrammarDialog } from './GrammarDialog.tsx';
import type { EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const source = 'Café: he could \\@ of $x$ *gone* to to it.\n\n```\nif if a b\n```\n';
const bytes = (s: string) => new TextEncoder().encode(s).length;
const at = (words: string) => ({ start: bytes(source.slice(0, source.indexOf(words))), end: bytes(source.slice(0, source.indexOf(words) + words.length)) });
const view: EditorView = {
  source,
  blocks: [
    {
      index: 0,
      kind: { type: 'paragraph' },
      range: { start: 0, end: bytes(source.split('\n')[0]!) },
      depth: 0,
      inlines: [
        { type: 'text', text: 'Café: he could ', range: at('Café: he could '), exact: true, marks: [] },
        { type: 'text', text: '@', range: at('\\@'), exact: false, marks: [] },
        { type: 'text', text: ' of ', range: at(' of '), exact: true, marks: [] },
        { type: 'math', source: '$x$', block: false, range: at('$x$') },
        { type: 'text', text: ' ', range: { start: at('$x$').end, end: at('$x$').end + 1 }, exact: true, marks: [] },
        { type: 'text', text: 'gone', range: at('gone'), exact: true, marks: ['strong'] },
        { type: 'text', text: ' to to it.', range: at(' to to it.'), exact: true, marks: [] },
      ],
    },
  ],
};
const read = 'Café: he could @ of \ufffc gone to to it.';
const finding: GrammarFinding = { from: read.indexOf('to to'), to: read.indexOf('to to') + 5, why: 'The word is there twice.', instead: ['to'], rule: 'repeated' };

describe('the page', () => {
  it('reads its paragraphs out, underlines what was found, and says where it is in the source', async () => {
    const onGrammar = vi.fn();
    const onSpelling = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    const page = (found: ReadonlyMap<string, GrammarFinding[]>) => <VisualEditor ref={ref} file="a.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onSpelling={onSpelling} grammar={found} onGrammar={onGrammar} />;
    const { rerender } = render(page(new Map()));
    expect(ref.current!.paragraphs()).toEqual([read]);
    const box = screen.getByRole('textbox', { name: 'Visual editor for a.typ' });
    rerender(page(new Map([[read, [finding]]])));
    await waitFor(() => expect([...box.querySelectorAll('.q-grammar')].map((e) => e.textContent)).toEqual(['to to']));

    act(() => ref.current!.reveal(at('to to').start + 1));
    fireEvent.keyDown(box, { key: 'F7' });
    expect(onGrammar).toHaveBeenLastCalledWith({ paragraph: read, finding, words: 'to to', at: { from: at('to to').start, to: at('to to').end } });
    expect(onSpelling).not.toHaveBeenCalled();

    // Elsewhere the key is about the spelling, as it always was.
    act(() => ref.current!.reveal(at('gone').start + 1));
    fireEvent.keyDown(box, { key: 'F7' });
    expect(onSpelling).toHaveBeenCalledTimes(1);
  });
});

describe('the dialog', () => {
  const asked = { paragraph: read, finding, words: 'to to', at: { from: 30, to: 35 } };

  it('says why, and replaces the words or leaves them alone for good', async () => {
    const replace = vi.fn(async (): Promise<string | null> => null);
    const ignore = vi.fn(async () => {});
    const onClose = vi.fn();
    const { rerender } = render(<GrammarDialog asked={asked} replace={replace} ignore={ignore} onClose={onClose} />);
    const user = userEvent.setup();
    const dialog = await screen.findByRole('dialog', { name: 'Grammar: “to to”' });
    expect(dialog.textContent).toContain('The word is there twice.');
    expect((await axe.run(dialog)).violations.map((v) => v.id)).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'to' }));
    expect(replace).toHaveBeenCalledWith(30, 35, 'to');
    expect(onClose).toHaveBeenCalledTimes(1);

    rerender(<GrammarDialog asked={{ ...asked }} replace={async () => 'That part is Typst.'} ignore={ignore} onClose={onClose} />);
    await user.click(screen.getByRole('button', { name: 'to' }));
    expect((await screen.findByRole('alert')).textContent).toBe('That part is Typst.');
    await user.click(screen.getByRole('button', { name: 'Ignore in this document' }));
    expect(ignore).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it('gives the words to try where it cannot change them itself', async () => {
    render(<GrammarDialog asked={{ ...asked, at: null }} replace={async () => null} ignore={async () => {}} onClose={() => {}} />);
    expect((await screen.findByRole('dialog')).textContent).toContain('Try: to');
    expect(screen.queryByRole('list', { name: 'Suggestions' })).toBeNull();
  });
});

describe('when it asks', () => {
  afterEach(() => vi.useRealTimers());

  const setUp = (check: NonNullable<Backend['grammar']>['check'], prefs: Partial<Prefs>) => {
    vi.useFakeTimers();
    const say = vi.fn();
    const ignore = vi.fn(async () => {});
    const backend = { grammar: { check, ignore, find: async () => {} } } as unknown as Backend;
    const all = { ...readPrefs(), ...prefs };
    let paragraphs = ['One of of these.', 'Two.'];
    const hook = renderHook(({ page, prefs, language = null }: { page: unknown; prefs: Prefs; language?: string | null }) => useGrammar({ backend, prefs, on: true, page, root: '/a', paragraphs: () => paragraphs, language, say }), { initialProps: { page: {}, prefs: all } as { page: unknown; prefs: Prefs; language?: string | null } });
    const write = async (now: string[], more: Partial<Prefs> = {}) => {
      paragraphs = now;
      hook.rerender({ page: {}, prefs: { ...all, ...more } });
      await act(() => vi.advanceTimersByTimeAsync(GRAMMAR_PAUSE_MS));
    };
    return { hook, write, say };
  };
  const slip = { ...finding, from: 4, to: 9 };

  it('sends nothing until it is chosen', async () => {
    expect(readPrefs().grammar).toBe('off');
    const check = vi.fn(async (_: string, p: string[]) => p.map(() => []));
    const { write } = setUp(check, {});
    await write(['A b c.']);
    expect(check).not.toHaveBeenCalled();
  });

  it('asks once about each paragraph, and again when one is ignored', async () => {
    const check = vi.fn(async (_: string, p: string[]) => p.map((t) => (t.includes('of of') ? [slip] : [])));
    const { hook, write } = setUp(check, { grammar: 'own', spelling: 'en-US' });
    await act(() => vi.advanceTimersByTimeAsync(GRAMMAR_PAUSE_MS));
    expect(check).toHaveBeenLastCalledWith('en-US', ['One of of these.', 'Two.'], null, null);
    expect([...hook.result.current.found]).toEqual([['One of of these.', [slip]]]);

    await write(['One of of these.', 'Two, now.']);
    expect(check).toHaveBeenLastCalledWith('en-US', ['Two, now.'], null, null);
    expect(hook.result.current.found.size).toBe(1);

    // Ignoring one asks again about those the same rule found something in. The rest stand.
    const other = { ...slip, rule: 'article' };
    check.mockImplementation(async (_: string, p: string[]) => p.map((t) => (t.includes('a hour') ? [other] : t.includes('of of') ? [slip] : [])));
    await write(['One of of these.', 'All of of it.', 'Only a hour.']);
    expect(hook.result.current.found.size).toBe(3);
    check.mockRejectedValueOnce(new Error('LanguageTool did not answer.'));
    await act(() => hook.result.current.ignore('One of of these.', slip));
    await act(() => vi.advanceTimersByTimeAsync(GRAMMAR_PAUSE_MS));
    expect(check).toHaveBeenLastCalledWith('en-US', ['One of of these.', 'All of of it.'], null, null);
    expect([...hook.result.current.found.keys()]).toEqual(['All of of it.', 'Only a hour.']);
    check.mockImplementation(async (_: string, p: string[]) => p.map(() => []));
    await write(['One of of these.', 'All of of it.', 'Only a hour.']);
    expect(check).toHaveBeenLastCalledWith('en-US', ['One of of these.', 'All of of it.'], null, null);
    expect([...hook.result.current.found.keys()]).toEqual(['Only a hour.']);
  });

  it('leaves another language to LanguageTool', async () => {
    const check = vi.fn(async (_: string, p: string[]) => p.map(() => []));
    const { hook } = setUp(check, { grammar: 'own' });
    const own = { ...readPrefs(), grammar: 'own' as const };
    hook.rerender({ page: {}, prefs: own, language: 'fr' });
    await act(() => vi.advanceTimersByTimeAsync(GRAMMAR_PAUSE_MS));
    expect(check).not.toHaveBeenCalled();
    hook.rerender({ page: {}, prefs: { ...own, grammar: 'languagetool' }, language: 'fr' });
    await act(() => vi.advanceTimersByTimeAsync(GRAMMAR_PAUSE_MS));
    expect(check).toHaveBeenLastCalledWith('en-GB', ['One of of these.', 'Two.'], expect.any(String), 'fr');
  });

  it('waits for an answer on its way before it asks again', async () => {
    const answers: (() => void)[] = [];
    const check = vi.fn((_: string, p: string[]) => new Promise<GrammarFinding[][]>((done) => answers.push(() => done(p.map(() => [])))));
    const { write } = setUp(check, { grammar: 'languagetool' });
    await write(['One.', 'Two.']);
    await write(['One.', 'Two, now.']);
    await write(['One.', 'Two, now, then.']);
    expect(check.mock.calls.map(([, p]) => p)).toEqual([['One.', 'Two.']]);
    await act(async () => answers.shift()!());
    expect(check.mock.calls.slice(1).map(([, p]) => p)).toEqual([['Two, now, then.']]);
    // Quoin's own rules do not wait for LanguageTool.
    await write(['One.', 'Two, now, then.'], { grammar: 'own' });
    expect(check).toHaveBeenLastCalledWith('en-GB', ['One.', 'Two, now, then.'], null, null);
  });

  it('says once that LanguageTool does not answer, and goes on when it does', async () => {
    let there = false;
    const check = vi.fn(async (_: string, p: string[]) => {
      if (!there) throw new Error('LanguageTool did not answer.');
      return p.map(() => []);
    });
    const { write, say } = setUp(check, { grammar: 'languagetool', languagetool: 'http://localhost:8099' });
    await write(['One.']);
    await write(['One, two.']);
    expect(check).toHaveBeenLastCalledWith('en-GB', ['One, two.'], 'http://localhost:8099', null);
    expect(say.mock.calls).toEqual([['LanguageTool did not answer.']]);
    there = true;
    await write(['One, two, three.']);
    there = false;
    await write(['Four.']);
    expect(say).toHaveBeenCalledTimes(2);
  });
});
