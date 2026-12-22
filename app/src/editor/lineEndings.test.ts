// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { edited, fromBox, inBox, toBox } from './lineEndings.ts';

describe('line endings', () => {
  const windows = '= One\r\n\r\nTwo\r\nThree\r\n';

  it('shows Windows lines as the box does, and finds the way back', () => {
    const box = inBox(windows);
    expect(box).toBe('= One\n\nTwo\nThree\n');
    for (let i = 0; i <= box.length; i++) expect(toBox(windows, fromBox(windows, i)), `${i}`).toBe(i);
    expect(windows.slice(fromBox(windows, box.indexOf('Three')))).toBe('Three\r\n');
    expect(fromBox('plain\ntext', 7)).toBe(7);
  });

  it('changes only what was typed', () => {
    const box = inBox(windows);
    expect(edited(windows, box)).toBe(windows);
    expect(edited(windows, box.replace('Two', 'Too'))).toBe('= One\r\n\r\nToo\r\nThree\r\n');
    expect(edited(windows, box.replace('Two', 'Two\n\nand'))).toBe('= One\r\n\r\nTwo\r\n\r\nand\r\nThree\r\n');
    expect(edited(windows, box.replace('Two\nThree', 'Two Three'))).toBe('= One\r\n\r\nTwo Three\r\n');
    expect(edited(windows, '')).toBe('');
    expect(edited(windows, `${box}End`)).toBe(`${windows}End`);
  });

  it('keeps a mixture as it is', () => {
    const mixed = 'a\nb\r\nc\rd\n';
    expect(edited(mixed, inBox(mixed).replace('d', 'dd'))).toBe('a\nb\r\nc\rdd\n');
    expect(edited(mixed, inBox(mixed).replace('b\n', ''))).toBe('a\nc\rd\n');
  });
});
