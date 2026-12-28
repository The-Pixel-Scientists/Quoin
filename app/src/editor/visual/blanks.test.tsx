// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Lines to write on, and what stands on its own in an item (issue #423).
// blanks-view.json is what the shell's mapper answers.

import { render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';

import blanks from './blanks-view.json';
import { piecesIn } from './model.ts';
import type { EditorView, EquationDrawing } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';

const view = blanks as EditorView;
const TABLE = '#table(columns: 2, [A], [B])';
const CODE = '```sh\n  quoin --version\n  ```';
const drawing = (words: string): EquationDrawing => ({ svg: `<svg><text>${words}</text></svg>`, width: 40, height: 2, below: 2 });

function open() {
  render(<VisualEditor file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={vi.fn()} equations={new Map([[TABLE, drawing('a table')], [CODE, null]])} />);
  return screen.getByRole('textbox');
}

it('a line to write on goes to the side of the page, unless words follow it', () => {
  const box = open();
  const kinds = [...box.querySelectorAll('[class*="q-chip-blank"]')].map((e) => e.className);
  expect(kinds).toEqual(['q-chip q-chip-blank-short', 'q-chip q-chip-blank', 'q-chip q-chip-blank', 'q-chip q-chip-blank']);
});

it('an empty box to draw in says how high it is (#483)', () => {
  const draw = open().querySelector('.q-chip-draw')!;
  expect(draw.textContent).toBe('Empty box, 4 cm high');
});

it('what stands on its own in an item is drawn', () => {
  expect(piecesIn(view)).toEqual([TABLE, CODE]);
  const box = open();
  const drawn = [...box.querySelectorAll('.q-drawn-piece')];
  expect(drawn.map((d) => d.textContent)).toEqual(['a table']);
  expect(drawn[0]!.getAttribute('aria-label')).toBe('table: AB');
  expect(drawn[0]!.classList.contains('q-own-line')).toBe(true);
  // Its source shows where there is no drawing.
  expect([...box.querySelectorAll('.q-chip-raw')].map((c) => c.textContent)).toEqual(['quoin --version']);
});
