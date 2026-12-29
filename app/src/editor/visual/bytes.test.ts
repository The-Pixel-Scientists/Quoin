// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, it } from 'vitest';
import { bytesOf } from './bytes.ts';

it('keeps the bytes of the last two texts', () => {
  const [a, b] = [bytesOf('naïve'), bytesOf('two')];
  expect([...a]).toEqual([110, 97, 195, 175, 118, 101]);
  expect(bytesOf('naïve')).toBe(a);
  expect(bytesOf('two')).toBe(b);
  bytesOf('three');
  expect(bytesOf('two')).not.toBe(a);
  expect(bytesOf('naïve')).toEqual(a);
});
