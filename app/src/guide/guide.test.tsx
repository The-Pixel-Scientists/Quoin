// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, describe, expect, it } from 'vitest';

import { App } from '../app/App.tsx';
import { sampleBackend } from '../app/backend.ts';
import { flat, inlines, read } from './markdown.ts';
import type { Block, Inline } from './markdown.ts';
import { CONTENTS, follow, keysHere, opening, pages, passages, rest, says } from './pages.ts';
import { searchGuide } from './search.ts';

const every = (blocks: readonly Block[]): Inline[][] => blocks.flatMap((b) => (b.kind === 'code' ? [] : b.kind === 'table' ? [...b.head, ...b.rows.flat()] : b.kind === 'list' ? b.items.flatMap(every) : [b.words]));
const linksIn = (words: readonly Inline[]): string[] => words.flatMap((w) => (typeof w === 'string' ? [] : w.kind === 'link' ? [w.to] : linksIn(w.words)));

describe('reading Markdown', () => {
  it('tells bold, code and links apart, also inside each other', () => {
    expect(inlines('Press **`F7`** on [a **bold** word](x.md#y).')).toEqual(['Press ', { kind: 'bold', words: [{ kind: 'code', words: ['F7'] }] }, ' on ', { kind: 'link', to: 'x.md#y', words: ['a ', { kind: 'bold', words: ['bold'] }, ' word'] }, '.']);
    // Two backticks hold one, and what is in code is left as it is.
    expect(inlines('`` `ls -l` `` and `**` and `# `')).toEqual([{ kind: 'code', words: ['`ls -l`'] }, ' and ', { kind: 'code', words: ['**'] }, ' and ', { kind: 'code', words: ['# '] }]);
  });

  it('reads lists in lists, tables and lines of code', () => {
    const blocks = read(['- one', '  goes on', '  1. first', '  2. second', '- two', '', 'After.', '', '| A | B |', '| --- | --- |', '| `x` | y |', '', '```', '# no heading', '```']);
    expect(blocks.map((b) => b.kind)).toEqual(['list', 'paragraph', 'table', 'code']);
    expect(blocks.map(says)).toEqual(['one goes on first second two', 'After.', 'A: B. x: y', '# no heading']);
  });
});

describe('the pages of the guide (issue #522)', () => {
  it('has the contents first, and each page that it names after it', () => {
    const ids = pages().map((p) => p.id);
    expect(ids.slice(0, 3)).toEqual([CONTENTS, 'getting-started', 'writing']);
    const named = every(pages()[0]!.blocks).flatMap(linksIn).map((l) => l.split('/').pop()!.replace('.md', ''));
    // All but the one for those who write templates by hand, which the page on templates leads to.
    expect(ids.filter((id) => id !== CONTENTS && id !== 'TEMPLATES').sort()).toEqual([...named].sort());
  });

  it('leaves no sign of Markdown in the words', () => {
    const words = pages().flatMap((p) => every(p.blocks)).map((w) => w.map((x) => (typeof x === 'string' ? x : x.kind === 'code' ? '' : flat(x.words))).join(''));
    expect(words.filter((w) => /\*\*|\]\(|`/.test(w))).toEqual([]);
  });

  it('has a page and a heading for each link to one', () => {
    const lost: string[] = [];
    for (const p of pages())
      for (const l of every(p.blocks).flatMap(linksIn)) {
        const to = follow(l, p.id);
        if (to && 'outside' in to) continue;
        const page = pages().find((x) => x.id === to?.page);
        // What is written for those who work on Quoin is not in the app.
        if (!page && p.id === 'TEMPLATES') continue;
        if (!page || (to?.at && !page.blocks.some((b) => b.kind === 'heading' && b.id === to.at))) lost.push(`${p.id}: ${l}`);
      }
    expect(lost).toEqual([]);
  });

  it('names the keys that this computer has', () => {
    expect(keysHere('Press Ctrl+K, or Ctrl+Space.', true)).toBe('Press ⌘+K, or Ctrl+Space.');
    expect(keysHere('Press Ctrl+K.', false)).toBe('Press Ctrl+K.');
  });

  it('calls an item by the start of what it says', () => {
    expect(opening('To put a list in order, press Ctrl+K in it, type `sort`.')).toBe('To put a list in order');
    expect(opening('Crop beside that cuts off what you do not want. Drag.')).toBe('Crop beside that cuts off what you do not want');
    expect(opening('One two three')).toBe('One two three');
  });
});

describe('searching the guide', () => {
  const first = (query: string) => searchGuide(passages(), query)[0]?.title;
  it.each([
    ['how do I add a page number', 'Header, footer and page numbers'],
    ['new page', 'Start a new page'],
    ['mail merge', 'A letter or certificate for each person'],
    ['print two sides', 'A booklet to fold'],
    ['undo', 'Undo, or Ctrl+Z, takes back the last thing you typed'],
    ['autosave', 'Save'],
    ['help', 'This guide'],
    ['spell check', 'Spelling'],
    ['watermark', 'Colours and pictures'],
    ['paste markdown', 'Text written in Markdown'],
    ['bold lines into headings', 'Tidy up headings and lists made by hand'],
    ['tabels', 'Tables'],
    ['formula', 'An equation looks as it does on the pages'],
  ])('answers “%s” with “%s”', (query, title) => expect(first(query)).toBe(title));

  it('does not say the start of an answer twice', () => {
    const p = passages().find((x) => x.title === 'To put a list in order')!;
    expect(rest(p)).toMatch(/^… press Ctrl\+K in it/);
    expect(rest({ ...p, title: 'Another' })).toBe(p.text);
  });

  it('says when there is nothing', () => {
    expect(searchGuide(passages(), 'zxqj vvkw')).toEqual([]);
    expect(searchGuide(passages(), '  ')).toEqual([]);
    expect(searchGuide(passages(), 'tabels', 3, true)).toEqual([]);
  });
});

describe('the guide beside the writing', () => {
  beforeEach(() => {
    localStorage.clear();
    localStorage.setItem('quoin.mode', 'basic');
  });
  const panel = () => screen.getByRole('complementary', { name: 'Guide' });
  const start = async () => {
    render(<App backend={sampleBackend()} />);
    await screen.findByRole('button', { name: /^F1\s*Guide$/ });
    return userEvent.setup();
  };

  it('opens with F1 in its search, follows links and goes back', async () => {
    const user = await start();
    const from = screen.getByRole('button', { name: /Find anything/ });
    from.focus();
    await user.keyboard('{F1}');
    const box = await within(panel()).findByRole('searchbox', { name: 'Search the guide' });
    await waitFor(() => expect(document.activeElement).toBe(box));
    expect(within(panel()).queryByRole('button', { name: 'Back' })).toBeNull();

    await user.click(await within(panel()).findByRole('button', { name: 'Tables' }));
    expect(within(panel()).getByRole('heading', { name: 'Tables', level: 3 })).toBeTruthy();
    expect(document.activeElement).toBe(within(panel()).getByRole('region', { name: 'Tables' }));
    await user.click(within(panel()).getByRole('button', { name: 'Back' }));
    expect(within(panel()).getByRole('heading', { name: 'Quoin guides', level: 3 })).toBeTruthy();

    await user.keyboard('{Escape}');
    expect(screen.queryByRole('complementary', { name: 'Guide' })).toBeNull();
    expect(document.activeElement).toBe(from);
  });

  it('searches as you type, and Enter goes to the first answer', async () => {
    const user = await start();
    await user.keyboard('{F1}');
    await within(panel()).findByRole('heading', { name: 'Quoin guides' });
    await user.keyboard('mail merge');
    const list = within(panel()).getByRole('list', { name: 'Found in the guide' });
    expect(within(list).getAllByRole('button')[0]!.textContent).toContain('A letter or certificate for each person');
    await user.keyboard('{Enter}');
    expect(within(panel()).getByRole('heading', { name: 'Numbers, tables and charts from data', level: 3 })).toBeTruthy();
    expect(document.activeElement?.getAttribute('data-at')).toMatch(/^b\d/);
    expect((await axe.run(panel(), { rules: { 'color-contrast': { enabled: false } } })).violations).toEqual([]);
    // Back leads to what was found.
    await user.click(within(panel()).getByRole('button', { name: 'Back' }));
    expect(within(panel()).getByRole<HTMLInputElement>('searchbox').value).toBe('mail merge');
    expect((await axe.run(panel(), { rules: { 'color-contrast': { enabled: false } } })).violations).toEqual([]);
    // Esc in the search empties it, and once more closes the guide.
    within(panel()).getByRole('searchbox').focus();
    await user.keyboard('{Escape}');
    expect(within(panel()).getByRole<HTMLInputElement>('searchbox').value).toBe('');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('complementary', { name: 'Guide' })).toBeNull();
  });

  it('says so when it has nothing, and gives addresses outside to copy', async () => {
    const user = await start();
    await user.click(screen.getByRole('button', { name: /^F1\s*Guide$/ }));
    await within(panel()).findByRole('heading', { name: 'Quoin guides' });
    fireEvent.change(within(panel()).getByRole('searchbox'), { target: { value: 'zxqj' } });
    expect(within(panel()).getByText(/The guide has nothing on “zxqj”/)).toBeTruthy();
    fireEvent.change(within(panel()).getByRole('searchbox'), { target: { value: '' } });
    await user.click(within(panel()).getByRole('button', { name: 'Packages' }));
    expect(within(panel()).getByText('typst.app/universe/')).toBeTruthy();
    expect(within(panel()).queryByRole('link')).toBeNull();
  });

  it('waits while a dialog is open', async () => {
    const user = await start();
    await user.keyboard('{Control>}/{/Control}');
    await screen.findByRole('dialog', { name: 'Keyboard shortcuts' });
    await user.keyboard('{F1}');
    expect(screen.queryByRole('complementary', { name: 'Guide', hidden: true })).toBeNull();
  });

  it('answers in Find anything too, after what can be done', async () => {
    const user = await start();
    await user.keyboard('{Control>}k{/Control}');
    const box = await screen.findByRole('combobox', { name: 'Find a file or an action' });
    await act(async () => void (await import('./pages.ts')));
    await user.click(box);
    await user.paste('help');
    expect((await screen.findAllByRole('option'))[0]!.textContent).toContain('Open the guide');
    fireEvent.change(box, { target: { value: 'mail merge' } });
    const said = await screen.findByRole('option', { name: /A letter or certificate for each person/ });
    await user.click(said);
    expect(await within(panel()).findByRole('heading', { name: 'Numbers, tables and charts from data', level: 3 })).toBeTruthy();
  });
});
