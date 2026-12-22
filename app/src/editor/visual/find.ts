// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Finding words in the visual editor (#125). Matches lie inside one run of
// text in one paragraph, heading or item, as the shell's Replace all finds
// them, so what is counted here is what Replace all changes.

import type { Node as PMNode } from 'prosemirror-model';

export interface Found {
  from: number;
  to: number;
}

/** Where `query` appears in the document's text, in ProseMirror positions. */
export function findIn(doc: PMNode, query: string, matchCase: boolean): Found[] {
  if (!query) return [];
  const needle = matchCase ? query : query.toLowerCase();
  const out: Found[] = [];
  doc.descendants((node, pos) => {
    if (!node.isText || !node.text) return true;
    const hay = matchCase ? node.text : node.text.toLowerCase();
    // Lowercasing can change lengths (rarely); skip such runs rather than misplace a match.
    if (hay.length !== node.text.length) return false;
    let i = hay.indexOf(needle);
    while (i >= 0) {
      out.push({ from: pos + i, to: pos + i + needle.length });
      i = hay.indexOf(needle, i + Math.max(needle.length, 1));
    }
    return false;
  });
  return out;
}
