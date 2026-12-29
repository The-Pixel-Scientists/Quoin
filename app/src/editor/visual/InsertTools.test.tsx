// SPDX-License-Identifier: AGPL-3.0-or-later

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { InsertDialogs, nameOk, suggestName } from './InsertTools.tsx';
import type { Asking, At } from './InsertTools.tsx';
import type { Edit, RefTarget, Unnamed } from './model.ts';

const targets: RefTarget[] = [
  { name: 'intro', kind: 'heading', text: 'Café notes', range: { start: 14, end: 21 } },
  { name: 'fig:dot', kind: 'figure', text: 'A small dot', range: { start: 175, end: 184 } },
];

const nameless: Unnamed[] = [
  { file: 'main.typ', block: 6, kind: 'table', text: 'Boats by harbour', start: 90, nth: 0 },
  { file: 'two.typ', block: 0, kind: 'heading', text: 'Café notes', start: 0, nth: 1 },
];

const beside = {
  'main.typ': { headings: [''], figures: ['Table 1: '], equations: [] },
  'two.typ': { headings: ['1', '2 '], figures: [], equations: [] },
};

function setup(asking: Asking, at: At, refuse: string | null = null) {
  const edits: Edit[] = [];
  const named: (Unnamed | undefined)[] = [];
  const apply = vi.fn(async (e: Edit, names?: Unnamed) => {
    edits.push(e);
    named.push(names);
    return refuse;
  });
  const onClose = vi.fn();
  render(<InsertDialogs asking={asking} at={at} targets={targets} nameless={nameless} beside={beside} files={['main.typ', 'two.typ']} file="main.typ" apply={apply} onClose={onClose} />);
  return { edits, named, onClose, user: userEvent.setup() };
}

describe('names', () => {
  it('are made from the words, with a prefix for what they name', () => {
    expect(suggestName('heading', 'Getting started, quickly', [])).toBe('getting-started-quickly');
    expect(suggestName('figure', 'Café au lait', [])).toBe('fig:cafe-au-lait');
    expect(suggestName('heading', '2024 results', [])).toBe('n2024-results');
    expect(suggestName('table', '', ['tab:table'])).toBe('tab:table-2');
  });

  it('follow the shell’s rules', () => {
    expect(nameOk('sec:método')).toBe(true);
    expect(nameOk('1st')).toBe(false);
    expect(nameOk('ends:')).toBe(false);
    expect(nameOk('has space')).toBe(false);
  });
});

describe('the insert dialogs (issue #19)', () => {
  it('offers numbered items by the numbers on the pages (#414)', async () => {
    const items: Unnamed[] = [
      { file: 'two.typ', block: 4, kind: 'item', text: 'Pay in time', start: 40, number: '3(a)', under: 2 },
      { file: 'main.typ', block: 9, kind: 'item', text: 'Buy milk', start: 95, number: '2' },
    ];
    const apply = vi.fn(async () => null);
    render(<InsertDialogs asking="reference" at={{ from: 3, to: 3, block: 1 }} targets={[]} nameless={items} beside={beside} files={['main.typ', 'two.typ']} file="main.typ" apply={apply} onClose={() => {}} />);
    expect(screen.getAllByRole('radio').map((r) => r.closest('label')!.textContent)).toEqual(['Item 2 Buy milk ', 'Item 2.3(a) Pay in time ']);
    const user = userEvent.setup();
    await user.type(screen.getByLabelText('Find'), '2.3(a){Enter}');
    expect(apply).toHaveBeenCalledWith({ op: 'insertReference', at: 3, label: 'item:pay-in-time' }, items[0]);
  });

  it('shows an equation as the pages do', () => {
    const drawn = { svg: '<svg><path d="M0 0"/></svg>', width: 3, height: 1, below: 0.2 };
    const all: RefTarget[] = [
      { name: 'eq:d', kind: 'equation', text: '$ d = h $', range: { start: 1, end: 5 } },
      { name: 'eq:s', kind: 'equation', text: '$ s $', range: { start: 9, end: 12 } },
    ];
    const equations = new Map([
      ['$ d\n  = h $', drawn],
      ['$ s $', null],
    ]);
    render(<InsertDialogs asking="reference" at={{ from: 0, to: 0, block: null }} targets={all} equations={equations} apply={async () => null} onClose={() => {}} />);
    expect(screen.getByRole('img', { name: '$ d = h $' }).querySelector('svg')!.getAttribute('width')).toBe('3em');
    expect(screen.getByText('$ s $')).toBeTruthy();
  });

  it('adds a footnote where the cursor was', async () => {
    const { edits, onClose, user } = setup('footnote', { from: 30, to: 30, block: 2 });
    await user.type(screen.getByRole('textbox', { name: 'Footnote' }), 'See the appendix.{Enter}');
    await waitFor(() => expect(edits).toEqual([{ op: 'insertFootnote', at: 30, text: 'See the appendix.' }]));
    expect(onClose).toHaveBeenCalled();
  });

  it('finds a target by its words and points at it', async () => {
    const { edits, user } = setup('reference', { from: 40, to: 40, block: 2 });
    expect(screen.getAllByRole('radio').map((r) => r.closest('label')!.textContent!.trim())).toEqual(['Heading Café notes', 'Table 1 Boats by harbour', 'Figure A small dot', 'Heading 2 Café notes']);
    const find = screen.getByRole('searchbox', { name: 'Find' });
    const chosen = () => screen.getAllByRole('radio').findIndex((r) => (r as HTMLInputElement).checked);
    await user.type(find, '{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}{ArrowUp}');
    expect(chosen()).toBe(2);
    await user.type(find, 'table 1');
    expect(screen.getAllByRole('radio')).toHaveLength(1);
    await user.clear(find);
    await user.type(find, 'dot');
    expect(screen.getAllByRole('radio')).toHaveLength(1);
    await user.click(screen.getByRole('button', { name: 'Add cross-reference' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'insertReference', at: 40, label: 'fig:dot' }]));
  });

  it('starts at the table or figure just before the cursor (#524)', () => {
    const all: RefTarget[] = [
      { name: 'boats', kind: 'heading', text: 'Boats', range: { start: 1, end: 5 }, nth: 0 },
      { name: 'tab:boats', kind: 'table', text: 'Boats by harbour', range: { start: 20, end: 30 }, nth: 0 },
      { name: 'tab:far', kind: 'table', text: 'Far', range: { start: 90, end: 95 }, nth: 1 },
      { name: 'tab:two', kind: 'table', text: 'Elsewhere', range: { start: 2, end: 9 }, nth: 0, file: 'two.typ' },
    ];
    const numbers = { 'main.typ': { headings: ['1'], figures: ['Table 1:', 'Table 2:'], equations: [] }, 'two.typ': { headings: [], figures: ['Table 3:'], equations: [] } };
    const chosenAt = (at: number) => {
      const { unmount } = render(<InsertDialogs asking="reference" at={{ from: at, to: at, block: 1 }} targets={all} beside={numbers} files={['main.typ', 'two.typ']} file="main.typ" apply={async () => null} onClose={() => {}} />);
      const words = screen.getAllByRole('radio').find((r) => (r as HTMLInputElement).checked)!.closest('label')!.textContent!.trim();
      unmount();
      return words;
    };
    expect([10, 40, 99].map(chosenAt)).toEqual(['Heading 1 Boats', 'Table 1 Boats by harbour', 'Table 2 Far']);
  });

  it('says the page instead when asked to, and warns that pages get numbers (#533)', async () => {
    const { edits, user } = setup('reference', { from: 40, to: 40, block: 2 });
    await user.type(screen.getByRole('searchbox', { name: 'Find' }), 'dot');
    expect(screen.queryByText(/no numbers yet/)).toBeNull();
    await user.selectOptions(screen.getByRole('combobox', { name: /What it says/ }), 'page');
    expect(screen.queryByText(/no numbers yet/)).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Add cross-reference' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'insertReference', at: 40, label: 'fig:dot', page: true }]));
    cleanup();
    render(<InsertDialogs asking="reference" at={{ from: 1, to: 1, block: 1 }} targets={[{ name: 'a', kind: 'heading', text: 'A', range: { start: 1, end: 5 } }]} numbered={false} apply={async () => null} onClose={() => {}} />);
    fireEvent.change(screen.getByRole('combobox', { name: /What it says/ }), { target: { value: 'page' } });
    expect(screen.getByText(/no numbers yet/)).toBeTruthy();
  });

  it('points at what has no name yet, and gives it one', async () => {
    const { edits, named, user } = setup('reference', { from: 40, to: 40, block: 2 });
    await user.click(screen.getAllByRole('radio', { name: 'Heading 2 Café notes' }).at(-1)!);
    await user.click(screen.getByRole('button', { name: 'Add cross-reference' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'insertReference', at: 40, label: 'cafe-notes' }]));
    expect(named).toEqual([nameless[1]]);
  });

  it('keeps the dialog open and says why when the shell refuses', async () => {
    const { onClose, user } = setup('reference', { from: 0, to: 0, block: 0 }, 'That part is outside the file.');
    await user.click(screen.getByRole('button', { name: 'Add cross-reference' }));
    expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'That part is outside the file.');
    expect(onClose).not.toHaveBeenCalled();
  });

  it('links the selected words', async () => {
    const { edits, user } = setup('link', { from: 10, to: 15, block: 2 });
    await user.type(screen.getByRole('textbox', { name: 'Web or email address' }), 'example.org{Enter}');
    await waitFor(() => expect(edits).toEqual([{ op: 'makeLink', from: 10, to: 15, url: 'https://example.org' }]));
  });

  it('asks for the words too where none are selected (issue #221)', async () => {
    const { edits, user } = setup('link', { from: 10, to: 10, block: 2 });
    expect(screen.getByRole('button', { name: 'Make link' })).toHaveProperty('disabled', true);
    await user.type(screen.getByRole('textbox', { name: 'Words to show' }), 'the site');
    await user.type(screen.getByRole('textbox', { name: 'Web or email address' }), 'example.org{Enter}');
    await waitFor(() => expect(edits).toEqual([{ op: 'insertLink', at: 10, text: 'the site', url: 'https://example.org' }]));
  });

  it('names a heading, refusing a name that is taken', async () => {
    const { edits, user } = setup('name', { from: 2, to: 2, block: 0, naming: { kind: 'heading', text: 'Method and data' } });
    const box = screen.getByRole('textbox', { name: 'Name' });
    expect((box as HTMLInputElement).value).toBe('method-and-data');
    await user.clear(box);
    await user.type(box, 'intro');
    expect(screen.getByText('Something else already has that name.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Save name' })).toHaveProperty('disabled', true);
    await user.type(box, '-2{Enter}');
    await waitFor(() => expect(edits).toEqual([{ op: 'addLabel', block: 0, name: 'intro-2' }]));
  });
});
