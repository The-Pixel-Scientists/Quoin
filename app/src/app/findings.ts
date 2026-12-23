// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What the accessibility check found (issue #188), in the words people see.
// The shell looks at the pages themselves (crates/quoin-compile/src/check.rs)
// and sends the kinds and places.

import type { Finding } from './backend.ts';

/** What is wrong, and why it matters to somebody. */
export function sayFinding(f: Finding): { what: string; why: string } {
  switch (f.kind) {
    case 'noTitle':
      return { what: 'The document has no title', why: 'It is the first thing a screen reader says, and the name on the window or tab.' };
    case 'noLanguage':
      return { what: 'The document does not say which language it is in', why: 'A screen reader needs it to pronounce the words.' };
    case 'firstHeading':
      return { what: `The first heading is level ${f.level}`, why: 'People who move by headings expect to start at level 1.' };
    case 'skippedHeading':
      return { what: `A level ${f.level} heading comes straight after level ${f.after}`, why: `Make it level ${(f.after ?? 0) + 1}, or add the one between, so nobody thinks a part is missing.` };
    case 'emptyHeading':
      return { what: 'A heading has no words', why: 'It is read out as a heading with nothing in it.' };
    case 'pictureAlt':
      return { what: 'A picture has no alt text', why: 'Readers who cannot see it get nothing.' };
    case 'chartAlt':
      return { what: 'A chart or drawing has no alt text', why: 'Readers who cannot see it get nothing.' };
    case 'equationAlt':
      return { what: 'An equation is not described in words', why: 'Many screen readers cannot read the symbols.' };
    case 'tableHeader':
      return { what: 'A table has no header row', why: 'Without one, a screen reader cannot say which column a cell is in.' };
    case 'vagueLink':
      return { what: 'A link does not say where it goes', why: 'People who move from link to link hear only its own words.' };
  }
}

/** What the button beside it does. */
export function fixLabel(f: Finding): string | null {
  if (f.kind === 'noTitle') return 'Add a title';
  if (f.kind === 'noLanguage') return 'Choose the language';
  if (!f.file || !f.range) return null;
  if (f.kind === 'pictureAlt' || f.kind === 'chartAlt') return 'Add alt text';
  if (f.kind === 'equationAlt') return 'Describe it';
  return 'Show me';
}

/** The shell stops at this many. */
const MOST = 300;

export const countFindings = (n: number) => (n === 1 ? '1 thing' : n >= MOST ? `${n} or more things` : `${n} things`);
