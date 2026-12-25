// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Keeps what is on the page there while typing (issue #238). Every node
// carries its place in the source, and a letter moves the place of all that
// follows it. ProseMirror takes a node with another attribute for another
// node and draws it again, so in a long file each letter cost a redraw of
// the rest of the document. These keep the drawing while a node looks the same.

import { DOMSerializer } from 'prosemirror-model';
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
  return contentDOM ? { dom, contentDOM, update } : { dom, update };
};

/** Only nodes that draw nothing of their place. */
export const STAYING: Record<string, NodeViewConstructor> = Object.fromEntries(['paragraph', 'heading', 'item', 'fixed', 'piece', 'slot', 'figure', 'pictures', 'several', 'table', 'row', 'cell', 'caption', 'frame', 'part', 'chip'].map((name) => [name, staying]));
