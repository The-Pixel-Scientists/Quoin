// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, render, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { Backend } from '../../app/backend.ts';
import type { EditorView } from './model.ts';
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
    rerender(editor(looks, moved(view, 3)));
    expect(card().querySelector('img')!.src).toBe('blob:picture-1');
    const from = view.source.indexOf('image(');
    expect(Number(card().querySelector('button')!.dataset['from'])).toBeGreaterThan(from);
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
