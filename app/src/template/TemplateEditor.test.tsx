// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The template editor (issue #32) in the app: each control writes the
// template's look file, Undo takes changes back, and Save keeps them.

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, describe, expect, it } from 'vitest';

import { App } from '../app/App.tsx';
import type { Backend, DocumentInfo } from '../app/backend.ts';
import { runEditCommand } from '../shell/editCommands.ts';
import { LOOK_FILE } from './look.ts';

const LOOK = `# House style
[colours]
text = "#1a1a1a"
accent = "#9a3412"
tint = "#f5f5f4"

[fonts]
body = "Source Serif 4"
size = 10.5
leading = 0.65
justify = false

[page]
paper = "a4"
top = 25
left = 25
columns = 1
numbers = true

[grid]
columns = 12
`;

function setup(files: Record<string, string> = { 'main.typ': 'Words\n', [LOOK_FILE]: LOOK }) {
  const disk = new Map(Object.entries(files));
  const sent = new Map<string, string>();
  let compiles = 0;
  const info: DocumentInfo = { root: '/docs/report', main: 'main.typ', name: 'report', files: [...disk.keys()] };
  const backend: Backend = {
    kind: 'sample',
    open: async () => info,
    create: async () => info,
    saveAs: async () => info,
    files: async () => info.files,
    read: async (f) => disk.get(f) ?? '',
    write: async (f, t) => void disk.set(f, t),
    setSource: async (f, t) => void sent.set(f, t),
    compile: async () => ({ diagnostics: [], millis: 1, pages: [{ hash: `h${compiles++}`, width: 420, height: 595, svg: '<svg></svg>' }] }),
    exportDocument: async () => [],
    visual: false,
    editorView: async () => {
      throw new Error('no mapper here');
    },
    editorEdit: async () => {
      throw new Error('no mapper here');
    },
    highlight: async () => [],
    jumpFromClick: async () => null,
    jumpFromCursor: async () => [],
    fontFamilies: async () => [
      { name: 'Source Serif 4', from: 'quoin' },
      { name: 'Source Sans 3', from: 'quoin' },
      { name: 'Local Only', from: 'computer' },
    ],
  };
  render(<App backend={backend} />);
  return { disk, sent };
}

async function openEditor() {
  await userEvent.click(await screen.findByRole('button', { name: 'Template' }));
  await screen.findByRole('group', { name: 'Colours' });
}

describe('the template editor', () => {
  beforeEach(() => {
    localStorage.clear();
    localStorage.setItem('quoin.mode', 'basic');
  });

  it('opens beside the pages in Basic, with the finer settings left to Expert', async () => {
    setup();
    await openEditor();
    expect(document.querySelector('[data-panel="preview"]')).toBeTruthy();
    expect(document.querySelector('[data-panel="source"]')).toBeNull();
    expect(screen.queryByRole('group', { name: 'Grid' })).toBeNull();
    // Only what this template has is offered.
    expect(screen.queryByRole('textbox', { name: 'Headings' })).toBeNull();
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });

  it('writes each change to the template, and saves it with the document', async () => {
    const { disk, sent } = setup();
    await openEditor();
    const colour = screen.getByRole('textbox', { name: 'Text' });
    await userEvent.clear(colour);
    expect(screen.getByText(/six digits/).getAttribute('role')).toBe('alert');
    await userEvent.type(colour, '#00339a');
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Text' }), 'Source Sans 3');
    fireEvent.change(screen.getByRole('spinbutton', { name: 'Top' }), { target: { value: '30' } });
    await userEvent.click(screen.getByRole('checkbox', { name: 'Page numbers' }));
    const want = LOOK.replace('#1a1a1a', '#00339a').replace('Source Serif 4', 'Source Sans 3').replace('top = 25', 'top = 30').replace('numbers = true', 'numbers = false');
    await waitFor(() => expect(sent.get(LOOK_FILE)).toBe(want));
    expect(disk.get(LOOK_FILE)).toBe(LOOK);
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(disk.get(LOOK_FILE)).toBe(want));
    expect(disk.get('main.typ')).toBe('Words\n');
  });

  it('undoes and redoes with the buttons, the keys and the menu', async () => {
    const { sent } = setup();
    await openEditor();
    const undo = screen.getByRole('button', { name: /^Undo/ });
    expect(undo.getAttribute('aria-disabled')).toBe('true');
    const top = screen.getByRole('spinbutton', { name: 'Top' });
    const left = screen.getByRole('spinbutton', { name: 'Left' });
    fireEvent.change(top, { target: { value: '30' } });
    fireEvent.change(left, { target: { value: '40' } });
    const one = LOOK.replace('top = 25', 'top = 30');
    const two = one.replace('left = 25', 'left = 40');
    await waitFor(() => expect(sent.get(LOOK_FILE)).toBe(two));
    left.focus();
    fireEvent.keyDown(left, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(sent.get(LOOK_FILE)).toBe(one));
    expect((left as HTMLInputElement).value).toBe('25');
    // Still in the box, so the next press works too.
    expect(document.activeElement).toBe(left);
    fireEvent.keyDown(left, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(sent.get(LOOK_FILE)).toBe(LOOK));
    runEditCommand('redo', Date.now() + 5000);
    await waitFor(() => expect(sent.get(LOOK_FILE)).toBe(one));
    await userEvent.click(undo);
    await waitFor(() => expect(sent.get(LOOK_FILE)).toBe(LOOK));
    await userEvent.click(screen.getByRole('button', { name: /^Redo/ }));
    await waitFor(() => expect(sent.get(LOOK_FILE)).toBe(one));
  });

  it('warns about colours that are hard to read and fonts others may lack', async () => {
    setup();
    await openEditor();
    fireEvent.change(screen.getByLabelText('Pick a colour for links and highlights'), { target: { value: '#cccccc' } });
    expect(await screen.findByText(/Hard to read on white paper: 1.6 to 1/)).toBeTruthy();
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Text' }), 'Local Only');
    expect(await screen.findByText(/Only on this computer/)).toBeTruthy();
  });

  it('shows the grid and text settings in Expert', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    setup();
    await openEditor();
    expect(screen.getByRole('group', { name: 'Grid' })).toBeTruthy();
    expect(screen.getByRole('spinbutton', { name: 'Space between lines' })).toBeTruthy();
    expect(document.querySelector('[data-panel="source"]')).toBeTruthy();
  });

  it('says so when the file has a mistake', async () => {
    const { sent } = setup({ 'main.typ': 'Words\n', [LOOK_FILE]: '[colours\n' });
    await userEvent.click(await screen.findByRole('button', { name: 'Template' }));
    expect(await screen.findByText(/has a mistake in it/)).toBeTruthy();
    expect(sent.size).toBe(0);
  });

  it('is not offered for a document without a template', async () => {
    setup({ 'main.typ': 'Words\n' });
    await screen.findByRole('button', { name: 'Save' });
    expect(screen.queryByRole('button', { name: 'Template' })).toBeNull();
  });
});
