// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Equations drawn in the writing (issue #291).

import { act, render, renderHook, screen, waitFor } from '@testing-library/react';
import { DOMSerializer } from 'prosemirror-model';
import { describe, expect, it, vi } from 'vitest';

import type { Backend } from '../../app/backend.ts';
import { build, chipText, schema } from './model.ts';
import type { EditorView, EquationDrawing } from './model.ts';
import { useEquations } from './useEquations.ts';
import { VisualEditor } from './VisualEditor.tsx';

const drawing: EquationDrawing = { svg: '<svg viewBox="0 0 5 9" width="5pt" height="9pt"><path fill="currentColor"/></svg>', width: 0.5, height: 0.9, below: 0.2 };

/** A view of paragraphs with one equation each. */
function viewOf(equations: { source: string; block?: boolean; alt?: string }[], before = ''): EditorView {
  let source = before;
  const blocks: EditorView['blocks'] = [];
  for (const { source: math, block = false, alt } of equations) {
    const start = source.length;
    source += `${math}\n\n`;
    const range = { start, end: start + math.length };
    blocks.push({ index: blocks.length, kind: { type: 'paragraph' }, range, depth: 0, inlines: [{ type: 'math', source: math, block, range, ...(alt ? { alt } : {}) }] });
  }
  return { source, blocks };
}

describe('an equation in the writing', () => {
  it('is drawn on its line, or shows its source when it will not draw', async () => {
    const view = viewOf([{ source: '$x$' }, { source: '$ y $', block: true, alt: 'the letter y' }, { source: '$nope$' }]);
    const page = (equations: ReadonlyMap<string, EquationDrawing | null>) => <VisualEditor file="a.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} equations={equations} />;
    const { rerender } = render(page(new Map()));
    const box = screen.getByRole('textbox', { name: 'Visual editor for a.typ' });
    expect([...box.querySelectorAll('.q-chip-math')].map((e) => e.textContent)).toEqual(['$x$', '$ y $', '$nope$']);

    rerender(page(new Map([['$x$', drawing], ['$ y $', drawing], ['$nope$', null]])));
    await waitFor(() => expect(box.querySelectorAll('.q-drawn')).toHaveLength(2));
    const x = screen.getByRole('img', { name: '$x$' });
    expect(x.classList.contains('q-own-line')).toBe(false);
    const svg = x.querySelector('svg')!;
    expect([svg.getAttribute('width'), svg.getAttribute('height'), svg.style.verticalAlign]).toEqual(['0.5em', '0.9em', '-0.2em']);
    // The words given for it are what a screen reader hears.
    expect(screen.getByRole('img', { name: 'the letter y' }).classList.contains('q-own-line')).toBe(true);
    expect([...box.querySelectorAll('.q-chip-math:not(.q-drawn)')].map((e) => e.textContent)).toEqual(['$nope$']);
  });

  it('has the number that the pages print at its side', () => {
    const view = viewOf([{ source: '$ x $', block: true }, { source: '#math.equation(block: true, alt: "why", $ y $)', block: true, alt: 'why' }, { source: '$ z $', block: true }]);
    const [x, y, z] = view.blocks.map((b) => b.range.start) as [number, number, number];
    // A call is counted from after its "#".
    const counted = { ...view, counted: { headings: [], figures: [], equations: [x, y + 1, z] } };
    const drawn = new Map(view.blocks.map((b) => [(b.inlines[0] as { source: string }).source, drawing]));
    render(<VisualEditor file="a.typ" view={counted} send={async () => counted} onView={() => {}} onRefused={() => {}} equations={drawn} printed={{ references: new Map(), equations: ['(1)', '(2)', ''] }} />);
    expect(screen.getAllByRole('img').filter((e) => e.classList.contains('q-own-line')).map((e) => [e.dataset['number'], e.getAttribute('aria-label')])).toEqual([['(1)', '$ x $ (1)'], ['(2)', 'why (2)'], [undefined, '$ z $']]);
  });

  it('does not take the window away when there is a link in it', () => {
    const svg = '<svg><a href="https://example.org" xlink:href="https://example.org"><path/></a></svg>';
    const view = viewOf([{ source: '$x$' }]);
    render(<VisualEditor file="a.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} equations={new Map([['$x$', { ...drawing, svg }]])} />);
    const link = screen.getByRole('img', { name: '$x$' }).querySelector('a')!;
    expect([link.getAttribute('href'), link.getAttribute('xlink:href')]).toEqual([null, null]);
  });

  it('is copied as its source', () => {
    const { doc } = build(viewOf([{ source: '$x$' }]), undefined, undefined, undefined, undefined, new Map([['$x$', drawing]]));
    const chip = doc.firstChild!.firstChild!;
    expect(chip.attrs['drawn']).toBe(drawing);
    expect(chipText(chip)).toBe('$x$');
    const copied = DOMSerializer.fromSchema(schema).serializeNode(chip) as HTMLElement;
    expect([copied.className, copied.textContent]).toEqual(['q-chip q-chip-math', '$x$']);
  });
});

describe('what it asks to be drawn', () => {
  it('asks once for each, and for all again when a definition changes', async () => {
    const draw = vi.fn(async (_: string, all: string[]) => all.map((s) => (s === '$nope$' ? null : drawing)));
    const backend = { drawEquations: draw } as unknown as Backend;
    const settle = () => act(async () => {});
    const { result, rerender } = renderHook(({ view }) => useEquations(backend, 'a.typ', view, 0), { initialProps: { view: viewOf([{ source: '$x$' }, { source: '$x$' }, { source: '$nope$' }]) } });
    await settle();
    expect(draw.mock.calls).toEqual([['a.typ', ['$x$', '$nope$']]]);
    expect([...result.current]).toEqual([['$x$', drawing], ['$nope$', null]]);

    rerender({ view: viewOf([{ source: '$x$' }, { source: '$z$' }], 'More words.\n\n') });
    await settle();
    expect(draw.mock.calls.slice(1)).toEqual([['a.typ', ['$z$']]]);
    expect(result.current.get('$z$')).toBe(drawing);

    rerender({ view: viewOf([{ source: '$x$' }, { source: '$z$' }], '#let z = 1\n\n') });
    // The old drawings stay until the new ones come.
    expect(result.current.get('$x$')).toBe(drawing);
    await settle();
    expect(draw.mock.calls.slice(2)).toEqual([['a.typ', ['$x$', '$z$']]]);
  });

  it('asks again after another file was open, and when any line of a definition changes', async () => {
    const draw = vi.fn(async (_: string, all: string[]) => all.map(() => drawing));
    const backend = { drawEquations: draw } as unknown as Backend;
    const settle = () => act(async () => {});
    const define = (last: string): EditorView => {
      const text = `#let v = {\n  let é = 1\n\n  ${last}\n}`;
      const view = viewOf([{ source: '$v$' }]);
      const end = new TextEncoder().encode(text).length;
      const locked = { index: 9, kind: { type: 'locked' }, range: { start: 0, end }, depth: 0, inlines: [] } as unknown as EditorView['blocks'][number];
      return { source: `${text}\n\n${view.source}`, blocks: [locked, ...view.blocks] };
    };
    const { rerender } = renderHook(({ file, view }) => useEquations(backend, file, view, 0), { initialProps: { file: 'main.typ', view: define('$a$') } });
    await settle();
    rerender({ file: 'main.typ', view: define('$b$') });
    await settle();
    expect(draw).toHaveBeenCalledTimes(2);
    rerender({ file: 'macros.typ', view: viewOf([]) });
    await settle();
    rerender({ file: 'main.typ', view: define('$b$') });
    await settle();
    expect(draw.mock.calls.slice(2)).toEqual([['main.typ', ['$v$']]]);
  });

  it('shows the source when the shell cannot draw', async () => {
    const backend = { drawEquations: async () => Promise.reject(new Error('no document')) } as unknown as Backend;
    const { result } = renderHook(() => useEquations(backend, 'a.typ', viewOf([{ source: '$x$' }]), 0));
    await act(async () => {});
    expect(result.current.size).toBe(0);
  });
});
