// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { drawable, toTex, toTypst, unwrapMath, wrapMath } from './mathConvert.ts';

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

describe('what the drawn field writes for itself', () => {
  it('is written in names Typst has', () => {
    expect(toTypst('\\int_0^1x\\,\\differentialD x')).toContain('dif x');
    expect(toTypst('\\exponentialE^{\\imaginaryI\\pi}')).toBe('e^(i pi)');
    expect(toTypst('f^{\\doubleprime}')).toBe('f^prime.double');
    expect(toTypst('a\\otimes\\aleph')).toBe('a times.o aleph');
    expect(toTypst('\\bm{x}')).toBe('bold(x)');
    expect(toTypst('\\left\\Vert x\\right\\Vert')).not.toBeNull();
    // Words are words.
    expect(toTypst('\\text{alef}')).toBe('"alef"');
  });

  it('is not read while a box is empty, or where Typst has nothing like it', () => {
    for (const tex of ['\\sqrt{\\placeholder{}}', '\\boxed{x}', '\\color{red}x']) expect(toTypst(tex)).toBeNull();
  });

  it('says what would be lost by drawing it', () => {
    for (const kept of ['x^2 + 1/2', 'sqrt(x)', 'integral_0^1 x dif x', 'mat(delim: "[", a, b; c, d)']) expect(drawable(kept)).toBe(true);
    for (const lost of ['norm(x)', '#calc.pi', 'sum_(']) expect(drawable(lost)).toBe(false);
  });
});
