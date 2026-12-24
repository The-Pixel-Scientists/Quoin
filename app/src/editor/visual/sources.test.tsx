// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Sources written in Quoin (issue #280): the form in the Citation dialog.

import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { describe, expect, it, vi } from 'vitest';

import type { Source } from '../../app/backend.ts';
import { CitationDialog } from './CitationDialog.tsx';
import type { Bibliography } from './CitationDialog.tsx';
import type { Edit } from './model.ts';
import { emptySource } from './SourceForm.tsx';

const NONE: Bibliography = { entries: [], styles: [], problems: [], own: null };
const HERE: Bibliography = {
  ...NONE,
  own: 'sources.bib',
  entries: [
    { key: 'brown2017', title: 'Sea walls', authors: 'Brown', year: 2017, file: 'sources.bib' },
    { key: 'ada1843', title: 'Sketch', authors: 'Lovelace', year: 1843, file: 'refs.bib' },
  ],
};
const TIDES: Source = { ...emptySource(), kind: 'article', title: 'Tides', authors: [{ family: 'Lovelace', given: 'Ada' }], editors: [], within: 'Journal of Tides', date: '2021', doi: '10.1000/182', read: '' };

function setup(bibliography: Bibliography, given: Partial<Parameters<typeof CitationDialog>[0]> = {}) {
  const edits: Edit[] = [];
  const sources = {
    lookUp: vi.fn(async (_doi: string) => TIDES),
    add: vi.fn(async (_source: Source, _writing: string) => ({ key: 'new2021', file: 'sources.bib', elsewhere: null })),
    read: vi.fn(async (_key: string): Promise<Source> => ({ ...emptySource(), title: 'Sea walls', authors: [{ family: 'Brown', given: 'Al' }], editors: [], date: '2017', read: '' })),
    change: vi.fn(async (_key: string, _source: Source) => {}),
  };
  const onClose = vi.fn();
  const onSources = vi.fn();
  render(<CitationDialog open at={12} bibliography={bibliography} call={null} file="main.typ" addFile={async () => false} sources={sources} onSources={onSources} apply={async (e) => (edits.push(e), null)} onClose={onClose} {...given} />);
  const box = (name: string | RegExp) => screen.getByRole<HTMLInputElement>('textbox', { name });
  return { edits, sources, onClose, onSources, box, user: userEvent.setup() };
}

describe('a source written here (issue #280)', () => {
  it('is kept and cited', async () => {
    const { edits, sources, onClose, onSources, box, user } = setup(NONE);
    await user.type(box(/^Page or part/), 'p. 4');
    await user.click(screen.getByRole('button', { name: 'New source' }));
    const dialog = screen.getByRole('dialog', { name: 'New source' });
    await user.selectOptions(screen.getByRole('combobox', { name: 'What it is' }), 'Report');
    await user.type(box('Title'), 'Clean water');
    await user.type(box('Family name, or organisation'), 'World Health Organization');
    await user.click(screen.getByRole('button', { name: 'Add another author' }));
    expect(document.activeElement).toBe(box('Family name, or organisation, author 2'));
    await user.keyboard('Smith');
    await user.type(box('First names, author 2'), 'Jo');
    await user.type(box('Year or date'), '2020');
    expect((await axe.run(dialog)).violations.map((v) => v.id)).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'Add and cite' }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    const authors = [{ family: 'World Health Organization', given: '' }, { family: 'Smith', given: 'Jo' }];
    expect(sources.add).toHaveBeenCalledWith(expect.objectContaining({ kind: 'report', title: 'Clean water', authors, date: '2020' }), 'main.typ');
    expect(edits).toEqual([{ op: 'insertReference', at: 12, label: 'new2021', words: 'p. 4', file: 'sources.bib' }]);
    expect(onSources).toHaveBeenCalled();
    expect(sources.lookUp).not.toHaveBeenCalled();
  });

  it('is filled in from its DOI only when asked', async () => {
    const { sources, box, user } = setup(NONE);
    await user.click(screen.getByRole('button', { name: 'New source' }));
    const look = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Look it up' });
    expect(look().disabled).toBe(true);
    await user.type(box(/^DOI/), '10.1000/182');
    expect(sources.lookUp).not.toHaveBeenCalled();
    await user.click(look());
    expect(await screen.findByText(/^Filled in from the publisher/)).toBeTruthy();
    expect(sources.lookUp.mock.calls).toEqual([['10.1000/182']]);
    expect([box('Title').value, box('Family name, or organisation').value, box('Journal or newspaper').value]).toEqual(['Tides', 'Lovelace', 'Journal of Tides']);

    sources.lookUp.mockRejectedValueOnce(new Error('Nothing has that DOI. Check it against the source.'));
    await user.click(look());
    expect((await screen.findByRole('alert')).textContent).toContain('Nothing has that DOI');
    expect(box('Title').value).toBe('Tides');
  });

  it('says why it cannot be kept, and stays as it was written', async () => {
    const { sources, onClose, box, user } = setup(NONE);
    await user.click(screen.getByRole('button', { name: 'New source' }));
    await user.type(box('Family name, or organisation'), 'Brown{Enter}');
    expect((await screen.findByRole('alert')).textContent).toBe('Give the title.');
    expect(box('Family name, or organisation').value).toBe('Brown');
    // The box it asks for has the keyboard.
    expect(document.activeElement).toBe(box('Title'));
    await user.keyboard('Tides');
    sources.add.mockRejectedValueOnce(new Error('The disk is full.'));
    await user.click(screen.getByRole('button', { name: 'Add and cite' }));
    expect(await screen.findByText('The disk is full.')).toBeTruthy();
    expect(sources.add).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('asks for a first source and no more in Basic (#299)', async () => {
    const search = vi.fn(async () => ({ state: 'closed' as const }));
    const { user } = setup(NONE, { expert: false, zotero: { search, add: vi.fn(), refresh: vi.fn() } });
    await waitFor(() => expect(search).toHaveBeenCalled());
    const buttons = () => screen.getAllByRole('button').map((b) => b.textContent);
    expect(buttons()).toEqual(['New source', 'Add a file from a reference manager', 'Cancel']);
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(screen.queryByRole('radio')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'New source' }));
    expect(screen.getByRole('dialog', { name: 'New source' })).toBeTruthy();
  });

  it('offers Zotero in Basic while it is open', async () => {
    setup(HERE, { expert: false, zotero: { search: async () => ({ state: 'ready', items: [] }), add: vi.fn(), refresh: vi.fn() } });
    expect(await screen.findByRole('radio', { name: 'Zotero' })).toBeTruthy();
    expect(screen.getByRole('textbox', { name: /^Page or part/ })).toBeTruthy();
  });

  it('can be changed later, and only one written here', async () => {
    const { edits, sources, onClose, box, user } = setup(HERE);
    expect(screen.queryByRole('button', { name: 'Change this source' })).toBeTruthy();
    await user.click(screen.getByRole('radio', { name: /Lovelace/ }));
    expect(screen.queryByRole('button', { name: 'Change this source' })).toBeNull();
    await user.click(screen.getByRole('radio', { name: /Brown/ }));
    await user.click(screen.getByRole('button', { name: 'Change this source' }));
    await screen.findByRole('dialog', { name: 'Change the source' });
    await user.type(box('Publisher'), 'Faber');
    await user.click(screen.getByRole('button', { name: 'Save source' }));
    await screen.findByRole('dialog', { name: 'Add a citation' });
    expect(sources.change).toHaveBeenCalledWith('brown2017', expect.objectContaining({ title: 'Sea walls', publisher: 'Faber' }));
    expect(onClose).not.toHaveBeenCalled();
    expect(edits).toEqual([]);
  });
});
