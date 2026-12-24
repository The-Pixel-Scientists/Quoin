// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Typst maths and LaTeX, both ways, for the maths editor (issue #20). The
// drawn editor (MathLive) speaks LaTeX; the document keeps Typst. The
// Typst text is what is saved, so a conversion that loses something shows
// in the Typst box before anything is written.

import { tex2typst, typst2tex } from 'tex2typst';

/** LaTeX for MathLive from Typst maths (without the dollars), or null when it cannot be read. */
export function toTex(typst: string): string | null {
  try {
    return typst2tex(typst, { blockMathMode: false });
  } catch {
    return null;
  }
}

/** What MathLive writes for some keys, such as the d of dx, and older names, as Typst has them now. */
const NAMES: Record<string, string> = {
  differentialD: 'dif',
  capitalDifferentialD: 'Dif',
  exponentialE: 'e',
  imaginaryI: 'i',
  imaginaryJ: 'j',
  doubleprime: 'prime.double',
  'dot.circle': 'dot.o',
  'times.circle': 'times.o',
  'minus.circle': 'minus.o',
  alef: 'aleph',
};
const NAME = /(?<![\w.])(?:differentialD|capitalDifferentialD|exponentialE|imaginaryI|imaginaryJ|doubleprime|dot\.circle|times\.circle|minus\.circle|alef)(?![\w.])/g;
/** Commands the converter lets through by name, which Typst would stop at. The first is a box still to be filled. */
const UNREAD = /\\(?:placeholder|boxed|color|textcolor|colorbox|fcolorbox|bbox|xleftarrow|xrightarrow|enclose|tripleprime)(?![A-Za-z])/;

/** Typst maths from MathLive's LaTeX, or null when it cannot be read. */
export function toTypst(tex: string): string | null {
  if (UNREAD.test(tex)) return null;
  try {
    const typst = tex2typst(tex.replace(/\\bm(?![A-Za-z])/g, '\\boldsymbol').replace(/\\(left|right)\\(?:lVert|rVert|Vert)(?![A-Za-z])/g, '\\$1\\|'), { fracToSlash: false });
    // Not in the words between quotation marks.
    return typst.replace(/"(?:[^"\\]|\\.)*"|[^"]+/g, (part) => (part.startsWith('"') ? part : part.replace(NAME, (name) => NAMES[name]!)));
  } catch {
    return null;
  }
}

/** Whether the drawn field can hold this maths: nothing it names is lost on the way there and back. */
export function drawable(typst: string): boolean {
  const tex = toTex(typst);
  const back = tex === null || typst.includes('#') ? null : toTypst(tex);
  if (back === null) return false;
  const words = (text: string): string[] => text.match(/[A-Za-z]{2,}/g) ?? [];
  const kept = new Set(words(back));
  return words(typst).every((word) => kept.has(word));
}

/** The maths inside the dollars, and whether it stands on its own line (spaces inside the dollars). */
export function unwrapMath(source: string): { body: string; block: boolean } {
  const inner = source.replace(/^\$/, '').replace(/\$$/, '');
  const block = /^\s/.test(inner) && /\s$/.test(inner) && inner.trim() !== '';
  return { body: inner.trim(), block };
}

/** The maths with its dollars: no spaces inline, spaces when on its own line. */
export function wrapMath(body: string, block: boolean): string {
  const b = body.trim();
  return block ? `$ ${b} $` : `$${b}$`;
}
