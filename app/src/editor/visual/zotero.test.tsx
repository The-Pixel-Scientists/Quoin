// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Citing from Zotero: the picker, and keeping the document's copies current.

import { act, render, renderHook, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { describe, expect, it, vi } from 'vitest';

import type { Backend, ZoteroAdded, ZoteroAnswer, ZoteroItem } from '../../app/backend.ts';
import { CitationDialog } from './CitationDialog.tsx';
import { build } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import sample from './sample-view.json';
import { useZotero } from './useZotero.ts';

const sketch: ZoteroItem = { library: 'users/0', group: '', item: 'ABCD2345', title: 'Sketch of the Analytical Engine', authors: 'Lovelace', year: '1843' };
const shared: ZoteroItem = { library: 'groups/77', group: 'Reading group', item: 'WXYZ2345', title: 'On Computable Numbers', authors: 'Turing', year: '1936' };

function setup({ answer = { state: 'ready', items: [sketch, shared] } as ZoteroAnswer, added = {} as Partial<ZoteroAdded>, call = null as Parameters<typeof CitationDialog>[0]['call'], refuse = null as string | null } = {}) {
  const edits: Edit[] = [];
  const zotero = {
    search: vi.fn(async (_words: string) => answer),
    add: vi.fn(async (): Promise<ZoteroAdded> => ({ key: 'turing_1936', file: 'zotero.bib', elsewhere: null, ...added })),
    refresh: vi.fn(async () => false),
  };
  const onClose = vi.fn();
  const say = vi.fn();
  const apply = async (e: Edit) => {
    edits.push(e);
    return refuse;
  };
  render(<CitationDialog open at={12} bibliography={{ entries: [], styles: [], problems: [] }} call={call} zotero={zotero} file="main.typ" say={say} apply={apply} onClose={onClose} />);
  return { zotero, edits, onClose, say, user: userEvent.setup() };
}

describe('citing from Zotero', () => {
  it('asks Zotero nothing until it is chosen', async () => {
    const { zotero, user } = setup();
    expect(screen.getByText(/No entries yet/)).toBeTruthy();
    expect(zotero.search).not.toHaveBeenCalled();
    await user.click(screen.getByRole('radio', { name: 'Zotero' }));
    expect(await screen.findByText('Reading group')).toBeTruthy();
    expect(zotero.search).toHaveBeenCalledWith('');
  });

  it('finds an item, copies it in and cites it, with the file for the bibliography to read', async () => {
    const { zotero, edits, onClose, user } = setup();
    await user.click(screen.getByRole('radio', { name: 'Zotero' }));
    await user.type(screen.getByRole('searchbox', { name: 'Find' }), 'comput');
    await waitFor(() => expect(zotero.search).toHaveBeenLastCalledWith('comput'));
    await user.click(await screen.findByRole('radio', { name: /Turing 1936/ }));
    const { violations } = await axe.run(screen.getByRole('dialog'));
    expect(violations.map((v) => v.id)).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'Add citation' }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(zotero.add).toHaveBeenCalledWith(shared, 'main.typ');
    expect(edits).toEqual([{ op: 'insertReference', at: 12, label: 'turing_1936', file: 'zotero.bib' }]);
  });

  it('leaves this file’s bibliography alone when another file has it, and says what that one needs', async () => {
    const { edits, say, onClose, user } = setup({ added: { elsewhere: { file: 'end.typ', reads: false } } });
    await user.click(screen.getByRole('radio', { name: 'Zotero' }));
    await screen.findByText('Reading group');
    await user.click(screen.getByRole('button', { name: 'Add citation' }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(edits).toEqual([{ op: 'insertReference', at: 12, label: 'turing_1936' }]);
    expect(say).toHaveBeenCalledWith('Add "/zotero.bib" to the bibliography in end.typ, so that the citation finds its entry.');
  });

  it.each([
    ['closed', /Zotero is not open/],
    ['notAllowed', /Allow other applications on this computer/],
  ] as const)('says what to do when Zotero is %s, and looks again when asked', async (state, words) => {
    const { zotero, user } = setup({ answer: { state } });
    await user.click(screen.getByRole('radio', { name: 'Zotero' }));
    expect(await screen.findByText(words)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Add citation' })).toHaveProperty('disabled', true);
    zotero.search.mockResolvedValue({ state: 'ready', items: [sketch] });
    await user.click(screen.getByRole('button', { name: 'Search again' }));
    expect(await screen.findByText('Sketch of the Analytical Engine')).toBeTruthy();
  });

  it('stays open and says why when an item cannot be copied', async () => {
    const { zotero, edits, onClose, user } = setup();
    zotero.add.mockRejectedValue(new Error('zotero.bib cannot be read.'));
    await user.click(screen.getByRole('radio', { name: 'Zotero' }));
    await screen.findByText('Reading group');
    await user.click(screen.getByRole('button', { name: 'Add citation' }));
    expect((await screen.findByRole('alert')).textContent).toBe('zotero.bib cannot be read.');
    expect(edits).toEqual([]);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('cites nothing when it is closed while Zotero is still answering', async () => {
    let answer = (_: ZoteroAdded) => {};
    const zotero = {
      search: vi.fn(async (): Promise<ZoteroAnswer> => ({ state: 'ready', items: [sketch] })),
      add: vi.fn(() => new Promise<ZoteroAdded>((done) => void (answer = done))),
      refresh: vi.fn(async () => false),
    };
    const apply = vi.fn(async () => null);
    const onClose = vi.fn();
    const user = userEvent.setup();
    const dialog = (open: boolean) => <CitationDialog open={open} at={12} bibliography={{ entries: [], styles: [], problems: [] }} call={null} zotero={zotero} file="main.typ" apply={apply} onClose={onClose} />;
    const { rerender } = render(dialog(true));
    await user.click(screen.getByRole('radio', { name: 'Zotero' }));
    await screen.findByText('Sketch of the Analytical Engine');
    await user.click(screen.getByRole('button', { name: 'Add citation' }));
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onClose).toHaveBeenCalledTimes(1);
    // Closed, and opened again for another place before the answer comes.
    rerender(dialog(false));
    rerender(dialog(true));
    await act(async () => answer({ key: 'ada', file: 'zotero.bib', elsewhere: null }));
    expect(apply).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('is not offered where the shell cannot reach it', () => {
    render(<CitationDialog open at={0} bibliography={{ entries: [], styles: [], problems: [] }} call={null} apply={async () => null} onClose={() => {}} />);
    expect(screen.queryByRole('radio', { name: 'Zotero' })).toBeNull();
  });
});

it('reads a citation written against a word as the citation it is', () => {
  const range = { start: 0, end: 0 };
  const call = { type: 'call' as const, name: 'ref', range: { start: 3, end: 14 }, marks: [], args: [{ type: 'value' as const, name: null, source: '<ada>', range }] };
  const view = { ...(sample as EditorView), blocks: [{ index: 0, kind: { type: 'paragraph' }, range: { start: 0, end: 14 }, inlines: [{ type: 'text', text: 'As ', exact: true, marks: [], range: { start: 0, end: 3 } }, call] }] } as unknown as EditorView;
  const labels: string[] = [];
  build(view, [{ key: 'ada', title: 'Sketch', authors: 'Lovelace', year: 1843, file: 'zotero.bib' }]).doc.descendants((n) => void (n.type.name === 'chip' && labels.push(`${n.attrs['kind'] as string}:${n.attrs['label'] as string}`)));
  expect(labels).toEqual(['cite:Lovelace 1843']);
});

describe('keeping Zotero entries current', () => {
  it('reads them when a document opens and when the person comes back, but not twice at once', () => {
    const now = vi.spyOn(performance, 'now').mockReturnValue(1000);
    const refresh = vi.fn(async () => {
      throw new Error('closed');
    });
    const backend = { zotero: { refresh } } as unknown as Backend;
    const { rerender, unmount } = renderHook(({ root }: { root: string | null }) => useZotero(backend, root), { initialProps: { root: null as string | null } });
    expect(refresh).not.toHaveBeenCalled();
    rerender({ root: '/doc' });
    expect(refresh).toHaveBeenCalledTimes(1);
    act(() => void window.dispatchEvent(new Event('focus')));
    expect(refresh).toHaveBeenCalledTimes(1);
    now.mockReturnValue(9000);
    act(() => void window.dispatchEvent(new Event('focus')));
    expect(refresh).toHaveBeenCalledTimes(2);
    unmount();
    now.mockReturnValue(99000);
    window.dispatchEvent(new Event('focus'));
    expect(refresh).toHaveBeenCalledTimes(2);
    now.mockRestore();
  });
});
