// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A document sent as one file (issue #279): making one, and opening one.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { EditorView } from '../editor/visual/model.ts';
import sample from '../editor/visual/sample-view.json';
import type * as Desktop from '../shell/desktop.ts';
import { TYPING_PAUSE_MS } from '../shell/Toasts.tsx';
import { App } from './App.tsx';
import type { Backend, DocumentInfo } from './backend.ts';

type ShellEvents = Parameters<typeof Desktop.listenToShell>[0];

const shell = vi.hoisted(() => ({ on: null as ShellEvents | null, pending: ['/docs/report'], asked: vi.fn(async () => '/docs/theirs') }));

vi.mock('../shell/desktop.ts', async (original) => ({
  ...(await original<typeof Desktop>()),
  listenToShell: async (on: ShellEvents) => ((shell.on = on), () => {}),
  takePendingOpens: async () => shell.pending.splice(0),
  recentDocuments: async () => [],
  setWindowUnsaved: async () => {},
  pickNewFolder: shell.asked,
  checkImport: async (source: string) => {
    if (source.endsWith('.doc')) throw 'That file is from Word 2003 or older (.doc).';
  },
  pickSavePath: async (_title: string, name: string) => `/out/${name}`,
}));

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('quoin.mode', 'basic');
  shell.pending = ['/docs/report'];
  shell.asked.mockClear();
});

function setup() {
  const view = sample as EditorView;
  const info: DocumentInfo = { root: '/docs/report', main: 'main.typ', name: 'report', files: ['main.typ'] };
  const opened = vi.fn(async (_path: string) => info);
  const imported = vi.fn(async (_path: string, _source: string | File) => ({ document: { ...info, root: '/docs/theirs', name: 'theirs' }, notes: [] }));
  const send = vi.fn(async () => {});
  const backend: Backend = {
    kind: 'desktop',
    open: opened,
    create: async () => info,
    saveAs: async () => info,
    importDocument: imported,
    files: async () => info.files,
    read: async () => view.source,
    readIfThere: async () => null,
    write: async () => {},
    setSource: async () => {},
    compile: async () => ({ diagnostics: [], millis: 1, pages: [] }),
    exportDocument: async () => [],
    parcel: { contents: async () => ({ files: 1, unsure: false, others: ['pay.csv'], versions: false, fonts: [], packages: [] }), send },
    visual: true,
    editorView: async () => view,
    editorEdit: async () => view,
    highlight: async () => [],
    jumpFromClick: async () => null,
    jumpFromCursor: async () => [],
  };
  render(<App backend={backend} />);
  return { opened, imported, send };
}

describe('a document sent as one file (issue #279)', () => {
  it('is made from the File menu', async () => {
    const { send } = setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => shell.on!.menu('send'));
    await userEvent.click(await screen.findByRole('checkbox', { name: 'With the other file in its folder' }));
    await userEvent.click(screen.getByRole('button', { name: 'Choose where to save' }));
    await waitFor(() => expect(send).toHaveBeenCalledWith('/out/report.quoin', { comments: false, others: true, versions: false }));
    // A tick counts as typing, and a message waits for a pause in that.
    expect(await screen.findByText('Made report.quoin. It is ready to send.', {}, { timeout: 2 * TYPING_PAUSE_MS })).toBeTruthy();
  });

  it('opens into a folder of its own, from a double-click or the menu', async () => {
    shell.pending = ['/mail/Report.quoin'];
    const { opened, imported } = setup();
    await waitFor(() => expect(imported).toHaveBeenCalledWith('/docs/theirs', '/mail/Report.quoin'));
    expect(await screen.findByText('This is your own copy of Report.quoin, in the folder you chose.')).toBeTruthy();
    act(() => shell.on!.open('/mail/Other.QUOIN'));
    await waitFor(() => expect(imported).toHaveBeenLastCalledWith('/docs/theirs', '/mail/Other.QUOIN'));
    expect(opened).not.toHaveBeenCalled();
  });

  it('offers to import a Word file chosen in Open (#554)', async () => {
    const { opened, imported } = setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => shell.on!.open('C:\\docs\\Plan.docx'));
    await screen.findByRole('dialog', { name: 'Import Plan.docx?' });
    await userEvent.click(screen.getByRole('button', { name: 'Choose a folder' }));
    await waitFor(() => expect(imported).toHaveBeenCalledWith('/docs/theirs', 'C:\\docs\\Plan.docx'));
    expect(opened).not.toHaveBeenCalledWith('C:\\docs\\Plan.docx');
  });

  it('says that it cannot read an old Word file before it asks for a folder (issue #584)', async () => {
    const { imported } = setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => shell.on!.open('C:\\docs\\Plan.doc'));
    await userEvent.click(await screen.findByRole('button', { name: 'Choose a folder' }));
    expect(await screen.findByText('That file is from Word 2003 or older (.doc).')).toBeTruthy();
    expect(shell.asked).not.toHaveBeenCalled();
    expect(imported).not.toHaveBeenCalled();
  });

  it('asks before opening one that is dropped', async () => {
    const { imported } = setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const file = new File(['x'], 'Report.quoin');
    fireEvent.drop(document.querySelector('header')!, { dataTransfer: { files: [file], types: ['Files'], items: [], getData: () => '', dropEffect: '' } });
    await screen.findByRole('dialog', { name: 'Open Report.quoin?' });
    await userEvent.click(screen.getByRole('button', { name: 'Choose a folder' }));
    await waitFor(() => expect(imported).toHaveBeenCalledWith('/docs/theirs', file));
  });
});
