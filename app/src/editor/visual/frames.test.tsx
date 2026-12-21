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
import { build, toSource } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import frames from './frames-view.json';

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
    render(<FrameTools frame={frame} apply={async () => 'That edit would break the Typst around it.'} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Frame settings' }));
    const fill = screen.getByRole('textbox', { name: 'Background' });
    await user.clear(fill);
    await user.type(fill, 'blue');
    await user.click(screen.getByRole('button', { name: 'Save settings' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Background: That edit would break the Typst around it.');
  });
});
