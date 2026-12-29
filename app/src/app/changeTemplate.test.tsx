// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Another template for a document that is written already (issue #368).

import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it, vi } from 'vitest';

import type { EditorView } from '../editor/visual/model.ts';
import sample from '../editor/visual/sample-view.json';
import type * as Desktop from '../shell/desktop.ts';
import { TYPING_PAUSE_MS } from '../shell/Toasts.tsx';
import { App } from './App.tsx';
import type { Backend, DocumentInfo } from './backend.ts';

type ShellEvents = Parameters<typeof Desktop.listenToShell>[0];

const shell = vi.hoisted(() => ({ on: null as ShellEvents | null, pending: [] as string[], asked: [] as string[] }));

vi.mock('../shell/desktop.ts', async (original) => ({
  ...(await original<typeof Desktop>()),
  listenToShell: async (on: ShellEvents) => ((shell.on = on), () => {}),
  takePendingOpens: async () => shell.pending.splice(0),
  recentDocuments: async () => [],
  setWindowUnsaved: async () => {},
  pickNewFolder: async (title: string) => (shell.asked.push(title), null),
}));

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('quoin.mode', 'basic');
  localStorage.setItem('quoin.author', 'Ada');
});

function setup() {
  const view = sample as EditorView;
  const info: DocumentInfo = { root: '/docs/notes', main: 'main.typ', name: 'notes', files: ['main.typ'] };
  let source = view.source;
  const changeTemplate = vi.fn(async (_id: string, _author: string) => ((source = 'New'), { files: ['main.typ', 'template/lib.typ'] }));
  const putTemplateBack = vi.fn(async () => ((source = view.source), { files: ['main.typ', 'template/lib.typ'] }));
  const seen = vi.fn();
  const backend: Backend = {
    kind: 'desktop',
    open: async () => info,
    create: async () => info,
    saveAs: async () => info,
    importDocument: async () => ({ document: info, notes: [] }),
    files: async () => info.files,
    read: async () => source,
    readIfThere: async () => null,
    write: async () => {},
    setSource: async () => {},
    compile: async () => ({ diagnostics: [], millis: 1, pages: [] }),
    exportDocument: async () => [],
    starters: async () => [
      { id: 'plain', name: 'Plain', description: '', own: false, slots: false },
      { id: 'report', name: 'Report', description: '', own: false, slots: true },
      { id: 'letter', name: 'Letter', description: '', own: false, slots: true },
    ],
    changeTemplate,
    putTemplateBack,
    visual: true,
    editorView: async (file, text) => (seen(file, text), { ...view, source: text }),
    editorEdit: async () => view,
    highlight: async () => [],
    jumpFromClick: async () => null,
    jumpFromCursor: async () => [],
  };
  render(<App backend={backend} />);
  return { changeTemplate, putTemplateBack, seen, was: view.source };
}

/** A click counts as typing, and a message waits for a pause in that. */
const patient = { timeout: 2 * TYPING_PAUSE_MS };

it('changes the template from the File menu, reads the files again and puts it back', async () => {
  shell.pending = ['/docs/notes'];
  const { changeTemplate, putTemplateBack, seen, was } = setup();
  await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
  act(() => shell.on!.menu('change-template'));
  const dialog = await screen.findByRole('dialog', { name: 'Change the template' });
  // Plain has nowhere to say what goes where, so it is not one to move to.
  await waitFor(() => expect(within(dialog).getAllByRole('radio')).toHaveLength(2));
  await userEvent.click(within(dialog).getByRole('radio', { name: /Letter/ }));
  await userEvent.click(within(dialog).getByRole('button', { name: 'Use this template' }));
  await waitFor(() => expect(changeTemplate).toHaveBeenCalledWith('letter', 'Ada'));
  await waitFor(() => expect(seen).toHaveBeenCalledWith('main.typ', 'New'));
  expect(await screen.findByText('This document is now in the template Letter.', {}, patient)).toBeTruthy();
  expect(screen.queryByRole('dialog')).toBeNull();
  await userEvent.click(screen.getByRole('button', { name: 'Put it back' }));
  await waitFor(() => expect(putTemplateBack).toHaveBeenCalledOnce());
  await waitFor(() => expect(seen).toHaveBeenLastCalledWith('main.typ', was));
  expect(await screen.findByText('The document is back in the template it had.', {}, patient)).toBeTruthy();
});

it('keeps the way back once the message has gone, and only once', async () => {
  shell.pending = ['/docs/notes'];
  const { putTemplateBack } = setup();
  await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
  const search = async () => {
    await userEvent.keyboard('{Control>}k{/Control}');
    await userEvent.type(await screen.findByRole('combobox'), 'old template');
    return screen.queryByRole('option', { name: /Put the old template back/ });
  };
  expect(await search()).toBeNull();
  await userEvent.keyboard('{Escape}');
  act(() => shell.on!.menu('change-template'));
  await userEvent.click(await screen.findByRole('button', { name: 'Use this template' }));
  await userEvent.click(await screen.findByRole('button', { name: 'Dismiss' }, patient));
  await userEvent.click((await search())!);
  await waitFor(() => expect(putTemplateBack).toHaveBeenCalledOnce());
  await waitFor(async () => expect(await search()).toBeNull());
});

it('says so when no document is open', async () => {
  shell.pending = [];
  setup();
  await waitFor(() => expect(shell.on).toBeTruthy());
  act(() => shell.on!.menu('change-template'));
  expect(await screen.findByText('Open the document that should have another template first.', {}, patient)).toBeTruthy();
});

it('starts from a template by its name in Find anything', async () => {
  setup();
  const user = userEvent.setup();
  await screen.findByRole('button', { name: /Find anything/ });
  await user.keyboard('{Control>}k{/Control}');
  await user.paste('letter');
  const [first] = await screen.findAllByRole('option');
  expect(first!.textContent).toContain('Start from Letter…');
  await user.keyboard('{Enter}');
  await waitFor(() => expect(shell.asked).toEqual(['New document']));
});
