// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Words at the right of a line (issue #424). gaps-view.json is what the
// shell's mapper answers.

import { render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';

import gaps from './gaps-view.json';
import { fitGaps } from './gaps.ts';
import type { EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';

const view = gaps as EditorView;
const box = (left: number, right: number) => ({ left, right, top: 0, bottom: 20, width: right - left, height: 20 }) as DOMRect;

afterEach(() => {
  vi.restoreAllMocks();
  delete (Range.prototype as Partial<Range>).getClientRects;
});

function open() {
  render(<VisualEditor file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={vi.fn()} />);
  return screen.getByRole('textbox');
}

it('what puts words at the right is no piece of Typst to the person', () => {
  const found = [...open().querySelectorAll('.q-chip')].map((e) => e.className);
  expect(found.map((c) => c.includes('q-chip-gap'))).toEqual([true, true, true, false]);
});

it('gaps fill what their line has left, and share it', () => {
  const root = open();
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue(box(0, 500));
  // The words end at 299, on the same line, and there is a line under them.
  Range.prototype.getClientRects = () => [box(100, 299), { ...box(0, 480), top: 20, bottom: 40 }] as unknown as DOMRectList;
  fitGaps(root);
  expect([...root.querySelectorAll<HTMLElement>('.q-chip-gap')].map((g) => g.style.width)).toEqual(['200px', '100px', '100px']);
});
