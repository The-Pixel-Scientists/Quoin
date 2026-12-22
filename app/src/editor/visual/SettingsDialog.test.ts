// SPDX-License-Identifier: AGPL-3.0-or-later

import { cleanup, render, screen } from '@testing-library/react';
import { createElement } from 'react';
import { describe, expect, it } from 'vitest';

import { SettingsDialog, settingEdits, typstString } from './SettingsDialog.tsx';

describe('document settings as a form (#124)', () => {
  const was = { title: 'Untitled', author: '', paper: 'a4', margin: '', language: 'en-gb', size: '' };

  it('changes only what changed, one argument each', () => {
    expect(settingEdits(was, { ...was, title: 'Annual "report"', paper: 'us-letter', size: '12pt' })).toEqual([
      { op: 'setDocSetting', rule: 'document', name: 'title', value: '"Annual \\"report\\""' },
      { op: 'setDocSetting', rule: 'page', name: 'paper', value: '"us-letter"' },
      { op: 'setDocSetting', rule: 'text', name: 'size', value: '12pt' },
    ]);
    expect(settingEdits(was, was)).toEqual([]);
  });

  it('splits language and region, and takes out what is cleared', () => {
    expect(settingEdits(was, { ...was, language: 'cy', title: '' })).toEqual([
      { op: 'setDocSetting', rule: 'document', name: 'title', value: null },
      { op: 'setDocSetting', rule: 'text', name: 'lang', value: '"cy"' },
      { op: 'setDocSetting', rule: 'text', name: 'region', value: null },
    ]);
  });

  it('writes Typst strings', () => {
    expect(typstString('a\\b')).toBe('"a\\\\b"');
  });

  it('leaves to a template what the template sets', () => {
    const show = (templated: boolean) => render(createElement(SettingsDialog, { open: true, settings: {}, templated, onClose: () => {}, apply: async () => null }));
    show(false);
    for (const name of ['Title', 'Author', 'Paper', 'Margins', 'Language', 'Text size']) expect(screen.getByLabelText(name)).toBeTruthy();
    cleanup();
    show(true);
    for (const name of ['Author', 'Language']) expect(screen.getByLabelText(name)).toBeTruthy();
    for (const name of ['Title', 'Paper', 'Margins', 'Text size']) expect(screen.queryByLabelText(name)).toBeNull();
  });

  it('names the usual in Basic, and Typst only in Expert (#173)', () => {
    const words = (expert: boolean) => {
      render(createElement(SettingsDialog, { open: true, expert, settings: {}, onClose: () => {}, apply: async () => null }));
      const said = document.body.textContent ?? '';
      cleanup();
      return said;
    };
    expect(words(false)).toContain('A4 (the usual)');
    expect(words(false)).not.toMatch(/Typst|PDF\/UA/);
    expect(words(true)).toContain('Typst’s default (A4)');
  });
});
