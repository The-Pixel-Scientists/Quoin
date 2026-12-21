// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { toTex, toTypst, unwrapMath, wrapMath } from './mathConvert.ts';

// Notation people write most, and what it reads as after a trip through
// the drawn editor and back. Where the Typst changes, it draws the same.
const COMMON: [string, string][] = [
  ['x^2 + y^2 = z^2', 'x^2 + y^2 = z^2'],
  ['frac(a, b)', 'frac(a, b)'],
  ['sqrt(x)', 'sqrt(x)'],
  ['root(3, x)', 'root(3, x)'],
  ['sum_(i = 1)^n i', 'sum_(i = 1)^n i'],
  ['integral_0^1 f(x) dif x', 'integral_0^1 f(x) dif x'],
  ['alpha + beta = gamma', 'alpha + beta = gamma'],
  ['mat(1, 2; 3, 4)', 'mat(1, 2; 3, 4)'],
  ['x_i', 'x_i'],
  ['hat(x) + overline(y)', 'hat(x) + overline(y)'],
  ['cal(A) subset RR', 'cal(A) subset RR'],
  ['x <= y', 'x <= y'],
  ['a != b', 'a != b'],
  ['e^(i pi) + 1 = 0', 'e^(i pi) + 1 = 0'],
  ['binom(n, k)', 'binom(n, k)'],
  ['a dot b', 'a dot.op b'],
  ['vec(a, b)', 'mat(a; b)'],
];

describe('maths both ways (issue #20)', () => {
  it.each(COMMON)('%s comes back as %s', (typst, back) => {
    const tex = toTex(typst);
    expect(tex).not.toBeNull();
    expect(toTypst(tex!)).toBe(back);
  });

  it('reads and writes the dollars', () => {
    expect(unwrapMath('$x^2$')).toEqual({ body: 'x^2', block: false });
    expect(unwrapMath('$ x^2 $')).toEqual({ body: 'x^2', block: true });
    expect(wrapMath(' a + b ', false)).toBe('$a + b$');
    expect(wrapMath('a + b', true)).toBe('$ a + b $');
  });
});
