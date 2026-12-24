// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The pages set out for the printer (issue #208).

import { render, waitFor } from '@testing-library/react';
import { expect, it, vi } from 'vitest';

import { placed, PrintPages, renamed } from './PrintPages.tsx';

const A4 = { width: 600, height: 800 };
const page = (n: number, size = A4) => ({ hash: `h${n}`, svg: `<svg data-n="${n}"></svg>`, ...size });

it('sets each page out on a sheet the size of the first, then says so', async () => {
  const onReady = vi.fn();
  const { unmount, rerender } = render(<PrintPages pages={[page(1), page(2, { width: 800, height: 600 })]} onReady={onReady} />);
  const sheets = () => [...document.querySelectorAll<HTMLElement>('body > .print-pages > .print-sheet')];
  expect(sheets().map((s) => s.querySelector('svg')?.dataset['n'])).toEqual(['1', '2']);
  expect(sheets().map((s) => s.style.width)).toEqual(['600pt', '600pt']);
  expect(document.querySelector('.print-pages style')?.textContent).toBe('@page { size: 600pt 800pt; margin: 0 }');
  await waitFor(() => expect(onReady).toHaveBeenCalledWith(600, 800));
  // The same pages again are printed again.
  rerender(<PrintPages pages={[page(1)]} onReady={onReady} />);
  await waitFor(() => expect(onReady).toHaveBeenCalledTimes(2));
  unmount();
  expect(sheets()).toEqual([]);
});

it('turns a page that lies the other way, and draws a larger one smaller', () => {
  expect(placed(A4, A4).transform).toBe('translate(0pt, 0pt)');
  expect(placed({ width: 800, height: 600 }, A4).transform).toBe('translate(600pt, 0pt) rotate(90deg)');
  expect(placed({ width: 1200, height: 1600 }, A4).transform).toBe('translate(0pt, 0pt) scale(0.5)');
  expect(placed({ width: 1600, height: 1200 }, A4).transform).toBe('translate(600pt, 0pt) rotate(90deg) scale(0.5)');
  // A smaller one keeps its size, in the middle.
  expect(placed({ width: 100, height: 100 }, A4).transform).toBe('translate(250pt, 350pt)');
});

it('gives the shades and clips of a drawing names of their own', () => {
  const drawing = '<svg><clipPath id="c1"/><g clip-path="url(#c1)"><use xlink:href="#g2"/></g><a href="https://example.org/#c1"><image xlink:href="data:image/png;base64,aa"/></a></svg>';
  expect(renamed(drawing)).toBe('<svg><clipPath id="print-c1"/><g clip-path="url(#print-c1)"><use xlink:href="#print-g2"/></g><a href="https://example.org/#c1"><image xlink:href="data:image/png;base64,aa"/></a></svg>');
});
