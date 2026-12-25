// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Nothing written is ever lost: what happens when someone types while Quoin
// is saving, reading or changing documents.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it } from 'vitest';

import { AddComment } from '../comments/AddComment.tsx';
import { COMMENTS_FILE, readComments } from '../comments/comments.ts';
import { useComments } from '../comments/useComments.ts';
import type { Comments } from '../comments/useComments.ts';
import { SourceEditor } from '../editor/SourceEditor.tsx';
import { App } from './App.tsx';
import type { Backend, DocumentInfo } from './backend.ts';
import { sampleBackend } from './backend.ts';
import { StoreProvider, useStore } from './store.tsx';

type Store = ReturnType<typeof useStore>;

/** Folders of files, one open, and gates that hold a read or a write until told. */
function disk(folders: Record<string, Record<string, string>>) {
  let open = '';
  const gates = new Map<string, Promise<void>>();
  /** Holds the next `what` until the answer is called. */
  const hold = (what: string) => {
    let go!: () => void;
    gates.set(what, new Promise((r) => (go = r)));
    return go;
  };
  const gate = async (what: string) => {
    const g = gates.get(what);
    gates.delete(what);
    await g;
  };
  const info = (): DocumentInfo => ({ root: open, main: 'main.typ', name: open.slice(1), files: Object.keys(folders[open]!) });
  const backend: Backend = {
    ...sampleBackend(),
    open: async (path) => {
      open = path;
      return info();
    },
    saveAs: async (path) => {
      folders[path] = { ...folders[open]! };
      open = path;
      return info();
    },
    files: async () => info().files,
    read: async (f) => {
      const text = folders[open]![f];
      if (text === undefined) throw new Error('No such file');
      await gate(`read ${f}`);
      return text;
    },
    write: async (f, t) => {
      const to = folders[open]!;
      await gate(`write ${f}`);
      if (t.includes('FULL')) throw new Error('The disk is full');
      to[f] = t;
    },
    setSource: async () => {},
    compile: async () => ({ diagnostics: [], millis: 1 }),
  };
  return { backend, folders, hold };
}

async function storeOn(backend: Backend, path = '/a') {
  let store!: Store;
  function Probe() {
    store = useStore();
    return null;
  }
  render(
    <StoreProvider backend={backend}>
      <Probe />
    </StoreProvider>,
  );
  await act(() => store.openPath(path));
  return () => store;
}

beforeEach(() => localStorage.clear());

it('shows a message said again once, as a key held down would', async () => {
  const store = await storeOn(disk({ '/a': { 'main.typ': 'One' } }).backend);
  act(() => store().say('Saved.'));
  for (let i = 0; i < 6; i += 1) act(() => store().say('There is nothing above it.'));
  expect(store().toasts.map((t) => t.text)).toEqual(['Saved.', 'There is nothing above it.']);
});

describe('typing while Quoin is busy', () => {
  it('stays unsaved until it is written too', async () => {
    const { backend, folders, hold } = disk({ '/a': { 'main.typ': 'One' } });
    const store = await storeOn(backend);
    act(() => store().edit('One two'));
    const go = hold('write main.typ');
    let saving!: Promise<boolean>;
    act(() => void (saving = store().save()));
    await act(() => Promise.resolve());
    act(() => store().edit('One two three'));
    await act(async () => {
      go();
      expect(await saving).toBe(true);
    });
    expect(folders['/a']!['main.typ']).toBe('One two three');
    expect(store().unsaved).toEqual([]);
  });

  it('is kept when the file changes on disk at that moment', async () => {
    const { backend, folders, hold } = disk({ '/a': { 'main.typ': 'One' } });
    const store = await storeOn(backend);
    folders['/a']!['main.typ'] = 'Theirs';
    const go = hold('read main.typ');
    let loading!: Promise<void>;
    act(() => void (loading = store().changedOnDisk(['main.typ'])));
    act(() => store().edit('One, mine'));
    await act(async () => {
      go();
      await loading;
    });
    expect(store().text).toBe('One, mine');
    expect(store().unsaved).toEqual(['main.typ']);
    expect(store().toasts.at(-1)!.text).toMatch(/changed outside Quoin/);
  });

  it('leaves the pages with nothing older than the disk after a save and a change outside Quoin', async () => {
    const { backend, folders, hold } = disk({ '/a': { 'main.typ': 'One' } });
    // What the shell draws from: text it was sent, until a save that matches.
    let sent: string | null = null;
    backend.setSource = async (_, text) => void (sent = text);
    const write = backend.write;
    backend.write = async (f, text) => {
      await write(f, text);
      if (sent === text) sent = null;
    };
    const drawn: string[] = [];
    backend.compile = async () => {
      drawn.push(sent ?? folders['/a']!['main.typ']!);
      return { diagnostics: [], millis: 1 };
    };
    const store = await storeOn(backend);
    act(() => store().edit('One two'));
    let saving!: Promise<boolean>;
    const go = hold('write main.typ');
    act(() => void (saving = store().save()));
    act(() => store().edit('One two three'));
    await act(async () => {
      go();
      await saving;
    });
    expect(store().unsaved).toEqual([]);
    folders['/a']!['main.typ'] = 'Pulled';
    await act(() => store().changedOnDisk(['main.typ']));
    expect(store().text).toBe('Pulled');
    expect(drawn.at(-1)).toBe('Pulled');
  });

  it('is not put in another file when that is opened before the answer comes', async () => {
    const { backend } = disk({ '/a': { 'main.typ': 'Main', 'two.typ': 'Two' } });
    const store = await storeOn(backend);
    // The visual editor answers an edit of main.typ after two.typ is on screen.
    const late = store().edit;
    await act(() => store().openFile('two.typ'));
    act(() => late('Main, longer', true));
    expect(store().text).toBe('Two');
    expect(await store().textOf('main.typ')).toBe('Main, longer');
    expect(store().unsaved).toEqual(['main.typ']);
  });

  it('is not replaced by a file read a moment before', async () => {
    const { backend, hold } = disk({ '/a': { 'main.typ': 'Main', 'look.toml': 'old' } });
    const store = await storeOn(backend);
    const go = hold('read look.toml');
    let opening!: Promise<unknown>;
    act(() => void (opening = store().openFile('look.toml')));
    act(() => store().amend('look.toml', 'new'));
    await act(async () => {
      go();
      await opening;
    });
    expect(store().text).toBe('new');
  });
});

describe('a file changed outside Quoin', () => {
  it('is not mentioned when it holds what Quoin already knew', async () => {
    const { backend, folders } = disk({ '/a': { 'main.typ': 'One' } });
    const store = await storeOn(backend);
    act(() => store().edit('One two'));
    await act(() => store().changedOnDisk(['main.typ']));
    expect(store().toasts).toEqual([]);
    expect(store().unsaved).toEqual(['main.typ']);
    folders['/a']!['main.typ'] = 'One two';
    await act(() => store().changedOnDisk(['main.typ']));
    expect(store().toasts).toEqual([]);
    expect(store().unsaved).toEqual([]);
  });

  it('keeps unsaved text when the file is deleted', async () => {
    const { backend, folders } = disk({ '/a': { 'main.typ': 'One' } });
    const store = await storeOn(backend);
    act(() => store().edit('One two'));
    delete folders['/a']!['main.typ'];
    await act(() => store().changedOnDisk(['main.typ']));
    await act(() => store().save());
    expect(folders['/a']!['main.typ']).toBe('One two');
  });
});

describe('changing documents', () => {
  it('leaves the window empty when the new one cannot be read, so nothing is saved into it', async () => {
    const { backend } = disk({ '/a': { 'main.typ': 'Mine' }, '/b': {} });
    const store = await storeOn(backend);
    await act(() => store().openPath('/b'));
    expect(store().doc).toBeNull();
    expect(store().file).toBeNull();
    expect(store().toasts.at(-1)!.text).toMatch(/could not be opened/);
  });

  it('keeps text unsaved in the copy when it cannot be written there', async () => {
    const { backend, folders } = disk({ '/a': { 'main.typ': 'One' } });
    const store = await storeOn(backend);
    act(() => store().edit('One FULL'));
    await act(() => store().saveAsAt('/b'));
    expect(store().doc!.root).toBe('/b');
    expect(store().text).toBe('One FULL');
    expect(store().unsaved).toEqual(['main.typ']);
    act(() => store().edit('One small'));
    await act(() => store().save());
    expect(folders).toEqual({ '/a': { 'main.typ': 'One' }, '/b': { 'main.typ': 'One small' } });
  });
});

describe('a file with Windows line endings', () => {
  it('changes only where someone types', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    const { backend, folders } = disk({ sample: { 'main.typ': '= One\r\n\r\nTwo\r\n' } });
    render(<App backend={backend} />);
    const box = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });
    expect(box.value).toBe('= One\n\nTwo\n');
    fireEvent.change(box, { target: { value: '= One\n\nTwo\nThree\n' } });
    fireEvent.keyDown(window, { key: 's', ctrlKey: true });
    await waitFor(() => expect(folders['sample']!['main.typ']).toBe('= One\r\n\r\nTwo\r\nThree\r\n'));
  });
});

describe('the cursor in the Typst view', () => {
  it('stays on its words when something else changes the text', async () => {
    let text = 'One two three';
    const draw = () => <SourceEditor file="main.typ" text={text} onChange={() => {}} />;
    const { rerender } = render(draw());
    const box = screen.getByRole<HTMLTextAreaElement>('textbox');
    box.setSelectionRange(8, 8);
    text = 'One hundred two three';
    rerender(draw());
    expect([box.selectionStart, box.selectionEnd]).toEqual([16, 16]);
    box.setSelectionRange(3, 11);
    text = 'One hundred two';
    rerender(draw());
    expect([box.selectionStart, box.selectionEnd]).toEqual([3, 11]);
  });
});

describe('comments', () => {
  const thread = (id: string, text: string) => ({ id, file: 'main.typ', quote: 'One', prefix: '', suffix: '', near: 0, messages: [{ author: 'Ann', at: '', text }] });

  async function commentsOn(backend: Backend, now: { text?: string } = {}) {
    let comments!: Comments;
    const said: string[] = [];
    function Probe({ text = 'One' }: { text?: string }) {
      comments = useComments({ backend, root: '/a', file: 'main.typ', text, diskChanges: 0, author: 'Bea', warn: (m) => said.push(m) });
      return null;
    }
    await backend.open('/a');
    const { rerender } = render(<Probe {...now} />);
    await act(async () => {});
    /** The writing as it is after a change. */
    const write = (text: string) => act(async () => rerender(<Probe text={text} />));
    return { comments: () => comments, said, write };
  }

  it('are added to what someone else has put there since', async () => {
    const { backend, folders } = disk({ '/a': { 'main.typ': 'One', [COMMENTS_FILE]: JSON.stringify({ threads: [thread('c-1', 'First')] }) } });
    const { comments } = await commentsOn(backend);
    expect(comments().placed).toHaveLength(1);
    folders['/a']![COMMENTS_FILE] = JSON.stringify({ threads: [thread('c-1', 'First'), thread('c-2', 'From Ann')] });
    await act(async () => comments().add(0, 3, 'Mine'));
    const kept = JSON.parse(folders['/a']![COMMENTS_FILE]!) as { threads: { messages: { text: string }[] }[] };
    expect(kept.threads.map((t) => t.messages[0]!.text)).toEqual(['First', 'From Ann', 'Mine']);
  });

  it('stay on their words while those, and then the words around them, are changed, and after saving', async () => {
    const was = 'The harbour master reads the swell at the bar. The boats turn back when the tide table says so, and wait.';
    const on = { ...thread('c-1', 'Which one?'), quote: 'the tide table', prefix: 'at the bar. The boats turn back when ', suffix: ' says so, and wait.' };
    const { backend, folders } = disk({ '/a': { 'main.typ': was, [COMMENTS_FILE]: JSON.stringify({ threads: [on] }) } });
    const { comments, write, said } = await commentsOn(backend, { text: was });
    const steps = ['the almanac', 'the almanac on the wall'].map((w) => was.replace('the tide table', w));
    steps.push(steps[1]!.replace('turn back when', 'are home as soon as'), steps[1]!.replace('turn back when', 'are home as soon as').replace('says so, and wait', 'has told them to'));
    for (const text of steps) await write(text);
    expect(comments().placed[0]!.words).toBe('the almanac on the wall');
    expect(readComments(folders['/a']![COMMENTS_FILE]!).threads[0]!.suffix).toBe(on.suffix);
    await act(() => comments().keepPlaces());
    const [kept] = readComments(folders['/a']![COMMENTS_FILE]!).threads;
    expect(kept).toMatchObject({ quote: 'the tide table', suffix: ' has told them to.' });
    expect(said).toEqual([]);
    // With nothing left of them, the comment says what it was on.
    await write(steps[3]!.replace('the almanac on the wall ', ''));
    expect(comments().placed[0]).toMatchObject({ at: null, words: 'the tide table' });
    for (const typed of ['t', 'th', 'the', 'the ', 'the log', 'the log.', 'the log. Then']) await write(steps[3]!.replace('the almanac on the wall', typed));
    expect(comments().placed[0]!.words).toBe('the log.');
  });

  it('never replace a file that cannot be read', async () => {
    const broken = '{"threads": [<<<<<<< HEAD';
    const { backend, folders } = disk({ '/a': { 'main.typ': 'One', [COMMENTS_FILE]: broken } });
    const { comments, said } = await commentsOn(backend);
    let saved: boolean | undefined;
    await act(async () => void (saved = await comments().add(0, 3, 'Mine')));
    expect(saved).toBe(false);
    expect(folders['/a']![COMMENTS_FILE]).toBe(broken);
    expect(said.at(-1)).toMatch(/^The comment was not saved/);
    expect(comments().placed).toEqual([]);
  });

  it('stay in their box until they are saved', async () => {
    const answers = [false, true];
    const added: string[] = [];
    let closed = 0;
    const names: string[] = [];
    render(
      <StoreProvider backend={sampleBackend()}>
        <AddComment quote="One" known={null} onAdd={async (text, by) => (added.push(text), names.push(by), answers.shift()!)} onClose={() => (closed += 1)} />
      </StoreProvider>,
    );
    // Asked for once, where neither Preferences nor the versions have one (#274).
    fireEvent.change(screen.getByRole('textbox', { name: /Your name/ }), { target: { value: ' Ada ' } });
    const box = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Comment' });
    fireEvent.change(box, { target: { value: 'Long and careful' } });
    const add = async () => act(async () => void fireEvent.click(screen.getByRole('button', { name: 'Add comment' })));
    // Enter in the one-line box does what the button does.
    await act(async () => void fireEvent.keyDown(screen.getByRole('textbox', { name: /Your name/ }), { key: 'Enter' }));
    expect([closed, box.value]).toEqual([0, 'Long and careful']);
    await add();
    expect([closed, added]).toEqual([1, ['Long and careful', 'Long and careful']]);
    expect(names).toEqual(['Ada', 'Ada']);
    expect(screen.queryByRole('textbox', { name: /Your name/ })).toBeNull();
    cleanup();
    // The name in Preferences goes before git's, as it does on replies.
    render(
      <StoreProvider backend={sampleBackend()}>
        <AddComment quote="One" known="From git" onAdd={async (_, by) => (names.push(by), true)} onClose={() => {}} />
      </StoreProvider>,
    );
    fireEvent.change(screen.getByRole('textbox', { name: 'Comment' }), { target: { value: 'So' } });
    await add();
    expect(names.at(-1)).toBe('Ada');
  });
});
