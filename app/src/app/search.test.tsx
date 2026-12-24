// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Find and replace in every file of a document (issue #204).

import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { FindBar, type LastFind } from '../editor/visual/FindBar.tsx';
import type { VisualEditorHandle } from '../editor/visual/VisualEditor.tsx';
import type { Edit, EditorView } from '../editor/visual/model.ts';
import { Toasts } from '../shell/Toasts.tsx';
import { sampleBackend } from './backend.ts';
import type { Backend, FoundIn } from './backend.ts';
import { StoreProvider, useStore } from './store.tsx';

/** The shell's side: files in memory, with a step of undo for each. */
function shell(files: Record<string, string>) {
  const now = { ...files };
  const was: Record<string, string> = {};
  const view = (source: string): EditorView => ({ source, blocks: [] });
  const find = (query: string): FoundIn[] =>
    Object.entries(now).flatMap(([file, text]) => {
      const matches: FoundIn['matches'] = [];
      for (let i = text.indexOf(query); query && i >= 0; i = text.indexOf(query, i + query.length)) matches.push({ from: i, to: i + query.length, before: text.slice(0, i), words: query, after: text.slice(i + query.length) });
      return matches.length > 0 ? [{ file, count: matches.length, matches }] : [];
    });
  const backend: Backend = {
    ...sampleBackend(),
    read: async (f) => files[f] ?? '',
    setSource: async (f, t) => void (now[f] = t),
    editorView: async (f, text) => view((now[f] = text)),
    editorEdit: async (f, edit) => {
      if (edit.op === 'undo') return view((now[f] = was[f]!));
      if (edit.op !== 'replaceAll' || now[f]!.includes('locked')) throw new Error('Not here.');
      was[f] = now[f]!;
      return view((now[f] = now[f]!.replaceAll(edit.query, edit.text)));
    },
    findInFiles: async (query) => find(query),
  };
  return { backend, now, find };
}

let store: ReturnType<typeof useStore>;
function Peek() {
  store = useStore();
  return null;
}
async function open(files: Record<string, string>) {
  const s = shell(files);
  render(
    <StoreProvider backend={s.backend}>
      <Peek />
      <Toasts />
    </StoreProvider>,
  );
  await act(async () => store.openPath('x'));
  await waitFor(() => expect(store.text).toBe(files['main.typ']));
  return s;
}

beforeEach(() => localStorage.clear());

describe('replacing in every file', () => {
  it('changes them all, unsaved, and takes it all back with one Undo', async () => {
    const files = { 'main.typ': 'A port. A port.', 'one.typ': 'The port.', 'two.typ': 'Hills.' };
    const { now } = await open(files);
    await act(async () => store.search!.replaceAll('port', 'harbour', false));
    expect(now).toEqual({ 'main.typ': 'A harbour. A harbour.', 'one.typ': 'The harbour.', 'two.typ': 'Hills.' });
    expect(store.text).toBe('A harbour. A harbour.');
    expect([...store.unsaved].sort()).toEqual(['main.typ', 'one.typ']);
    expect(await screen.findByText('Replaced 3 matches in 2 files.')).toBeTruthy();
    await userEvent.click(screen.getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(now).toEqual(files));
    expect(await screen.findByText('The replacements are undone.')).toBeTruthy();
  });

  it('keeps the replacement when the last step was another, though the words are the same', async () => {
    const { now, backend } = await open({ 'main.typ': 'A port.', 'one.typ': 'The port.' });
    await act(async () => store.search!.replaceAll('port', 'harbour', false));
    // A letter typed and deleted again: Undo in the editor brings the letter back.
    const edit = backend.editorEdit;
    backend.editorEdit = async (f, e) => {
      if (f !== 'main.typ') return edit(f, e);
      return { source: (now[f] = e.op === 'undo' ? 'A harbour.x' : 'A harbour.'), blocks: [] };
    };
    await userEvent.click(screen.getByRole('button', { name: 'Undo' }));
    expect(await screen.findByText(/main.typ changed since/)).toBeTruthy();
    expect(now).toEqual({ 'main.typ': 'A harbour.', 'one.typ': 'The port.' });
    expect(store.text).toBe('A harbour.');
  });

  it('says which files it could not change, and leaves alone what was written since', async () => {
    const { now } = await open({ 'main.typ': 'A port.', 'one.typ': 'The port.', 'two.typ': 'A locked port.' });
    await act(async () => store.search!.replaceAll('port', 'harbour', false));
    expect(await screen.findByText(/Nothing was replaced in two.typ/)).toBeTruthy();
    act(() => store.edit('A harbour, I think.'));
    await userEvent.click(screen.getByRole('button', { name: 'Undo' }));
    expect(await screen.findByText(/main.typ changed since/)).toBeTruthy();
    expect(now).toMatchObject({ 'main.typ': 'A harbour, I think.', 'one.typ': 'The port.' });
  });
});

describe('the find bar in every file', () => {
  /** An editor whose cursor is a number, over the shell's text. */
  function Bar({ s, one = false, hidden, missing, find, last }: { s: ReturnType<typeof shell>; /** The document has one file. */ one?: boolean; /** A place the editor cannot select words, as in a footnote. */ hidden?: [string, number]; missing?: string; last?: { current: LastFind }; find?: (q: string) => Promise<FoundIn[]> }) {
    const [file, setFile] = useState('main.typ');
    const [text, setText] = useState(s.now[file]!);
    const [editor] = useState(() => {
      let at = 0;
      const e = { file: 'main.typ', at: () => at };
      const put = (from: number, to: number, t: string) => {
        s.now[e.file] = s.now[e.file]!.slice(0, from) + t + s.now[e.file]!.slice(to);
        setText(s.now[e.file]!);
      };
      const handle = {
        find: (q: string, _mc: boolean, index: number | 'cursor') => {
          const all = (s.find(q).find((f) => f.file === e.file)?.matches ?? []).filter((m) => hidden?.[0] !== e.file || hidden[1] !== m.from);
          const i = index === 'cursor' ? Math.max(0, all.findIndex((m) => m.from >= at)) : index;
          if (all[i]) at = all[i].from;
          return { count: all.length, index: i };
        },
        selection: () => ({ from: at, to: at, place: null, link: null }),
        reveal: (o: number) => void (at = o),
        endFind: () => {},
        focus: () => {},
        source: () => s.now[e.file]!,
        replaceMatch: async (q: string, t: string) => put(at, at + q.length, t),
        apply: async (edit: Edit) => {
          if (edit.op === 'replaceText') put(edit.from, edit.to, edit.text);
          return null;
        },
      } as unknown as VisualEditorHandle;
      return { e, handle, get: () => handle };
    });
    return (
      <>
        <output>{file}</output>
        <FindBar
          editor={editor.get}
          file={file}
          ready
          text={text}
          search={one ? undefined : { find: find ?? (async (q) => s.find(q)), replaceAll: async () => {} }}
          nameOf={(f) => f}
          onOpen={async (f) => {
            if (f === missing) return false;
            editor.e.file = f;
            editor.handle.reveal(0);
            setFile(f);
            setText(s.now[f]!);
            return true;
          }}
          onClose={() => {}}
          say={() => {}}
          {...(last ? { last } : {})}
        />
      </>
    );
  }
  const files = { 'main.typ': 'A port. A port.', 'one.typ': 'The port.', 'two.typ': 'port' };
  const status = (words: string) => waitFor(() => expect(screen.getByRole('search').querySelector('[aria-live]')?.textContent).toBe(words));

  it('looks for the same words in the same files when it is opened again (issue #221)', async () => {
    const user = userEvent.setup();
    const last = { current: { query: '', matchCase: false, everywhere: false } };
    const first = render(<Bar s={shell(files)} last={last} />);
    await user.click(screen.getByRole('checkbox', { name: 'Every file' }));
    await user.type(screen.getByRole('textbox', { name: 'Find' }), 'port');
    await status('1 of 4 in 3 files');
    first.unmount();
    render(<Bar s={shell(files)} last={last} />);
    await status('1 of 4 in 3 files');
    expect((screen.getByRole('textbox', { name: 'Find' }) as HTMLInputElement).value).toBe('port');
  });

  it('lists the matches of each, and goes from one file to the next and round again', async () => {
    const user = userEvent.setup();
    render(<Bar s={shell(files)} />);
    await user.click(screen.getByRole('checkbox', { name: 'Every file' }));
    await user.type(screen.getByRole('textbox', { name: 'Find' }), 'port');
    await status('1 of 4 in 3 files');
    const list = screen.getByRole('region', { name: 'Matches' });
    expect(within(list).getAllByRole('button').map((b) => b.textContent)).toEqual(['A port. A port.', 'A port. A port.', 'The port.', 'port']);
    await user.keyboard('{Enter}');
    await status('2 of 4 in 3 files');
    await user.keyboard('{Enter}');
    await status('3 of 4 in 3 files');
    expect(screen.getByRole('status').textContent).toBe('one.typ');
    await user.keyboard('{Enter}{Enter}');
    await status('1 of 4 in 3 files');
    await user.keyboard('{Shift>}{Enter}{/Shift}');
    await status('4 of 4 in 3 files');
    await user.click(within(list).getByRole('button', { name: 'The port.' }));
    await status('3 of 4 in 3 files');
    expect(within(list).getByRole('button', { name: 'The port.' }).getAttribute('aria-current')).toBe('true');
  });

  it('counts Enter from the match it has just gone to in another file, drawn or not', async () => {
    const user = userEvent.setup();
    render(<Bar s={shell(files)} />);
    await user.click(screen.getByRole('checkbox', { name: 'Every file' }));
    const input = screen.getByRole('textbox', { name: 'Find' });
    await user.type(input, 'port');
    await status('1 of 4 in 3 files');
    await user.keyboard('{Enter}{Enter}');
    await status('3 of 4 in 3 files');
    const frames: FrameRequestCallback[] = [];
    const later = vi.spyOn(window, 'requestAnimationFrame').mockImplementation((f) => frames.push(f));
    try {
      await user.keyboard('{Enter}');
      await waitFor(() => expect(frames).toHaveLength(1));
      expect(screen.getByRole('status').textContent).toBe('two.typ');
    } finally {
      later.mockRestore();
    }
    // The bar goes to the match, and the key comes before it is drawn again.
    act(() => {
      frames[0]!(0);
      input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    });
    await status('1 of 4 in 3 files');
  });

  it('replaces one at a time and goes on past the new words, even when the old ones are in them', async () => {
    const user = userEvent.setup();
    const s = shell(files);
    render(<Bar s={s} />);
    await user.click(screen.getByRole('checkbox', { name: 'Every file' }));
    await user.type(screen.getByRole('textbox', { name: 'Replace with' }), 'seaport');
    await user.type(screen.getByRole('textbox', { name: 'Find' }), 'port');
    await status('1 of 4 in 3 files');
    const press = () => user.click(screen.getByRole('button', { name: 'Replace' }));
    await press();
    await status('2 of 4 in 3 files');
    await press();
    await status('3 of 4 in 3 files');
    await press();
    await status('4 of 4 in 3 files');
    expect(s.now).toEqual({ 'main.typ': 'A seaport. A seaport.', 'one.typ': 'The seaport.', 'two.typ': 'port' });
  });

  it('does the same in a document of one file', async () => {
    const user = userEvent.setup();
    const s = shell({ 'main.typ': 'A port. A port.' });
    render(<Bar s={s} one />);
    expect(screen.queryByRole('checkbox', { name: 'Every file' })).toBeNull();
    await user.type(screen.getByRole('textbox', { name: 'Replace with' }), 'seaport');
    await user.type(screen.getByRole('textbox', { name: 'Find' }), 'port');
    await user.click(screen.getByRole('button', { name: 'Replace' }));
    await status('2 of 2');
    await user.click(screen.getByRole('button', { name: 'Replace' }));
    expect(s.now).toEqual({ 'main.typ': 'A seaport. A seaport.' });
  });

  const start = async (props: Partial<Parameters<typeof Bar>[0]> & { s: ReturnType<typeof shell> }) => {
    const user = userEvent.setup();
    render(<Bar {...props} />);
    await user.click(screen.getByRole('checkbox', { name: 'Every file' }));
    await user.type(screen.getByRole('textbox', { name: 'Replace with' }), 'bay');
    await user.type(screen.getByRole('textbox', { name: 'Find' }), 'port');
    await status('1 of 4 in 3 files');
    return { user, replace: () => user.click(screen.getByRole('button', { name: 'Replace' })) };
  };

  it('goes on from words the editor does not show, and replaces them where they are', async () => {
    const s = shell(files);
    const { user, replace } = await start({ s, hidden: ['main.typ', 10] });
    await user.keyboard('{Enter}');
    await status('2 of 4 in 3 files');
    await user.keyboard('{Enter}');
    await status('3 of 4 in 3 files');
    await user.keyboard('{Shift>}{Enter}{/Shift}');
    await status('2 of 4 in 3 files');
    await replace();
    await status('2 of 3 in 3 files');
    expect(s.now['main.typ']).toBe('A port. A bay.');
  });

  it('goes on to the next file after the last match in one, not back to what was passed over', async () => {
    const s = shell(files);
    const { user, replace } = await start({ s });
    await user.keyboard('{Enter}');
    await status('2 of 4 in 3 files');
    await user.keyboard('{Enter}');
    await status('3 of 4 in 3 files');
    await replace();
    await status('3 of 3 in 2 files');
    expect(screen.getByRole('status').textContent).toBe('two.typ');
  });

  it('carries on after a file that cannot be opened', async () => {
    const s = shell(files);
    const { user, replace } = await start({ s, missing: 'one.typ' });
    await user.click(screen.getByRole('button', { name: 'The port.' }));
    await status('1 of 4 in 3 files');
    await replace();
    await status('1 of 3 in 3 files');
    expect(s.now['main.typ']).toBe('A bay. A port.');
  });

  it('leaves someone who went on writing where they are', async () => {
    const s = shell(files);
    let release = () => {};
    let slow = false;
    const find = async (q: string) => {
      if (slow) await new Promise<void>((r) => (release = r));
      return s.find(q);
    };
    const { replace } = await start({ s, find });
    slow = true;
    await replace();
    s.now['main.typ'] += ' And on.';
    await act(async () => release());
    expect(screen.getByRole('status').textContent).toBe('main.typ');
    expect(screen.getByRole('search').querySelector('[aria-live]')?.textContent).not.toMatch(/^2/);
  });
});
