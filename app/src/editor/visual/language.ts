// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The languages a document can be in, and what follows from it for the page
// it is written on (issue #379).

/** Language and region pairs, as Typst writes them: English first, then by name. */
export const LANGUAGES = [
  ['en', 'English'],
  ['en-gb', 'English (UK)'],
  ['en-us', 'English (US)'],
  ['sq', 'Albanian'],
  ['ar', 'Arabic'],
  ['eu', 'Basque'],
  ['bg', 'Bulgarian'],
  ['ca', 'Catalan'],
  ['zh', 'Chinese (Simplified)'],
  ['zh-tw', 'Chinese (Traditional)'],
  ['hr', 'Croatian'],
  ['cs', 'Czech'],
  ['da', 'Danish'],
  ['nl', 'Dutch'],
  ['et', 'Estonian'],
  ['fi', 'Finnish'],
  ['fr', 'French'],
  ['gl', 'Galician'],
  ['de', 'German'],
  ['el', 'Greek'],
  ['he', 'Hebrew'],
  ['hi', 'Hindi'],
  ['hu', 'Hungarian'],
  ['is', 'Icelandic'],
  ['id', 'Indonesian'],
  ['ga', 'Irish'],
  ['it', 'Italian'],
  ['ja', 'Japanese'],
  ['ko', 'Korean'],
  ['lv', 'Latvian'],
  ['lt', 'Lithuanian'],
  ['nb', 'Norwegian (Bokmål)'],
  ['nn', 'Norwegian (Nynorsk)'],
  ['fa', 'Persian'],
  ['pl', 'Polish'],
  ['pt', 'Portuguese'],
  ['pt-br', 'Portuguese (Brazil)'],
  ['ro', 'Romanian'],
  ['ru', 'Russian'],
  ['gd', 'Scottish Gaelic'],
  ['sr', 'Serbian'],
  ['sk', 'Slovak'],
  ['sl', 'Slovenian'],
  ['es', 'Spanish'],
  ['sv', 'Swedish'],
  ['tr', 'Turkish'],
  ['uk', 'Ukrainian'],
  ['ur', 'Urdu'],
  ['vi', 'Vietnamese'],
  ['cy', 'Welsh'],
] as const;

/** Languages for some of the words in a document, which have no region (issue #497). */
export const WORDS_LANGUAGES: readonly (readonly [string, string])[] = [
  ...LANGUAGES.filter(([tag]) => !tag.includes('-')).map(([tag, name]) => [tag, tag === 'zh' ? 'Chinese' : name] as const),
  ['la', 'Latin'] as const,
].sort(([, a], [, b]) => a.localeCompare(b, 'en'));

/** What a language is called, or its code where it is not in the list. */
export const languageName = (code: string) => WORDS_LANGUAGES.find(([tag]) => tag === code)?.[1] ?? code;

/** Whether words in the language `words`, if they say one, are in another than their document. */
export const isAnother = (words: string | null, document: string | null) => words !== null && words !== (document ?? 'en').split('-')[0];

/** Those Typst sets from the right. */
const FROM_RIGHT = new Set(['ar', 'dv', 'fa', 'he', 'ks', 'pa', 'ps', 'sd', 'ug', 'ur', 'yi']);

/** A document's language as one tag, or null when it does not say. */
export function languageOf(settings: { lang?: string; region?: string } | undefined): string | null {
  if (!settings?.lang) return null;
  return (settings.region ? `${settings.lang}-${settings.region}` : settings.lang).toLowerCase();
}

export const isFromRight = (language: string | null) => FROM_RIGHT.has(language?.split('-')[0] ?? '');

/** Quoin's own spelling and grammar are of English, which a document is in until it says otherwise. */
export const isEnglish = (language: string | null) => language === null || language.split('-')[0] === 'en';

/** A day, today unless it says which, as a language writes it. */
export function dayIn(language: string, day = new Date()): string {
  try {
    return new Intl.DateTimeFormat(language, { dateStyle: 'long' }).format(day);
  } catch {
    // A tag that is not one, as while it is being typed.
    return dayIn('en-GB', day);
  }
}
