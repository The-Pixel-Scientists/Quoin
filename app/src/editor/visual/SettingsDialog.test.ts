// SPDX-License-Identifier: AGPL-3.0-or-later

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createElement } from 'react';
import { describe, expect, it } from 'vitest';

import { SettingsDialog, inWords, settingEdits, typstString } from './SettingsDialog.tsx';

describe('document settings as a form (#124)', () => {
  const was = { title: 'Untitled', author: '', paper: 'a4', flipped: '', margin: '', language: 'en-gb', size: '', headings: '', font: '', headingFont: '', headingFill: '', ruled: '', captionsAbove: '', bullet: '', leading: '', indent: '', justify: '', hyphenate: '', fill: '', chapters: '', numbers: '', place: 'bottom center', header: '', footer: '', mark: '', frame: '', frameColour: '', behind: '', behindFirst: '', bareFirst: '', chapter: '', beside: '', columns: '', lines: '' };

  it('says a value that is none of the choices without its Typst signs', () => {
    expect(inWords('(x: 3.17cm, y: 2.54cm)')).toBe('3.17 cm at the sides, 2.54 cm above and below');
    expect(inWords('(top: 3cm, right: 2cm, bottom: 1in, left: 2cm)')).toBe('3 cm above, 2 cm on the right, 1 in below, 2 cm on the left');
    expect(inWords('"a"')).toBe('a');
    expect(inWords('(amount: 3.3em, all: true)')).toBe('3.3 em, under headings too');
    expect(inWords('10.5pt')).toBe('10.5 pt');
    expect(inWords('ar')).toBe('Arabic');
    expect(inWords('iso-b5')).toBe('iso-b5');
    // What works something out is shown as it is.
    expect(inWords('(x: 2cm + 1pt, y: 3cm)')).toBe('(x: 2cm + 1pt, y: 3cm)');
    expect(inWords('auto')).toBe('auto');
    expect(inWords('(70mm, 2.5in)')).toBe('70 mm × 2.5 in');
  });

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

  it('lays the paper on its side and stands it up again (#277)', () => {
    expect(settingEdits(was, { ...was, flipped: 'true' })).toEqual([{ op: 'setDocSetting', rule: 'page', name: 'flipped', value: 'true' }]);
    expect(settingEdits({ ...was, flipped: 'true' }, was)).toEqual([{ op: 'setDocSetting', rule: 'page', name: 'flipped', value: null }]);
  });

  it('has an indented first line in place of a space (#374)', () => {
    const par = (name: string, value: string | null) => ({ op: 'setDocSetting', rule: 'par', name, value });
    const indented = { ...was, indent: '1.5em' };
    expect(settingEdits(was, indented)).toEqual([par('first-line-indent', '1.5em'), par('spacing', '0.65em')]);
    expect(settingEdits(indented, was, '0.65em')).toEqual([par('first-line-indent', null), par('spacing', null)]);
    expect(settingEdits(indented, { ...indented, leading: '1.1em' }, '0.65em')).toEqual([par('leading', '1.1em'), par('spacing', '1.1em')]);
    expect(settingEdits({ ...was, leading: '1.1em' }, { ...indented, leading: '1.1em' }, '1.65em')).toEqual([par('first-line-indent', '1.5em'), par('spacing', '1.1em')]);
    // One that somebody chose stays as it is.
    expect(settingEdits(was, indented, '3em')).toEqual([par('first-line-indent', '1.5em')]);
  });
  it('sets fonts, line spacing and lined-up edges (#275)', () => {
    expect(settingEdits(was, { ...was, font: 'Lato', headingFont: 'Georgia', headingFill: 'rgb("#a32020")', leading: '1.7em', justify: 'true' })).toEqual([
      { op: 'setDocSetting', rule: 'text', name: 'font', value: '"Lato"' },
      { op: 'setDocSetting', rule: 'heading text', name: 'font', value: '"Georgia"' },
      { op: 'setDocSetting', rule: 'heading text', name: 'fill', value: 'rgb("#a32020")' },
      { op: 'setDocSetting', rule: 'par', name: 'leading', value: '1.7em' },
      { op: 'setDocSetting', rule: 'par', name: 'spacing', value: '2.25em' },
      { op: 'setDocSetting', rule: 'par', name: 'justify', value: 'true' },
    ]);
    const double = { ...was, leading: '1.7em' };
    expect(settingEdits(double, was, '2.25em')).toEqual([
      { op: 'setDocSetting', rule: 'par', name: 'leading', value: null },
      { op: 'setDocSetting', rule: 'par', name: 'spacing', value: null },
    ]);
    // A space between paragraphs that somebody chose stays.
    expect(settingEdits(double, was, '3em')).toEqual([{ op: 'setDocSetting', rule: 'par', name: 'leading', value: null }]);
  });

  it('offers the fonts there are, and leaves one chosen with Typst alone (#275)', async () => {
    const families = async () => [
      { name: 'Lato', from: 'quoin' as const },
      { name: 'Georgia', from: 'computer' as const },
    ];
    const done: unknown[] = [];
    const apply = async (edit: unknown) => {
      done.push(edit);
      return null;
    };
    render(createElement(SettingsDialog, { open: true, settings: { font: 'Georgia', headingFontByHand: true, justify: 'true' }, families, onClose: () => {}, apply }));
    await screen.findByText(/on this computer/i);
    expect(screen.getByLabelText<HTMLSelectElement>('Text font').value).toBe('Georgia');
    expect(screen.queryByLabelText('Heading font')).toBeNull();
    expect(document.body.textContent).toContain('chooses it with Typst of its own');
    expect(screen.getByLabelText<HTMLInputElement>(/Line up both edges/).checked).toBe(true);
    fireEvent.change(screen.getByLabelText('Text font'), { target: { value: '' } });
    fireEvent.click(screen.getByRole('button', { name: /Save|Apply|Done|Change/ }));
    await waitFor(() => expect(done).toEqual([{ op: 'setDocSetting', rule: 'text', name: 'font', value: null }]));
    cleanup();
  });

  it('sets columns and numbered lines', () => {
    expect(settingEdits(was, { ...was, columns: '2', lines: '"1"' })).toEqual([
      { op: 'setDocSetting', rule: 'page', name: 'columns', value: '2' },
      { op: 'setDocSetting', rule: 'par.line', name: 'numbering', value: '"1"' },
    ]);
  });

  it('starts a page at each main heading (#383)', () => {
    const chapters = (value: string | null) => [{ op: 'setDocSetting', rule: 'chapters', name: 'start a page', value }];
    expect(settingEdits(was, { ...was, chapters: 'true' })).toEqual(chapters('true'));
    expect(settingEdits({ ...was, chapters: 'true' }, was)).toEqual(chapters(null));
    // Or on the right, as in a book (#445).
    expect(settingEdits({ ...was, chapters: 'true' }, { ...was, chapters: 'right' })).toEqual(chapters('right'));
  });

  it('draws a line under each main heading (#507)', () => {
    const line = (value: string | null) => [{ op: 'setDocSetting', rule: 'heading', name: 'line under', value }];
    expect(settingEdits(was, { ...was, ruled: 'true' })).toEqual(line('true'));
    expect(settingEdits({ ...was, ruled: 'true' }, was)).toEqual(line(null));
  });

  it('puts the captions of tables above them (#554)', () => {
    const above = (value: string | null) => [{ op: 'setDocSetting', rule: 'table', name: 'captions above', value }];
    expect(settingEdits(was, { ...was, captionsAbove: 'true' })).toEqual(above('true'));
    expect(settingEdits({ ...was, captionsAbove: 'true' }, was)).toEqual(above(null));
  });

  it('puts the main heading in the header (#445)', () => {
    const on = { ...was, chapter: 'true' };
    expect(settingEdits(was, on)).toEqual([expect.objectContaining({ op: 'setRunning', chapter: true, header: '', bareFirst: false })]);
    // It is something to leave off the first page.
    expect(settingEdits(on, { ...on, bareFirst: 'true' })).toEqual([expect.objectContaining({ chapter: true, bareFirst: true })]);
    expect(settingEdits(on, was)).toEqual([expect.objectContaining({ op: 'setRunning', chapter: false })]);
    // A header in Typst of the document's own is left alone.
    expect(settingEdits(was, { ...on, bareFirst: 'true' }, undefined, { headerByHand: true })).toEqual([expect.objectContaining({ bareFirst: false })]);
  });

  it('writes Typst strings', () => {
    expect(typstString('a\\b')).toBe('"a\\\\b"');
  });

  it('sets the colour of the page, and whether words are broken (#458)', () => {
    expect(settingEdits(was, { ...was, fill: 'rgb("#fdf6e3")', hyphenate: 'false' })).toEqual([
      { op: 'setDocSetting', rule: 'text', name: 'hyphenate', value: 'false' },
      { op: 'setDocSetting', rule: 'page', name: 'fill', value: 'rgb("#fdf6e3")' },
    ]);
    expect(settingEdits({ ...was, hyphenate: 'false' }, was)).toEqual([{ op: 'setDocSetting', rule: 'text', name: 'hyphenate', value: null }]);
  });

  it('sets the header, footer and page numbers together (#197)', () => {
    expect(settingEdits(was, { ...was, numbers: '"1 of 1"', place: 'top right', footer: ' Draft ' })).toEqual([{ op: 'setRunning', numbers: '"1 of 1"', top: true, side: 'right', header: '', footer: 'Draft', mark: '', frame: null, behind: null, bareFirst: false, chapter: false, beside: false }]);
    expect(settingEdits(was, { ...was, mark: ' DRAFT ' })).toEqual([{ op: 'setRunning', numbers: null, top: false, side: 'center', header: '', footer: '', mark: 'DRAFT', frame: null, behind: null, bareFirst: false, chapter: false, beside: false }]);
    expect(settingEdits(was, { ...was, frame: 'double' })).toEqual([expect.objectContaining({ op: 'setRunning', frame: 'double', mark: '' })]);
    const numbers = { ...was, numbers: '"1"' };
    expect(settingEdits(numbers, { ...numbers, bareFirst: 'true' })).toEqual([{ op: 'setRunning', numbers: '"1"', top: false, side: 'center', header: '', footer: '', mark: '', frame: null, behind: null, bareFirst: true, chapter: false, beside: false }]);
    // "Page 1", where there are words and a number at the same edge (#544).
    const page = { ...numbers, footer: 'Page', beside: 'true' };
    expect(settingEdits(numbers, page)).toEqual([expect.objectContaining({ footer: 'Page', beside: true })]);
    expect(settingEdits(page, { ...page, place: 'top right' })).toEqual([expect.objectContaining({ top: true, beside: false })]);
    expect(settingEdits(numbers, { ...numbers, beside: 'true' })).toEqual([]);
    // There is nothing to leave off.
    expect(settingEdits(was, { ...was, bareFirst: 'true' })).toEqual([]);
    // Nor what the document writes in Typst of its own.
    expect(settingEdits(numbers, { ...numbers, bareFirst: 'true' }, undefined, { footerByHand: true })).toEqual([]);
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
    for (const name of ['Title', 'Author', 'Paper', 'Margins', 'Language', 'Text font', 'Heading font', 'Text size', 'Space between lines', 'Header', 'Footer', 'Page numbers']) expect(screen.getByLabelText(name)).toBeTruthy();
    cleanup();
    show(true);
    for (const name of ['Author', 'Language']) expect(screen.getByLabelText(name)).toBeTruthy();
    for (const name of ['Title', 'Paper', 'Margins', 'Text font', 'Text size', 'Space between lines', 'Header', 'Page numbers']) expect(screen.queryByLabelText(name)).toBeNull();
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
