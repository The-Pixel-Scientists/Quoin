// @vitest-environment jsdom
// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import type { PagePoint } from '../app/backend.ts';
import { PagePreview } from './PagePreview.tsx';

const PX = 96 / 72;
const PAGES = Array.from({ length: 6 }, (_, i) => ({ hash: String(i), width: 400, height: 600, svg: '' }));

// Nothing is laid out here, so a mark is where its page and style put it.
beforeEach(() => {
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
    const pane = this.closest<HTMLElement>('[data-pages]')!;
    if (this === pane) return new DOMRect(0, 100, 600, 600);
    const page = [...pane.children].indexOf(this.closest('li')!);
    const style = (this as HTMLElement).style;
    return new DOMRect(0, 100 + page * 600 * PX + parseFloat(style.top) - pane.scrollTop, 2, parseFloat(style.height));
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('goes to the caret, and leaves someone who has scrolled away alone (issue #213)', () => {
  const drawn = (carets: PagePoint[]) => <PagePreview pages={[...PAGES]} zoom={1} stale={false} carets={carets} />;
  const { container, rerender } = render(drawn([{ page: 3, x: 60, y: 100 }]));
  const pane = container.querySelector<HTMLElement>('[data-pages]')!;
  const top = (page: number, y: number) => (page * 600 + y - 9) * PX - 200;
  const near = (page: number, y: number) => expect(pane.scrollTop).toBeCloseTo(top(page, y), 0);
  near(3, 100);

  // A line further down can be seen already, so nothing moves.
  rerender(drawn([{ page: 3, x: 60, y: 115 }]));
  near(3, 100);

  // Someone who scrolls away to look at something stays there as they type.
  pane.scrollTop = 0;
  fireEvent.scroll(pane);
  rerender(drawn([{ page: 3, x: 90, y: 115 }]));
  expect(pane.scrollTop).toBe(0);

  // Going to another place brings the pages along, and to the first of
  // several, which is the one in the writing.
  rerender(drawn([{ page: 5, x: 60, y: 50 }, { page: 0, x: 60, y: 50 }]));
  near(5, 50);
});

it('draws only the pages near the view, on sheets of the same size', () => {
  const watched = new Map<Element, (near: boolean) => void>();
  vi.stubGlobal('IntersectionObserver', class {
    constructor(private readonly tell: (seen: { isIntersecting: boolean }[]) => void) {}
    observe(el: Element) { watched.set(el, (near) => this.tell([{ isIntersecting: near }])); }
    disconnect() {}
  });
  const { container } = render(<PagePreview pages={PAGES.map((p) => ({ ...p, svg: '<svg></svg>' }))} zoom={1} stale={false} />);
  const sheets = [...container.querySelectorAll<HTMLElement>('.quoin-page')];
  const drawn = () => sheets.map((s) => s.querySelector('svg') !== null);
  expect(drawn()).toEqual([false, false, false, false, false, false]);
  act(() => [0, 1].forEach((i) => watched.get(sheets[i]!)!(true)));
  expect(drawn()).toEqual([true, true, false, false, false, false]);
  act(() => watched.get(sheets[0]!)!(false));
  expect(drawn()).toEqual([false, true, false, false, false, false]);
  expect(new Set(sheets.map((s) => s.style.height))).toEqual(new Set([`${600 * PX}px`]));
});
