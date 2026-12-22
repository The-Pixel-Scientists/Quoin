// SPDX-License-Identifier: AGPL-3.0-or-later

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { cleanColour, contrast, hardToRead, readLook, setLook } from './look.ts';

const TEXT = `# My house style
[colours]
text = "#1a1a1a" # nearly black
accent = '#9a3412'

[fonts]
size = 10.5
justify = false

[mine]
list = ["a", "b"]
`;

describe('changing a look file', () => {
  it('changes one value and leaves every other byte alone', () => {
    expect(setLook(TEXT, 'colours', 'text', '#000000')).toBe(TEXT.replace('#1a1a1a', '#000000'));
    expect(setLook(TEXT, 'colours', 'accent', '#112233')).toBe(TEXT.replace("'#9a3412'", '"#112233"'));
    expect(setLook(TEXT, 'fonts', 'size', 11)).toBe(TEXT.replace('10.5', '11'));
    expect(setLook(TEXT, 'fonts', 'justify', true)).toBe(TEXT.replace('false', 'true'));
    const windows = TEXT.replaceAll('\n', '\r\n');
    expect(setLook(windows, 'fonts', 'size', 11)).toBe(windows.replace('10.5', '11'));
    const noted = windows.replace('[fonts]', '[ fonts ] # sizes in points');
    expect(setLook(noted, 'fonts', 'size', 11)).toBe(noted.replace('10.5', '11'));
  });

  it('adds a value the table lacks at its end', () => {
    expect(setLook(TEXT, 'fonts', 'scale', 1.2)).toBe(TEXT.replace('justify = false\n', 'justify = false\nscale = 1.2\n'));
  });

  it('writes any text safely', () => {
    const next = setLook(TEXT, 'colours', 'text', 'a "b" \\ # $& [x]')!;
    expect(readLook(next)!['colours']!['text']).toBe('a "b" \\ # $& [x]');
  });

  it('refuses what it cannot change safely', () => {
    expect(setLook('colours = { text = "#000000" }\n', 'colours', 'text', '#111111')).toBeNull();
    expect(setLook('[colours]\ntext = """\n#000000"""\n', 'colours', 'text', '#111111')).toBeNull();
    expect(setLook('[colours\n', 'colours', 'text', '#111111')).toBeNull();
    expect(readLook('[colours\n')).toBeNull();
  });

  it('can change every value of the templates Quoin ships', () => {
    const starters = join(import.meta.dirname, '../../../src-tauri/starters');
    let seen = 0;
    for (const s of readdirSync(starters)) {
      let text: string;
      try {
        text = readFileSync(join(starters, s, 'template/look.toml'), 'utf8');
      } catch {
        continue; // Plain has no template.
      }
      for (const [table, keys] of Object.entries(readLook(text)!)) {
        for (const [key, value] of Object.entries(keys)) {
          const other = typeof value === 'number' ? 7 : typeof value === 'boolean' ? !value : `${value}x`;
          const next = setLook(text, table, key, other);
          expect(readLook(next ?? '')?.[table]?.[key], `${s} ${table}.${key}`).toBe(other);
          expect(setLook(next!, table, key, value)).toBe(text);
          seen++;
        }
      }
    }
    expect(seen).toBeGreaterThan(40);
  });
});

describe('colours', () => {
  it('reads the usual ways of writing one', () => {
    expect(cleanColour('#ABC')).toBe('#aabbcc');
    expect(cleanColour(' 12263a ')).toBe('#12263a');
    expect(cleanColour('#12')).toBeNull();
    expect(cleanColour('red')).toBeNull();
  });

  it('warns about words that are hard to read', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21);
    expect(hardToRead({ text: '#767676' }, 'text')).toBeNull();
    expect(hardToRead({ text: '#777777' }, 'text')).toContain('4.4 to 1');
    expect(hardToRead({ text: '#767676', tint: '#eeeeee' }, 'text')).toContain('the panel colour');
    expect(hardToRead({ rule: '#eeeeee' }, 'rule')).toBeNull();
  });
});
