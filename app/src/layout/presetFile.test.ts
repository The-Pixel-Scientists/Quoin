// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { FORMAT, fileNameFor, presetFromToml, presetToToml } from './presetFile.ts';
import { SHIPPED } from './presets.ts';

describe('preset files (issue #42)', () => {
  it('round-trips every shipped preset, and a hidden panel’s way back', () => {
    for (const p of SHIPPED) {
      const got = presetFromToml(presetToToml(p));
      expect(got).toEqual({ ok: true, preset: { name: p.name, layout: p.layout, places: {} }, warnings: [] });
    }
    const mine = { name: 'Thesis “final”', layout: { outline: 'start', preview: 'hidden' }, places: { preview: 'start' } } as const;
    const text = presetToToml(mine);
    expect(text).toContain('[returns]');
    expect(presetFromToml(text)).toEqual({ ok: true, preset: mine, warnings: [] });
  });

  it('writes a file people can read and edit', () => {
    expect(presetToToml(SHIPPED[1]!)).toBe(
      ['# A Quoin workspace preset. Panels are "start", "end" or "hidden".', 'name = "Academic"', `format = ${FORMAT}`, '', '[panels]', 'outline = "start"', 'preview = "end"', ''].join('\n'),
    );
  });

  it('skips what it does not know, with a warning for each, and loads the rest', () => {
    const got = presetFromToml(
      [
        'name = "From the future"',
        'format = 9',
        'toolbar = ["bold"]',
        '[panels]',
        'outline = "end"',
        'comments = "start"',
        'preview = "middle"',
        '[returns]',
        'outline = "hidden"',
      ].join('\n'),
    );
    expect(got.ok).toBe(true);
    if (!got.ok) return;
    expect(got.preset.layout).toEqual({ outline: 'end', preview: 'end' });
    expect(got.preset.places).toEqual({});
    expect(got.warnings).toEqual([
      'Skipped “toolbar”, which this version of Quoin does not know.',
      'This preset was written by a later version of Quoin. Parts of it may be skipped.',
      'Skipped the panel “comments”, which this version of Quoin does not have.',
      'Skipped Page preview: “middle” is not a place it can go.',
      'Skipped Outline: “hidden” is not a place it can go.',
    ]);
  });

  it('refuses only a file that is not TOML or has no name', () => {
    expect(presetFromToml('name = "x\n[panels')).toEqual({ ok: false, error: expect.stringMatching(/^This is not a TOML file Quoin can read \(line \d+\)\.$/) });
    expect(presetFromToml('[panels]\noutline = "start"')).toEqual({ ok: false, error: 'The preset has no name. Add a line such as name = "Thesis".' });
    expect(presetFromToml('name = "x"\npanels = 3')).toMatchObject({ ok: true, warnings: ['Skipped “panels”, which should be a table.'] });
  });

  it('names files plainly', () => {
    expect(fileNameFor('Thèse: chapter 2')).toBe('these-chapter-2.toml');
    expect(fileNameFor('???')).toBe('preset.toml');
  });
});
