// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { FORMAT, fileNameFor, presetFromToml, presetToToml } from './presetFile.ts';
import { SHIPPED } from './presets.ts';

describe('preset files (issue #42)', () => {
  it('round-trips every shipped preset, and a hidden panel’s way back', () => {
    for (const p of SHIPPED) {
      const got = presetFromToml(presetToToml(p));
      expect(got).toEqual({ ok: true, preset: { name: p.name, layout: p.layout, places: {}, shortcuts: {}, pinned: [] }, warnings: [] });
    }
    const mine = { name: 'Thesis “final”', layout: { outline: 'start', preview: 'hidden', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' }, places: { preview: 'start' }, shortcuts: {}, pinned: [] } as const;
    const text = presetToToml(mine);
    expect(text).toContain('[returns]');
    expect(presetFromToml(text)).toEqual({ ok: true, preset: mine, warnings: [] });
  });

  it('writes a file people can read and edit', () => {
    expect(presetToToml(SHIPPED[1]!)).toBe(
      ['# A Quoin workspace preset. Panels are "start", "end" or "hidden".', 'name = "Academic"', `format = ${FORMAT}`, '', '[panels]', 'outline = "start"', 'preview = "end"', 'comments = "hidden"', 'versions = "hidden"', 'slots = "hidden"', 'template = "hidden"', 'check = "hidden"', ''].join('\n'),
    );
  });

  it('skips what it does not know, with a warning for each, and loads the rest', () => {
    const got = presetFromToml(
      [
        'name = "From the future"',
        'format = 9',
        'ribbon = ["bold"]',
        '[panels]',
        'outline = "end"',
        'notes = "start"',
        'preview = "middle"',
        '[returns]',
        'outline = "hidden"',
      ].join('\n'),
    );
    expect(got.ok).toBe(true);
    if (!got.ok) return;
    expect(got.preset.layout).toEqual({ outline: 'end', preview: 'end', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' });
    expect(got.preset.places).toEqual({});
    expect(got.warnings).toEqual([
      'Skipped “ribbon”, which this version of Quoin does not know.',
      'This preset was written by a later version of Quoin. Parts of it may be skipped.',
      'Skipped the panel “notes”, which this version of Quoin does not have.',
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

  it('carries changed keys, and skips ones it cannot use (issue #42)', () => {
    const mine = { name: 'Keys', layout: SHIPPED[0]!.layout, places: {}, shortcuts: { math: 'Mod+Shift+E', find: 'Mod+Shift+F', focus: 'Mod+K' }, pinned: [] } as const;
    const text = presetToToml(mine);
    expect(text).toContain('[shortcuts]\nfind = "Mod+Shift+F"\nfocus = "Mod+K"\nmath = "Mod+Shift+E"');
    expect(presetFromToml(text)).toEqual({ ok: true, preset: mine, warnings: [] });

    const odd = presetFromToml(['name = "Odd"', '[shortcuts]', 'math = "mod+alt+q"', 'save = "Mod+P"', 'teleport = "Mod+T"', 'bold = "B"', 'italic = "Mod+Z"', 'link = "Mod+K"'].join('\n'));
    expect(odd.ok && odd.preset.shortcuts).toEqual({ math: 'Mod+Alt+Q' });
    expect(odd.ok && odd.warnings).toEqual([
      'Skipped the shortcut for “save”: its keys belong to the menus and cannot change.',
      'Skipped the shortcut for “teleport”, a command this version of Quoin does not have.',
      'Skipped the shortcut for “bold”: “B” is not keys Quoin can use.',
      'Skipped the shortcut for “italic”: Mod+Z is kept for editing or used by another command.',
      'Skipped the shortcut for “link”: Mod+K is kept for editing or used by another command.',
    ]);
  });

  it('pins palette commands by id, skipping ones it does not know (issue #42)', () => {
    const mine = { name: 'Pins', layout: SHIPPED[0]!.layout, places: {}, shortcuts: {}, pinned: ['export', 'zoom-in'] };
    const text = presetToToml(mine);
    expect(text).toContain('pinned = [ "export", "zoom-in" ]');
    expect(presetFromToml(text)).toEqual({ ok: true, preset: mine, warnings: [] });
    const odd = presetFromToml('name = "Odd"\npinned = ["preview", "launch-rockets", "preview", 3]\n');
    expect(odd.ok && odd.preset.pinned).toEqual(['preview']);
    expect(odd.ok && odd.warnings).toEqual(['Skipped the pinned command “launch-rockets”, which this version of Quoin does not have.', 'Skipped the pinned command “3”, which this version of Quoin does not have.']);
    expect(presetFromToml('name = "Odd"\npinned = "export"\n')).toMatchObject({ ok: true, warnings: ['Skipped “pinned”, which should be a list such as ["export"].'] });
  });

  it('carries what Export starts on, and skips formats it does not know (issue #42)', () => {
    const mine = { name: 'Print', layout: SHIPPED[0]!.layout, places: {}, shortcuts: {}, pinned: [], exporting: { format: 'png', ppi: 300 } };
    const text = presetToToml(mine);
    expect(text).toContain('[export]\nformat = "png"\nppi = 300');
    expect(presetFromToml(text)).toEqual({ ok: true, preset: mine, warnings: [] });
    expect(presetFromToml('name = "X"\n[export]\nformat = "clay-tablet"\n')).toMatchObject({ ok: true, preset: { name: 'X' }, warnings: ['Skipped the export format “clay-tablet”, which this version of Quoin does not have.'] });
    const odd = presetFromToml('name = "X"\n[export]\nformat = "png"\nppi = 96\n');
    expect(odd).toMatchObject({ ok: true, preset: { exporting: { format: 'png' } }, warnings: ['Skipped ppi = 96: use 72, 150, 300, 600.'] });
  });

  it('carries what New document starts from, and skips an id it cannot read (issue #42)', () => {
    const mine = { name: 'Reports', layout: SHIPPED[0]!.layout, places: {}, shortcuts: {}, pinned: [], template: 'report' };
    const text = presetToToml(mine);
    expect(text).toContain('template = "report"');
    expect(presetFromToml(text)).toEqual({ ok: true, preset: mine, warnings: [] });
    expect(presetFromToml('name = "X"\ntemplate = "../etc"\n')).toMatchObject({ ok: true, preset: { name: 'X' }, warnings: ['Skipped template = "../etc": name a template by its id, such as "report".'] });
    const own = presetFromToml('name = "X"\ntemplate = "own-thesis"\n');
    expect(own.ok && own.preset.template).toBe('own-thesis');
  });

  it('carries the Insert bar’s buttons and snippets, skipping what it cannot use (issue #42)', () => {
    const mine = { name: 'Lean', layout: SHIPPED[0]!.layout, places: {}, shortcuts: {}, pinned: [], toolbar: ['footnote', 'comment'], snippets: [{ name: 'Funding', text: 'Funded by "the trust".\nThanks.' }] };
    const text = presetToToml(mine);
    expect(text).toContain('toolbar = [ "footnote", "comment" ]');
    expect(text).toContain('[[snippets]]\nname = "Funding"');
    expect(presetFromToml(text)).toEqual({ ok: true, preset: mine, warnings: [] });
    const odd = presetFromToml(['name = "Odd"', 'toolbar = ["comment", "rocket", "footnote"]', '[[snippets]]', 'name = "No text"', '[[snippets]]', `name = "Huge"`, `text = "${'x'.repeat(4001)}"`].join('\n'));
    expect(odd.ok && odd.preset.toolbar).toEqual(['footnote', 'comment']);
    expect(odd.ok && odd.preset.snippets).toBeUndefined();
    expect(odd.ok && odd.warnings).toEqual([
      'Skipped the Insert bar button “rocket”, which this version of Quoin does not have.',
      'Skipped a snippet without both a name and a text.',
      'Skipped the snippet “Huge”, which is longer than 4000 characters.',
    ]);
  });
});
