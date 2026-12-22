// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Slots panel (issue #31), on its own and in the app: what it lists,
// and that dropping, the buttons and the page all lead to the same edits.

import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../app/App.tsx';
import type { Backend, DocumentInfo, Target } from '../app/backend.ts';
import type { Edit, EditorView, Slot } from '../editor/visual/model.ts';
import sample from '../editor/visual/slots-view.json';
import { SlotsPanel } from './SlotsPanel.tsx';

const view = sample as EditorView;

/** What a drop carries; jsdom has no DataTransfer of its own. */
const carried = (files: File[], text = '') => ({ files, types: files.length ? ['Files'] : ['text/plain'], getData: () => text, dropEffect: '' });

describe('the Slots panel', () => {
  const none = { open: vi.fn(), move: vi.fn(), picture: vi.fn(), drop: vi.fn() };

  it('lists the slots in order, and says which are empty and what goes in them', async () => {
    const { container } = render(<SlotsPanel slots={view.slots!} actions={none} />);
    const cards = screen.getAllByRole('listitem');
    expect(cards.map((c) => c.getAttribute('aria-label'))).toEqual(view.slots!.map((s) => s.label));
    expect(within(screen.getByRole('listitem', { name: 'Summary' })).getByText('what the report found')).toBeTruthy();
    expect(within(screen.getByRole('listitem', { name: 'Summary' })).getByText('(empty)')).toBeTruthy();
    // A line takes no picture.
    expect(screen.queryByRole('button', { name: 'Add a picture to Title' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Add a picture to Summary' })).toBeTruthy();
    const result = await axe.run(container);
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });

  it('says where the words of a slot the template lacks go', () => {
    const extra: Slot = { ...view.slots![0]!, name: 'aside', label: 'Aside', declared: false, main: false };
    render(<SlotsPanel slots={[...view.slots!, extra]} actions={none} />);
    const main = view.slots!.find((s) => s.main)!.label;
    expect(screen.getByText(`Not in this template. What it holds goes in ${main}.`)).toBeTruthy();
  });

  it('says why there is nothing to list', () => {
    render(<SlotsPanel slots={[]} actions={none} />);
    expect(screen.getByText(/has no template, so it has no slots/)).toBeTruthy();
  });
});

describe('filling slots in the app', () => {
  beforeEach(() => {
    localStorage.clear();
    localStorage.setItem('quoin.mode', 'basic');
  });

  function setup(target: Target | null = null) {
    const edits: Edit[] = [];
    let now = view;
    const info: DocumentInfo = { root: '/docs/report', main: 'main.typ', name: 'report', files: ['main.typ', 'template/typst.toml'] };
    const backend: Backend = {
      kind: 'sample',
      open: async () => info,
      create: async () => info,
      saveAs: async () => info,
      files: async () => info.files,
      read: async () => now.source,
      write: async () => {},
      setSource: async () => {},
      compile: async () => ({ diagnostics: [], millis: 1, pages: [{ hash: 'a', width: 420, height: 595, svg: '<svg><a href="https://example.org/"><text>Out</text></a></svg>' }] }),
      exportDocument: async () => [],
      visual: true,
      editorView: async () => now,
      editorEdit: async (_file, edit) => {
        edits.push(edit);
        now = { ...now, source: `${now.source}\n` };
        return now;
      },
      highlight: async () => [],
      jumpFromClick: async () => target,
      jumpFromCursor: async () => [],
      addPicture: async () => 'assets/quay.png',
      addDroppedPicture: vi.fn(async (f: File) => `assets/${f.name}`),
    };
    render(<App backend={backend} />);
    return { edits, backend, user: userEvent.setup() };
  }
  const showSlots = async (user: ReturnType<typeof userEvent.setup>) => user.click(await screen.findByRole('button', { name: 'Slots' }));

  it('opens a slot, chooses a picture for one, and takes drops', async () => {
    const { edits, backend, user } = setup();
    await showSlots(user);
    const card = screen.getByRole('listitem', { name: 'Summary' });
    await user.click(within(card).getByRole('button', { name: /^Summary/ }));
    await waitFor(() => expect(edits).toEqual([{ op: 'openSlot', name: 'summary' }]));

    await user.click(screen.getByRole('button', { name: 'Add a picture to Summary' }));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'pictureToSlot', name: 'summary', file: 'assets/quay.png' }));

    fireEvent.drop(card, { dataTransfer: carried([new File(['x'], 'crane.png', { type: 'image/png' })]) });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'pictureToSlot', name: 'summary', file: 'assets/crane.png' }));
    expect(backend.addDroppedPicture).toHaveBeenCalledTimes(1);

    fireEvent.drop(card, { dataTransfer: carried([], 'Words from elsewhere') });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'textToSlot', name: 'summary', text: 'Words from elsewhere' }));
    expect(await screen.findByText('Added to Summary.', {}, { timeout: 4000 })).toBeTruthy();
  });

  it('says that nothing was added when the writing has gone from the screen', async () => {
    const { edits, backend, user } = setup();
    let choose!: (file: string) => void;
    backend.addPicture = () => new Promise((r) => (choose = r));
    await showSlots(user);
    await user.click(screen.getByRole('button', { name: 'Add a picture to Summary' }));
    // The file window is open, and the pages take the place of the writing.
    await user.click(screen.getByRole('button', { name: 'Pages' }));
    choose('assets/quay.png');
    expect(await screen.findByText(/Nothing was added/, {}, { timeout: 4000 })).toBeTruthy();
    expect(screen.queryByText(/^Added/)).toBeNull();
    expect(edits).toEqual([]);
  });

  it('reads a dropped text file as it was written, or refuses it', async () => {
    const { edits, user } = setup();
    await showSlots(user);
    const card = screen.getByRole('listitem', { name: 'Summary' });
    const drop = (bytes: number[]) => fireEvent.drop(card, { dataTransfer: carried([new File([new Uint8Array(bytes)], 'notes.txt', { type: 'text/plain' })]) });
    drop([0x63, 0x61, 0x66, 0xe9]);
    expect(await screen.findByText(/notes.txt is in an old text encoding/, {}, { timeout: 4000 })).toBeTruthy();
    expect(edits).toEqual([]);
    drop([0xff, 0xfe, 0x63, 0, 0x61, 0, 0x66, 0, 0xe9, 0]);
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'textToSlot', name: 'summary', text: 'café' }));
  });

  it('keeps the window when a file or a link is dropped where nothing takes it', async () => {
    const { user } = setup();
    await showSlots(user);
    const dropped = (on: Element, type: string) => !fireEvent.drop(on, { dataTransfer: { types: [type], files: [], getData: () => '', dropEffect: 'copy' } });
    const header = document.querySelector('header')!;
    expect(dropped(header, 'Files')).toBe(true);
    expect(dropped(header, 'text/uri-list')).toBe(true);
    expect(dropped(header, 'text/plain')).toBe(false);
    const field = document.createElement('input');
    document.body.append(field);
    expect(dropped(field, 'text/uri-list')).toBe(false);
    field.remove();
  });

  it('asks for a selection before moving one', async () => {
    const { edits, user } = setup();
    await showSlots(user);
    await user.click(screen.getByRole('button', { name: 'Move the selection to Summary' }));
    expect(await screen.findByText('Select the writing to move first.', {}, { timeout: 4000 })).toBeTruthy();
    expect(edits).toEqual([]);
  });

  it('goes from an empty slot on the page to the slot in the writing', async () => {
    const { edits, user } = setup({ kind: 'slot', name: 'summary' });
    await user.click(await screen.findByRole('button', { name: 'Pages' }));
    const link = await screen.findByText('Out');
    // A link on the page never takes the window with it.
    expect(fireEvent.click(link)).toBe(false);
    await waitFor(() => expect(edits).toEqual([{ op: 'openSlot', name: 'summary' }]));
    expect(screen.getByRole('textbox', { name: 'Visual editor for main.typ' })).toBeTruthy();
  });
});
