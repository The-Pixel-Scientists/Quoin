// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { settingEdits, typstString } from './SettingsDialog.tsx';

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
});
