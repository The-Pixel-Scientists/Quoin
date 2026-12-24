// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { SaidProblems, SETTLED_MS } from '../app/SaidProblems.tsx';
import { goToPart, watchParts } from './parts.ts';

const at = () => document.activeElement?.getAttribute('aria-label');

describe('going from part to part with F6 (issue #265)', () => {
  let stop: () => void;
  beforeEach(() => void (stop = watchParts()));
  afterEach(() => stop());

  const window = (extra?: React.ReactNode) =>
    render(
      <>
        <aside data-part="files">
          <button aria-label="Find" />
          <button aria-label="Report" />
        </aside>
        <div data-part="hidden" hidden>
          <button aria-label="Hidden" />
        </div>
        <div data-panel="source">
          <div data-part="here">
            <button aria-label="Row above" />
          </div>
          <textarea aria-label="Writing" />
        </div>
        <div data-part="status">No buttons here</div>
        <div data-panel="slots">
          <button aria-label="Title slot" />
        </div>
        {extra}
      </>,
    );

  it('goes round every part that takes the keyboard, and to the writing itself', () => {
    window();
    const round = [1, 2, 3, 4, 5].map(() => (goToPart(false), at()));
    expect(round).toEqual(['Find', 'Row above', 'Writing', 'Title slot', 'Find']);
    goToPart(true);
    expect(at()).toBe('Title slot');
  });

  it('goes back to where it was in a part', () => {
    window();
    screen.getByLabelText('Report').focus();
    goToPart(false);
    goToPart(true);
    expect(at()).toBe('Report');
  });

  it('stays in a dialog', () => {
    window(
      <div role="dialog">
        <button aria-label="Save" />
      </div>,
    );
    screen.getByLabelText('Save').focus();
    goToPart(false);
    expect(at()).toBe('Save');
  });
});

describe('what a screen reader is told of errors (issue #265)', () => {
  it('says them once they settle, and when they are gone', () => {
    vi.useFakeTimers();
    const one = { severity: 'error', message: 'unknown variable: x' } as never;
    const { rerender } = render(<SaidProblems problems={[]} />);
    const said = () => screen.getByRole('status').textContent;
    act(() => void vi.advanceTimersByTime(SETTLED_MS));
    expect(said()).toBe('');
    rerender(<SaidProblems problems={[one]} />);
    act(() => void vi.advanceTimersByTime(SETTLED_MS - 1));
    expect(said()).toBe('');
    act(() => void vi.advanceTimersByTime(1));
    expect(said()).toBe('1 error: unknown variable: x');
    rerender(<SaidProblems problems={[]} />);
    act(() => void vi.advanceTimersByTime(SETTLED_MS));
    expect(said()).toBe('No errors now.');
    vi.useRealTimers();
  });
});
