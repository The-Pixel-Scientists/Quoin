// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { LONG_MS, SLOW_MS, unlessOvertaken } from './overtaken.ts';

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

it('waits for pages that take long, and says so', async () => {
  const slow = vi.fn();
  let finish!: (pages: string) => void;
  const answer = unlessOvertaken(new Promise<string>((r) => (finish = r)), () => false, slow);
  await vi.advanceTimersByTimeAsync(SLOW_MS - 1);
  expect(slow).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(LONG_MS);
  expect(slow.mock.calls).toEqual([[true]]);
  finish('pages');
  expect(await answer).toBe('pages');
  expect(slow).toHaveBeenLastCalledWith(false);
  expect(vi.getTimerCount()).toBe(0);
});

it('stops waiting for pages that are long out of date, but not at once', async () => {
  let changed = false;
  const done = vi.fn();
  void unlessOvertaken(new Promise<string>(() => {}), () => changed, () => {}).then(done);
  await vi.advanceTimersByTimeAsync(1000);
  changed = true;
  await vi.advanceTimersByTimeAsync(LONG_MS - 2000);
  expect(done).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1500);
  expect(done).toHaveBeenCalledWith(null);
  expect(vi.getTimerCount()).toBe(0);
});
