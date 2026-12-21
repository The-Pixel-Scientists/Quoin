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

/** Typst maths from MathLive's LaTeX, or null when it cannot be read. */
export function toTypst(tex: string): string | null {
  try {
    return tex2typst(tex, { fracToSlash: false });
  } catch {
    return null;
  }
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
