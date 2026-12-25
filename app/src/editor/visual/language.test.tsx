// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Documents in other languages than English (issue #379).

import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { readCopied } from './clipboard.ts';
import { LANGUAGES, dayIn, isEnglish, isFromRight, languageOf } from './language.ts';
import type { EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';

const view: EditorView = {
  source: '\u05e9\u05dc\u05d5\u05dd\n',
  blocks: [{ index: 0, kind: { type: 'paragraph' }, range: { start: 0, end: 8 }, depth: 0, inlines: [{ type: 'text', text: '\u05e9\u05dc\u05d5\u05dd', range: { start: 0, end: 8 }, exact: true, marks: [] }] }],
};

describe('the language of a document', () => {
  it('is read from its settings', () => {
    expect(languageOf({ lang: 'en', region: 'GB' })).toBe('en-gb');
    expect(languageOf({ lang: 'fr' })).toBe('fr');
    expect(languageOf({})).toBeNull();
    expect(languageOf(undefined)).toBeNull();
    expect([null, 'en', 'en-gb', 'fr', 'he-il'].map(isEnglish)).toEqual([true, true, true, false, false]);
    expect([null, 'en', 'he', 'ar-sa', 'fa'].map(isFromRight)).toEqual([false, false, true, true, true]);
  });

  it('has the page run from the right where the writing does', () => {
    const page = (language: string | null) => <VisualEditor file="main.typ" view={view} language={language} send={async () => view} onView={() => {}} onRefused={() => {}} />;
    const { rerender } = render(page('he-il'));
    const around = () => screen.getByRole('textbox').parentElement!;
    expect([around().dir, around().lang]).toEqual(['rtl', 'he-il']);
    rerender(page('fr'));
    expect([around().dir, around().lang]).toEqual(['', 'fr']);
  });

  it('says which side a pasted paragraph is set to', () => {
    // Word says both of what it copies.
    const html = '<p dir="RTL" style="text-align: right">A</p><p style="text-align: left">B</p><p style="text-align: center">C</p>';
    const sides = (fromRight: boolean) => readCopied(html, false, fromRight).blocks?.map((b) => (b.type === 'aligned' ? b.side : null));
    expect(sides(true)).toEqual([null, 'left', 'center']);
    expect(sides(false)).toEqual(['right', null, 'center']);
  });

  it('says how a day is written', () => {
    const day = new Date(2026, 11, 25);
    expect(['en-GB', 'en-US', 'fr', 'de-de'].map((l) => dayIn(l, day))).toEqual(['25 December 2026', 'December 25, 2026', '25 décembre 2026', '25. Dezember 2026']);
    expect(dayIn('e', day)).toBe('25 December 2026');
  });

  it('is chosen from a list with English first and the rest by name', () => {
    const names = LANGUAGES.slice(3).map(([, name]) => name);
    expect(names).toEqual([...names].sort((a, b) => a.localeCompare(b, 'en')));
    expect(new Set(LANGUAGES.map(([tag]) => tag)).size).toBe(LANGUAGES.length);
  });
});
