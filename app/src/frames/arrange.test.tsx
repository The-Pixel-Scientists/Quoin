// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Arranging frames on the page (issue #34), from the pointer and the
// keyboard to the edits the shell gets. The shell here keeps a list of
// frames and answers as the real one does.

import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, describe, expect, it } from 'vitest';

import { App } from '../app/App.tsx';
import { sampleBackend } from '../app/backend.ts';
import type { Backend, PlacedFrame } from '../app/backend.ts';
import type { Edit, EditorView } from '../editor/visual/model.ts';
import { toPt } from './geometry.ts';
import { LOOK_FILE } from './look.ts';
import { frameWords } from './useArrange.ts';

const FIRST = '#frame(x: 20mm, y: 30mm, width: 60mm, height: 40mm)[Sale now on]';
const SECOND = '#frame(x: 50mm, y: 50mm, width: 60mm, height: 40mm)[]';
const HEAD = '#import "quoin-frames.typ": frame\nWords\n\n';
const SOURCE = `${HEAD}${FIRST}\n\n${SECOND}\n`;

function placed(from: number, call: string, x: number, y: number, more: Partial<PlacedFrame> = {}): PlacedFrame {
  return { page: 0, x: toPt(x), y: toPt(y), width: toPt(60), height: toPt(40), rotate: 0, margins: { top: 50, right: 50, bottom: 50, left: 50 }, line: 0, file: 'main.typ', offset: from + call.indexOf('[') + 1, from, to: from + call.length, movable: true, over: false, ...more };
}

function shell(frames: PlacedFrame[], look?: string) {
  const edits: Edit[] = [];
  const puts: unknown[] = [];
  let source = SOURCE;
  let list = frames;
  const view = (frame?: [number, number]): EditorView => ({ source, blocks: [], ...(frame ? { frame } : {}) });
  const backend: Backend = {
    ...sampleBackend(),
    visual: true,
    read: async (f) => (look !== undefined && f === LOOK_FILE ? look : source),
    ...(look === undefined ? {} : { files: async () => ['main.typ', LOOK_FILE], open: async () => ({ root: '/docs/poster', main: 'main.typ', name: 'poster', files: ['main.typ', LOOK_FILE] }) }),
    compile: async () => ({ diagnostics: [], millis: 1, frames: list, pages: [{ hash: source, width: 420, height: 595, svg: '<svg></svg>' }] }),
    addPicture: async () => 'assets/new.png',
    editorView: async () => view(),
    editorEdit: async (_file, e) => {
      edits.push(e);
      source += ' ';
      if (e.op === 'setFrame') {
        list = list.map((f) => (f.from === e.from ? { ...f, x: e.x ?? f.x, y: e.y ?? f.y, width: e.width ?? f.width, height: e.height ?? f.height, rotate: e.rotate ?? f.rotate } : f));
        return view([e.from, e.to]);
      }
      if (e.op === 'deleteFrame') list = list.filter((f) => f.from !== e.from);
      return view();
    },
    putFrame: async (_file, spot, moved) => {
      puts.push([spot, moved]);
      source += ' ';
      const at = 500 + list.length;
      list = [...list, placed(at, '#frame()[]', 0, 0, { ...spot })];
      return view([at, at + 10]);
    },
  };
  return { backend, edits, puts };
}

const two = () => [placed(HEAD.length, FIRST, 20, 30), placed(HEAD.length + FIRST.length + 2, SECOND, 50, 50)];

async function arranging(frames = two(), look?: string) {
  localStorage.setItem('quoin.mode', 'expert');
  localStorage.setItem('quoin.editor', 'typst');
  const s = shell(frames, look);
  render(<App backend={s.backend} />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole('button', { name: 'Arrange frames', pressed: false }));
  return { ...s, user };
}

const frame = (name: RegExp) => screen.findByRole('button', { name });

beforeEach(() => localStorage.clear());

describe('arranging frames', () => {
  it('is for Expert: Basic has no bar', async () => {
    localStorage.setItem('quoin.mode', 'basic');
    render(<App backend={shell(two()).backend} />);
    await userEvent.setup().click(await screen.findByRole('button', { name: 'Pages' }));
    await screen.findByRole('region', { name: 'Pages' });
    expect(screen.queryByRole('button', { name: 'Arrange frames' })).toBeNull();
  });

  it('names each frame by its words and place, with no axe violations', async () => {
    await arranging();
    expect((await frame(/^Frame 1/)).getAttribute('aria-label')).toBe('Frame 1, Sale now on. 20 mm across, 30 mm down, 60 by 40 mm');
    expect((await frame(/^Frame 2/)).getAttribute('aria-label')).toContain('empty');
    fireEvent.focus(await frame(/^Frame 1/));
    await screen.findByRole('group', { name: 'Chosen frame' });
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(' ')}`)).toEqual([]);
  });

  it('moves a frame with a drag as one edit of what changed', async () => {
    const { edits } = await arranging();
    const box = await frame(/^Frame 1/);
    const layer = document.querySelector('[data-arrange="0"]')!;
    // Page scale: jsdom has no width, so the preview is at its smallest zoom.
    const scale = parseFloat((document.querySelector('.quoin-page[data-page]') as HTMLElement).style.width) / 420;
    fireEvent.pointerDown(box, { button: 0, clientX: 100, clientY: 100, pointerId: 1 });
    // Alt lets go of the grid.
    fireEvent.pointerMove(layer, { clientX: 100 + 30 * scale, clientY: 100, altKey: true, pointerId: 1 });
    expect(edits).toEqual([]);
    fireEvent.pointerUp(layer, { clientX: 100 + 30 * scale, clientY: 100, pointerId: 1 });
    await waitFor(() => expect(edits).toHaveLength(1));
    expect(edits[0]).toEqual({ op: 'setFrame', from: HEAD.length, to: HEAD.length + FIRST.length, x: expect.closeTo(toPt(20) + 30, 5) });
    await waitFor(async () => expect((await frame(/^Frame 1/)).getAttribute('aria-pressed')).toBe('true'));
  });

  it('snaps to the margin while dragging, and Escape puts it back', async () => {
    const { edits } = await arranging();
    const box = await frame(/^Frame 1/);
    const layer = document.querySelector('[data-arrange="0"]')!;
    const scale = parseFloat((document.querySelector('.quoin-page[data-page]') as HTMLElement).style.width) / 420;
    fireEvent.pointerDown(box, { button: 0, clientX: 0, clientY: 0, pointerId: 1 });
    fireEvent.pointerMove(layer, { clientX: (50 - toPt(20) - 3) * scale, clientY: 0, pointerId: 1 });
    expect(document.querySelector('[data-guide="x"]')).toBeTruthy();
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(document.querySelector('[data-guide="x"]')).toBeNull();
    fireEvent.pointerUp(layer, { pointerId: 1 });
    expect(edits).toEqual([]);
  });

  it('snaps to a grid that has been changed and not yet saved', async () => {
    const { user } = await arranging(two(), '[page]\npaper = "a4"\n\n[grid]\ncolumns = 1\nrows = 1\ngutter = 0\n');
    const box = await frame(/^Frame 1/);
    const layer = () => document.querySelector('[data-arrange="0"]')!;
    const snaps = () => {
      const scale = parseFloat((document.querySelector('.quoin-page[data-page]') as HTMLElement).style.width) / 420;
      fireEvent.pointerDown(box, { button: 0, clientX: 0, clientY: 0, pointerId: 1 });
      // Three points short of the third of five columns, and near nothing else.
      fireEvent.pointerMove(layer(), { clientX: (50 + (2 * 320) / 5 - toPt(20) - 3) * scale, clientY: 0, pointerId: 1 });
      const guide = document.querySelector('[data-guide="x"]') !== null;
      fireEvent.keyDown(window, { key: 'Escape' });
      fireEvent.pointerUp(layer(), { pointerId: 1 });
      return guide;
    };
    expect(snaps()).toBe(false);
    await user.click(screen.getByRole('button', { name: 'Template' }));
    const columns = within(await screen.findByRole('group', { name: 'Grid' })).getByRole('spinbutton', { name: 'Columns' });
    await user.clear(columns);
    await user.type(columns, '5');
    await user.tab();
    await waitFor(() => expect(snaps()).toBe(true));
  });

  it('nudges with the arrow keys, many presses as one edit', async () => {
    const { edits, user } = await arranging();
    (await frame(/^Frame 1/)).focus();
    await user.keyboard('{ArrowRight}{ArrowRight}{Shift>}{ArrowDown}{/Shift}{Alt>}{ArrowLeft}{/Alt}');
    expect((await frame(/^Frame 1/)).getAttribute('aria-label')).toContain('21.9 mm across, 40 mm down');
    await waitFor(() => expect(edits).toHaveLength(1));
    expect(edits[0]).toEqual({ op: 'setFrame', from: HEAD.length, to: HEAD.length + FIRST.length, x: expect.closeTo(toPt(21.9), 5), y: expect.closeTo(toPt(40), 5) });
    expect(document.activeElement).toBe(await frame(/^Frame 1/));
  });

  it('takes exact values, and refuses what is not a number', async () => {
    const { edits, user } = await arranging();
    await user.click(await frame(/^Frame 1/));
    const width = await screen.findByRole('textbox', { name: /Width/ });
    await user.clear(width);
    await user.type(width, '72,5{Enter}');
    await waitFor(() => expect(edits).toEqual([expect.objectContaining({ op: 'setFrame', width: expect.closeTo(toPt(72.5), 5) })]));
    expect(edits[0]).not.toHaveProperty('x');
    const turn = await screen.findByRole('textbox', { name: /Turn/ });
    await user.clear(turn);
    await user.type(turn, 'lots{Enter}');
    expect((turn as HTMLInputElement).value).toBe('0');
    expect(edits).toHaveLength(1);
  });

  it('layers among the frames on the page and deletes', async () => {
    const { edits, user } = await arranging();
    await user.click(await frame(/^Frame 1/));
    expect((screen.getByRole('button', { name: 'To back' }) as HTMLButtonElement).disabled).toBe(true);
    await user.click(screen.getByRole('button', { name: 'Forward' }));
    const [a, b] = two();
    await waitFor(() => expect(edits).toEqual([{ op: 'layerFrame', from: a!.from, to: a!.to, page: [[a!.from, a!.to], [b!.from, b!.to]], layer: 'forward' }]));
    (await frame(/^Frame 2/)).focus();
    await user.keyboard('{Delete}');
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'deleteFrame', from: b!.from, to: b!.to }));
    await waitFor(() => expect(screen.queryByRole('button', { name: /^Frame 2/ })).toBeNull());
    (await frame(/^Frame 1/)).focus();
    await user.keyboard('{Control>}z{/Control}');
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'undo' }));
  });

  it('adds a frame from the button or by drawing one, and chooses it', async () => {
    const { puts, user } = await arranging();
    await user.click(screen.getByRole('button', { name: 'Add frame' }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toEqual([{ page: 0, x: 50, y: 50 + 595 / 5, width: 160, height: 595 / 6 }, null]);
    await waitFor(async () => expect((await frame(/^Frame 3/)).getAttribute('aria-pressed')).toBe('true'));

    const layer = document.querySelector('[data-arrange="0"]')!;
    fireEvent.pointerDown(layer, { button: 0, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(layer, { clientX: 110, clientY: 60, altKey: true, pointerId: 1 });
    fireEvent.pointerUp(layer, { clientX: 110, clientY: 60, pointerId: 1 });
    await waitFor(() => expect(puts).toHaveLength(2));
  });

  it('runs text on into another frame, and ends the run', async () => {
    const [a, b] = two();
    const later = placed(300, SECOND, 10, 10, { page: 1 });
    const linked = placed(400, SECOND, 10, 10, { page: 1, link: 'story-1' });
    const { user, edits } = await arranging([a!, b!, later, linked]);
    (await frame(/^Frame 1, Sale/)).focus();
    const bar = screen.getByRole('toolbar', { name: 'Frames' });
    const into = within(bar).getByRole('combobox', { name: 'Text runs on into' });
    // A frame has one chain at most, so a linked one is not offered.
    await waitFor(() => expect(within(into).getAllByRole('option').map((o) => o.textContent)).toEqual(['Nothing', 'Frame 2, empty', 'Frame 1 on page 2, empty']));
    await user.selectOptions(into, 'Frame 2, empty');
    const call = (f: PlacedFrame) => [f.from, f.to];
    await waitFor(() => expect(edits).toEqual([{ op: 'linkFrame', from: a!.from, to: a!.to, into: call(b!), page: [call(a!), call(b!)] }]));
  });

  it('shows a chain, and where its text has no room', async () => {
    const [a, b] = two();
    const { user, edits } = await arranging([
      { ...a!, link: 'story-1' },
      { ...b!, link: 'story-1', over: true },
    ]);
    (await frame(/^Frame 1, Sale.*Linked, 1 of 2$/)).focus();
    const bar = screen.getByRole('toolbar', { name: 'Frames' });
    const into = within(bar).getByRole('combobox', { name: 'Text runs on into' });
    await waitFor(() => expect((into as HTMLSelectElement).selectedOptions[0]!.textContent).toBe('Frame 2, text from another frame'));
    // Text fills them in order, so neither goes over the other.
    expect((within(bar).getByRole('button', { name: 'To front' }) as HTMLButtonElement).disabled).toBe(true);
    await user.selectOptions(into, 'Nothing');
    await waitFor(() => expect(edits).toEqual([{ op: 'unlinkFrame', from: a!.from, to: a!.to, rest: true }]));

    (await frame(/^Frame 2, text from another frame.*Linked, 2 of 2\. The text doesn’t fit$/)).focus();
    await waitFor(() => expect(within(bar).getByRole('status').textContent).toContain('The text doesn’t fit'));
    const { violations } = await axe.run(bar, { rules: { 'color-contrast': { enabled: false } } });
    expect(violations).toEqual([]);
    await user.click(within(bar).getByRole('button', { name: 'Unlink' }));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'unlinkFrame', from: b!.from, to: b!.to, rest: false }));
    // The warning stays once arranging is done.
    await user.click(within(bar).getByRole('button', { name: 'Arrange frames' }));
    expect(within(bar).getByText('The text doesn’t fit in one frame.')).toBeTruthy();
  });

  it('colours, lines and shapes the chosen frame, each as one edit', async () => {
    const [a, b] = two();
    const look = { fill: '#dde8f5', border: 'other', borderWidth: 2, radius: 0, inset: toPt(3), ellipse: true };
    const { user, edits } = await arranging([a!, { ...b!, look, plainLine: false }]);
    await user.click(await frame(/^Frame 1/));
    await user.click(screen.getByRole('button', { name: 'Colour and shape' }));
    const bar = within(screen.getByRole('group', { name: 'How it is drawn' }));
    const call = { op: 'setFrameLook', from: a!.from, to: a!.to };
    const said = async (n: number, change: object) => {
      await waitFor(() => expect(edits).toHaveLength(n));
      expect(edits.at(-1)).toEqual({ ...call, ...change });
    };
    await user.type(bar.getByRole('textbox', { name: 'Fill' }), 'red{Enter}');
    expect((bar.getByRole('textbox', { name: 'Fill' }) as HTMLInputElement).value).toBe('');
    await user.type(bar.getByRole('textbox', { name: 'Fill' }), '#12263A{Enter}');
    await said(1, { fill: '#12263a' });
    fireEvent.change(bar.getByLabelText('Pick a colour for the line'), { target: { value: '#ff0000' } });
    await said(2, { border: { colour: '#ff0000' } });
    const width = bar.getByRole('textbox', { name: /Line width/ });
    await user.clear(width);
    await user.type(width, '2{Enter}');
    await said(3, { border: { width: 2 } });
    const corners = bar.getByRole('textbox', { name: /Round corners/ });
    await user.clear(corners);
    await user.type(corners, '3{Enter}');
    await said(4, { radius: expect.closeTo(toPt(3), 5) });
    await user.selectOptions(bar.getByRole('combobox', { name: 'Shape' }), 'Ellipse');
    await said(5, { ellipse: true });

    // What one has shows, and what does not apply cannot be changed.
    await user.click(await frame(/^Frame 2/));
    await waitFor(() => expect((bar.getByRole('textbox', { name: 'Fill' }) as HTMLInputElement).value).toBe('#dde8f5'));
    expect((bar.getByRole('textbox', { name: /Round corners/ }) as HTMLInputElement).disabled).toBe(true);
    expect((bar.getByRole('textbox', { name: /Line width/ }) as HTMLInputElement).disabled).toBe(true);
    expect((bar.getByRole('textbox', { name: 'Line' }) as HTMLInputElement).placeholder).toBe('Other');
    expect((bar.getByRole('textbox', { name: 'Line' }) as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByText(/Code sets its line\. Change that in the Typst view\./)).toBeTruthy();
    await user.clear(bar.getByRole('textbox', { name: 'Fill' }));
    await user.tab();
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setFrameLook', from: b!.from, to: b!.to, fill: 'none' }));
    const { violations } = await axe.run(screen.getByRole('toolbar', { name: 'Frames' }), { rules: { 'color-contrast': { enabled: false } } });
    expect(violations.map((v) => v.id)).toEqual([]);
  });

  it('gives what was typed for one frame to it, though another is chosen next', async () => {
    const [a, b] = two();
    const { user, edits } = await arranging([a!, b!]);
    await user.click(await frame(/^Frame 1/));
    await user.click(screen.getByRole('button', { name: 'Colour and shape' }));
    const box = (name: RegExp) => screen.getByRole('textbox', { name }) as HTMLInputElement;
    // The frames have the same look, and not the same place.
    await user.type(box(/^Fill/), '#12263a');
    await user.click(await frame(/^Frame 2/));
    await waitFor(() => expect(edits).toEqual([{ op: 'setFrameLook', from: a!.from, to: a!.to, fill: '#12263a' }]));
    expect(box(/^Fill/).value).toBe('');
    expect(box(/^Across/).value).toBe('50');
    await user.clear(box(/^Across/));
    await user.type(box(/^Across/), '55');
    await user.click(await frame(/^Frame 1/));
    await waitFor(() => expect(edits).toHaveLength(2));
    expect(edits[1]).toEqual({ op: 'setFrame', from: b!.from, to: b!.to, x: expect.closeTo(toPt(55), 5) });
    // The answer about the other frame leaves the new one chosen.
    await frame(/^Frame 2.*55 mm across/);
    expect(box(/^Across/).value).toBe('20');
  });

  it('puts a picture in an empty frame, and changes one that is there', async () => {
    const [a, b] = two();
    const picture = { path: 'assets/quay.png', alt: 'A quay', crop: true };
    const { user, edits } = await arranging([a!, { ...b!, empty: true }, placed(400, SECOND, 10, 10, { picture })]);
    await user.click(await frame(/^Frame 1/));
    await user.click(screen.getByRole('button', { name: 'Colour and shape' }));
    const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;
    // Its words would be lost.
    expect(button('Add picture').disabled).toBe(true);
    await user.click(await frame(/^Frame 2/));
    await user.click(button('Add picture'));
    const dialog = await screen.findByRole('dialog', { name: 'Add a picture to the frame' });
    expect(within(dialog).getByText(/assets\/new\.png/)).toBeTruthy();
    await user.type(within(dialog).getByRole('textbox', { name: /What it shows/ }), 'A crane{Enter}');
    await waitFor(() => expect(edits).toEqual([{ op: 'fillFrame', from: b!.from, to: b!.to, path: 'assets/new.png', alt: 'A crane', crop: false }]));

    await user.click(await frame(/^Frame 3/));
    await user.click(button('Change picture'));
    const change = await screen.findByRole('dialog', { name: 'Change the picture' });
    expect((within(change).getByRole('textbox') as HTMLTextAreaElement).value).toBe('A quay');
    const { violations } = await axe.run(change, { rules: { 'color-contrast': { enabled: false } } });
    expect(violations.map((v) => v.id)).toEqual([]);
    await user.click(within(change).getByRole('radio', { name: 'Show all of it' }));
    await user.click(within(change).getByRole('button', { name: 'Save picture' }));
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'fillFrame', ...picture, crop: false }));
  });

  it('says why a frame set by code or in another file stays put', async () => {
    const [a] = two();
    const { user, edits } = await arranging([{ ...a!, movable: false }, placed(0, SECOND, 80, 80, { file: 'chapter.typ' })]);
    expect(await screen.findAllByRole('button', { name: /Set by code$/ })).toHaveLength(2);
    await user.click(screen.getByRole('button', { name: /^Frame 1/ }));
    const bar = screen.getByRole('toolbar', { name: 'Frames' });
    expect(within(bar).getByRole('status').textContent).toContain('Code sets this frame');
    await user.keyboard('{ArrowLeft}{Delete}');
    expect(edits).toEqual([]);
  });
});

describe('a frame’s words', () => {
  it('are its text without the markup', () => {
    expect(frameWords('#frame(x: 1mm)[*Big* \\#1 sale @fig]')).toBe('Big #1 sale @fig');
    expect(frameWords('#frame[#image("assets/cat.png", width: 100%)]')).toBe('picture cat.png');
    expect(frameWords('#frame(y: 2mm)[]')).toBe('empty');
    expect(frameWords(`#frame[${'long '.repeat(20)}]`)).toHaveLength(32);
  });
});
