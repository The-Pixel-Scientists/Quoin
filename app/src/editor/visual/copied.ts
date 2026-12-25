// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What goes on the clipboard. The writing draws a table with boxes of its
// own; another program needs a real one, and a spreadsheet given plain words
// needs a tab between cells and a line for each row.

import { DOMSerializer } from 'prosemirror-model';
import type { DOMOutputSpec, Node as PMNode, Slice } from 'prosemirror-model';

import { chipText, schema } from './model.ts';

const TABLES: Record<string, (node: PMNode) => DOMOutputSpec> = {
  table: () => ['table', ['tbody', 0]],
  row: () => ['tr', 0],
  cell: (node) => {
    const { header, span, deep, side } = node.attrs as { header: boolean; span: number; deep: number; side: string | null };
    const attrs = { ...(span > 1 ? { colspan: String(span) } : {}), ...(deep > 1 ? { rowspan: String(deep) } : {}), ...(side ? { style: `text-align: ${side}` } : {}) };
    return [header ? 'th' : 'td', attrs, 0];
  },
};

export const copiedAs = new DOMSerializer({ ...DOMSerializer.nodesFromSchema(schema), ...TABLES }, DOMSerializer.marksFromSchema(schema));

const leafText = (leaf: PMNode) => (leaf.type.name === 'chip' ? chipText(leaf) : '');

/** The plain words of what is copied. */
export function copiedText(slice: Slice): string {
  let out = '';
  /** What parts the next words from the ones before. */
  let gap = '';
  /** The first column copied, and the one the last cell is in. */
  let edge = Infinity;
  let column = 0;
  slice.content.descendants((node) => {
    if (node.type.name === 'cell') edge = Math.min(edge, node.attrs['column'] as number);
  });
  slice.content.descendants((node, _pos, _parent, index) => {
    if (node.type.name === 'row') {
      out += index > 0 ? '\n' : gap;
      column = edge;
    }
    if (node.isTextblock) {
      if (node.type.name === 'cell') {
        // One for each place that a merged cell covers, too.
        const here = node.attrs['column'] as number;
        out += '\t'.repeat(Math.max(0, here - column));
        column = here;
      } else out += gap;
      gap = '\n\n';
      out += node.textBetween(0, node.content.size, undefined, leafText);
      return false;
    }
    if (node.isText) out += node.text ?? '';
    else if (node.isLeaf) out += leafText(node);
    return true;
  });
  return out;
}
