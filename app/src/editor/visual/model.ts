// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The visual editor's model (issue #12). The shell's source mapper sends a
// view of the file: blocks of inline runs, each tied to its byte range in
// the Typst source. This turns that view into a ProseMirror document and
// keeps a map both ways between ProseMirror positions and source bytes, so
// every keystroke can be sent back as an edit at a source offset. The
// ProseMirror document is only ever drawn from the shell's answer; it is
// never edited on its own.

import { Schema } from 'prosemirror-model';
import type { Node as PMNode } from 'prosemirror-model';

export interface SourceRange {
  start: number;
  end: number;
}

export type Mark = 'strong' | 'emph';

export type Inline =
  | { type: 'text'; text: string; range: SourceRange; exact: boolean; marks: Mark[] }
  | { type: 'chip'; label: string; range: SourceRange }
  | { type: 'math'; source: string; block: boolean; range: SourceRange }
  | { type: 'raw'; text: string; lang?: string | null; block: boolean; range: SourceRange }
  | { type: 'ref'; target: string; range: SourceRange }
  | { type: 'label'; name: string; range: SourceRange }
  | { type: 'link'; url: string; range: SourceRange }
  | { type: 'linebreak'; range: SourceRange }
  | { type: 'call'; name: string; range: SourceRange; marks: Mark[] }
  | { type: 'comment'; range: SourceRange };

export type BlockKind =
  | { type: 'paragraph' }
  | { type: 'heading'; level: number }
  | { type: 'list_item' }
  | { type: 'enum_item' }
  | { type: 'term_item' }
  | { type: 'break' }
  | { type: 'comment' }
  | { type: 'locked' };

export interface BlockView {
  index: number;
  kind: BlockKind;
  range: SourceRange;
  depth: number;
  inlines: Inline[];
}

/** What the shell answers: the file's text, its blocks, and where the cursor goes. */
export interface EditorView {
  source: string;
  blocks: BlockView[];
  caret?: number;
}

/** Block kinds the person can choose for a one-line block. */
export type ChosenKind = { type: 'paragraph' } | { type: 'heading'; level: number } | { type: 'listItem' } | { type: 'enumItem' };

/** An edit, at byte offsets in the source, as the shell's `Edit` takes it. */
export type Edit =
  | { op: 'insertText'; at: number; text: string }
  | { op: 'pasteText'; at: number; text: string }
  | { op: 'deleteRange'; from: number; to: number }
  | { op: 'splitBlock'; at: number }
  | { op: 'joinWithNext'; block: number }
  | { op: 'setHeadingLevel'; block: number; level: number }
  | { op: 'setBlockKind'; block: number; kind: ChosenKind }
  | { op: 'makeStrong'; from: number; to: number }
  | { op: 'makeEmph'; from: number; to: number }
  | { op: 'indentItem'; block: number }
  | { op: 'outdentItem'; block: number }
  | { op: 'undo' }
  | { op: 'redo' };

const blockAttrs = { index: { default: 0 }, from: { default: 0 }, to: { default: 0 } };

export const schema = new Schema({
  nodes: {
    doc: { content: 'block+' },
    paragraph: {
      group: 'block',
      content: 'inline*',
      attrs: blockAttrs,
      toDOM: () => ['p', { class: 'q-block q-paragraph' }, 0],
    },
    heading: {
      group: 'block',
      content: 'inline*',
      attrs: { ...blockAttrs, level: { default: 1 } },
      toDOM: (n) => [`h${Math.min(6, n.attrs['level'] as number)}`, { class: 'q-block q-heading' }, 0],
    },
    item: {
      group: 'block',
      content: 'inline*',
      attrs: { ...blockAttrs, depth: { default: 0 }, marker: { default: 'bullet' } },
      toDOM: (n) => ['p', { class: `q-block q-item q-${n.attrs['marker'] as string}`, 'data-depth': String(n.attrs['depth']), style: `margin-left: ${1.5 + 1.5 * (n.attrs['depth'] as number)}em` }, 0],
    },
    fixed: {
      group: 'block',
      atom: true,
      selectable: true,
      attrs: { ...blockAttrs, label: { default: '' }, comment: { default: false } },
      toDOM: (n) => [
        'div',
        { class: n.attrs['comment'] ? 'q-block q-fixed q-comment' : 'q-block q-fixed', contenteditable: 'false', title: 'Typst the visual editor leaves alone. Edit it in the Typst view.' },
        ['span', { class: 'q-chip' }, n.attrs['label'] as string],
      ],
    },
    text: { group: 'inline' },
    chip: {
      group: 'inline',
      inline: true,
      atom: true,
      attrs: { from: { default: 0 }, to: { default: 0 }, label: { default: '' }, kind: { default: 'chip' } },
      toDOM: (n) => ['span', { class: `q-chip q-chip-${n.attrs['kind'] as string}`, contenteditable: 'false' }, n.attrs['label'] as string],
    },
  },
  marks: {
    strong: { toDOM: () => ['strong', 0] },
    emph: { toDOM: () => ['em', 0] },
  },
});

/** One stretch of a block: text that maps byte for byte, or an atom. */
interface Run {
  /** ProseMirror positions. */
  pmFrom: number;
  pmTo: number;
  src: SourceRange;
  /** Text that equals its source, so any offset inside maps straight across. */
  exactText?: string;
}

interface BlockMap {
  index: number;
  kind: BlockKind;
  /** ProseMirror positions of the block's content. */
  pmFrom: number;
  pmTo: number;
  src: SourceRange;
  runs: Run[];
  editable: boolean;
}

export interface Built {
  doc: PMNode;
  blocks: BlockMap[];
}

const encoder = new TextEncoder();
const bytes = (s: string) => encoder.encode(s).length;

function chipLabel(i: Inline): { label: string; kind: string } {
  switch (i.type) {
    case 'chip':
      return { label: i.label, kind: 'chip' };
    case 'math':
      return { label: i.source, kind: 'math' };
    case 'raw':
      return { label: i.text, kind: 'raw' };
    case 'ref':
      return { label: `@${i.target}`, kind: 'ref' };
    case 'label':
      return { label: `<${i.name}>`, kind: 'label' };
    case 'link':
      return { label: i.url, kind: 'link' };
    case 'linebreak':
      return { label: '↵', kind: 'linebreak' };
    case 'call':
      return { label: i.name, kind: 'call' };
    case 'comment':
      return { label: '//', kind: 'comment' };
    case 'text':
      return { label: i.text, kind: 'fixed-text' };
  }
}

/** Builds the ProseMirror document and the position map from the shell's view. */
export function build(view: EditorView): Built {
  const nodes: PMNode[] = [];
  const blocks: BlockMap[] = [];
  let pos = 0;
  for (const b of view.blocks) {
    if (b.kind.type === 'break') continue;
    const attrs = { index: b.index, from: b.range.start, to: b.range.end };
    if (b.kind.type === 'locked' || b.kind.type === 'comment') {
      const first = b.inlines[0];
      const label = first ? chipLabel(first).label : '';
      nodes.push(schema.nodes['fixed']!.create({ ...attrs, label, comment: b.kind.type === 'comment' }));
      blocks.push({ index: b.index, kind: b.kind, pmFrom: pos, pmTo: pos + 1, src: b.range, runs: [], editable: false });
      pos += 1;
      continue;
    }
    const content: PMNode[] = [];
    const runs: Run[] = [];
    let at = pos + 1;
    for (const i of b.inlines) {
      // Spacing that is not plain text (a line end after a call) has nothing to show.
      if (i.type === 'text' && !i.exact && i.text.trim() === '') continue;
      if (i.type === 'text' && i.exact && i.text.length > 0) {
        content.push(schema.text(i.text, i.marks.map((m) => schema.marks[m]!.create())));
        runs.push({ pmFrom: at, pmTo: at + i.text.length, src: i.range, exactText: i.text });
        at += i.text.length;
      } else {
        const { label, kind } = chipLabel(i);
        const marks = i.type === 'text' || i.type === 'call' ? i.marks.map((m) => schema.marks[m]!.create()) : [];
        content.push(schema.nodes['chip']!.create({ from: i.range.start, to: i.range.end, label, kind }, null, marks));
        runs.push({ pmFrom: at, pmTo: at + 1, src: i.range });
        at += 1;
      }
    }
    const type = b.kind.type === 'heading' ? 'heading' : b.kind.type === 'paragraph' ? 'paragraph' : 'item';
    const extra = b.kind.type === 'heading' ? { level: b.kind.level } : type === 'item' ? { depth: b.depth, marker: b.kind.type === 'enum_item' ? 'enum' : b.kind.type === 'term_item' ? 'term' : 'bullet' } : {};
    nodes.push(schema.nodes[type]!.create({ ...attrs, ...extra }, content));
    blocks.push({ index: b.index, kind: b.kind, pmFrom: pos + 1, pmTo: at, src: b.range, runs, editable: true });
    pos = at + 1;
  }
  if (nodes.length === 0) {
    nodes.push(schema.nodes['paragraph']!.create({ index: -1, from: 0, to: 0 }));
    blocks.push({ index: -1, kind: { type: 'paragraph' }, pmFrom: 1, pmTo: 1, src: { start: bytes(view.source), end: bytes(view.source) }, runs: [], editable: true });
  }
  return { doc: schema.nodes['doc']!.create(null, nodes), blocks };
}

/** The block a ProseMirror position is in. */
export function blockAt(built: Built, pm: number): BlockMap | undefined {
  return built.blocks.find((b) => pm >= b.pmFrom && pm <= b.pmTo);
}

/**
 * The source byte offset for a ProseMirror position. Between two runs it
 * takes the end of the one before, so typing carries on the formatting
 * there, as ProseMirror itself does.
 */
export function toSource(built: Built, pm: number): number | undefined {
  const block = blockAt(built, pm);
  if (!block || !block.editable) return undefined;
  if (block.runs.length === 0) return contentStart(block);
  for (let i = block.runs.length - 1; i >= 0; i--) {
    const r = block.runs[i]!;
    if (pm > r.pmTo) return r.src.end;
    if (pm === r.pmTo) return r.src.end;
    if (pm > r.pmFrom) return r.exactText !== undefined ? r.src.start + bytes(r.exactText.slice(0, pm - r.pmFrom)) : r.src.end;
    if (pm === r.pmFrom && i === 0) return r.src.start;
  }
  return block.runs[0]!.src.start;
}

/** Where typing starts in a block with no text: after its marker. */
function contentStart(block: BlockMap): number {
  return block.src.end;
}

/** The ProseMirror position for a source byte offset, the nearest one when it falls inside markup. */
export function toPm(built: Built, src: number): number {
  let best = built.blocks[0]?.pmFrom ?? 1;
  for (const block of built.blocks) {
    if (src < block.src.start) break;
    if (!block.editable) {
      best = block.pmTo;
      continue;
    }
    best = block.pmTo;
    if (src > block.src.end) continue;
    for (const r of block.runs) {
      if (src < r.src.start) return r.pmFrom;
      if (src <= r.src.end) {
        if (r.exactText === undefined) return src === r.src.start ? r.pmFrom : r.pmTo;
        // Walk characters until their bytes reach the offset.
        let b = r.src.start;
        let i = 0;
        for (const ch of r.exactText) {
          if (b >= src) break;
          b += bytes(ch);
          i += ch.length;
        }
        return r.pmFrom + i;
      }
    }
    return block.pmTo;
  }
  return best;
}
