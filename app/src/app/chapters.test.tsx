// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Going into a chapter and back out (issue #207).

import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { EditorView as Writing } from 'prosemirror-view';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { COMMENTS_FILE } from '../comments/comments.ts';
import { App } from './App.tsx';
import { sampleBackend } from './backend.ts';
import type { Backend, Rest } from './backend.ts';
import type { Edit, EditorView } from '../editor/visual/model.ts';
import numberless from '../editor/visual/numberless-view.json';

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('quoin.mode', 'basic');
});

/** What the shell answers for text made of plain paragraphs, headings and chapters. */
function view(source: string): EditorView {
  const blocks = [];
  for (const m of source.matchAll(/[^\n]+/g)) {
    const range = { start: m.index, end: m.index + m[0].length };
    const mark = m[0].startsWith('= ') ? 2 : 0;
    const kind = mark ? { type: 'heading', level: 1 } : { type: m[0].startsWith('#include') ? 'locked' : 'paragraph' };
    blocks.push({ index: blocks.length, kind, range, inlines: kind.type === 'locked' ? [] : [{ type: 'text', text: m[0].slice(mark), exact: true, marks: [], range: { start: range.start + mark, end: range.end } }] });
  }
  return { source, blocks, counts: { words: source.replace(/^#.*$/gm, '').match(/\w+/g)?.length ?? 0, characters: 0, blocks: 0 } } as unknown as EditorView;
}

function shell(texts: Record<string, string>) {
  const edits: [string, Edit][] = [];
  /** What an edit waits for, as on a long document. */
  const slow = { until: Promise.resolve() };
  const names = () => Object.keys(texts).sort();
  const info = () => ({ root: '/docs/book', main: 'main.typ', name: 'Book', files: names() });
  const backend: Backend = {
    ...sampleBackend(),
    visual: true,
    open: async () => info(),
    files: async () => names(),
    read: async (f) => {
      if (texts[f] === undefined) throw new Error('There is no such file.');
      return texts[f];
    },
    setSource: async (f, t) => void (texts[f] = t),
    editorView: async (f, text) => view((texts[f] = text)),
    editorEdit: async (f, edit) => {
      edits.push([f, edit]);
      await slow.until;
      if (edit.op !== 'addChapter') throw new Error('Not here.');
      if (edit.chapter === 'No') throw new Error('It cannot go there.');
      texts['chapters/tides.typ'] = `= ${edit.chapter}\n\n\n`;
      return view((texts[f] += '\n#include "chapters/tides.typ"\n'));
    },
    // As the shell answers: the design and the files Quoin writes are left out.
    chapters: async () => names().filter((f) => !/^(look|quoin-\w+)\.typ$/.test(f)).map((file) => ({ file, title: /^= (.*)$/m.exec(texts[file]!)?.[1] ?? null })),
  };
  return { backend, edits, slow };
}

const editor = (file: string) => screen.findByRole('textbox', { name: `Visual editor for ${file}` });
const boxes = () => [...document.querySelectorAll('.q-piece-chapter .q-piece-detail')].map((n) => n.textContent);

it('adds a chapter, names it by its heading, opens it and comes back', async () => {
  const { backend, edits } = shell({ 'main.typ': 'Start.\n\n#include "chapters/one.typ"\n\n#include "gone.typ"\n', 'chapters/one.typ': '= The old harbour\n\nWords.\n' });
  render(<App backend={backend} />);
  const user = userEvent.setup();
  await editor('main.typ');
  await waitFor(() => expect(boxes()).toEqual(['The old harbour', 'gone.typ']));

  await user.click(screen.getByRole('button', { name: 'Chapter' }));
  // A file that is in the document already is not offered again.
  expect(screen.queryByRole('combobox', { name: 'Which chapter' })).toBeNull();
  await user.type(screen.getByRole('textbox', { name: /^Name/ }), 'No{Enter}');
  expect((await within(screen.getByRole('dialog')).findByRole('alert')).textContent).toBe('It cannot go there.');
  await user.clear(screen.getByRole('textbox', { name: /^Name/ }));
  await user.type(screen.getByRole('textbox', { name: /^Name/ }), 'Tides{Enter}');
  await waitFor(() => expect(boxes()).toEqual(['The old harbour', 'gone.typ', 'Tides']));
  expect(edits.at(-1)).toMatchObject(['main.typ', { op: 'addChapter', chapter: 'Tides', new: true }]);
  expect(await within(screen.getByRole('list', { name: 'Files' })).findByRole('button', { name: 'Tides' })).toBeTruthy();

  // jsdom has no layout, so it is told what is under the pointer.
  const under = vi.spyOn(Writing.prototype, 'posAtCoords');
  const click = (pos: number) => {
    under.mockReturnValue({ pos, inside: pos, affinity: 1 });
    const chapter = document.querySelector('.q-piece-chapter')!;
    fireEvent.mouseDown(chapter);
    fireEvent.mouseUp(chapter);
  };
  // The first paragraph takes up the eight places before the first chapter.
  click(8);
  expect(await editor('chapters/one.typ')).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Back to Book' }));
  expect(await editor('main.typ')).toBeTruthy();
  expect(boxes()[0]).toBe('The old harbour');
  // The chapter it came from is the one chosen, not the one after.
  await waitFor(() => expect(document.querySelector('.q-piece-chapter.ProseMirror-selectednode')?.textContent).toContain('The old harbour'));
  // One whose file is gone says so and stays here.
  click(9);
  expect(await screen.findByText(/gone.typ could not be opened/)).toBeTruthy();
  expect(await editor('main.typ')).toBeTruthy();
  under.mockRestore();
});

it('adds one chapter however often Enter is pressed, and holds an assistant’s change meanwhile', async () => {
  const { backend, edits, slow } = shell({ 'main.typ': 'Start.\n' });
  let ask!: (asked: { id: number; file: string }) => void;
  const answers: unknown[][] = [];
  backend.assistant = {
    status: async () => ({ enabled: true, changes: true, config: {}, calls: [] }),
    set: async () => ({ enabled: true, changes: true, config: {}, calls: [] }),
    kept: async (...answer) => void answers.push(answer),
    onEdit: async (then) => ((ask = then), () => {}),
    onCalled: async () => () => {},
  };
  render(<App backend={backend} />);
  const user = userEvent.setup();
  await editor('main.typ');
  await user.click(screen.getByRole('button', { name: 'Chapter' }));
  ask({ id: 5, file: 'main.typ' });
  await waitFor(() => expect(answers).toEqual([[5, false, true]]));

  let answer!: () => void;
  slow.until = new Promise((done) => (answer = done));
  await user.type(screen.getByRole('textbox', { name: /^Name/ }), 'Tides{Enter}{Enter}');
  await user.click(screen.getByRole('button', { name: 'Add chapter' }));
  answer();
  await waitFor(() => expect(boxes()).toEqual(['Tides']));
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(edits).toHaveLength(1);
});

describe('from inside a chapter (issue #212)', () => {
  const BOOK = { 'main.typ': 'Start.\n\n#include "chapters/one.typ"\n', 'chapters/one.typ': '= The old harbour\n\nWords here.\n' };
  const REST: Rest = {
    files: 1,
    words: 1500,
    targets: [{ name: 'tides', kind: 'heading', text: 'Tides', range: { start: 0, end: 7 } }],
    bibliography: null,
    main: { settings: { title: 'The book' }, running: { top: false, side: 'center', header: '', footer: '', headerByHand: false, footerByHand: false, later: false } },
  };

  async function inChapter(change: (backend: Backend) => void = () => {}) {
    const { backend } = shell({ ...BOOK });
    const edits: [string, Edit][] = [];
    backend.restOfDocument = async (f) => (f === 'main.typ' ? { ...REST, words: 5, main: null } : REST);
    const drawn = new Map<string, string>(Object.entries(BOOK));
    backend.editorView = async (f, text) => (drawn.set(f, text), view(text));
    backend.editorEdit = async (f, e) => (edits.push([f, e]), view(`${drawn.get(f)!} `));
    change(backend);
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await editor('main.typ');
    await screen.findByText('6 words');
    await user.click(within(screen.getByRole('list', { name: 'Files' })).getByRole('button', { name: 'The old harbour' }));
    await editor('chapters/one.typ');
    await screen.findByText('5 words, 1,505 in the whole document');
    return { edits, user };
  }

  it('changes the settings of the whole document', async () => {
    const { edits, user } = await inChapter();
    // Basic calls it by its heading.
    expect(document.querySelector('header h1')?.textContent).toBe('The old harbour');
    await user.click(screen.getByRole('button', { name: 'Settings' }));
    const title = (await screen.findByRole('textbox', { name: 'Title' })) as HTMLInputElement;
    expect(title.value).toBe('The book');
    await user.type(title, 's');
    await user.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(edits).toEqual([['main.typ', { op: 'setDocSetting', rule: 'document', name: 'title', value: '"The books"' }]]));
  });

  it('opens Settings with what was last saved, while the document has an error', async () => {
    let title = 'The book';
    const { user } = await inChapter((backend) => {
      backend.compile = async () => ({ pages: null, diagnostics: [{ severity: 'error', message: 'No.', file: null, range: null, hints: [], package: null }], millis: 1, frames: [], findings: [] }) as never;
      backend.restOfDocument = async (f) => (f === 'main.typ' ? { ...REST, words: 5, main: null } : { ...REST, main: { ...REST.main!, settings: { title } } });
    });
    title = 'Another book';
    await user.click(screen.getByRole('button', { name: 'Settings' }));
    expect(((await screen.findByRole('textbox', { name: 'Title' })) as HTMLInputElement).value).toBe('Another book');
  });

  it('keeps the chapter chosen when the rest of the document is known late', async () => {
    const { backend } = shell({ ...BOOK });
    let known = () => {};
    backend.restOfDocument = async (f) => {
      if (f === 'main.typ') await new Promise<void>((done) => (known = done));
      return { ...REST, main: null };
    };
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await editor('main.typ');
    await user.click(within(screen.getByRole('list', { name: 'Files' })).getByRole('button', { name: 'The old harbour' }));
    await editor('chapters/one.typ');
    await user.click(screen.getByRole('button', { name: 'Back to Book' }));
    await editor('main.typ');
    const chosen = () => expect(document.querySelector('.q-piece-chapter.ProseMirror-selectednode')).toBeTruthy();
    await waitFor(chosen);
    known();
    await screen.findByText('1,501 words');
    chosen();
  });

  it('keeps the files Quoin writes for itself out of the way in Basic', async () => {
    for (const mode of ['basic', 'expert']) {
      localStorage.setItem('quoin.mode', mode);
      const { backend } = shell({ ...BOOK, 'quoin-data.typ': '', 'quoin-frames.typ': '' });
      const { unmount } = render(<App backend={backend} />);
      const user = userEvent.setup();
      await editor('main.typ');
      const n = mode === 'basic' ? 0 : 2;
      expect(screen.queryAllByRole('button', { name: /quoin-(data|frames)/ })).toHaveLength(n);
      await user.keyboard('{Control>}k{/Control}');
      await user.type(await screen.findByRole('combobox'), 'quoin-');
      expect(screen.queryAllByRole('option', { name: /quoin-(data|frames)/ })).toHaveLength(n);
      unmount();
    }
  });

  it('calls the files by their names in Basic, in the order they print, without the design (issue #220)', async () => {
    const texts = { ...BOOK, 'chapters/two.typ': '= The old harbour\n', 'look.typ': '' };
    for (const [mode, names] of [
      ['basic', ['Book', 'The old harbour (chapters/two)', 'The old harbour (chapters/one)']],
      ['expert', ['chapters/one.typ', 'chapters/two.typ', 'look.typ', 'main.typ']],
    ] as const) {
      localStorage.setItem('quoin.mode', mode);
      const { backend } = shell(texts);
      backend.chapters = async () => ['main.typ', 'chapters/two.typ', 'chapters/one.typ'].map((file) => ({ file, title: 'The old harbour' }));
      const { unmount } = render(<App backend={backend} />);
      await editor('main.typ');
      const list = screen.getByRole('list', { name: 'Files' });
      await waitFor(() => expect(within(list).getAllByRole('button').map((b) => b.textContent)).toEqual(names));
      unmount();
    }
  });

  it('says where the design sets the page numbers (issue #221)', async () => {
    const { user } = await inChapter((backend) => {
      const running = { top: false, side: 'center', header: '', footer: '', headerByHand: false, footerByHand: false, later: false, look: 'look' } as const;
      backend.restOfDocument = async (f) => (f === 'main.typ' ? { ...REST, words: 5, main: null } : { ...REST, main: { ...REST.main!, running }, design: { file: 'look.typ', header: false, footer: false, numbers: true } });
    });
    await user.click(screen.getByRole('button', { name: 'Settings' }));
    const pages = await screen.findByRole('group', { name: 'On every page' });
    expect(within(within(pages).getByRole('combobox', { name: 'Page numbers' })).getByRole('option', { name: 'Set by the design' })).toBeTruthy();
    expect((within(pages).getByRole('textbox', { name: 'Header' }) as HTMLInputElement).placeholder).toBe('None');
    expect(pages.textContent).toContain('make it in look.typ, which Expert opens.');
  });

  it('saves the settings on Enter in any of their one-line boxes', async () => {
    const { edits, user } = await inChapter();
    await user.click(screen.getByRole('button', { name: 'Settings' }));
    const pages = await screen.findByRole('group', { name: 'On every page' });
    await user.type(within(pages).getByRole('textbox', { name: 'Header' }), 'Draft{Enter}');
    await waitFor(() => expect(JSON.stringify(edits)).toContain('Draft'));
  });

  it('has long tables go on over the pages of every chapter (issue #359)', async () => {
    const { edits, user } = await inChapter((backend) => {
      const lost = { severity: 'warning' as const, message: 'The last 9 rows of this table are on top of each other at the foot of the page.', fix: 'longTables' as const };
      backend.compile = async () => ({ diagnostics: [lost], millis: 1, pages: [] });
    });
    await user.click(await screen.findByRole('button', { name: 'Let it go on over the pages' }));
    await waitFor(() => expect(edits).toEqual([['main.typ', { op: 'longTables' }]]));
  });

  it('opens the page that has Aptos, which Word keeps to itself (issue #558)', async () => {
    const openAptos = vi.fn(async () => {});
    const { user } = await inChapter((backend) => {
      const lost = { severity: 'warning' as const, message: 'The font Aptos is not on this computer, so another stands in.', hints: ['Word keeps its own copy.'], fix: 'aptos' as const };
      backend.compile = async () => ({ diagnostics: [lost], millis: 1, pages: [] });
      backend.openAptos = openAptos;
    });
    expect(await screen.findByText('Word keeps its own copy.')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Get Aptos from Microsoft' }));
    expect(openAptos).toHaveBeenCalledOnce();
  });

  it('puts back the list of sources that its citations need (issue #400)', async () => {
    const { edits, user } = await inChapter((backend) => {
      const lost = { severity: 'warning' as const, message: 'The document no longer has its list of sources, so the pages say ?? for each citation.', fix: { sources: 'sources.bib' } };
      backend.compile = async () => ({ diagnostics: [lost], millis: 1, pages: [] });
    });
    await user.click(await screen.findByRole('button', { name: 'Put the list back' }));
    await waitFor(() => expect(edits).toEqual([['main.typ', { op: 'listBibliography', file: 'sources.bib' }]]));
  });

  it('points at a heading in another chapter', async () => {
    const { edits, user } = await inChapter();
    await user.click(screen.getByRole('button', { name: 'Cross-reference' }));
    expect(await screen.findByRole('radio', { name: /Tides/ })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Add cross-reference' }));
    // The rule a reference to a heading without a number needs goes where it reaches every chapter (#215).
    await waitFor(() => expect(edits).toMatchObject([['main.typ', { op: 'readyReferences', kind: 'heading' }], ['chapters/one.typ', { op: 'insertReference', label: 'tides' }]]));
    expect(edits[1]![1]).not.toHaveProperty('ready');
  });

  it('names what has no name yet as it points at it, here or in another chapter', async () => {
    const nameless = [
      { file: 'chapters/one.typ', block: 0, kind: 'heading', text: 'Boats', start: 0 },
      { file: 'main.typ', block: 4, kind: 'figure', text: 'Tide heights', start: 60 },
    ] as const;
    const { edits, user } = await inChapter((backend) => {
      backend.restOfDocument = async (f) => (f === 'main.typ' ? { ...REST, words: 5, main: null } : { ...REST, nameless: [...nameless] });
    });
    for (const name of [/Boats/, /Tide heights/]) {
      await user.click(screen.getByRole('button', { name: 'Cross-reference' }));
      await user.click(await screen.findByRole('radio', { name }));
      await user.click(screen.getByRole('button', { name: 'Add cross-reference' }));
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    }
    expect(edits).toMatchObject([
      ['main.typ', { op: 'readyReferences', kind: 'heading' }],
      ['chapters/one.typ', { op: 'insertReference', label: 'boats', names: 0 }],
      ['main.typ', { op: 'addLabel', block: 4, name: 'fig:tide-heights' }],
      ['chapters/one.typ', { op: 'insertReference', label: 'fig:tide-heights' }],
    ]);
    expect(edits[3]![1]).not.toHaveProperty('names');
  });

  it('takes the number off a heading that another file may point at (issue #387)', async () => {
    const answer = numberless as EditorView;
    const { edits, user } = await inChapter((backend) => {
      const { compile, editorView } = backend;
      backend.compile = async (...of) => ({ ...(await compile(...of)), printed: { references: {}, beside: { 'chapters/one.typ': { headings: ['1', ''], figures: [], equations: [] } } } });
      const targets = [{ name: 'one', kind: 'heading', text: 'One', range: { start: 0, end: 1 }, nth: 0 }] as const;
      backend.editorView = async (f, text) => {
        const plain = await editorView!(f, text);
        return f === 'main.typ' ? plain : { ...answer, counts: plain.counts, targets: [...targets] };
      };
    });
    const box = screen.getByRole('textbox', { name: /Visual editor/ });
    await waitFor(() => expect(box.querySelector('[data-before="1"]')).toBeTruthy());
    await user.keyboard('{Control>}k{/Control}');
    await user.type(await screen.findByRole('combobox'), 'number off');
    await user.click(await screen.findByRole('option', { name: /Take the number off/ }));
    const { block } = answer.sections![0]!;
    await waitFor(() => expect(edits).toEqual([['main.typ', { op: 'readyReferences', kind: 'heading' }], ['chapters/one.typ', { op: 'setNumbered', block, on: false }]]));
  });

  it('numbers the headings, and keeps references readable without the numbers (issue #215)', async () => {
    let headings: string | undefined;
    const { edits, user } = await inChapter((backend) => {
      backend.restOfDocument = async (f) => (f === 'main.typ' ? { ...REST, words: 5, main: null } : { ...REST, main: { ...REST.main!, settings: headings ? { headings } : {} } });
    });
    const choose = async (value: string) => {
      await user.click(screen.getByRole('button', { name: 'Settings' }));
      await user.selectOptions(await screen.findByRole('combobox', { name: 'Heading numbers' }), value);
      await user.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Save' }));
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    };
    await choose('"1.1"');
    headings = '"1.1"';
    await choose('');
    const set = (value: string | null) => ['main.typ', { op: 'setDocSetting', rule: 'heading', name: 'numbering', value }];
    expect(edits).toEqual([set('"1.1"'), set(null), ['main.typ', { op: 'readyReferences', kind: 'heading' }]]);
  });

  it('puts the list of references in the main file', async () => {
    const { edits, user } = await inChapter((backend) => {
      backend.bibliography = async () => ({ entries: [{ key: 'ada', title: 'Notes', authors: 'Lovelace', year: '1843', file: 'refs.bib' }], styles: [], problems: [] }) as never;
      backend.citationNeeds = async () => ({ add: 'refs.bib', holder: 'main.typ' });
    });
    await user.click(screen.getByRole('button', { name: 'Citation' }));
    await user.click(await screen.findByRole('radio', { name: /Notes/ }));
    await user.click(screen.getByRole('button', { name: 'Add citation' }));
    expect(await screen.findByText('The document has a list of references now, at the end of its main file.')).toBeTruthy();
    expect(edits).toMatchObject([['chapters/one.typ', { op: 'insertReference', label: 'ada' }], ['main.typ', { op: 'listBibliography', file: 'refs.bib' }]]);
  });

  it('lists the comments in other files, and goes to one', async () => {
    const thread = { id: 't1', file: 'chapters/one.typ', quote: 'Words', prefix: '', suffix: ' here', near: 19, messages: [{ author: 'Ann', text: 'Which words?', at: '2026-12-24T00:00:00Z' }] };
    const { backend } = shell({ ...BOOK });
    backend.readIfThere = async (f) => (f === COMMENTS_FILE ? JSON.stringify({ version: 1, threads: [thread] }) : null);
    localStorage.setItem('quoin.mode', 'expert');
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await editor('main.typ');
    await user.keyboard('{Control>}k{/Control}');
    await user.type(await screen.findByRole('combobox'), 'comments{Enter}');
    const other = within(await screen.findByRole('list', { name: 'Comments in other files' }));
    await user.click(other.getByRole('button', { name: /one\.typ.*“Words”.*Ann.*Which words\?/ }));
    expect(await editor('chapters/one.typ')).toBeTruthy();
    expect(within(await screen.findByRole('list', { name: 'Open comments' })).getByText('Which words?')).toBeTruthy();
  });
});

it('opens a chapter from the list ready to go on in, where it was left', async () => {
  const { backend } = shell({ 'main.typ': 'Start.\n\n#include "chapters/one.typ"\n\n#include "chapters/two.typ"\n', 'chapters/one.typ': '= The old harbour\n\nWords here.\n', 'chapters/two.typ': '= Tides\n' });
  render(<App backend={backend} />);
  const user = userEvent.setup();
  await editor('main.typ');
  const choose = async (name: string, file: string) => {
    await user.click(await within(screen.getByRole('list', { name: 'Files' })).findByRole('button', { name }));
    const box = await editor(file);
    await waitFor(() => expect(document.activeElement).toBe(box));
    return box;
  };
  const words = (await choose('The old harbour', 'chapters/one.typ')).querySelector('p')!.firstChild!;
  document.getSelection()!.collapse(words, 5);
  document.dispatchEvent(new Event('selectionchange'));
  await choose('Tides', 'chapters/two.typ');
  await choose('The old harbour', 'chapters/one.typ');
  await waitFor(() => expect([document.getSelection()!.anchorNode?.textContent, document.getSelection()!.anchorOffset]).toEqual(['Words here.', 5]));
});
