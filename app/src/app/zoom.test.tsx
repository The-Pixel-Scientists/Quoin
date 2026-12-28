// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, render } from '@testing-library/react';
import { expect, it, vi } from 'vitest';

import { nextSize, useWheelZoom, zoomedAt } from './zoom.ts';

function Panes({ onZoom, pages }: { onZoom: (step: number, on: string) => void; pages: boolean }) {
  useWheelZoom(onZoom);
  return (
    <>
      <div className="quoin-writing">
        <p>Words</p>
      </div>
      {pages && <div data-panel="preview">Page</div>}
      <nav>Files</nav>
    </>
  );
}

it('steps through the sizes and stops at the ends', () => {
  expect(nextSize([13, 16, 20], 16, 1)).toBe(20);
  expect(nextSize([13, 16, 20], 16, -1)).toBe(13);
  expect(nextSize([13, 16, 20], 20, 1)).toBe(20);
  // From between two, as pages that are fitted to the window are.
  expect(nextSize([0.5, 1, 1.5], 0.83, 1)).toBe(1);
});

it('zooms the writing where no pages show, and what the wheel is over', () => {
  const onZoom = vi.fn();
  const { getByText, rerender } = render(<Panes onZoom={onZoom} pages={false} />);
  expect(zoomedAt()).toBe('writing');
  rerender(<Panes onZoom={onZoom} pages />);
  expect(zoomedAt()).toBe('pages');
  const turn = (words: string, deltaY: number, ctrlKey = true) => fireEvent.wheel(getByText(words), { deltaY, ctrlKey });
  expect(turn('Words', -100, false)).toBe(true);
  // Never the whole window, buttons and all.
  expect(turn('Files', -100)).toBe(false);
  expect(onZoom).not.toHaveBeenCalled();
  turn('Words', -100);
  expect(onZoom).toHaveBeenLastCalledWith(1, 'writing');
  turn('Page', 100);
  expect(onZoom).toHaveBeenLastCalledWith(-1, 'pages');
  // A pinch comes as many small turns.
  for (let i = 0; i < 6; i += 1) turn('Page', -10);
  expect(onZoom).toHaveBeenCalledTimes(3);
});
