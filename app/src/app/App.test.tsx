// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from './App.tsx';
import { StoreProvider, useStore } from './store.tsx';
import { DocumentView } from './DocumentView.tsx';
import { useWorkspace } from '../layout/useWorkspace.ts';
import type { Backend, Compiled, DocumentInfo, ExportFormat } from './backend.ts';
import { ExportFailed, sampleBackend } from './backend.ts';
import { charRange } from '../editor/SourceEditor.tsx';
import { reloadHints } from './hints.ts';
import type { Edit, EditorView } from '../editor/visual/model.ts';
import type { WantedStyle } from '../editor/visual/StyleDialog.tsx';
import fresh from '../editor/visual/new-view.json';
import sample from '../editor/visual/sample-view.json';
import { SHORTCUTS, chordKeys } from '../shell/shortcuts.ts';
import { Toasts, TYPING_PAUSE_MS } from '../shell/Toasts.tsx';

/** A backend that records calls and draws one page whose hash follows the text. */
function fakeBackend(files: Record<string, string>, diagnostics: Compiled['diagnostics'] = []) {
  const texts = new Map(Object.entries(files));
  const calls: { compile: string[][]; setSource: [string, string][]; write: [string, string][]; clicks: [number, number, number][]; carets: [string, number][] } = { compile: [], setSource: [], write: [], clicks: [], carets: [] };
  const info = (): DocumentInfo => ({ root: '/docs/report', main: 'main.typ', name: 'report', files: [...texts.keys()].sort() });
  const backend: Backend = {
    kind: 'sample',
    open: async () => info(),
    create: async () => info(),
    saveAs: async () => info(),
    files: async () => info().files,
    read: async (f) => texts.get(f) ?? '',
    write: async (f, t) => {
      calls.write.push([f, t]);
      texts.set(f, t);
    },
    setSource: async (f, t) => {
      calls.setSource.push([f, t]);
      texts.set(f, t);
    },
    compile: async (known) => {
      calls.compile.push(known);
      const hash = `h${texts.get('main.typ')!.length}`;
      return { diagnostics, millis: 3.2, pages: [{ hash, width: 420, height: 595, ...(known.includes(hash) ? {} : { svg: `<svg data-hash="${hash}"></svg>` }) }] };
    },
    exportDocument: async () => [],
    visual: false,
    editorView: async () => {
      throw new Error('no mapper here');
    },
    editorEdit: async () => {
      throw new Error('no mapper here');
    },
    highlight: async () => [],
    jumpFromClick: async (page, x, y) => {
      calls.clicks.push([page, x, y]);
      return { kind: 'source', file: 'main.typ', offset: 6 };
    },
    jumpFromCursor: async (file, offset) => {
      calls.carets.push([file, offset]);
      return [{ page: 0, x: 72, y: 72 }];
    },
  };
  return { backend, calls };
}

beforeEach(() => {
  localStorage.clear();
  reloadHints();
  document.documentElement.removeAttribute('data-page');
  document.documentElement.removeAttribute('data-reading');
});

/** Basic opens on the writing page alone; these tests also need the pages beside it. */
/** Puts the pages beside the writing: Expert, where they sit side by side. */
async function showPages() {
  await screen.findByRole('button', { name: 'Pages' });
  const hidden = screen.queryByRole('button', { name: 'Pages', pressed: false });
  if (hidden) await userEvent.setup().click(hidden);
}

async function startIn(mode: 'Basic' | 'Expert') {
  const user = userEvent.setup();
  await user.click(await screen.findByRole('radio', { name: new RegExp(mode) })); // nosemgrep: javascript.lang.security.audit.detect-non-literal-regexp.detect-non-literal-regexp (test names from a fixed list)
  await user.click(screen.getByRole('button', { name: `Start in ${mode}` }));
  return user;
}

describe('first open', () => {
  it('asks Basic or Expert once and keeps the answer', async () => {
    const { unmount } = render(<App backend={sampleBackend()} />);
    expect(await screen.findByRole('dialog', { name: 'Welcome to Quoin' })).toBeTruthy();
    await startIn('Basic');
    expect(localStorage.getItem('quoin.mode')).toBe('basic');
    unmount();
    render(<App backend={sampleBackend()} />);
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    expect(screen.queryByRole('dialog', { name: 'Welcome to Quoin' })).toBeNull();
  });
});

describe('the start screen', () => {
  it('opens a sample as a document of the person’s own', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = fakeBackend({ 'main.typ': '= Walking to school' });
    const asked: string[] = [];
    const { container } = render(
      <App
        backend={{
          ...backend,
          open: () => Promise.reject(new Error('Nothing yet')),
          samples: async () => [{ id: 'report', name: 'Walking to school', description: 'A short report.' }],
          openSample: async (id) => {
            asked.push(id);
            return backend.open('');
          },
        }}
      />,
    );
    const samples = await screen.findByRole('region', { name: 'Samples' });
    const result = await axe.run(container, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => v.id)).toEqual([]);
    // A double-click, as on Windows, still opens it once (#182).
    await userEvent.setup().dblClick(within(samples).getByRole('button', { name: /Walking to school/ }));
    expect(await screen.findByRole('textbox', { name: 'Text of main.typ' })).toBeTruthy();
    expect(asked).toEqual(['report']);
  });
});

describe('opening another document over unsaved writing (#160)', () => {
  it('asks first, keeps the writing on Cancel and replaces it only on Don’t save', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = fakeBackend({ 'main.typ': 'Hello' });
    const asked: string[] = [];
    render(
      <App
        backend={{
          ...backend,
          samples: async () => [{ id: 'report', name: 'Walking to school', description: 'A short report.' }],
          openSample: async (id) => {
            asked.push(id);
            return backend.open('');
          },
        }}
      />,
    );
    const user = userEvent.setup();
    const editor = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });
    await user.type(editor, '!');
    expect(await screen.findByText('Not saved')).toBeTruthy();
    const runSample = async () => {
      await user.keyboard('{Control>}k{/Control}');
      await user.keyboard('Walking to school');
      await user.keyboard('{Enter}');
      return screen.findByRole('dialog', { name: /^Save the changes to/ });
    };
    let ask = await runSample();
    expect(ask.textContent).toContain('Another document is about to open');
    await user.click(within(ask).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog', { name: /^Save the changes to/ })).toBeNull());
    expect(asked).toEqual([]);
    expect(screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' }).value).toBe('Hello!');
    ask = await runSample();
    await user.click(within(ask).getByRole('button', { name: 'Don’t save' }));
    await waitFor(() => expect(asked).toEqual(['report']));
  });
});

describe('the document', () => {
  it('shows the source beside its page', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    render(<App backend={sampleBackend()} />);
    await showPages();
    const editor = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });
    expect(editor.value).toContain('= A short report');
    const pages = screen.getByRole('region', { name: 'Pages' });
    await waitFor(() => expect(within(pages).getAllByRole('listitem', { name: /^Page / })).toHaveLength(1));
    expect(pages.querySelector('svg')).toBeTruthy();
  });

  it('sends each edit and asks only for pages it does not hold', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend, calls } = fakeBackend({ 'main.typ': 'Hello' });
    render(<App backend={backend} />);
    await showPages();
    const user = userEvent.setup();
    const editor = await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await waitFor(() => expect(calls.compile).toHaveLength(1));
    await user.type(editor, '!');
    await waitFor(() => expect(calls.setSource).toEqual([['main.typ', 'Hello!']]));
    await waitFor(() => expect(calls.compile.length).toBeGreaterThan(1));
    expect(calls.compile.at(-1)).toEqual(['h5']);
    expect(await screen.findByText('Not saved')).toBeTruthy();
    await waitFor(() => expect(document.querySelector('[data-hash="h6"]')).toBeTruthy());
  });

  it('saves unsaved text with Ctrl+S', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, calls } = fakeBackend({ 'main.typ': 'Hello' });
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const editor = await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await user.type(editor, '!');
    await user.keyboard('{Control>}s{/Control}');
    await waitFor(() => expect(calls.write).toEqual([['main.typ', 'Hello!']]));
    await waitFor(() => expect(screen.queryByText('Not saved')).toBeNull());
  });

  it('takes the person to the text of an error', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const text = 'Café #nope';
    const { backend } = fakeBackend({ 'main.typ': text }, [{ severity: 'error', message: 'unknown variable: nope', file: 'main.typ', range: [6, 11] }]);
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole('button', { name: 'Show me' }));
    const editor = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });
    await waitFor(() => expect(editor.value.slice(editor.selectionStart, editor.selectionEnd)).toBe('#nope'));
    // It is said once it has stayed a while (SaidProblems).
    await waitFor(() => expect(screen.getAllByRole('status').some((s) => s.textContent === '1 error: unknown variable: nope')).toBe(true), { timeout: 3000 });
  });
});

describe('the visual editor (issue #12)', () => {
  /** A desktop-like backend whose mapper answers the sample view and appends a mark per edit. */
  function visualBackend() {
    const made = fakeBackend({ 'main.typ': sample.source });
    const edits: Edit[] = [];
    const views: [string, string][] = [];
    let source = sample.source;
    made.backend.visual = true;
    made.backend.editorView = async (file, text) => {
      views.push([file, text]);
      source = text;
      return { ...(sample as EditorView), source };
    };
    made.backend.editorEdit = async (_file, edit) => {
      edits.push(edit);
      if (edit.op === 'undo') throw new Error('Nothing to undo.');
      source = `${source}// edited\n`;
      return { ...(sample as EditorView), source };
    };
    return { ...made, edits, views };
  }

  it('opens in the visual editor and sends edits through the mapper, not as text', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, calls, edits, views } = visualBackend();
    render(<App backend={backend} />);
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    expect(views).toEqual([['main.typ', sample.source]]);
    expect(within(box).getByRole('heading', { name: /^Café notes/ })).toBeTruthy();
    await waitFor(() => expect(calls.compile).toHaveLength(1));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits).toHaveLength(1));
    expect(await screen.findByText('Not saved')).toBeTruthy();
    await waitFor(() => expect(calls.compile.length).toBeGreaterThan(1));
    // The shell already holds the new text; asking for the view again would lose its undo.
    expect(calls.setSource).toEqual([]);
    expect(views).toHaveLength(1);
  });

  it('lists the headings under the file in Basic, goes to one, and moves a section (issue #351)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, edits, calls } = visualBackend();
    const under = (sample as EditorView).blocks.find((b) => b.kind.type === 'list_item')!;
    const later = under.range.start;
    const sections = [...(sample as EditorView).sections!, { level: 2, text: 'Boats', start: later, block: under.index, nth: 1 }];
    const plain = backend.editorView!;
    backend.editorView = async (file, text) => ({ ...(await plain(file, text)), sections });
    const edit = backend.editorEdit!;
    backend.editorEdit = async (...asked) => ({ ...(await edit(...asked)), sections });
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const list = within(await within(screen.getByRole('list', { name: 'Files' })).findByRole('list', { name: 'Headings' }));
    await user.click(list.getByRole('button', { name: 'Boats' }));
    await waitFor(() => expect(document.activeElement).toBe(box));
    await waitFor(() => expect(calls.carets.at(-1)![1]).toBeGreaterThanOrEqual(later));
    expect(list.getByRole('button', { name: 'Boats' }).getAttribute('aria-current')).toBe('location');
    await user.keyboard('{Control>}k{/Control}');
    await user.keyboard('boats');
    expect(screen.getByRole('option', { name: /^Boats/ })).toBeTruthy();
    await user.keyboard('{Escape}');
    await user.click(list.getByRole('button', { name: 'Move Boats up' }));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'moveSection', block: sections[1]!.block, place: 'up' }));
    fireEvent.keyDown(list.getByRole('button', { name: 'Boats' }), { key: 'ArrowRight', altKey: true });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'moveSection', block: sections[1]!.block, place: 'in' }));
    await user.click(list.getByRole('button', { name: 'Boats' }));
    await waitFor(() => expect(document.activeElement).toBe(box));
    await user.keyboard('{Control>}k{/Control}');
    await user.type(await screen.findByRole('combobox'), 'out a level');
    await user.click(await screen.findByRole('option', { name: /out a level/ }));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'moveSection', block: sections[1]!.block, place: 'out' }));
    // A second press while the first is under way would name what stands there now.
    let answer = () => {};
    const slow = backend.editorEdit;
    backend.editorEdit = (...asked) => new Promise((done) => (answer = () => void slow(...asked).then(done)));
    const count = edits.length;
    const row = list.getByRole('button', { name: 'Boats' });
    fireEvent.keyDown(row, { key: 'ArrowUp', altKey: true });
    fireEvent.keyDown(row, { key: 'ArrowUp', altKey: true });
    await act(async () => new Promise((done) => setTimeout(done, 20)));
    await act(async () => answer());
    await act(async () => new Promise((done) => setTimeout(done, 20)));
    expect(edits).toHaveLength(count + 1);
    // Nor does one move a heading that has changed since the list was drawn.
    backend.editorEdit = async (...asked) => ({ ...(await edit(...asked)), sections: [sections[0]!, { ...sections[1]!, text: 'Trains' }] });
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.keyDown(row, { key: 'ArrowUp', altKey: true });
    expect(await screen.findByText('The headings have just changed. Try again.')).toBeTruthy();
    expect(edits.filter((e) => e.op === 'moveSection')).toHaveLength(4);
  });

  it('takes the number off a heading, and gives it back (issue #387)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, edits } = visualBackend();
    const { block } = (sample as EditorView).sections![0]!;
    const { editorView: plain, compile } = backend;
    let unnumbered = false;
    backend.editorView = async (file, text) => {
      const view = await plain!(file, text);
      return { ...view, blocks: view.blocks.map((b) => (b.index === block ? { ...b, unnumbered } : b)) };
    };
    backend.compile = async (...of) => ({ ...(await compile(...of)), printed: { references: {}, beside: { 'main.typ': { headings: ['1'], figures: [], equations: [] } } } });
    const user = userEvent.setup();
    for (const name of ['Take the number off the heading', 'Give the heading its number back']) {
      const { unmount } = render(<App backend={backend} />);
      const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
      await waitFor(() => expect(box.querySelector('[data-before="1"]')).toBeTruthy());
      box.focus();
      await user.keyboard('{Control>}k{/Control}');
      await user.type(await screen.findByRole('combobox'), 'number heading');
      await user.click(await screen.findByRole('option', { name: new RegExp(name) }));
      await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setNumbered', block, on: unnumbered }));
      unnumbered = true;
      unmount();
    }
  });

  it('says in a cross-reference what the page prints (issue #325)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = visualBackend();
    const compile = backend.compile;
    backend.compile = async (...of) => ({ ...(await compile(...of)), printed: { references: { intro: 'Section 1' }, beside: {} } });
    render(<App backend={backend} />);
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await waitFor(() => expect(box.querySelector('.q-chip-ref')?.textContent).toContain('Section 1'));
  });

  it('saves, and shows in Typst, what was typed a moment before (issue #323)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, calls } = visualBackend();
    let answer = () => {};
    const editorEdit = backend.editorEdit;
    backend.editorEdit = async (...edit) => {
      await new Promise<void>((done) => (answer = done));
      return editorEdit(...edit);
    };
    render(<App backend={backend} />);
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.keyDown(box, { key: 's', code: 'KeyS', ctrlKey: true });
    await act(() => new Promise((then) => setTimeout(then, 20)));
    expect(calls.write).toEqual([]);
    answer();
    await waitFor(() => expect(calls.write).toEqual([['main.typ', `${sample.source}// edited\n`]]));
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.click(screen.getByRole('button', { name: 'Typst' }));
    await act(() => new Promise((then) => setTimeout(then, 20)));
    expect(screen.queryByRole('textbox', { name: 'Text of main.typ' })).toBeNull();
    answer();
    expect((await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' })).value).toBe(`${sample.source}// edited\n// edited\n`);
  });

  it('switches to Typst and back, and remembers the choice', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = visualBackend();
    const { unmount } = render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.click(screen.getByRole('button', { name: 'Typst', pressed: false }));
    const source = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });
    expect(source.value).toBe(sample.source);
    expect(screen.queryByRole('combobox', { name: 'Kind of block' })).toBeNull();
    unmount();
    render(<App backend={backend} />);
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await user.click(screen.getByRole('button', { name: 'Visual', pressed: false }));
    expect(await screen.findByRole('textbox', { name: 'Visual editor for main.typ' })).toBeTruthy();
    expect(localStorage.getItem('quoin.editor')).toBe('visual');
  });

  it('goes from the pages to either kind of writing', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = visualBackend();
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    for (const [kind, name] of [['Visual', 'Visual editor for main.typ'], ['Typst', 'Text of main.typ']] as const) {
      await user.click(screen.getByRole('button', { name: 'Pages', pressed: false }));
      await waitFor(() => expect(screen.queryByRole('textbox', { name: /main\.typ/ })).toBeNull());
      await user.click(screen.getByRole('button', { name: kind, pressed: false }));
      expect(await screen.findByRole('textbox', { name })).toBeTruthy();
    }
  });

  it('says why an edit was refused, quietly', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = visualBackend();
    render(<App backend={backend} />);
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    fireEvent.keyDown(box, { key: 'z', ctrlKey: true });
    expect(await screen.findByText('Nothing to undo.', {}, { timeout: 4000 })).toBeTruthy();
  });

  it('keeps a new style that cannot go where the cursor is, and says so (issue #305)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend } = visualBackend();
    const made: string[] = [];
    backend.saveStyle = async (style) => (made.push(style.label), 'aside');
    backend.editorEdit = async () => Promise.reject(new Error('That cannot be done here.'));
    // A click on the page lands in a paragraph.
    const at = new TextEncoder().encode(sample.source.slice(0, sample.source.indexOf('Some '))).length + 2;
    backend.jumpFromClick = async () => ({ kind: 'source', file: 'main.typ', offset: at });
    const read = vi.spyOn(backend, 'files');
    render(<App backend={backend} />);
    await showPages();
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.click(await waitFor(() => document.querySelector<HTMLElement>('[data-page="0"]')!));
    // The cursor starts in the heading. The keyboard goes to the paragraph with it, which closes a menu.
    await waitFor(() => expect(screen.getByRole('combobox', { name: 'Kind of block' })).toHaveProperty('value', 'paragraph'));
    await user.click(await screen.findByRole('button', { name: 'More' }));
    await user.click(await screen.findByRole('button', { name: 'Styles' }));
    const dialog = await screen.findByRole('dialog', { name: 'Styles of your own' });
    await user.type(within(dialog).getByRole('textbox', { name: 'Name' }), 'Aside');
    read.mockClear();
    await user.click(within(dialog).getByRole('button', { name: 'Make it and use it here' }));
    expect(await screen.findByText(/^Made Aside, but .* That cannot be done here\.$/)).toBeTruthy();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(made).toEqual(['Aside']);
    // The styles' file has changed, for the list of files and wherever it is open.
    expect(read).toHaveBeenCalled();
  });

  it.each([
    ['puts a paragraph in a box', 'callout', { name: 'boxed', label: 'Boxed', look: { fill: '#eef2f7' } }],
    ['sets in the lines of a paragraph after the first', 'hanging', { name: 'hanging-indent', label: 'Hanging indent', look: { hang: 1.27 } }],
  ])('%s by a style that it makes once', async (_, asked, { name, label, look }) => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend, edits } = visualBackend();
    const made: WantedStyle[] = [];
    backend.saveStyle = async (style) => (made.push(style), name);
    const at = new TextEncoder().encode(sample.source.slice(0, sample.source.indexOf('Some '))).length + 2;
    backend.jumpFromClick = async () => ({ kind: 'source', file: 'main.typ', offset: at });
    render(<App backend={backend} />);
    await showPages();
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.click(await waitFor(() => document.querySelector<HTMLElement>('[data-page="0"]')!));
    await waitFor(() => expect(screen.getByRole('combobox', { name: 'Kind of block' })).toHaveProperty('value', 'paragraph'));
    await user.keyboard('{Control>}k{/Control}');
    await user.type(await screen.findByRole('combobox'), asked);
    await user.keyboard('{Enter}');
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'setParagraphStyle', style: name }));
    expect(made).toMatchObject([{ name: null, label, paragraph: true, look }]);
  });

  it('asks for alt text on every picture and writes it through the mapper (issue #18)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, edits } = visualBackend();
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const note = await screen.findByText('1 picture has no alt text');
    await user.click(within(note).getByRole('button', { name: 'Add alt text' }));
    const dialog = await screen.findByRole('dialog', { name: 'Add alt text' });
    const save = within(dialog).getByRole('button', { name: 'Save alt text' });
    expect((save as HTMLButtonElement).disabled).toBe(true);
    await user.type(within(dialog).getByRole('textbox', { name: 'Alt text' }), 'A small black dot');
    await user.click(save);
    const bytes = (s: string) => new TextEncoder().encode(s).length;
    const start = bytes(sample.source.slice(0, sample.source.indexOf('image(')));
    const end = bytes(sample.source.slice(0, sample.source.indexOf(', caption')));
    await waitFor(() => expect(edits).toEqual([{ op: 'setPicture', from: start, to: end, alt: 'A small black dot' }]));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('shows table controls while the cursor is in a cell (issue #18)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend, edits } = visualBackend();
    // A click on the page lands in the "Ann" cell.
    const ann = new TextEncoder().encode(sample.source.slice(0, sample.source.indexOf('[Ann]'))).length + 2;
    backend.jumpFromClick = async () => ({ kind: 'source', file: 'main.typ', offset: ann });
    render(<App backend={backend} />);
    await showPages();
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    expect(screen.queryByRole('toolbar', { name: 'Table' })).toBeNull();
    const page = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[data-page="0"]');
      if (!el) throw new Error('no page yet');
      return el;
    });
    await user.click(page);
    const tools = await screen.findByRole('toolbar', { name: 'Table' });
    // Over the writing only: the pages beside it have a bar of their own.
    expect(tools.closest('[data-panel]')?.getAttribute('data-panel')).toBe('source');
    await user.click(within(tools).getByRole('button', { name: 'Add row below' }));
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'changeTable', row: 1, change: 'rowBelow' }));
    expect(within(tools).getByRole('button', { name: 'Header row' }).getAttribute('aria-pressed')).toBe('true');
    await user.click(within(tools).getByRole('button', { name: 'Header row' }));
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'changeTable', change: 'header' }));
    await user.click(within(tools).getByRole('button', { name: 'Merge with next cell' }));
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'changeTable', row: 1, column: 0, change: 'mergeRight' }));
    expect(within(tools).queryByRole('button', { name: 'Split cell' })).toBeNull();
    // Lists can stand in a cell, headings cannot.
    const kinds = within(screen.getByRole('combobox', { name: 'Kind of block' })).getAllByRole('option');
    expect(kinds.map((o) => o.textContent)).toEqual(['Paragraph', 'Heading 1', 'Heading 2', 'Heading 3', 'Bulleted item', 'Numbered item']);
  });

  it('a click on a page puts the visual cursor at the text that drew it (issue #13)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend, calls } = visualBackend();
    render(<App backend={backend} />);
    await showPages();
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const page = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[data-page="0"]');
      if (!el) throw new Error('no page yet');
      return el;
    });
    await user.click(page);
    await waitFor(() => expect(calls.clicks).toHaveLength(1));
    // The fake answers byte 6, the middle of the two-byte é in "= Café
    // notes", so the cursor lands just after the é (byte 7), never inside it.
    await waitFor(() => expect(calls.carets.at(-1)).toEqual(['main.typ', 7]));
    const sel = document.getSelection();
    expect(sel?.anchorNode?.textContent).toBe('Café notes ');
    expect(sel?.anchorOffset).toBe(4);
  });

  it('edits locked Typst in the drawer and nowhere else (issue #15)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend, edits } = visualBackend();
    const bytes = (s: string) => new TextEncoder().encode(s).length;
    const start = bytes(sample.source.slice(0, sample.source.indexOf('#mystery')));
    const end = bytes(sample.source.slice(0, sample.source.indexOf(' here.')));
    backend.jumpFromClick = async () => ({ kind: 'source', file: 'main.typ', offset: start });
    render(<App backend={backend} />);
    await showPages();
    const user = userEvent.setup();
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const page = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[data-page="0"]');
      if (!el) throw new Error('no page yet');
      return el;
    });
    await user.click(page);
    await waitFor(() => expect(document.activeElement).toBe(box));
    fireEvent.keyDown(box, { key: 'ArrowRight', keyCode: 39 });
    fireEvent.keyDown(box, { key: 'Enter' });
    const area = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Typst' });
    expect(area.value).toBe('#mystery(1)');
    await user.clear(area);
    await user.type(area, '#mystery(2)');
    await user.click(screen.getByRole('button', { name: 'Save Typst' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'replaceLocked', from: start, to: end, text: '#mystery(2)' }]));
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Edit locked Typst' })).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(box));
  });

  it('adds a cross-reference from the Insert bar, and the outline moves the visual cursor (issue #19)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    localStorage.setItem('quoin.presets', JSON.stringify({ current: 'academic', own: [] }));
    const { backend, edits, calls } = visualBackend();
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const outline = within(await screen.findByRole('region', { name: 'Outline' }));
    await user.click(outline.getByRole('button', { name: 'Café notes' }));
    // The cursor goes to the heading's first word, after "= ".
    await waitFor(() => expect(calls.carets.at(-1)).toEqual(['main.typ', 2]));
    await waitFor(() => expect(document.activeElement).toBe(box));
    const bar = within(screen.getByRole('toolbar', { name: 'Writing tools' }));
    await user.click(bar.getByRole('button', { name: 'Cross-reference' }));
    const dialog = within(await screen.findByRole('dialog', { name: 'Add a cross-reference' }));
    await user.click(dialog.getByRole('radio', { name: /A small dot/ }));
    await user.click(dialog.getByRole('button', { name: 'Add cross-reference' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'insertReference', at: 2, label: 'dot' }]));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  it('shows, marks, answers and resolves comments kept beside the document (issue #28)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    localStorage.setItem('quoin.presets', JSON.stringify({ current: 'editor', own: [] }));
    localStorage.setItem('quoin.author', 'Bea');
    const { backend, calls } = visualBackend();
    const at = sample.source.indexOf('Café notes');
    const sidecar = { format: 1, threads: [{ id: 'c-1', file: 'main.typ', quote: 'Café notes', prefix: sample.source.slice(0, at), suffix: '', near: at, messages: [{ author: 'Ann', at: '2026-12-21T19:00:00.000Z', text: 'A better title?' }] }] };
    const read = backend.read;
    backend.read = async (f) => (f === '.quoin/comments.json' ? (calls.write.filter(([w]) => w === f).at(-1)?.[1] ?? JSON.stringify(sidecar)) : read(f));
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const panel = within(await screen.findByRole('region', { name: 'Comments' }));
    const thread = within(await panel.findByRole('listitem', { name: 'Comment on “Café notes”' }));
    expect(thread.getByText('A better title?')).toBeTruthy();
    await waitFor(() => expect([...box.querySelectorAll('.q-commented')].map((e) => e.textContent).join('')).toBe('Café notes'));

    await user.type(thread.getByRole('textbox', { name: 'Reply to comment on “Café notes”' }), 'Agreed');
    await user.click(thread.getByRole('button', { name: 'Reply' }));
    expect(thread.getByText('Agreed')).toBeTruthy();
    const written = () => JSON.parse(calls.write.filter(([f]) => f === '.quoin/comments.json').at(-1)![1]) as typeof sidecar & { threads: { resolved?: boolean }[] };
    expect(written().threads[0]!.messages.map((m) => [m.author, m.text])).toEqual([
      ['Ann', 'A better title?'],
      ['Bea', 'Agreed'],
    ]);

    await user.click(thread.getByRole('button', { name: 'Resolve' }));
    expect(written().threads[0]!.resolved).toBe(true);
    expect(panel.queryByRole('list', { name: 'Resolved comments' })).toBeNull();
    await waitFor(() => expect(box.querySelectorAll('.q-commented')).toHaveLength(0));
    await user.click(panel.getByRole('button', { name: 'Show 1 resolved comment' }));
    expect(within(panel.getByRole('list', { name: 'Resolved comments' })).getByText('Agreed')).toBeTruthy();

    // With nothing selected, a comment is on the word the cursor is in.
    fireEvent.keyDown(box, { key: 'k', code: 'KeyK', ctrlKey: true, altKey: true });
    const asked = within(await screen.findByRole('dialog', undefined, { timeout: TYPING_PAUSE_MS + 1000 }));
    expect(asked.getByText('Café', { exact: false })).toBeTruthy();
    await user.type(asked.getByRole('textbox', { name: /comment/i }), 'Which one?');
    await user.click(asked.getByRole('button', { name: /^(Add c|C)omment$/ }));
    await waitFor(() => expect(written().threads.at(-1)).toMatchObject({ quote: 'Café' }));

    const result = await axe.run(screen.getByRole('region', { name: 'Comments' }), { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });

  it('puts the comments away in Basic, and brings them back (#298)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = visualBackend();
    const said = (id: string, file: string, quote: string) => ({ id, file, quote, prefix: '', suffix: '', near: 0, messages: [{ author: 'Ann', at: '', text: 'Hm' }] });
    const read = backend.read;
    backend.read = async (f) => (f === '.quoin/comments.json' ? JSON.stringify({ format: 1, threads: [said('a', 'main.typ', 'Café notes'), said('b', 'other.typ', 'x')] }) : read(f));
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const panel = () => screen.queryByRole('region', { name: 'Comments' });
    // They were there all along, and the line at the foot says so.
    await user.click(await screen.findByRole('button', { name: '2 comments' }));
    expect(panel()).toBeTruthy();
    expect(screen.queryByRole('button', { name: '2 comments' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Close the comments' }));
    expect(panel()).toBeNull();
    // The pages have no comments on them, so asking for them goes back to the writing.
    await user.click(screen.getByRole('button', { name: 'Pages' }));
    await user.click(screen.getByRole('button', { name: '2 comments' }));
    expect(panel()).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Visual editor for main.typ' })).toBeTruthy();
    // And so does Find anything.
    await user.click(screen.getByRole('button', { name: 'Pages' }));
    expect(panel()).toBeNull();
    await user.keyboard('{Control>}k{/Control}show the comments{Enter}');
    await waitFor(() => expect(panel()).toBeTruthy());
    await user.keyboard('{Control>}k{/Control}hide the comments{Enter}');
    await waitFor(() => expect(panel()).toBeNull());
  });

  it('comes back from the pages for the comments in a narrow Expert window', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    localStorage.setItem('quoin.presets', JSON.stringify({ current: 'editor', own: [] }));
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    const width = vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(700);
    render(<App backend={visualBackend().backend} />);
    const user = userEvent.setup();
    const panel = () => screen.queryByRole('region', { name: 'Comments' });
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    expect(panel()).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Pages' }));
    expect(panel()).toBeNull();
    // The layout has them, behind the pages.
    await user.keyboard('{Control>}k{/Control}the comments');
    expect(screen.getAllByRole('option')[0]!.textContent).toBe('Show the comments');
    await user.keyboard('{Enter}');
    await waitFor(() => expect(panel()).toBeTruthy());
    width.mockRestore();
    vi.unstubAllGlobals();
  });

  it('says so when a table has nowhere to go, and does not just sit there (#318)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend } = visualBackend();
    // Only what Typst writes by itself, so the cursor has to be on that.
    const source = '#lorem(20)\n';
    const range = { start: 0, end: source.length - 1 };
    const view: EditorView = { ...(fresh as EditorView), source, blocks: [{ index: 0, depth: 0, range, kind: { type: 'locked' }, inlines: [{ type: 'chip', label: 'lorem', range }] }] };
    backend.editorView = async () => view;
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.keyboard('{Control>}k{/Control}add a table{Enter}');
    expect(await screen.findByText('Click in the writing first, where it should go.')).toBeTruthy();
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('finds the writing tools by what they are for (#299)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={visualBackend().backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.keyboard('{Control>}k{/Control}');
    // Orca is silent about a box that points at a choice as it opens (#318).
    const find = () => screen.getByRole('combobox', { name: 'Find a file or an action' });
    expect(find().getAttribute('aria-activedescendant')).toBeNull();
    // A moment later it says what Enter would choose.
    await waitFor(() => expect(document.getElementById(find().getAttribute('aria-activedescendant')!)).toBe(screen.getAllByRole('option')[0]));
    await user.keyboard('landscape');
    expect(document.getElementById(find().getAttribute('aria-activedescendant')!)?.textContent).toBe('Turn the pages on their side, or upright…');
    const all = screen.getAllByRole('option').map((o) => o.textContent);
    expect(all.slice(0, 2)).toEqual(['Turn the pages on their side, or upright…', 'Turn only some of the pages on their side']);
    // Then what the guide says about it, a few at most (#522).
    expect(all.slice(2).join()).toContain('Paper and margins');
    expect(all.length).toBeLessThan(6);
    await user.keyboard('{Control>}a{/Control}');
    await user.paste('middle of the page');
    expect(screen.getAllByRole('option')[0]!.textContent).toBe('Put this page in the middle, top to bottom');
    await user.keyboard('{Control>}a{/Control}reference{Enter}');
    expect(await screen.findByRole('dialog', { name: 'Add a cross-reference' })).toBeTruthy();
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await user.click(screen.getByRole('button', { name: 'Pages' }));
    await user.keyboard('{Control>}k{/Control}qwertz');
    expect(screen.queryAllByRole('option')).toEqual([]);
    // Said beside the list, which holds only what can be chosen.
    expect(within(screen.getByRole('dialog')).getByRole('status').textContent).toBe('Nothing matches “qwertz”.');
    expect(within(screen.getByRole('listbox')).queryByText(/Nothing matches/)).toBeNull();
    // Closed by the keys that opened it, it starts afresh as well.
    await user.keyboard('{Control>}k{/Control}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await user.keyboard('{Control>}k{/Control}');
    expect((find() as HTMLInputElement).value).toBe('');
    // What is for the writing goes back to it from the pages (#481).
    expect(screen.queryByRole('textbox', { name: 'Visual editor for main.typ' })).toBeNull();
    await user.paste('reference');
    await user.keyboard('{Enter}');
    expect(await screen.findByRole('dialog', { name: 'Add a cross-reference' })).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Visual editor for main.typ', hidden: true })).toBeTruthy();
  });

  it('is not opened over a dialog, where what it does would be done behind that', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = visualBackend();
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.keyboard('{Control>}k{/Control}page border{Enter}');
    const settings = await screen.findByRole('dialog', { name: 'Document settings' });
    await user.keyboard('{Control>}k{/Control}');
    expect(screen.getAllByRole('dialog')).toEqual([settings]);
  });

  it('makes a clause of a paragraph, for someone who has no list yet', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, edits } = visualBackend();
    const source = 'In this agreement:\n';
    const range = { start: 0, end: source.length - 1 };
    const view: EditorView = { ...(fresh as EditorView), source, blocks: [{ index: 0, depth: 0, range, kind: { type: 'paragraph' }, inlines: [{ type: 'text', text: 'In this agreement:', marks: [], exact: true, range }] }] };
    backend.editorView = async () => view;
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.keyboard('{Control>}k{/Control}');
    await user.paste('clauses');
    await user.keyboard('{Enter}');
    await waitFor(() => expect(edits[0]).toMatchObject({ op: 'setBlockKind', kind: { type: 'enumItem' } }));
    // The clauses count under the headings, which so need numbers.
    await waitFor(() => expect(edits).toContainEqual({ op: 'setDocSetting', rule: 'heading', name: 'numbering', value: '"1.1"' }));
  });

  it('puts a column in place of the words that were selected, for a copy for each row (issue #474)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, edits } = visualBackend();
    const table = { at: [], columns: [{ name: 'Name', numeric: false }], rows: [['Ann'], ['Bo']], count: 2 };
    backend.data = { files: async () => [{ file: 'people.csv', tables: [table], values: [] }], draw: async (all) => all.map(() => ({ text: 'Ann', width: 20, height: 10 })), add: async () => null };
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => box.focus());
    fireEvent.keyDown(box, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    await user.keyboard('{Control>}k{/Control}');
    await user.paste('mail merge');
    await user.keyboard('{Enter}');
    expect((await screen.findByRole<HTMLInputElement>('radio', { name: 'A copy for each row' })).checked).toBe(true);
    await user.click(screen.getByRole('button', { name: 'Add to each copy' }));
    await waitFor(() => expect(edits.map((e) => e.op)).toEqual(['deleteRange', 'insertData']));
    expect(edits[1]).toMatchObject({ at: (edits[0] as { from: number }).from, item: { type: 'each', file: 'people.csv', column: 'Name' } });
  });

  /** What Find anything has first for what people ask it. */
  const ASKED = Object.entries({
    bullets: 'Bulleted item',
    'numbered list': 'Numbered item',
    'roman list': 'Count in letters or Roman numerals',
    'heading font': 'Change the font of the headings…',
    'reading level': 'How many words…',
    autocorrect: 'Put words right as you type…',
    'table caption above': 'Put the captions of tables above them…',
    'line under heading': 'Draw a line under each main heading…',
    'date on the right': 'Put the rest of the line at the right',
    poem: 'Start a new line in the same paragraph',
    'heading 2': 'Heading 2',
    undo: 'Undo',
    'move section': 'Move the section up',
    hyperlink: 'Add a link…',
    toc: 'Add a table of contents…',
    'clear formatting': 'Take the formatting off',
    'dark mode': 'Use the dark appearance',
    'word count': 'How many words…',
    'word limit': 'How many words…',
    'spell check': 'Preferences…',
    A4: 'Change the paper size or the margins…',
    margins: 'Change the paper size or the margins…',
    'page numbers': 'Number the pages…',
    'restart page numbers': 'Start counting the pages again…',
    'front matter': 'Start counting the pages again…',
    footer: 'Put a header or a footer on the pages…',
    'line spacing': 'Change the space between lines…',
    'font size': 'Change the font or the size of the text…',
    'two columns': 'Put the writing in columns…',
    'page border': 'Put a line round the page…',
    'page setup': 'Document settings…',
    color: 'Highlight',
    glossary: 'Mark a word for the index or glossary…',
    'restart page numbers at 3': 'Start counting the pages again…',
    'column break': 'Add a column break',
    'page break before': 'Start chapters on a new page…',
    hyphenation: 'Break long words at the ends of lines, or not…',
    envelope: 'Make an envelope…',
    'page colour': 'Colour of the page…',
    'smart quotes': 'Curly or straight quotation marks',
    'non breaking space': 'A space that keeps two words on one line',
    'format painter': 'Copy the look of these words',
    'reading time': 'How many words…',
    'sub bullet': 'Make a list with more than one level',
    endnote: 'Add a footnote…',
    'euro sign': 'Add a special character…',
    'find and replace': 'Find and replace…',
    'duplicate a page': 'Make a copy of a page',
    'email link': 'Add a link…',
    'bullet style': 'Change the sign of bulleted lists…',
    harvard: 'Add a citation…',
    'list of references': 'Add a citation…',
    appendix: 'Start the appendices here',
    'student number': 'Put a header or a footer on the pages…',
    'times new roman': 'Change the font or the size of the text…',
    'behind words': 'Highlight',
    formula: 'Add an equation…',
    'insert date': expect.stringMatching(/^Add today’s date/),
    'refer to clause': 'Add a cross-reference…',
    'paste special': 'Paste without the formatting',
    'american english': 'Change the document’s language…',
    'no number on first page': 'Number the pages…',
    'space after paragraph': 'Indent the first line of each paragraph…',
    'update contents': 'Bring the contents up to date',
    'stop spell check': 'Preferences…',
    help: 'Open the guide',
    'getting started': 'Open the guide',
    messy: 'Tidy up the document…',
  });
  const half = Math.ceil(ASKED.length / 2);
  it.each([ASKED.slice(0, half), ASKED.slice(half)])('finds what Quoin does by what other programs call it, from “%s”', async (...asked) => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = visualBackend();
    backend.madeByHand = async () => [];
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const choices = () => screen.getAllByRole('option').map((o) => o.querySelector('.font-medium')!.textContent);
    await user.keyboard('{Control>}k{/Control}');
    for (const [words, title] of asked) {
      // All at once: a key at a time, so many words take seconds.
      await user.keyboard('{Control>}a{/Control}');
      await user.paste(words);
      expect(choices()[0], words).toEqual(title);
    }
  });

  it('goes on from what is chosen in Find anything', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, edits } = visualBackend();
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.keyboard('{Control>}k{/Control}');
    // A setting is where the keyboard goes.
    await user.keyboard('{Control>}a{/Control}page border{Enter}');
    const settings = await screen.findByRole('dialog', { name: 'Document settings' });
    await waitFor(() => expect(document.activeElement).toBe(within(settings).getByRole('combobox', { name: 'Line round the page' })));
    await user.keyboard('{Escape}{Control>}k{/Control}');
    // What has no button in Basic opens from here all the same.
    await user.keyboard('{Control>}a{/Control}list of marked words{Enter}');
    expect(((await screen.findByRole('combobox', { name: 'What to list' })) as HTMLSelectElement).value).toBe('index');
    await user.keyboard('{Escape}');
    // At once, before the writing has the keyboard back: it does not take it from the search.
    await user.keyboard('{Control>}k{/Control}bullets{Enter}');
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'setBlockKind', kind: { type: 'listItem' } }));
  });

  it('holds an assistant’s change while a dialog remembers a place in the text, and makes it when only the pages show (issue #50)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, edits } = visualBackend();
    let ask!: (asked: { id: number; file: string }) => void;
    const answers: [number, boolean, boolean | undefined][] = [];
    backend.assistant = {
      status: async () => ({ enabled: true, changes: true, config: {}, calls: [] }),
      set: async () => ({ enabled: true, changes: true, config: {}, calls: [] }),
      kept: async (...answer) => void answers.push(answer as (typeof answers)[number]),
      onEdit: async (then) => ((ask = then), () => {}),
      onCalled: async () => () => {},
    };
    let choose!: (path: string | null) => void;
    backend.addPicture = () => new Promise((then) => (choose = then));
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.click(screen.getByRole('button', { name: 'Footnote' }));
    const dialog = await screen.findByRole('dialog', { name: /footnote/i });
    await act(async () => ask({ id: 1, file: 'main.typ' }));
    await waitFor(() => expect(answers).toEqual([[1, false, true]]));
    expect(edits).toEqual([]);
    await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));

    // The same while a picture is being chosen, before there is a dialog.
    await user.click(screen.getByRole('button', { name: 'Picture' }));
    await act(async () => ask({ id: 9, file: 'main.typ' }));
    await waitFor(() => expect(answers.at(-1)).toEqual([9, false, true]));
    await act(async () => choose(null));

    await act(async () => ask({ id: 2, file: 'main.typ' }));
    await waitFor(() => expect(answers.at(-1)).toEqual([2, true, false]));

    await user.click(screen.getByRole('button', { name: 'Pages' }));
    expect(screen.queryByRole('textbox', { name: 'Visual editor for main.typ' })).toBeNull();
    await act(async () => ask({ id: 3, file: 'main.typ' }));
    await waitFor(() => expect(answers.at(-1)).toEqual([3, true, false]));
    expect(edits).toEqual([
      { op: 'assistant', id: 2 },
      { op: 'assistant', id: 3 },
    ]);
  });

  it.each(['Footnote', 'Table', 'Equation'])('gives the keyboard back to the writing after the %s button’s dialog', async (name) => {
    localStorage.setItem('quoin.mode', 'basic');
    // The page may be drawn before the dialog has given the focus back.
    const early = vi.spyOn(window, 'requestAnimationFrame').mockImplementation((then) => (then(0), 0));
    try {
      render(<App backend={visualBackend().backend} />);
      const user = userEvent.setup();
      const writing = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
      await user.click(screen.getByRole('button', { name }));
      const dialog = await screen.findByRole('dialog');
      await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
      await act(() => new Promise((then) => setTimeout(then, 20)));
      expect(document.activeElement).toBe(writing);
    } finally {
      early.mockRestore();
    }
  });

  it('gives the keyboard back to the writing after Find anything (issue #168)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={visualBackend().backend} />);
    const user = userEvent.setup();
    const writing = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => writing.focus());
    await user.keyboard('{Control>}k{/Control}');
    expect(document.activeElement).toBe(await screen.findByRole('combobox', { name: 'Find a file or an action' }));
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(writing));
  });

  it('opens Find with the keys other word processors have for Replace', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={visualBackend().backend} />);
    const user = userEvent.setup();
    const writing = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => writing.focus());
    await user.keyboard('{Control>}h{/Control}');
    expect(document.activeElement).toBe(await screen.findByRole('textbox', { name: 'Find' }));
    expect(screen.getByRole('textbox', { name: 'Replace with' })).toBeTruthy();
  });

  it('gives the keyboard to the pages, then back to the writing where the cursor was (issue #168)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, edits } = visualBackend();
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = () => screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => window.document.querySelector<HTMLElement>('.ProseMirror')?.focus());
    (await box()).focus();
    await user.keyboard('{Control>}\\{/Control}');
    await waitFor(() => expect(document.activeElement?.closest('[aria-label="Pages"]')).toBeTruthy());
    await user.keyboard('{Control>}\\{/Control}');
    const writing = await box();
    await waitFor(() => expect(document.activeElement).toBe(writing));
    // The button does the same when it is clicked, and keeps the keyboard when it is pressed.
    const pages = () => screen.getByRole('button', { name: 'Pages' });
    await user.click(pages());
    await user.click(pages());
    await waitFor(() => expect(document.activeElement?.className).toContain('ProseMirror'));
    act(() => pages().focus());
    await user.keyboard('{Enter}');
    await user.keyboard('{Enter}');
    await box();
    expect(document.activeElement).toBe(pages());
    expect(edits).toEqual([]);
  });

  it('names the document in Basic and the file in Expert (issue #173)', async () => {
    for (const mode of ['basic', 'expert']) {
      localStorage.setItem('quoin.mode', mode);
      const { backend } = visualBackend();
      const open = backend.open;
      backend.open = async (path) => ({ ...(await open(path)), name: 'Harbour' });
      const { unmount } = render(<App backend={backend} />);
      await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
      expect(document.querySelector('header h1')?.textContent).toBe(mode === 'basic' ? 'Harbour' : 'main.typ');
      unmount();
    }
  });

  it('names the title in the menu of kinds, and only the document has one (issue #329)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const view = fresh as EditorView;
    const { backend } = fakeBackend({ 'main.typ': view.source, 'chapters/one.typ': sample.source });
    const edits: Edit[] = [];
    backend.visual = true;
    backend.editorView = async (file, text) => ({ ...(file === 'main.typ' ? view : (sample as EditorView)), source: text });
    backend.editorEdit = async (_file, edit) => (edits.push(edit), view);
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const kind = () => screen.getByRole<HTMLSelectElement>('combobox', { name: 'Kind of block' });
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await waitFor(() => expect(kind().value).toBe('title'));
    await user.selectOptions(kind(), 'Heading 1');
    const block = view.blocks.find((b) => b.style === 'title')!.index;
    await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKind', block, kind: { type: 'heading', level: 1 }, at: expect.any(Number) }]));
    await user.click(screen.getByRole('button', { name: /one/ }));
    await screen.findByRole('textbox', { name: 'Visual editor for chapters/one.typ' });
    expect([...kind().options].map((o) => o.text)).not.toContain('Title');
  });

  it('says when Tab leaves the writing, and takes typing back to it (issue #172)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={visualBackend().backend} />);
    const user = userEvent.setup();
    const writing = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    act(() => writing.focus());
    await user.tab();
    expect(document.activeElement).not.toBe(writing);
    expect(await screen.findByText(/^Tab moved on from the writing\./)).toBeTruthy();
    // The first stop is the picture's own button, which takes no words either.
    expect(writing.contains(document.activeElement) && document.activeElement?.textContent).toBe('Add alt text');
    fireEvent.keyDown(document.activeElement!, { key: 'w' });
    expect(document.activeElement).toBe(writing);
    // Typing elsewhere is left alone.
    await user.tab();
    const kind = screen.getByRole('combobox', { name: 'Kind of block' });
    act(() => kind.focus());
    fireEvent.keyDown(kind, { key: 'h' });
    expect(document.activeElement).toBe(kind);
    act(() => writing.focus());
    await user.tab();
    await user.keyboard('{Enter}');
    await user.click(within(await screen.findByRole('dialog', { name: /alt text/i })).getByRole('button', { name: 'Cancel' }));
    act(() => writing.focus());
    await user.tab();
    // Past it, and out of the writing.
    while (writing.contains(document.activeElement)) await user.tab();
    // A space would press a button, so it is left alone.
    fireEvent.keyDown(document.activeElement!, { key: ' ' });
    expect(document.activeElement).not.toBe(writing);
    fireEvent.keyDown(document.activeElement!, { key: 'w' });
    expect(document.activeElement).toBe(writing);
  });

  it.each(['basic', 'expert'])('opens a document ready to be typed in, in %s', async (mode) => {
    localStorage.setItem('quoin.mode', mode);
    render(<App backend={visualBackend().backend} />);
    const writing = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await waitFor(() => expect(document.activeElement).toBe(writing));
    // So does typing with the keyboard nowhere, as a dialog can leave it.
    act(() => writing.blur());
    fireEvent.keyDown(document.body, { key: ' ' });
    expect(document.activeElement).toBe(document.body);
    fireEvent.keyDown(document.body, { key: 'w' });
    expect(document.activeElement).toBe(writing);
  });

  it('leaves the keyboard where someone put it while the document opened', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={visualBackend().backend} />);
    await waitFor(() => screen.getByRole('textbox', { name: 'Visual editor for main.typ' }));
    const settings = screen.getByRole('button', { name: 'Settings' });
    settings.focus();
    await act(() => new Promise((then) => setTimeout(then, 20)));
    expect(document.activeElement).toBe(settings);
  });

  it('takes typing to the writing after a button is pressed (issue #213)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={visualBackend().backend} />);
    const writing = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const button = screen.getByRole('button', { name: 'Settings' });
    act(() => button.focus());
    // With no cursor in the writing, a letter is nothing to do with it.
    document.getSelection()!.removeAllRanges();
    fireEvent.keyDown(button, { key: 'w' });
    expect(document.activeElement).toBe(button);
    // A browser leaves the cursor drawn in the writing; jsdom takes it along.
    document.getSelection()!.collapse(writing.querySelector('p'), 0);
    fireEvent.keyDown(button, { key: ' ' });
    expect(document.activeElement).toBe(button);
    fireEvent.keyDown(button, { key: 'w' });
    expect(document.activeElement).toBe(writing);
  });

  it('trims the Insert bar and pastes a snippet, both kept in the preset (issue #42)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend, edits } = visualBackend();
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    const bar = () => within(screen.getByRole('toolbar', { name: 'Writing tools' }));
    expect(bar().getByRole('button', { name: 'Footnote' })).toBeTruthy();
    expect(bar().queryByRole('button', { name: 'Snippet' })).toBeNull();

    await user.keyboard('{Control>},{/Control}');
    const dialog = within(await screen.findByRole('dialog', { name: 'Preferences' }));
    await user.click(within(dialog.getByRole('group', { name: 'Insert bar' })).getByRole('checkbox', { name: 'Footnote' }));
    await user.click(dialog.getByRole('button', { name: 'Add a snippet' }));
    await user.type(dialog.getByRole('textbox', { name: 'Text of Snippet 1' }), 'Funded by the trust.');
    await user.tab();
    await user.keyboard('{Escape}');

    expect(bar().queryByRole('button', { name: 'Footnote' })).toBeNull();
    act(() => box.focus());
    await user.click(bar().getByRole('button', { name: 'Snippet' }));
    const picker = within(await screen.findByRole('dialog', { name: 'Paste a snippet' }));
    await user.click(picker.getByRole('button', { name: /^Snippet 1/ }));
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'pasteText', text: 'Funded by the trust.' }));
  });

  it('has no axe violations in the visual editor with the cross-reference dialog open', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = visualBackend();
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    await user.click(within(screen.getByRole('toolbar', { name: 'Writing tools' })).getByRole('button', { name: 'Cross-reference' }));
    await screen.findByRole('dialog', { name: 'Add a cross-reference' });
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
  });

  it('has no switch in the browser sample, which has no mapper', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={sampleBackend()} />);
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    expect(screen.queryByRole('group', { name: 'Editor' })).toBeNull();
  });
});

describe('page and source (issue #13)', () => {
  it('a click on a page selects the text that drew it', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend, calls } = fakeBackend({ 'main.typ': 'Café au lait' });
    render(<App backend={backend} />);
    await showPages();
    const user = userEvent.setup();
    const editor = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });
    const page = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[data-page="0"]');
      if (!el) throw new Error('no page yet');
      return el;
    });
    await user.click(page);
    await waitFor(() => expect(calls.clicks).toHaveLength(1));
    // Byte 6 is after "Café " (é is two bytes), so index 5 in the text.
    await waitFor(() => expect(editor.selectionStart).toBe(5));
  });

  it('in Basic, a click on a page is where the writing carries on from', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, calls } = fakeBackend({ 'main.typ': 'Café au lait' });
    render(<App backend={backend} />);
    await showPages();
    const user = userEvent.setup();
    const page = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[data-page="0"]');
      if (!el) throw new Error('no page yet');
      return el;
    });
    await user.click(page);
    await waitFor(() => expect(calls.clicks).toHaveLength(1));
    await waitFor(() => expect(calls.carets.at(-1)).toEqual(['main.typ', 6]));
    await user.keyboard('{Control>}\\{/Control}');
    const editor = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });
    await waitFor(() => expect(document.activeElement).toBe(editor));
    await waitFor(() => expect(editor.selectionStart).toBe(5));
  });

  it('comes back from the pages to the same words when the file changed meanwhile', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = fakeBackend({ 'main.typ': 'One two three' });
    let changed: (files: string[]) => Promise<void> = async () => {};
    function Watch() {
      changed = useStore().changedOnDisk;
      const { layout, toggle } = useWorkspace(false);
      return <DocumentView layout={layout} onTogglePreview={() => toggle('preview')} zoom={1} onFit={() => {}} onExport={() => {}} canExport={false} />;
    }
    let store!: ReturnType<typeof useStore>;
    function Open() {
      store = useStore();
      return null;
    }
    render(
      <StoreProvider backend={backend}>
        <Watch />
        <Open />
      </StoreProvider>,
    );
    await act(async () => void (await store.openPath('/docs/report')));
    const user = userEvent.setup();
    const box = () => screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });
    const editor = await box();
    editor.focus();
    editor.setSelectionRange(4, 4);
    document.dispatchEvent(new Event('selectionchange'));
    await user.click(screen.getByRole('button', { name: 'Pages' }));
    await backend.write('main.typ', 'Above. One two three');
    await act(() => changed(['main.typ']));
    await user.click(screen.getByRole('button', { name: 'Pages' }));
    const back = await box();
    await waitFor(() => expect(document.activeElement).toBe(back));
    await waitFor(() => expect(back.selectionStart).toBe(11));
  });

  it('marks where the caret is on the page, counting bytes as Typst does', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend, calls } = fakeBackend({ 'main.typ': 'Café au lait' });
    render(<App backend={backend} />);
    await showPages();
    const editor = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });
    await waitFor(() => expect(document.querySelector('[data-page="0"]')).toBeTruthy());
    editor.focus();
    editor.setSelectionRange(8, 8);
    document.dispatchEvent(new Event('selectionchange'));
    await waitFor(() => expect(calls.carets.at(-1)).toEqual(['main.typ', 9]));
    await waitFor(() => expect(document.querySelector('[data-caret]')).toBeTruthy());
  });
});

describe('exports (issue #23)', () => {
  function Probe({ onReady }: { onReady: (s: ReturnType<typeof useStore>) => void }) {
    const store = useStore();
    onReady(store);
    return <Toasts />;
  }

  async function exportWith(answer: Backend['exportDocument'], format: ExportFormat) {
    const { backend } = fakeBackend({ 'main.typ': 'Hello' });
    backend.exportDocument = answer;
    let store!: ReturnType<typeof useStore>;
    render(
      <StoreProvider backend={backend}>
        <Probe onReady={(s) => (store = s)} />
      </StoreProvider>,
    );
    await waitFor(() => expect(store).toBeTruthy());
    await act(async () => store.exportAs('/out/Notes.png', format));
  }

  it('opens what it made, or the folder of several', async () => {
    const opened: string[] = [];
    const made = async (paths: string[]) => {
      const { backend } = fakeBackend({ 'main.typ': 'Hello' });
      backend.exportDocument = async () => paths;
      backend.openMade = async (path) => void opened.push(path);
      let store!: ReturnType<typeof useStore>;
      render(
        <StoreProvider backend={backend}>
          <Probe onReady={(s) => (store = s)} />
        </StoreProvider>,
      );
      await act(async () => store.exportAs(paths[0]!, { kind: 'pdf' }));
      fireEvent.click(await screen.findByRole('button', { name: /^Open/ }));
      cleanup();
    };
    await made(['/out/Notes.pdf']);
    await made(['C:\\Out\\Notes-1.png', 'C:\\Out\\Notes-2.png']);
    expect(opened).toEqual(['/out/Notes.pdf', 'C:\\Out\\']);
  });

  it('says how many pictures it wrote', async () => {
    await exportWith(async () => ['/out/Notes-1.png', '/out/Notes-2.png', '/out/Notes-3.png'], { kind: 'png', ppi: 150 });
    expect(await screen.findByText('Exported 3 pictures, Notes-1.png to Notes-3.png.')).toBeTruthy();
  });

  it('puts the comments in a PDF or a Word file only when asked', async () => {
    const { backend } = fakeBackend({ 'main.typ': 'Hello' });
    const read = backend.read;
    const thread = { id: 'c-1', file: 'main.typ', quote: 'Hello', prefix: '', suffix: '', near: 0, messages: [{ author: 'Ann', at: '2026-12-21T19:00:00.000Z', text: 'To whom?' }] };
    backend.read = async (f) => (f === '.quoin/comments.json' ? JSON.stringify({ format: 1, threads: [thread] }) : read(f));
    const made = vi.fn(async (path: string) => [path]);
    backend.exportDocument = made;
    let store!: ReturnType<typeof useStore>;
    render(
      <StoreProvider backend={backend}>
        <Probe onReady={(s) => (store = s)} />
      </StoreProvider>,
    );
    await waitFor(() => expect(store).toBeTruthy());
    for (const kind of ['pdf', 'docx'] as const) {
      await act(async () => store.exportAs('/out/a', { kind, comments: true }));
      expect(made).toHaveBeenLastCalledWith('/out/a', { kind }, [expect.objectContaining({ file: 'main.typ', quote: 'Hello', messages: thread.messages })]);
      await act(async () => store.exportAs('/out/a', { kind }));
      expect(made).toHaveBeenLastCalledWith('/out/a', { kind });
    }
  });

  it('says what a standard needs when Typst refuses it', async () => {
    await exportWith(async () => {
      throw new ExportFailed('The document does not meet that standard yet, so nothing was written.', [{ severity: 'error', message: 'PDF/UA-1 error: missing document title', hints: ['set the title of the document'] }]);
    }, { kind: 'pdf', standard: 'ua-1' });
    expect(await screen.findByText('Nothing was written: The document does not meet that standard yet, so nothing was written. PDF/UA-1 error: missing document title (set the title of the document).')).toBeTruthy();
  });
});

describe('changes made outside Quoin (issue #14)', () => {
  function Probe({ onReady }: { onReady: (s: ReturnType<typeof useStore>) => void }) {
    const store = useStore();
    onReady(store);
    return <DocumentView layout={{ outline: 'hidden', preview: 'hidden', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' }} zoom={1} onFit={() => {}} onExport={() => {}} canExport={false} />;
  }

  it('loads new text for a saved file and keeps unsaved edits', async () => {
    const { backend, calls } = fakeBackend({ 'main.typ': 'One', 'notes.typ': 'Notes' });
    let store!: ReturnType<typeof useStore>;
    render(
      <StoreProvider backend={backend}>
        <Probe onReady={(s) => (store = s)} />
      </StoreProvider>,
    );
    await waitFor(() => expect(store).toBeTruthy());
    await store.openPath('/docs/report');
    const editor = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });

    // Saved: the new text replaces it.
    await backend.write('main.typ', 'One, edited elsewhere');
    const compiles = calls.compile.length;
    await store.changedOnDisk(['main.typ']);
    await waitFor(() => expect(editor.value).toBe('One, edited elsewhere'));
    expect(calls.compile.length).toBeGreaterThan(compiles);

    // Unsaved: the person's text stays and they are told.
    const user = userEvent.setup();
    await user.type(editor, '!');
    await backend.write('main.typ', 'Changed again elsewhere');
    await store.changedOnDisk(['main.typ']);
    expect(editor.value).toBe('One, edited elsewhere!');
    await waitFor(() => expect(store.toasts.map((t) => t.text).join(' ')).toMatch(/report changed outside Quoin/));
  });
});

describe('quiet while typing (issue #49)', () => {
  afterEach(() => vi.useRealTimers());

  it('holds a new message until two seconds after the last keystroke', () => {
    vi.useFakeTimers();
    let store!: ReturnType<typeof useStore>;
    function Probe() {
      store = useStore();
      return <textarea aria-label="Writing" />;
    }
    render(
      <StoreProvider backend={sampleBackend()}>
        <Probe />
        <Toasts />
      </StoreProvider>,
    );
    const field = screen.getByRole('textbox', { name: 'Writing' });
    fireEvent.input(field, { target: { value: 'a' } });
    act(() => store.say('Saved main.typ.', 'success'));
    expect(screen.queryByText('Saved main.typ.')).toBeNull();
    // Still typing: the clock starts again.
    act(() => vi.advanceTimersByTime(TYPING_PAUSE_MS - 100));
    fireEvent.input(field, { target: { value: 'ab' } });
    act(() => vi.advanceTimersByTime(TYPING_PAUSE_MS - 100));
    expect(screen.queryByText('Saved main.typ.')).toBeNull();
    act(() => vi.advanceTimersByTime(100));
    expect(screen.getByText('Saved main.typ.')).toBeTruthy();
    // Once shown, more typing does not take it away.
    fireEvent.input(field, { target: { value: 'abc' } });
    expect(screen.getByText('Saved main.typ.')).toBeTruthy();
  });

  it('closes a message in its own time while the document keeps changing', () => {
    vi.useFakeTimers();
    let store!: ReturnType<typeof useStore>;
    function Probe() {
      store = useStore();
      return null;
    }
    render(
      <StoreProvider backend={sampleBackend()}>
        <Probe />
        <Toasts />
      </StoreProvider>,
    );
    act(() => store.say('Saved main.typ.', 'success'));
    expect(screen.getByText('Saved main.typ.')).toBeTruthy();
    for (let i = 0; i < 6; i += 1) {
      act(() => vi.advanceTimersByTime(1000));
      // Any change to the store draws the messages again.
      act(() => store.dismiss(-1));
    }
    expect(screen.queryByText('Saved main.typ.')).toBeNull();
  });

  it('shows a failure at once, even mid-sentence and in focus view', () => {
    vi.useFakeTimers();
    let store!: ReturnType<typeof useStore>;
    function Probe() {
      store = useStore();
      return <textarea aria-label="Writing" />;
    }
    const { rerender } = render(
      <StoreProvider backend={sampleBackend()}>
        <Probe />
        <Toasts />
      </StoreProvider>,
    );
    fireEvent.input(screen.getByRole('textbox', { name: 'Writing' }), { target: { value: 'a' } });
    act(() => store.say('Not saved: the disk is full', 'danger'));
    expect(screen.getByText('Not saved: the disk is full')).toBeTruthy();
    rerender(
      <StoreProvider backend={sampleBackend()}>
        <Probe />
        <Toasts hidden />
      </StoreProvider>,
    );
    act(() => store.say('main.typ changed outside Quoin.', 'neutral', true));
    act(() => store.say('Saved a copy.', 'success'));
    expect(screen.getByText('main.typ changed outside Quoin.')).toBeTruthy();
    expect(screen.queryByText('Saved a copy.')).toBeNull();
  });

  it('shows a message at once when nobody is typing', () => {
    let store!: ReturnType<typeof useStore>;
    function Probe() {
      store = useStore();
      return null;
    }
    render(
      <StoreProvider backend={sampleBackend()}>
        <Probe />
        <Toasts />
      </StoreProvider>,
    );
    act(() => store.say('Exported report.pdf.', 'success'));
    expect(screen.getByText('Exported report.pdf.')).toBeTruthy();
  });
});

describe('focus view (issue #49)', () => {
  it('hides the side column and messages, and brings both back', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend } = fakeBackend({ 'main.typ': 'Hello' });
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    expect(screen.getByRole('list', { name: 'Files' })).toBeTruthy();

    // From the palette.
    await user.keyboard('{Control>}k{/Control}');
    await user.type(screen.getByRole('combobox'), 'focus');
    await user.keyboard('{Enter}');
    await waitFor(() => expect(screen.queryByRole('list', { name: 'Files' })).toBeNull());
    expect(screen.getByRole('textbox', { name: 'Text of main.typ' })).toBeTruthy();

    // Messages wait while focus view is on.
    await user.keyboard('{Control>}s{/Control}');
    expect(screen.queryByText('Everything is saved.')).toBeNull();

    // The quiet button, or the shortcut, leaves it.
    await user.click(screen.getByRole('button', { name: 'Leave focus view' }));
    expect(screen.getByRole('list', { name: 'Files' })).toBeTruthy();
    // (Typing "focus" in the palette counts as typing, so allow for the pause.)
    expect(await screen.findByText('Everything is saved.', undefined, { timeout: TYPING_PAUSE_MS + 1000 })).toBeTruthy();
    await user.keyboard('{Control>}{Shift>}F{/Shift}{/Control}');
    expect(screen.queryByRole('list', { name: 'Files' })).toBeNull();
    await user.keyboard('{Control>}{Shift>}F{/Shift}{/Control}');
    expect(screen.getByRole('list', { name: 'Files' })).toBeTruthy();
  });
});

describe('every command from the keyboard (issue #44)', () => {
  it('shows each shortcut in the palette, and every shortcut has a palette entry', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={fakeBackend({ 'main.typ': 'Hello' }).backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await user.keyboard('{Control>}k{/Control}');
    const options = within(screen.getByRole('listbox', { name: 'Matches' }));
    const save = options.getByRole('option', { name: /^Save/ });
    expect(within(save).getByLabelText(/^Shortcut Ctrl S$/)).toBeTruthy();
    // In a browser the desktop-only commands are absent; every other
    // shortcut also has a palette entry, for anyone who forgets the keys.
    // Going to a part of the window means nothing once the palette is over it.
    for (const s of Object.values(SHORTCUTS).filter((x) => !x.desktopOnly && !x.inEditor && !['Mod+K', 'F6', 'Shift+F6'].includes(x.chord))) {
      expect(options.queryAllByLabelText(`Shortcut ${chordKeys(s.chord).join(' ')}`), s.does).toHaveLength(1);
    }
  });

  it('names the shortcut after a click on Save, once', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={fakeBackend({ 'main.typ': 'Hello' }).backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText(/Next time,/)).toBeTruthy();
    expect(screen.getByText(/will save\./)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Dismiss the tip' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(screen.queryByText(/Next time,/)).toBeNull();
  });
});

describe('workspace presets and fixed panel places (issues #42 and #45)', () => {
  const order = () => [...document.querySelectorAll('[data-panel]')].map((el) => el.getAttribute('data-panel'));

  async function pick(user: ReturnType<typeof userEvent.setup>, title: string) {
    await user.keyboard('{Control>}k{/Control}');
    await user.type(screen.getByRole('combobox'), title);
    await user.click(screen.getByRole('option', { name: new RegExp(`^${title}`) })); // nosemgrep: javascript.lang.security.audit.detect-non-literal-regexp.detect-non-literal-regexp (test names from a fixed list)
  }

  it('switches presets, restores each exactly, and keeps a saved one', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { unmount } = render(<App backend={fakeBackend({ 'main.typ': '= One\n\nText\n\n== Two' }).backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    expect(order()).toEqual(['source', 'preview']);

    await user.selectOptions(screen.getByRole('combobox', { name: 'Workspace' }), 'Designer');
    expect(order()).toEqual(['preview', 'source']);
    // Hiding and showing the preview brings it back to the same side.
    await user.keyboard('{Control>}\\{/Control}');
    expect(order()).toEqual(['source']);
    expect(screen.getByRole('option', { name: 'Designer (changed)' })).toBeTruthy();
    await user.keyboard('{Control>}\\{/Control}');
    expect(order()).toEqual(['preview', 'source']);

    await pick(user, 'Use the Academic workspace');
    expect(order()).toEqual(['outline', 'source', 'preview']);
    const outline = within(screen.getByRole('region', { name: 'Outline' }));
    expect(outline.getAllByRole('button').map((b) => b.textContent)).toEqual(['One', 'Two']);
    // Moving the outline across leaves the preview's place alone.
    await pick(user, 'Move the outline to the right');
    expect(order()).toEqual(['source', 'outline', 'preview']);
    await pick(user, 'Save this layout as a workspace preset');
    // (The palette search counts as typing, so the message waits for the pause.)
    expect(await screen.findByText(/Saved as Academic \(mine\)/, undefined, { timeout: TYPING_PAUSE_MS + 1000 })).toBeTruthy();
    unmount();

    render(<App backend={fakeBackend({ 'main.typ': 'Hi' }).backend} />);
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    expect((screen.getByRole('combobox', { name: 'Workspace' }) as HTMLSelectElement).selectedOptions[0]!.textContent).toBe('Academic (mine)');
    expect(order()).toEqual(['source', 'outline', 'preview']);
  });

  it('duplicates, exports and imports presets from Preferences by keyboard alone', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const made: Blob[] = [];
    URL.createObjectURL = vi.fn((b: Blob) => {
      made.push(b);
      return 'blob:preset';
    });
    URL.revokeObjectURL = vi.fn();
    const clicked = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    render(<App backend={fakeBackend({ 'main.typ': 'Hi' }).backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await user.keyboard('{Control>},{/Control}');
    const dialog = within(await screen.findByRole('dialog', { name: 'Preferences' }));
    const tools = within(dialog.getByRole('group', { name: 'Writer preset' }));

    tools.getByRole('button', { name: 'Duplicate' }).focus();
    await user.keyboard('{Enter}');
    expect(within(dialog.getByRole('list', { name: 'Your presets' })).getByRole('textbox', { name: 'Name of Writer copy' })).toBeTruthy();

    within(dialog.getByRole('group', { name: 'Writer copy preset' })).getByRole('button', { name: 'Export…' }).focus();
    await user.keyboard('{Enter}');
    expect(clicked).toHaveBeenCalledOnce();
    expect(clicked.mock.contexts[0]).toMatchObject({ download: 'writer-copy.toml' });
    expect(await made[0]!.text()).toContain('name = "Writer copy"');

    const file = new File(['name = "Shared"\n[panels]\noutline = "start"\npreview = "end"\nnotes = "end"\n'], 'shared.toml', { type: 'application/toml' });
    await user.upload(screen.getByTestId('preset-picker'), file);
    expect(await screen.findByText(/Imported Shared and switched to it\. Skipped the panel “notes”/, undefined, { timeout: TYPING_PAUSE_MS + 1000 })).toBeTruthy();
    expect(dialog.getByRole('textbox', { name: 'Name of Shared' })).toBeTruthy();
    expect(order()).toEqual(['outline', 'source', 'preview']);

    const result = await axe.run(screen.getByRole('dialog', { name: 'Preferences' }), { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
    clicked.mockRestore();
  });

  it('changes a preset’s keys from Preferences, by keyboard, and keeps them (issue #42)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    render(<App backend={fakeBackend({ 'main.typ': 'Hi' }).backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await user.keyboard('{Control>},{/Control}');
    const dialog = within(await screen.findByRole('dialog', { name: 'Preferences' }));
    within(dialog.getByRole('group', { name: 'Writer preset' })).getByRole('button', { name: 'Duplicate' }).focus();
    await user.keyboard('{Enter}');
    expect(dialog.getByRole('heading', { name: 'Keys in Writer copy' })).toBeTruthy();

    // Taken keys are refused and the old ones stay.
    dialog.getByRole('button', { name: 'Change the keys for: Find a file or an action' }).focus();
    await user.keyboard('{Enter}');
    await user.keyboard('{Control>}{Shift>}f{/Shift}{/Control}');
    expect(dialog.getByRole('alert').textContent).toBe('Ctrl+Shift+F already does: enter or leave focus view.');
    await user.keyboard('{Control>}j{/Control}');
    const row = dialog.getByRole('row', { name: /Find a file or an action/ });
    expect(within(row).getByText('Ctrl+J')).toBeTruthy();
    expect(dialog.queryByRole('alert')).toBeNull();
    await user.keyboard('{Escape}');

    await user.keyboard('{Control>}k{/Control}');
    expect(screen.queryByRole('listbox', { name: 'Matches' })).toBeNull();
    await user.keyboard('{Control>}j{/Control}');
    expect(screen.getByRole('listbox', { name: 'Matches' })).toBeTruthy();
    expect(JSON.parse(localStorage.getItem('quoin.presets')!).own[0].shortcuts).toEqual({ find: 'Mod+J' });
  });

  it('pins commands to the top of Find anything from Preferences (issue #42)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    render(<App backend={fakeBackend({ 'main.typ': 'Hi' }).backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await user.keyboard('{Control>},{/Control}');
    const dialog = within(await screen.findByRole('dialog', { name: 'Preferences' }));
    const pins = within(dialog.getByRole('group', { name: 'Pinned in Find anything' }));
    expect(pins.queryByRole('checkbox', { name: 'Export the document' })).toBeNull(); // desktop only
    await user.click(pins.getByRole('checkbox', { name: 'Zoom in' }));
    await user.click(pins.getByRole('checkbox', { name: 'Save' }));
    await user.keyboard('{Escape}');
    await user.keyboard('{Control>}k{/Control}');
    const options = within(screen.getByRole('listbox', { name: 'Matches' })).getAllByRole('option');
    expect(options.slice(0, 2).map((o) => o.textContent?.replace(/Ctrl.*/, ''))).toEqual(['Zoom in', 'Save']);
    expect(screen.getByText('Pinned')).toBeTruthy();
    expect(options.filter((o) => o.textContent?.startsWith('Zoom in'))).toHaveLength(1);
  });

  it('sets what Export starts on for a preset, and Export… writes it to the file (issue #42)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const made: Blob[] = [];
    URL.createObjectURL = vi.fn((b: Blob) => {
      made.push(b);
      return 'blob:preset';
    });
    URL.revokeObjectURL = vi.fn();
    const clicked = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    render(<App backend={fakeBackend({ 'main.typ': 'Hi' }).backend} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await user.keyboard('{Control>},{/Control}');
    const dialog = within(await screen.findByRole('dialog', { name: 'Preferences' }));
    await user.selectOptions(dialog.getByRole('combobox', { name: 'Export starts on' }), 'png');
    await user.selectOptions(dialog.getByRole('combobox', { name: 'At' }), '300');
    await user.click(within(dialog.getByRole('group', { name: 'Writer preset' })).getByRole('button', { name: 'Export…' }));
    expect(await made[0]!.text()).toContain('[export]\nformat = "png"\nppi = 300');
    expect(dialog.getByRole('button', { name: 'Reset to shipped' })).toBeTruthy();
    clicked.mockRestore();
  });

  it('offers the presets a document carries, read only, and says so', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend } = fakeBackend({ 'main.typ': '= One\n\nText' });
    const files = [
      { id: 'thesis', text: 'name = "Thesis"\n[panels]\noutline = "end"\npreview = "end"\n' },
      { id: 'broken', text: 'name = ' },
    ];
    render(<App backend={{ ...backend, documentPresets: async () => files }} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    expect(await screen.findByText('This document suggests the Thesis workspace. Choose it under Workspace.', undefined, { timeout: TYPING_PAUSE_MS + 1000 })).toBeTruthy();
    expect(screen.getByText(/The document’s workspace preset broken\.toml was skipped\./)).toBeTruthy();
    const box = screen.getByRole('combobox', { name: 'Workspace' });
    await user.selectOptions(box, 'Thesis (this document)');
    expect(order()).toEqual(['source', 'outline', 'preview']);
    // Read only: a change lasts the session and can be put back.
    await user.keyboard('{Control>}\\{/Control}');
    expect(screen.getByRole('option', { name: 'Thesis (this document) (changed)' })).toBeTruthy();
    await user.keyboard('{Control>},{/Control}');
    const dialog = within(await screen.findByRole('dialog', { name: 'Preferences' }));
    expect(dialog.queryByRole('list', { name: 'Your presets' })).toBeNull();
    await user.click(dialog.getByRole('button', { name: 'Reset to the document’s' }));
    expect(order()).toEqual(['source', 'outline', 'preview']);
  });

  it('Basic keeps its one layout whatever preset Expert chose', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    localStorage.setItem('quoin.presets', JSON.stringify({ current: 'designer', own: [] }));
    render(<App backend={fakeBackend({ 'main.typ': 'Hi' }).backend} />);
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    // One writing page; the pages are a click away, in its place: Basic
    // shows one view at any window size.
    expect(order()).toEqual(['source']);
    expect(document.querySelector('[data-panel="source"] [data-page-mode]')).toBeTruthy();
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Pages', pressed: false }));
    expect(order()).toEqual(['preview']);
    expect(screen.queryByRole('toolbar', { name: 'Writing tools' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Pages', pressed: true }));
    expect(order()).toEqual(['source']);
    expect(screen.queryByRole('combobox', { name: 'Workspace' })).toBeNull();
  });
});

describe('Basic and Expert', () => {
  const controls = () =>
    screen
      .getAllByRole('button')
      .map((b) => b.textContent?.trim() || b.getAttribute('aria-label') || '')
      .filter(Boolean);

  it('Expert adds to Basic without moving any Basic control (issue #46)', async () => {
    const files = { 'main.typ': 'Hi', 'refs.bib': '', 'logo.png': '' };
    localStorage.setItem('quoin.mode', 'basic');
    const basic = render(<App backend={fakeBackend(files).backend} />);
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    // Basic calls the document by its name.
    const inBasic = controls().map((c) => (c === 'report' ? 'main.typ' : c));
    basic.unmount();

    localStorage.setItem('quoin.mode', 'expert');
    render(<App backend={fakeBackend(files).backend} />);
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await screen.findByText(/Drawn in 3\.2 ms/);
    const inExpert = controls();
    // Every Basic control is still there, in the same order.
    expect(inExpert.filter((c) => inBasic.includes(c))).toEqual(inBasic);
    expect(inExpert).toContain('refs.bib');
    expect(inBasic).not.toContain('refs.bib');
  });

  it('Expert shows how long typing takes to reach the page (issue #47)', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    render(<App backend={fakeBackend({ 'main.typ': 'Hi' }).backend} />);
    const editor = await screen.findByRole('textbox', { name: 'Text of main.typ' });
    expect(screen.queryByText(/Typing to page/)).toBeNull();
    await userEvent.setup().type(editor, '!');
    expect(await screen.findByText(/^Typing to page [\d.]+ ms$/)).toBeTruthy();
  });
});

describe('Preferences', () => {
  it('applies the page colour and reading font at once and keeps them (issue #48)', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={sampleBackend()} />);
    const user = userEvent.setup();
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    await user.click(screen.getByRole('button', { name: /Preferences/ }));
    const dialog = await screen.findByRole('dialog', { name: 'Preferences' });
    expect(document.documentElement.dataset['page']).toBe('light');
    await user.click(within(dialog).getByRole('radio', { name: 'Light text on a dark page' }));
    await user.click(within(dialog).getByRole('radio', { name: 'Serif' }));
    await user.click(within(dialog).getByRole('radio', { name: '20 px' }));
    expect(document.documentElement.dataset['page']).toBe('dark');
    expect(document.documentElement.dataset['reading']).toBe('serif');
    expect(document.documentElement.style.getPropertyValue('--reading-size')).toBe('20px');
    expect(localStorage.getItem('quoin.page')).toBe('dark');
    expect(localStorage.getItem('quoin.reading')).toBe('serif');
    expect(localStorage.getItem('quoin.readingSize')).toBe('20');
  });
});

describe('accessibility', () => {
  it.each(['light', 'dark'])('has no axe violations in the %s scheme (issue #11)', async (scheme) => {
    localStorage.setItem('quoin.mode', 'basic');
    document.documentElement.dataset['scheme'] = scheme;
    const { container } = render(<App backend={sampleBackend()} />);
    await screen.findByRole('textbox', { name: 'Text of main.typ' });
    // jsdom draws nothing, so colour contrast is checked in tokens.test.ts instead.
    const result = await axe.run(container, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
  });
  it('has no axe violations in Expert with every panel shown', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    localStorage.setItem('quoin.presets', JSON.stringify({ current: 'academic', own: [] }));
    const { container } = render(<App backend={fakeBackend({ 'main.typ': '= One\n\n== Two' }).backend} />);
    await screen.findByRole('region', { name: 'Outline' });
    const result = await axe.run(container, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
  });
});

describe('charRange', () => {
  it('turns UTF-8 byte offsets into string indices', () => {
    expect(charRange('Café #nope', [6, 11])).toEqual([5, 10]);
    expect(charRange('abc', [0, 99])).toEqual([0, 3]);
  });
});

describe('a document just made, in Basic', () => {
  it('opens on the writing, though the last one was left on its pages', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const user = userEvent.setup();
    let store!: ReturnType<typeof useStore>;
    function Desk() {
      store = useStore();
      const { layout, toggle } = useWorkspace(false);
      return store.doc && <DocumentView key={store.doc.root} layout={layout} onTogglePreview={() => toggle('preview')} onToggleTemplate={() => toggle('template')} zoom={1} onFit={() => {}} onExport={() => {}} canExport={false} />;
    }
    const { backend } = fakeBackend({ 'main.typ': 'Hello' });
    const made = { root: '/docs/next', main: 'main.typ', name: 'next', files: ['main.typ'] };
    render(
      <StoreProvider backend={{ ...backend, create: async () => made }}>
        <Desk />
      </StoreProvider>,
    );
    await act(async () => {
      await store.openPath('/docs/report');
    });
    await user.click(await screen.findByRole('button', { name: 'Pages', pressed: false }));
    expect(screen.getByRole('button', { name: 'Pages', pressed: true })).toBeTruthy();
    await act(async () => {
      await store.createAt('/docs/next');
    });
    await screen.findByRole('heading', { level: 1, name: 'next' });
    expect(await screen.findByRole('button', { name: 'Pages', pressed: false })).toBeTruthy();
    // After that the choice is the person's again.
    await user.click(screen.getByRole('button', { name: 'Pages' }));
    expect(screen.getByRole('button', { name: 'Pages', pressed: true })).toBeTruthy();
  });
});
