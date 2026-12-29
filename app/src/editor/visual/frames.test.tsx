// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Layout calls drawn as frames whose content is edited in place (issue #58).
// frames-view.json is what the shell's mapper answers for a block, a grid,
// a placed note and a box with a setting it leaves alone.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { FrameTools } from './FigureTools.tsx';
import { build, toPm, toSource } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import frames from './frames-view.json';
import pageFrame from './page-frame-view.json';

const view = frames as EditorView;
const bytes = (s: string) => new TextEncoder().encode(s).length;
const at = (piece: string) => bytes(view.source.slice(0, view.source.indexOf(piece)));

describe('frames (issue #58)', () => {
  const built = build(view);

  it('draws each layout call as a frame around its content', () => {
    const kinds: string[] = [];
    built.doc.forEach((n) => kinds.push(`${n.type.name}:${n.attrs['callee'] as string}:${n.childCount}`));
    expect(kinds).toEqual(['frame:block:1', 'frame:grid:2', 'frame:place:1', 'frame:box:1']);
    expect(built.doc.child(1).attrs['columns']).toBe(2);
    const parts = built.blocks.filter((b) => b.role === 'part');
    expect(parts.map((p) => built.doc.textBetween(p.pmFrom, p.pmTo, '', '|'))).toEqual(['Hello world|Second part', 'Left', 'Right', 'Note', 'Odd']);
  });

  it('maps typing in a part into the call’s brackets', () => {
    const left = built.blocks.find((b) => b.role === 'part' && b.src.start === at('[Left]'))!;
    expect(toSource(built, left.pmFrom + 2)).toBe(at('[Left]') + 3);
  });

  it('lists the settings, reading a call such as luma(230) as written', () => {
    const block = built.blocks.find((b) => b.role === 'part')!;
    expect(block.frame?.settings.map((s) => [s.name, s.source])).toEqual([
      ['fill', 'luma(230)'],
      ['inset', '8pt'],
    ]);
    const box = built.blocks.filter((b) => b.role === 'part').at(-1)!;
    expect(box.frame?.settings).toEqual([{ name: 'baseline', source: null, range: expect.anything() }]);
  });

  it('types in a part and refuses a new paragraph there', async () => {
    const edits: Edit[] = [];
    const onRefused = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    render(
      <VisualEditor
        ref={ref}
        file="frames.typ"
        view={view}
        send={async (e) => {
          edits.push(e);
          return view;
        }}
        onView={() => {}}
        onRefused={onRefused}
      />,
    );
    const box = screen.getByRole('textbox', { name: 'Visual editor for frames.typ' });
    expect(within(box).getByText('Grid')).toBeTruthy();
    const note = at('Note');
    act(() => ref.current!.reveal(note));
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onRefused).toHaveBeenCalledWith('Each part of a frame is one paragraph here. Add more in the Typst view.');
    act(() => {
      void ref.current!.apply({ op: 'insertText', at: note, text: 'A ' });
    });
    await waitFor(() => expect(edits).toEqual([{ op: 'insertText', at: note, text: 'A ' }]));
  });
});

describe('paragraphs in a frame on the page (issue #39)', () => {
  const page = pageFrame as EditorView;
  const start = (piece: string) => bytes(page.source.slice(0, page.source.indexOf(piece)));
  const parts = (v: EditorView) => {
    const b = build(v);
    return b.blocks.filter((p) => p.role === 'part').map((p) => ({ ...p, text: b.doc.textBetween(p.pmFrom, p.pmTo, '', '|') }));
  };

  it('draws each on its own line, with the empty ones Enter left', () => {
    // The heading and the items under it have lines of their own as they are drawn.
    expect(parts(page).map((p) => p.text)).toEqual(['First words ', 'Second bold one', '', 'Third|Heading|Item|Other', '', '']);
    const cards: unknown[] = [];
    build(page).doc.forEach((n) => n.type.name === 'frame' && cards.push(n.attrs['filled']));
    expect(cards).toEqual([false, true]);
    const [, , empty] = parts(page);
    expect(empty!.empty).toBe(start('Third') - 2);
    // A space typed at the end belongs to the paragraph, not to the break.
    const b = build(page);
    const first = b.blocks.find((p) => p.role === 'part')!;
    expect(toSource(b, first.pmTo)).toBe(start('Second') - 2);
    expect(toPm(b, start('Second') - 2)).toBe(first.pmTo);
  });

  it('splits with Enter, and joins with Backspace and Delete', async () => {
    const edits: Edit[] = [];
    const onRefused = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    render(
      <VisualEditor
        ref={ref}
        file="main.typ"
        view={page}
        send={async (e) => {
          edits.push(e);
          return page;
        }}
        onView={() => {}}
        onRefused={onRefused}
      />,
    );
    const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
    const press = async (at: number, key: string, want: Edit[]) => {
      edits.length = 0;
      act(() => ref.current!.reveal(at));
      fireEvent.keyDown(box, { key });
      await waitFor(() => expect(edits).toEqual(want));
    };
    const second = start('Second');
    await press(second - 2, 'Enter', [{ op: 'splitBlock', at: second - 2 }]);
    const gone: Edit = { op: 'deleteRange', from: second - 2, to: second };
    await press(second, 'Backspace', [gone]);
    await press(second - 2, 'Delete', [gone]);
    // The empty paragraph goes alone.
    const third = start('Third');
    await press(third - 2, 'Backspace', [{ op: 'deleteRange', from: third - 4, to: third - 2 }]);
    await press(third - 2, 'Enter', []);
    expect(onRefused).not.toHaveBeenCalled();
  });
});

describe('frame settings', () => {
  const frame = build(view).blocks.find((b) => b.role === 'part')!.frame!;

  it('sends each changed setting as one edit to the call', async () => {
    const edits: Edit[] = [];
    render(<FrameTools frame={frame} apply={async (e) => (edits.push(e), null)} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Frame settings' }));
    const inset = screen.getByRole('textbox', { name: 'Space inside' });
    expect((inset as HTMLInputElement).value).toBe('8pt');
    await user.clear(inset);
    await user.type(inset, '1em');
    await user.type(screen.getByRole('textbox', { name: 'Rounded corners' }), '4pt');
    await user.click(screen.getByRole('button', { name: 'Save settings' }));
    const call = { from: frame.call.start, to: frame.call.end };
    await waitFor(() =>
      expect(edits).toEqual([
        { op: 'setArg', ...call, name: 'inset', value: '1em' },
        { op: 'setArg', ...call, name: 'radius', value: '4pt' },
      ]),
    );
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  it('keeps the dialog open and says which setting the shell refused', async () => {
    render(<FrameTools frame={frame} apply={async () => 'That would not fit with what is around it, so nothing changed.'} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Frame settings' }));
    const fill = screen.getByRole('textbox', { name: 'Background' });
    await user.clear(fill);
    await user.type(fill, 'blue');
    await user.click(screen.getByRole('button', { name: 'Save settings' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Background: That would not fit with what is around it, so nothing changed.');
  });
});
