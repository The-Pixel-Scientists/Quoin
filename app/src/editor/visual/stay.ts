// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Keeps what is on the page there while typing (issue #238). Every node
// carries its place in the source, and a letter moves the place of all that
// follows it. ProseMirror takes a node with another attribute for another
// node and draws it again, so in a long file each letter cost a redraw of
// the rest of the document. These keep the drawing while a node looks the same.

import { DOMSerializer, Fragment } from 'prosemirror-model';
import type { Node as PMNode } from 'prosemirror-model';
import type { NodeView, NodeViewConstructor } from 'prosemirror-view';

import { drawnEquation } from './model.ts';

/** Attributes that say where a node is, not how it looks. */
const PLACES = new Set(['index', 'from', 'to']);

export const looksTheSame = (a: PMNode, b: PMNode) => a.type === b.type && Object.keys(a.attrs).every((k) => PLACES.has(k) || a.attrs[k] === b.attrs[k]);

const staying: NodeViewConstructor = (node): NodeView => {
  const { dom, contentDOM } = DOMSerializer.renderSpec(document, node.attrs['drawn'] ? drawnEquation(node) : node.type.spec.toDOM!(node));
  let drawn = node;
  const update = (next: PMNode) => {
    if (!looksTheSame(drawn, next)) return false;
    drawn = next;
    return true;
  };
  // A table has other widths while an edge of a column is dragged.
  const ignoreMutation: NodeView['ignoreMutation'] = (m) => m.type === 'attributes' && m.target === dom;
  return contentDOM ? { dom, contentDOM, update, ...(node.type.name === 'table' ? { ignoreMutation } : {}) } : { dom, update };
};

/** Only nodes that draw nothing of their place. */
export const STAYING: Record<string, NodeViewConstructor> = Object.fromEntries(['paragraph', 'heading', 'item', 'fixed', 'piece', 'edge', 'slot', 'figure', 'pictures', 'several', 'table', 'row', 'cell', 'caption', 'frame', 'part', 'chip'].map((name) => [name, staying]));

/** The same size and words, so that a place in one is the same place in the other. */
const readsTheSame = (a: PMNode, b: PMNode) => looksTheSame(a, b) && a.nodeSize === b.nodeSize && a.textContent === b.textContent;

/**
 * `next` with the blocks of `shown` put back wherever they read the same, or
 * null when no block is new or drawn another way. ProseMirror draws again all
 * that follows a block it cannot keep, unless what follows are the very nodes
 * it has. So this is shown first, which draws only the blocks that differ, and
 * then `next`, which only moves the places. Both have the same positions.
 */
export function halfway(shown: PMNode, next: PMNode): PMNode | null {
  const was = shown.childCount;
  const now = next.childCount;
  let same = 0;
  while (same < was && same < now && looksTheSame(shown.child(same), next.child(same))) same++;
  if (same === was && same === now) return null;
  const blocks: PMNode[] = [];
  next.forEach((block, _, i) => {
    // From the first difference on, blocks are paired from the end.
    const at = i < same ? i : was - (now - i);
    const old = at >= (i < same ? 0 : same) ? shown.child(at) : null;
    blocks.push(old && readsTheSame(old, block) ? old : block);
  });
  return next.copy(Fragment.from(blocks));
}
