// SPDX-License-Identifier: AGPL-3.0-or-later

import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { createElement } from 'react';
import { describe, expect, it } from 'vitest';

import { SettingsDialog, settingEdits, typstString } from './SettingsDialog.tsx';

describe('document settings as a form (#124)', () => {
  const was = { title: 'Untitled', author: '', paper: 'a4', margin: '', language: 'en-gb', size: '', headings: '', numbers: '', place: 'bottom center', header: '', footer: '' };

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

  it('sets the header, footer and page numbers together (#197)', () => {
    expect(settingEdits(was, { ...was, numbers: '"1 of 1"', place: 'top right', footer: ' Draft ' })).toEqual([{ op: 'setRunning', numbers: '"1 of 1"', top: true, side: 'right', header: '', footer: 'Draft' }]);
    // Where a number would go is nothing when there is none.
    expect(settingEdits(was, { ...was, place: 'top right' })).toEqual([]);
  });

  it('leaves a footer of the document’s own alone, and says so', () => {
    const running = { top: false, side: 'center' as const, header: 'Draft', footer: '', headerByHand: false, footerByHand: true, look: 'house', later: false };
    render(createElement(SettingsDialog, { open: true, settings: {}, running, onClose: () => {}, apply: async () => null }));
    expect(screen.getByLabelText<HTMLInputElement>('Header').value).toBe('Draft');
    expect(screen.queryByLabelText('Footer')).toBeNull();
    expect(document.body.textContent).toMatch(/footer is more than plain words.*house lays out this document/);
    // A number can only go at the top.
    fireEvent.change(screen.getByLabelText('Page numbers'), { target: { value: '"1"' } });
    const where = screen.getByLabelText<HTMLSelectElement>('Where the number goes');
    expect(where.value).toBe('top center');
    expect([...where.options].every((o) => o.value.startsWith('top'))).toBe(true);
    cleanup();
    // One that numbers its pages may print the number in there.
    render(createElement(SettingsDialog, { open: true, settings: {}, running: { ...running, numbers: '"1"' }, onClose: () => {}, apply: async () => null }));
    expect(screen.queryByLabelText('Page numbers')).toBeNull();
    cleanup();
  });

  it('leaves to a template what the template sets', () => {
    const show = (templated: boolean) => render(createElement(SettingsDialog, { open: true, settings: {}, templated, onClose: () => {}, apply: async () => null }));
    show(false);
    for (const name of ['Title', 'Author', 'Paper', 'Margins', 'Language', 'Text size', 'Header', 'Footer', 'Page numbers']) expect(screen.getByLabelText(name)).toBeTruthy();
    cleanup();
    show(true);
    for (const name of ['Author', 'Language']) expect(screen.getByLabelText(name)).toBeTruthy();
    for (const name of ['Title', 'Paper', 'Margins', 'Text size', 'Header', 'Page numbers']) expect(screen.queryByLabelText(name)).toBeNull();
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
