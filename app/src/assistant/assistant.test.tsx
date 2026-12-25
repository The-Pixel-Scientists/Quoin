// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The assistant connection (issue #50): off by default behind a plain
// warning, changes behind a second switch, and a change asked for by the
// assistant taken into the window's text without losing the person's.

import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, describe, expect, it } from 'vitest';

import { StoreProvider, useStore } from '../app/store.tsx';
import { sampleBackend } from '../app/backend.ts';
import type { AssistantStatus, Backend } from '../app/backend.ts';
import type { EditorView } from '../editor/visual/model.ts';
import { Toasts } from '../shell/Toasts.tsx';
import { AssistantSettings } from './AssistantSettings.tsx';
import { movedWith } from './edits.ts';

const view = (source: string): EditorView => ({ source, blocks: [] });

/** A backend whose shell changes "May" to "June" when asked, and can undo it. */
function fake() {
  let status: AssistantStatus = { enabled: false, changes: false, config: { mcpServers: { quoin: { command: '/opt/quoin', args: ['--mcp'] } } }, calls: [] };
  let ask: (asked: { id: number; file: string }) => void = () => {};
  let called: () => void = () => {};
  const kept: [number, boolean][] = [];
  const sent: [string, string][] = [];
  let held = '';
  let release: (() => void) | null = null;
  let slow = false;
  const backend: Backend = {
    ...sampleBackend(),
    read: async (f) => (f === 'main.typ' ? 'We start in May.' : 'Two in May.'),
    setSource: async (f, t) => void sent.push([f, t]),
    editorView: async (_f, text) => view((held = text)),
    editorEdit: async (_f, edit) => {
      if (slow) await new Promise<void>((r) => (release = r));
      if (edit.op === 'undo') return { ...view((held = held.replace('June', 'May'))), assistant: true };
      if (edit.op === 'assistant' && edit.id === 9) throw new Error('No block reads that way.');
      return view((held = held.replace('May', 'June')));
    },
    assistant: {
      status: async () => status,
      set: async (change) => (status = { ...status, ...change }),
      kept: async (id, k) => void kept.push([id, k]),
      onEdit: async (then) => {
        ask = then;
        return () => {};
      },
      onCalled: async (then) => {
        called = then;
        return () => {};
      },
    },
  };
  return {
    backend,
    kept,
    sent,
    ask: (id: number, file: string) => act(async () => ask({ id, file })),
    calls: (calls: AssistantStatus['calls']) =>
      act(async () => {
        status = { ...status, calls };
        called();
      }),
    slowly: () => (slow = true),
    release: () => act(async () => release?.()),
  };
}

let store: ReturnType<typeof useStore>;
function Peek() {
  store = useStore();
  return null;
}

async function open(backend: Backend) {
  render(
    <StoreProvider backend={backend}>
      <Peek />
      <AssistantSettings />
      <Toasts />
    </StoreProvider>,
  );
  await act(async () => store.openPath('x'));
  await waitFor(() => expect(store.text).toBe('We start in May.'));
}

beforeEach(() => localStorage.clear());

describe('switching it on', () => {
  it('is off until turned on, and says where what is read goes', async () => {
    const { backend } = fake();
    await open(backend);
    const connect = await screen.findByRole('checkbox', { name: /Let an assistant connect/ }) as HTMLInputElement;
    const change = screen.getByRole('checkbox', { name: /Let it change documents/ }) as HTMLInputElement;
    expect(connect.checked).toBe(false);
    expect(change.disabled).toBe(true);
    expect(screen.getByText(/goes to the company that runs it/)).toBeTruthy();
    expect(screen.queryByLabelText('Connection settings')).toBeNull();

    await userEvent.click(connect);
    expect((await screen.findByLabelText('Connection settings')).textContent).toContain('"--mcp"');
    expect(change.disabled).toBe(false);
    expect(change.checked).toBe(false);
    expect((await axe.run(document.body, { rules: { region: { enabled: false } } })).violations).toEqual([]);
  });

  it('lists what was asked for as it happens', async () => {
    const f = fake();
    await open(f.backend);
    await userEvent.click(await screen.findByRole('checkbox', { name: /Let an assistant connect/ }));
    await userEvent.click(screen.getByText('What the assistant has asked for'));
    expect(screen.getByText('Nothing since Quoin opened.')).toBeTruthy();
    await f.calls([{ at: Date.UTC(2026, 11, 22, 9), tool: 'read_text', outcome: 'Done' }]);
    expect(await screen.findByText('Read text')).toBeTruthy();
  });

  it('is not offered where there is no shell to connect to', async () => {
    await act(async () => void render(<StoreProvider backend={sampleBackend()}><AssistantSettings /></StoreProvider>));
    expect(screen.queryByText('AI assistant')).toBeNull();
  });
});

describe('a change the assistant asks for', () => {
  it('becomes unsaved text, and its message undoes it', async () => {
    const f = fake();
    await open(f.backend);
    await f.ask(1, 'main.typ');
    await waitFor(() => expect(f.kept).toEqual([[1, true]]));
    expect(store.text).toBe('We start in June.');
    expect(store.unsaved).toEqual(['main.typ']);
    await userEvent.click(await screen.findByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(store.text).toBe('We start in May.'));
  });

  it('reaches a file that is not on screen without moving the person', async () => {
    const f = fake();
    await open(f.backend);
    await f.ask(2, 'chapters/two.typ');
    await waitFor(() => expect(f.kept).toEqual([[2, true]]));
    expect(store.file).toBe('main.typ');
    expect(store.text).toBe('We start in May.');
    expect(store.unsaved).toEqual(['chapters/two.typ']);
    await act(async () => store.openFile('chapters/two.typ'));
    expect(store.text).toBe('Two in June.');
  });

  it('gives way to what the person types meanwhile', async () => {
    const f = fake();
    await open(f.backend);
    f.slowly();
    await f.ask(3, 'main.typ');
    act(() => store.edit('We start in May, I think.'));
    await f.release();
    await waitFor(() => expect(f.kept).toEqual([[3, false]]));
    expect(store.text).toBe('We start in May, I think.');
    // The shell is put back on the person's text.
    expect(f.sent.at(-1)).toEqual(['main.typ', 'We start in May, I think.']);
  });

  it('that the shell refuses changes nothing', async () => {
    const f = fake();
    await open(f.backend);
    await f.ask(9, 'main.typ');
    await waitFor(() => expect(f.kept).toEqual([[9, false]]));
    expect(store.unsaved).toEqual([]);
    expect(screen.queryByRole('button', { name: 'Undo' })).toBeNull();
  });

  it('does not undo the person’s later typing from its message', async () => {
    const f = fake();
    await open(f.backend);
    await f.ask(1, 'main.typ');
    await waitFor(() => expect(store.text).toBe('We start in June.'));
    act(() => store.edit('We start in June!'));
    await userEvent.click(await screen.findByRole('button', { name: 'Undo' }));
    expect(await screen.findByText(/has changed since/)).toBeTruthy();
    expect(store.text).toBe('We start in June!');
  });
});

describe('the cursor', () => {
  it('stays on its words when the change is elsewhere', () => {
    const at = (n: number) => ({ from: n, to: n });
    expect(movedWith('é May end', 'é June end', at(1))).toEqual(at(1));
    // Bytes, not characters: "é" is two.
    expect(movedWith('é May end', 'é June end', at(10))).toEqual(at(11));
    expect(movedWith('é May end', 'é June end', at(4))).toEqual(at(3));
    expect(movedWith('same', 'same', at(2))).toEqual(at(2));
    // Two changes, one on each side of the cursor: a frame and its import.
    const words = 'We counted the café twice over the summer, and wrote it down here.';
    expect(movedWith(`${words}\n\nEnd.\n`, `#import "x"\n${words}\n\n#frame()\n\nEnd.\n`, at(40))).toEqual(at(52));
    // An item brought out of its list, with an empty line made on each side.
    expect(movedWith('Up\n- Two\nDown', 'Up\n\nTwo\n\nDown', at(5))).toEqual(at(4));
    expect(movedWith('Up\n- Two\nDown', 'Up\n\nTwo\n\nDown', at(6))).toEqual(at(5));
    expect(movedWith('  - Two\n- Three', '- Two\n- Three', at(4))).toEqual(at(2));
  });

  it('never selects what lies between two places that say the same', () => {
    const filler = 'The harbour master reads the swell at the bar before six. '.repeat(20);
    const chapter = `See the authors.\n\n#heading(numbering: none)[Questions]\n\n${filler}\n\n`;
    const before = `#set text(size: 11pt)\n\n${chapter}${chapter}End.\n`;
    const from = before.lastIndexOf('#heading');
    const to = before.indexOf(']', from) + 1;
    const after = `#set text(size: 11pt)\n#show <x>: set heading(numbering: none)\n\n${chapter}${chapter.replace('#heading(numbering: none)[Questions]', '= Questions <x>')}End.\n`;
    const now = movedWith(before, after, { from, to });
    expect(now.to - now.from).toBeLessThan(60);
    expect(now.from).toBeGreaterThan(after.indexOf('#heading') + chapter.length / 2);
    // A few words close by say more than many far away.
    const cursor = movedWith(before, after, { from: from - 5, to: from - 5 });
    expect(cursor).toEqual({ from: after.lastIndexOf('= Questions') - 5, to: after.lastIndexOf('= Questions') - 5 });
  });
});
