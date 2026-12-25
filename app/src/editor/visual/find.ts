// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Finding words in the visual editor (#125). A match lies in one paragraph,
// heading or item, and may be bold in part. The shell's Replace all finds the
// same ones, so what is counted here is what it changes: see find.rs.

import type { Node as PMNode } from 'prosemirror-model';

export interface Found {
  from: number;
  to: number;
}

const KEYS: Record<string, string> = { '\u00a0': ' ', '\u202f': ' ', '\t': ' ', '‘': "'", '’': "'", '“': '"', '”': '"' };

/** Letters as they are on a keyboard, each with where it is. One that stands for itself has a place of its own, whatever its case. */
function letters(text: string, matchCase: boolean, at = 0): { letter: string; from: number; to: number }[] {
  let to = at;
  return [...text].map((c) => {
    const from = to;
    to += c.length;
    const plain = KEYS[c] ?? c;
    return { letter: matchCase ? plain : [...plain.toLowerCase()][0]!, from, to };
  });
}

/** Where `query` appears in the document's text, in ProseMirror positions. */
export function findIn(doc: PMNode, query: string, matchCase: boolean): Found[] {
  const needle = letters(query, matchCase).map((l) => l.letter);
  if (needle.length === 0) return [];
  const out: Found[] = [];
  const look = (run: { letter: string; from: number; to: number }[]) => {
    for (let i = 0; i + needle.length <= run.length; ) {
      if (needle.every((n, k) => run[i + k]!.letter === n)) {
        out.push({ from: run[i]!.from, to: run[i + needle.length - 1]!.to });
        i += needle.length;
      } else i += 1;
    }
  };
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    let run: ReturnType<typeof letters> = [];
    node.forEach((child, offset) => {
      if (child.isText) run = run.concat(letters(child.text!, matchCase, pos + 1 + offset));
      else {
        look(run);
        run = [];
      }
    });
    look(run);
    return false;
  });
  return out;
}
