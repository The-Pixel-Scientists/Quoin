// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Insert bar's buttons, by id, and the snippets a workspace preset may
// carry (issue #42). A preset names buttons by id only; an id not listed
// here is skipped with a warning. Snippets are plain text: they are pasted
// as words, never run as Typst.

export const INSERT_BUTTONS: readonly { id: string; title: string }[] = [
  { id: 'underline', title: 'Underline' },
  { id: 'superscript', title: 'Superscript' },
  { id: 'subscript', title: 'Subscript' },
  { id: 'quotation', title: 'Quotation' },
  { id: 'center', title: 'Centre' },
  { id: 'right', title: 'Right' },
  { id: 'picture', title: 'Picture' },
  { id: 'table', title: 'Table' },
  { id: 'contents', title: 'Table of contents' },
  { id: 'index', title: 'Index and glossary' },
  { id: 'pagebreak', title: 'Page break' },
  { id: 'chapter', title: 'Chapter' },
  { id: 'move', title: 'Move up and down' },
  { id: 'footnote', title: 'Footnote' },
  { id: 'reference', title: 'Cross-reference' },
  { id: 'citation', title: 'Citation' },
  { id: 'math', title: 'Equation' },
  { id: 'data', title: 'Data' },
  { id: 'link', title: 'Link' },
  { id: 'symbol', title: 'Special character' },
  { id: 'comment', title: 'Comment' },
  { id: 'name', title: 'Name it' },
  { id: 'snippet', title: 'Snippet' },
  { id: 'styles', title: 'Styles' },
  { id: 'highlight', title: 'Highlight' },
  { id: 'strike', title: 'Strikethrough' },
  { id: 'colour', title: 'Text colour' },
  { id: 'size', title: 'Size of the words' },
];

const IDS = new Set(INSERT_BUTTONS.map((b) => b.id));
export const isInsertButton = (id: string) => IDS.has(id);

/** The known button ids in a list, once each, in the bar's own order. */
export function cleanToolbar(raw: unknown): string[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const want = new Set(raw.filter((v): v is string => typeof v === 'string'));
  return INSERT_BUTTONS.map((b) => b.id).filter((id) => want.has(id));
}

export interface Snippet {
  name: string;
  text: string;
}

/** Longest snippet text kept, so a preset file cannot carry a novel. */
export const SNIPPET_LIMIT = 4000;

export function cleanSnippets(raw: unknown): Snippet[] {
  if (!Array.isArray(raw)) return [];
  const out: Snippet[] = [];
  for (const s of raw) {
    const o = (s ?? {}) as Record<string, unknown>;
    if (typeof o.name === 'string' && o.name.trim() && typeof o.text === 'string' && o.text.length <= SNIPPET_LIMIT) out.push({ name: o.name.trim(), text: o.text });
  }
  return out;
}
