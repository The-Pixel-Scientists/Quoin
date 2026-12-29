// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Files dropped on the window (issue #187): each kind leads to the dialog or
// edit it does from the Insert bar.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { EditorView as Writing } from 'prosemirror-view';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { Edit, EditorView } from '../editor/visual/model.ts';
import sample from '../editor/visual/sample-view.json';
import type * as Desktop from '../shell/desktop.ts';
import { App } from './App.tsx';
import type { Backend, ByHand, DocumentInfo } from './backend.ts';
import { dropKind, filesIn, landShellDrop } from './drops.ts';

vi.mock('../shell/desktop.ts', async (original) => ({
  ...(await original<typeof Desktop>()),
  listenToShell: async () => () => {},
  takePendingOpens: async () => ['/docs/report'],
  recentDocuments: async () => [],
  setWindowUnsaved: async () => {},
  pickNewFolder: async () => '/docs/new',
}));

/** What a drop carries; jsdom has no DataTransfer of its own. */
const carried = (...files: File[]) => ({ files, types: ['Files'], items: [], getData: () => '', dropEffect: '' });
const file = (name: string, words = 'x') => new File([words], name);

describe('what a dropped file is', () => {
  it('goes by its name', () => {
    expect(['a.PNG', 'b.csv', 'c.bib', 'd.docx', 'd.odt', 'd.rtf', 'd.doc', 'd.html', 'e.txt', 'main.typ', 'f.zip', 'png'].map(dropKind)).toEqual(['picture', 'data', 'bibliography', 'document', 'document', 'document', 'document', 'document', 'text', 'typst', null, null]);
  });

  it('tells a folder from a file', () => {
    const entry = (name: string, isDirectory: boolean) => ({ kind: 'file', webkitGetAsEntry: () => ({ name, isDirectory }) });
    const data = { files: [file('Report'), file('a.png')], items: [entry('Report', true), entry('a.png', false)] } as unknown as DataTransfer;
    const found = filesIn(data);
    expect(found.folder).toBe(true);
    expect(found.files.map((f) => f.name)).toEqual(['a.png']);
  });
});

describe('dropping files on a document', () => {
  beforeEach(() => {
    localStorage.clear();
    localStorage.setItem('quoin.mode', 'basic');
  });

  async function setup() {
    const edits: Edit[] = [];
    const byHand: ByHand[] = [];
    const view = sample as EditorView;
    const info: DocumentInfo = { root: '/docs/report', main: 'main.typ', name: 'report', files: ['main.typ'] };
    const added = vi.fn(async (kind: string, f: File) => (kind === 'bibliography' ? f.name : `${kind === 'data' ? 'data' : 'assets'}/${f.name}`));
    const back = vi.fn(async (_path: string) => true);
    const imported = vi.fn(async (_path: string, _source: string | File) => ({ document: info, notes: [] }));
    const backend: Backend = {
      kind: 'desktop',
      open: async () => info,
      create: async () => info,
      saveAs: async () => info,
      importDocument: imported,
      files: async () => info.files,
      read: async () => view.source,
      write: async () => {},
      setSource: async () => {},
      madeByHand: async () => [...byHand],
      compile: async () => ({ diagnostics: [], millis: 1, pages: [] }),
      exportDocument: async () => [],
      visual: true,
      editorView: async () => view,
      editorEdit: async (_file, edit) => (edits.push(edit), { ...view, source: `${view.source}\n`.repeat(edits.length) }),
      highlight: async () => [],
      jumpFromClick: async () => null,
      jumpFromCursor: async () => [],
      addDropped: added,
      takeBack: back,
      data: { files: async () => ['data/a.csv', 'data/b.csv'].map((f) => ({ file: f, tables: [], values: [{ at: ['x'], text: f }] }) as never), draw: async () => [], add: async () => null },
    };
    render(<App backend={backend} />);
    const writing = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    return { back, byHand, edits, added, imported, writing, user: userEvent.setup() };
  }
  const header = () => document.querySelector('header')!;

  it('asks what several pictures show in one window, and puts them in rows (#514)', async () => {
    const { edits, user, back } = await setup();
    fireEvent.drop(header(), { dataTransfer: carried(file('one.png'), file('notes.txt', 'Some words'), file('two.jpg')) });
    const window = await screen.findByRole('dialog', { name: 'Add 2 pictures' });
    // Enter goes to the next, and from the last it adds them.
    await user.type(within(window).getByRole('textbox', { name: 'one.png' }), 'A crane{Enter}');
    expect(document.activeElement).toBe(within(window).getByRole('textbox', { name: 'two.jpg' }));
    expect(within(window).getByText(/One of them has no words/)).toBeTruthy();
    await user.click(within(window).getByRole('radio', { name: '4' }));
    await user.type(within(window).getByRole('textbox', { name: 'two.jpg' }), 'A quay{Enter}');
    const pictures = [
      { path: 'assets/one.png', alt: 'A crane' },
      { path: 'assets/two.jpg', alt: 'A quay' },
    ];
    await waitFor(() => expect(edits[0]).toMatchObject({ op: 'insertPictures', pictures, across: 4 }));
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'pasteText' }));
    expect(edits).toHaveLength(2);

    // Someone who thinks better of them has none of them left in the folder.
    back.mockClear();
    fireEvent.drop(header(), { dataTransfer: carried(file('a.png'), file('b.png')) });
    await user.click(within(await screen.findByRole('dialog', { name: 'Add 2 pictures' })).getByRole('button', { name: 'Cancel' }));
    expect(back.mock.calls.map(([path]) => path)).toEqual(['assets/a.png', 'assets/b.png']);
  });

  it('offers to make real headings of bold lines after an import (#528)', async () => {
    const { edits, user, byHand } = await setup();
    byHand.push({ n: 0, what: 'heading', level: 1, words: 'Boats', count: 1 }, { n: 1, what: 'bullets', level: null, words: 'rope', count: 2 });
    fireEvent.drop(header(), { dataTransfer: carried(file('pack.docx')) });
    await user.click(await screen.findByRole('button', { name: 'Choose a folder' }));
    await user.click(await screen.findByRole('button', { name: 'Tidy up' }));
    const window = await screen.findByRole('dialog', { name: 'Tidy up the document' });
    await user.click(within(window).getByRole('checkbox', { name: /^rope/ }));
    byHand.shift();
    await user.click(within(window).getByRole('button', { name: 'Make them real' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'makeReal', chosen: [0], of: 2 }]));
    expect(await screen.findByText('Tidied up. Undo takes it back.')).toBeTruthy();
    expect(screen.queryByRole('dialog', { name: 'Tidy up the document' })).toBeNull();
  });

  it('opens the Data dialog on a data file', async () => {
    await setup();
    fireEvent.drop(header(), { dataTransfer: carried(file('b.csv')) });
    const box = (await screen.findByRole('combobox', { name: /file/i })) as HTMLSelectElement;
    expect(box.value).toBe('data/b.csv');
  });

  it('keeps a bibliography, and puts in the words of a text file', async () => {
    const { edits, added } = await setup();
    fireEvent.drop(header(), { dataTransfer: carried(file('refs.bib'), file('notes.txt', 'Some words')) });
    expect(await screen.findByText('Added refs.bib. Choose Citation to cite from it.')).toBeTruthy();
    expect(added.mock.calls.map(([kind]) => kind)).toEqual(['bibliography']);
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'pasteText', text: 'Some words' }));
  });

  it('puts a picture where it fell, also after a file that puts nothing in', async () => {
    const { edits, added, writing } = await setup();
    const at = vi.spyOn(Writing.prototype, 'posAtCoords').mockReturnValue({ pos: 30, inside: -1, affinity: 1 });
    try {
      let copied = (_path: string) => {};
      added.mockImplementation((kind, f) => (kind === 'picture' ? new Promise((done) => (copied = done)) : Promise.resolve(f.name)));
      fireEvent.drop(writing, { dataTransfer: carried(file('cat.png')) });
      await waitFor(() => expect(added).toHaveBeenCalledTimes(1));
      copied('assets/cat.png');
      await screen.findByText(/assets\/cat\.png/);
      fireEvent.click(screen.getByRole('button', { name: 'Add picture' }));
      await waitFor(() => expect(edits).toHaveLength(1));
      const alone = edits[0]!;
      expect(alone).toMatchObject({ op: 'insertPicture' });
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

      fireEvent.drop(writing, { dataTransfer: carried(file('refs.bib'), file('dog.png')) });
      await waitFor(() => expect(added).toHaveBeenCalledTimes(3));
      copied('assets/dog.png');
      await screen.findByText(/assets\/dog\.png/);
      fireEvent.click(screen.getByRole('button', { name: 'Add picture' }));
      await waitFor(() => expect(edits).toHaveLength(2));
      expect(edits[1]).toMatchObject({ op: 'insertPicture', path: 'assets/dog.png', at: (alone as { at: number }).at });
    } finally {
      at.mockRestore();
    }
  });

  it('takes a picture out of the folder again when it is not wanted (issue #219)', async () => {
    const { back, added, edits } = await setup();
    added.mockImplementation(async (_kind, f) => `assets/${f.name}`);
    fireEvent.drop(header(), { dataTransfer: carried(file('cat.png')) });
    await screen.findByText(/assets\/cat\.png/);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    fireEvent.drop(header(), { dataTransfer: carried(file('dog.png')) });
    await screen.findByText(/assets\/dog\.png/);
    expect(back.mock.calls).toEqual([['assets/cat.png']]);
    // One that is put in stays.
    fireEvent.click(screen.getByRole('button', { name: 'Add picture' }));
    await waitFor(() => expect(edits).toHaveLength(1));
    expect(back).toHaveBeenCalledTimes(1);
  });

  it('does the same with a data file (issue #219)', async () => {
    const { back } = await setup();
    fireEvent.drop(header(), { dataTransfer: carried(file('b.csv')) });
    await screen.findByRole('combobox', { name: /file/i });
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    // The shell keeps it when the document draws from it.
    await waitFor(() => expect(back.mock.calls).toEqual([['data/b.csv']]));
  });

  it('says what it leaves out beside a document', async () => {
    await setup();
    fireEvent.drop(header(), { dataTransfer: carried(file('Letter.docx'), file('Other.docx'), file('a.png')) });
    await screen.findByRole('dialog', { name: 'Import Letter.docx?' });
    expect(screen.getByText('Quoin imports one document at a time, so it left out Other.docx and a.png.')).toBeTruthy();
  });

  it('asks before importing a document', async () => {
    const { imported, user } = await setup();
    const letter = file('Letter.docx');
    fireEvent.drop(header(), { dataTransfer: carried(letter) });
    await screen.findByRole('dialog', { name: 'Import Letter.docx?' });
    // A second drop waits its turn.
    fireEvent.drop(header(), { dataTransfer: carried(file('Other.docx')) });
    expect(screen.getByRole('dialog', { name: 'Import Letter.docx?' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Choose a folder' }));
    await waitFor(() => expect(imported).toHaveBeenCalledWith('/docs/new', letter));
  });

  it('lands a drop the shell took on whatever is under it', async () => {
    const { added } = await setup();
    document.elementFromPoint = () => header();
    const read = vi.fn(async () => new TextEncoder().encode('@book{a}').buffer as ArrayBuffer);
    await act(() => landShellDrop({ files: [{ name: 'refs.bib', folder: false }, { name: 'song.mp3', folder: false }], link: false, x: 5, y: 5 }, read));
    expect(await screen.findByText('Added refs.bib. Choose Citation to cite from it.')).toBeTruthy();
    // Nothing is read that Quoin would not take.
    expect(read.mock.calls).toEqual([[0]]);
    expect(await added.mock.calls[0]![1].text()).toBe('@book{a}');
  });

  it('says what can be dropped when something else is', async () => {
    const { edits } = await setup();
    fireEvent.drop(header(), { dataTransfer: carried(file('song.mp3')) });
    expect(await screen.findByText(/^Quoin cannot use song.mp3. You can drop pictures/)).toBeTruthy();
    fireEvent.drop(header(), { dataTransfer: carried(file('main.typ')) });
    expect(await screen.findByText(/Choose Open in the File menu/)).toBeTruthy();
    expect(edits).toEqual([]);
  });
});
