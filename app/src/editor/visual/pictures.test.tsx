// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, cleanup, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { Backend } from '../../app/backend.ts';
import { ChangePictureDialog } from './FigureTools.tsx';
import { build } from './model.ts';
import type { Edit, EditorView, Picture } from './model.ts';
import { widthAs } from './pictureDrag.ts';
import { kindOf, usePictures } from './pictures.ts';
import type { Looks } from './pictures.ts';
import sample from './sample-view.json';
import { VisualEditor } from './VisualEditor.tsx';

const view = sample as EditorView;

describe('pictures in the writing (issue #169)', () => {
  const freed: string[] = [];
  beforeEach(() => {
    let n = 0;
    freed.length = 0;
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL: () => `blob:picture-${++n}`, revokeObjectURL: (u: string) => freed.push(u) }));
  });
  afterEach(() => vi.unstubAllGlobals());

  const editor = (pictures?: Looks, shown = view) => (
    <VisualEditor file="main.typ" view={shown} send={async () => shown} onView={() => {}} onRefused={() => {}} {...(pictures ? { pictures } : {})} />
  );
  const card = () => document.querySelector<HTMLElement>('.q-picture')!;

  it('shows the picture once it is read, with its name until then', () => {
    const { rerender } = render(editor());
    expect(card().querySelector('.q-picture-file')!.textContent).toBe('a.png');
    expect(card().querySelector('img')).toBeNull();
    rerender(editor(new Map([['a.png', { url: 'blob:picture-1' }]])));
    const image = card().querySelector('img')!;
    expect(image.src).toBe('blob:picture-1');
    expect(card().querySelector<HTMLElement>('.q-picture-file')!.hidden).toBe(true);
    expect(card().textContent).toContain('No alt text');

    // Typing above it moves it in the source; it is still shown.
    const looks: Looks = new Map([['a.png', { url: 'blob:picture-1' }]]);
    const shown = card().querySelector('img')!;
    rerender(editor(looks, moved(view, 3)));
    expect(card().querySelector('img')).toBe(shown);
    expect(shown.src).toBe('blob:picture-1');
    const from = view.source.indexOf('image(');
    expect(Number(card().querySelector('button')!.dataset['from'])).toBeGreaterThan(from);
  });

  it('shows the picture at its size, on its side (#276)', () => {
    const source = '#align(right, image("a.png", width: 25%))\n';
    const range = (words: string) => ({ start: source.indexOf(words), end: source.indexOf(words) + words.length });
    const image = {
      type: 'call',
      name: null,
      callee: 'image',
      range: range('image("a.png", width: 25%)'),
      args: [
        { type: 'value', name: null, source: '"a.png"', range: range('"a.png"') },
        { type: 'value', name: 'width', source: '25%', range: range('width: 25%') },
      ],
    };
    const call = { type: 'call', name: 'align', marks: [], range: range('#align(right, image("a.png", width: 25%))'), args: [{ type: 'value', name: null, source: 'right', range: range('right') }, image] };
    const shown = { source, blocks: [{ kind: { type: 'paragraph' }, range: { start: 0, end: source.length }, inlines: [call] }] } as unknown as EditorView;
    render(editor(new Map([['a.png', { url: 'blob:picture-1' }]]), shown));
    expect(card().querySelector('img')!.parentElement!.style.width).toBe('25%');
    expect(card().querySelector<HTMLElement>('.q-picture-shown')!.dataset['stands']).toBe('right');
    // It stays at the right, so only its left corner can be pulled.
    expect([...card().querySelectorAll<HTMLElement>('.q-picture-corner')].filter((c) => !c.hidden).map((c) => c.dataset['side'])).toEqual(['left']);
    expect(build(shown).pictures).toEqual([{ call: image.range, path: 'a.png', alt: null, look: { width: '25%', stands: 'right', fixed: false } }]);
  });

  it('is sized by a corner (#462)', async () => {
    const sent: Edit[] = [];
    render(<VisualEditor file="main.typ" view={view} send={async (e) => (sent.push(e), view)} onView={() => {}} onRefused={() => {}} pictures={new Map([['a.png', { url: 'blob:picture-1' }]])} />);
    const frame = card().querySelector<HTMLElement>('.q-picture-frame')!;
    vi.spyOn(frame.parentElement!, 'clientWidth', 'get').mockReturnValue(400);
    vi.spyOn(frame, 'getBoundingClientRect').mockReturnValue(new DOMRect(100, 0, 200, 100));
    const before = frame.style.width;
    const corner = frame.querySelector<HTMLElement>('.q-picture-corner[data-side="right"]')!;
    const pull = (to: number) => {
      fireEvent.mouseDown(corner, { clientX: 300, button: 0 });
      fireEvent.mouseMove(window, { clientX: to });
    };
    // It stands in the middle, so it grows at the other side as well.
    pull(330);
    expect([frame.style.width, frame.dataset['width']]).toEqual(['65%', '65%']);
    fireEvent.keyDown(window, { key: 'Escape' });
    fireEvent.mouseUp(window, { clientX: 330 });
    expect([frame.style.width, frame.dataset['width']]).toEqual([before, undefined]);
    pull(301);
    fireEvent.mouseUp(window, { clientX: 301 });
    expect(sent).toEqual([]);
    pull(330);
    fireEvent.mouseUp(window, { clientX: 330 });
    const { call } = build(view).pictures[0]!;
    await waitFor(() => expect(sent).toEqual([{ op: 'setPicture', from: call.start, to: call.end, width: '65%' }]));
  });

  it('keeps the measure a width was written in (#462)', () => {
    expect(widthAs('6cm', 189, 600)).toBe('5cm');
    expect(widthAs('60mm', 191, 600)).toBe('51mm');
    expect(widthAs('2in', 240, 600)).toBe('2.5in');
    expect(widthAs('80%', 200, 600)).toBe('33%');
    expect(widthAs(null, 590, 600)).toBe('100%');
  });

  it('asks for a size and a side, and sends only what changed (#276)', async () => {
    const done: unknown[] = [];
    const apply = async (e: unknown) => {
      done.push(e);
      return null;
    };
    const picture: Picture = { call: { start: 8, end: 40 }, path: '/a.png', alt: 'A dog', look: { width: '50%', stands: 'middle', fixed: false } };
    const show = (p: Picture) => render(<ChangePictureDialog picture={p} at="size" apply={apply} onClose={() => {}} />);
    show(picture);
    const save = screen.getByRole<HTMLButtonElement>('button', { name: 'Save' });
    expect(save.disabled).toBe(true);
    const size = screen.getByLabelText<HTMLSelectElement>('Size');
    expect(size.value).toBe('50%');
    fireEvent.change(size, { target: { value: 'exact' } });
    expect(save.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText('Width in centimetres'), { target: { value: '6,5' } });
    fireEvent.click(screen.getByLabelText('Left'));
    await act(async () => fireEvent.click(save));
    expect(done).toEqual([{ op: 'setPicture', from: 8, to: 40, width: '6.5cm', stands: 'left' }]);
    cleanup();
    // A width of the person's own is shown, and one with a caption stays in the middle.
    show({ ...picture, look: { width: '2in', stands: 'middle', fixed: true } });
    expect(screen.getByLabelText<HTMLSelectElement>('Size').selectedOptions[0]!.textContent).toBe('As it is now (2in)');
    expect(screen.queryByLabelText('Left')).toBeNull();
    cleanup();
  });

  it('has a picture run across all the columns, where there are some (#354)', async () => {
    const done: unknown[] = [];
    const apply = async (e: unknown) => {
      done.push(e);
      return null;
    };
    const picture: Picture = { call: { start: 8, end: 40 }, path: '/a.png', alt: 'A dog', look: { width: null, stands: 'left', fixed: false } };
    const show = (p: Picture) => render(<ChangePictureDialog picture={p} at="size" apply={apply} onClose={() => {}} />);
    const tick = () => screen.queryByLabelText<HTMLInputElement>('Run across all the columns');
    show(picture);
    expect(tick()).toBeNull();
    cleanup();
    show({ ...picture, look: { ...picture.look!, across: false } });
    fireEvent.click(screen.getByLabelText('Right'));
    fireEvent.click(tick()!);
    // One of its own size grows to go across them.
    expect(screen.getByLabelText<HTMLSelectElement>('Size').value).toBe('100%');
    // It goes over the whole page, so there is no side to choose.
    expect(screen.queryByLabelText('Right')).toBeNull();
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Save' })));
    expect(done).toEqual([{ op: 'setPicture', from: 8, to: 40, width: '100%', across: true }]);
    cleanup();
    show({ ...picture, look: { ...picture.look!, across: true } });
    expect(tick()!.checked).toBe(true);
    cleanup();
  });

  it('knows a picture that runs across the columns (#354)', () => {
    const source = '#figure(placement: auto, scope: "parent", image("a.png"))\n';
    const range = (text: string) => ({ start: source.indexOf(text), end: source.indexOf(text) + text.length });
    const image = { type: 'call', name: null, callee: 'image', range: range('image("a.png")'), args: [{ type: 'value', name: null, source: '"a.png"', range: range('"a.png"') }] };
    const value = (name: string, given: string) => ({ type: 'value', name, source: given, range: range(`${name}: ${given}`) });
    const call = { type: 'call', name: 'figure', marks: [], range: range(source.trim()), args: [value('placement', 'auto'), value('scope', '"parent"'), image] };
    const shown = { source, columns: true, blocks: [{ kind: { type: 'paragraph' }, range: { start: 0, end: source.length }, inlines: [call] }] } as unknown as EditorView;
    expect(build(shown).pictures[0]!.look).toEqual({ width: null, stands: 'middle', fixed: false, across: true });
  });

  it('says when the picture is not there, or cannot be drawn', () => {
    const { rerender } = render(editor(new Map([['a.png', { problem: 'There is no picture at a.png.' }]])));
    expect(card().querySelector('.q-picture-file')!.textContent).toBe('There is no picture at a.png.');
    rerender(editor(new Map([['a.png', { url: 'blob:picture-1' }]])));
    act(() => card().querySelector('img')!.dispatchEvent(new Event('error')));
    expect(card().querySelector<HTMLElement>('.q-picture-file')!.hidden).toBe(false);
    expect(card().querySelector('.q-picture-file')!.textContent).toBe('a.png');
  });

  it('reads each file once, and again when the folder changes', async () => {
    const asked: string[] = [];
    const backend = {
      picture: async (file: string, path: string) => {
        asked.push(`${file} ${path}`);
        return new ArrayBuffer(1);
      },
    } as unknown as Backend;
    const { result, rerender, unmount } = renderHook(({ v, disk }) => usePictures(backend, 'main.typ', v, disk), { initialProps: { v: view, disk: 0 } });
    await waitFor(() => expect(result.current.get('a.png')).toEqual({ url: 'blob:picture-1' }));
    rerender({ v: { ...view }, disk: 0 });
    await act(async () => {});
    expect(asked).toEqual(['main.typ a.png']);
    rerender({ v: view, disk: 1 });
    await waitFor(() => expect(result.current.get('a.png')).toEqual({ url: 'blob:picture-2' }));
    expect(freed).toEqual(['blob:picture-1']);
    unmount();
    expect(freed).toEqual(['blob:picture-1', 'blob:picture-2']);
  });

  it('leaves what a web view cannot draw to the pages', () => {
    expect(kindOf('/assets/a.PNG')).toBe('image/png');
    expect(kindOf('/assets/plan.pdf')).toBeUndefined();
  });
});

/** The same view with `by` letters typed at the end of the first heading. */
function moved(v: EditorView, by: number): EditorView {
  const at = v.blocks[0]!.range.end;
  const shift = (x: unknown): unknown => {
    if (Array.isArray(x)) return x.map(shift);
    if (x && typeof x === 'object') {
      const o = x as Record<string, unknown>;
      if (typeof o['start'] === 'number' && typeof o['end'] === 'number' && o['start'] >= at) return { ...o, start: o['start'] + by, end: o['end'] + by };
      return Object.fromEntries(Object.entries(o).map(([k, y]) => [k, shift(y)]));
    }
    return x;
  };
  const bytes = new TextEncoder().encode(v.source);
  const text = new TextDecoder();
  return { ...(shift(v) as EditorView), source: text.decode(bytes.slice(0, at)) + ' '.repeat(by) + text.decode(bytes.slice(at)) };
}
