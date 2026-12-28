// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How a style the document made for itself looks (#305), as the shell reads
// it from quoin-styles.typ, and the same in CSS for the writing.

import { cleanColour } from '../../template/look.ts';
import type { Style } from './model.ts';

export interface StyleLook {
  font: string | null;
  /** In points. */
  size: number | null;
  bold: boolean;
  italic: boolean;
  underline: boolean;
  strike: boolean;
  smallCaps: boolean;
  highlight: boolean;
  colour: string | null;
  // The rest is for a whole paragraph.
  align: 'center' | 'right' | null;
  /** The colour behind it. */
  fill: string | null;
  /** The colour of a line down its left side. */
  bar: string | null;
  /** How far in it is, in centimetres. */
  indent: number | null;
  /** How much further in the lines after the first are, in centimetres (issue #435). */
  hang: number | null;
}

export const PLAIN_LOOK: StyleLook = { font: null, size: null, bold: false, italic: false, underline: false, strike: false, smallCaps: false, highlight: false, colour: null, align: null, fill: null, bar: null, indent: null, hang: null };

/** How far in Word has the lines of a reference after the first, half an inch. */
export const HANGING = 1.27;

/** What Typst sets text in when the document says nothing. */
const USUAL = 11;

/** `look` in CSS, in a document whose text is `points` high. */
export function lookRules(look: StyleLook, paragraph: boolean, points = USUAL): Record<string, string> {
  const out: Record<string, string> = {};
  // A name with nothing in it that would end it.
  if (look.font && /^[\p{L}\p{N} .&+-]+$/u.test(look.font)) out['font-family'] = `'${look.font}'`;
  if (look.size) out['font-size'] = `${Math.round((look.size / points) * 100) / 100}em`;
  if (look.bold) out['font-weight'] = '700';
  if (look.italic) out['font-style'] = 'italic';
  if (look.smallCaps) out['font-variant-caps'] = 'small-caps';
  const lines = [look.underline && 'underline', look.strike && 'line-through'].filter(Boolean).join(' ');
  if (lines) out['text-decoration'] = lines;
  const colour = cleanColour(look.colour ?? '');
  if (colour) out['color'] = colour;
  if (!paragraph) {
    if (look.highlight) out['background'] = '#fffd11a1';
    return out;
  }
  if (look.align) out['text-align'] = look.align;
  const [fill, bar] = [look.fill, look.bar].map((c) => cleanColour(c ?? ''));
  out['border-inline-start'] = bar ? `2px solid ${bar}` : '0';
  if (fill) {
    out['background'] = fill;
    // The page may be dark, and this never is.
    if (!colour) out['color'] = '#1a1a1a';
  }
  out['padding'] = fill || bar ? '0.6em 0.75em' : '0';
  if (look.indent) out['margin-inline-start'] = `${look.indent}cm`;
  if (look.hang) {
    out['padding-inline-start'] = fill || bar ? `calc(0.75em + ${look.hang}cm)` : `${look.hang}cm`;
    out['text-indent'] = `-${look.hang}cm`;
  }
  return out;
}

/** The rules for the same style once round several blocks (issue #454): each block has a piece of the box behind it. */
function boxRules(name: string, look: StyleLook, points?: number): string {
  const { background, padding: _, 'border-inline-start': bar, 'margin-inline-start': out, 'padding-inline-start': __, 'text-indent': ___, 'font-size': size, ...words } = lookRules(look, true, points);
  const rules = Object.entries({ ...words, '--q-fill': background ?? 'none', '--q-bar': bar, ...(out ? { '--q-out': out } : {}) }).map(([k, v]) => `${k}:${v}`);
  const at = `.q-visual [data-box="${name}"]`;
  // Its headings are as large as any others.
  const sized = size ? `${at}:is(.q-paragraph,.q-item){font-size:${size}}` : '';
  return `${at}{${rules.join(';')}}${sized}${at} .q-edge-label{opacity:0}`;
}

/** The rule that shows the document's own sign for bulleted lists (issue #493). */
export function bulletRule(marker: string | undefined): string {
  const sign = /^\[([^\s\p{L}\p{N}"'\\#])\]$/u.exec(marker ?? '')?.[1];
  return sign ? `.q-visual .q-bullet::before{content:"${sign}"}` : '';
}

/** The rules that show the document's own styles in the writing. */
export function styleSheet(styles: { paragraph: readonly Style[]; character: readonly Style[] }, points?: number): string {
  const rule = (of: string, paragraph: boolean) => (s: Style) => {
    // A name Typst takes holds nothing else, so it can end no string here.
    if (!s.look || !/^[\p{L}\p{N}_-]+$/u.test(s.name)) return '';
    const rules = Object.entries(lookRules(s.look, paragraph, points)).map(([k, v]) => `${k}:${v}`);
    if (!paragraph && !s.look.underline && !s.look.strike) rules.push('text-decoration:none');
    const at = `.q-visual .${of}[data-style="${s.name}"]`;
    const box = paragraph ? `\n${boxRules(s.name, s.look, points)}` : '';
    // Seen as it looks, so its name need not stand in the margin as well.
    return `${at}{${rules.join(';')}}${paragraph ? `${at}::before{content:none}` : ''}${box}`;
  };
  return [...styles.paragraph.map(rule('q-styled', true)), ...styles.character.map(rule('q-cstyle', false))].filter(Boolean).join('\n');
}
