// SPDX-License-Identifier: AGPL-3.0-or-later

/**
 * A block of a table's cells, chosen by dragging over them or with Shift and
 * the arrows. What is between two places in a table is all the cells from one
 * to the other along the rows, which nobody means by it.
 */

import { Fragment, Slice } from 'prosemirror-model';
import type { Node as PMNode, ResolvedPos } from 'prosemirror-model';
import { Selection, SelectionRange, TextSelection } from 'prosemirror-state';

import type { CellBlock } from './model.ts';

interface Spot {
  row: number;
  column: number;
  span: number;
  deep: number;
}
interface Found extends Spot {
  /** Just before the cell. */
  pos: number;
  node: PMNode;
}

const spot = (node: PMNode): Spot => {
  const { row, column, span, deep } = node.attrs as Spot;
  return { row, column, span, deep };
};

/** Just before the cell that a place is in, or null. */
export const cellAround = ($pos: ResolvedPos): number | null => ($pos.parent.type.name === 'cell' ? $pos.before() : null);

/** Just before the table that the cell at `pos` is in. */
const tableOf = (doc: PMNode, pos: number) => doc.resolve(pos).before(-1 + doc.resolve(pos).depth);

function cellsOf(doc: PMNode, table: number): Found[] {
  const all: Found[] = [];
  doc.nodeAt(table)?.descendants((node, at) => {
    if (node.type.name === 'cell') all.push({ ...spot(node), pos: table + 1 + at, node });
    return node.type.name === 'row';
  });
  return all;
}

const covers = (block: CellBlock, c: Spot) => c.row <= block.rows[1] && c.row + c.deep > block.rows[0] && c.column <= block.columns[1] && c.column + c.span > block.columns[0];

/** The block from one cell to another, with all of any merged cell that it reaches. */
function blockOf(all: Found[], ends: Spot[]): CellBlock {
  const round = (some: Spot[]): CellBlock => ({
    rows: [Math.min(...some.map((c) => c.row)), Math.max(...some.map((c) => c.row + c.deep - 1))],
    columns: [Math.min(...some.map((c) => c.column)), Math.max(...some.map((c) => c.column + c.span - 1))],
  });
  let block = round(ends);
  for (;;) {
    const wider = round(all.filter((c) => covers(block, c)));
    if (JSON.stringify(wider) === JSON.stringify(block)) return block;
    block = wider;
  }
}

/** The words of the cell it began in come first, so what knows nothing of blocks acts on those alone. */
export class CellsSelection extends Selection {
  readonly table: number;
  readonly block: CellBlock;
  readonly cells: readonly { pos: number; node: PMNode }[];

  constructor(
    doc: PMNode,
    readonly anchorCell: number,
    readonly headCell: number,
  ) {
    const table = tableOf(doc, anchorCell);
    const all = cellsOf(doc, table);
    const ends = [anchorCell, headCell].map((pos) => all.find((c) => c.pos === pos)!);
    const block = blockOf(all, ends);
    const cells = all.filter((c) => covers(block, c));
    const first = [ends[0]!, ...cells.filter((c) => c !== ends[0])];
    const ranges = first.map((c) => new SelectionRange(doc.resolve(c.pos + 1), doc.resolve(c.pos + 1 + c.node.content.size)));
    super(ranges[0]!.$from, ranges[0]!.$to, ranges);
    this.table = table;
    this.block = block;
    this.cells = cells;
  }

  /** From the cell that one place is in to that of another, when they are two of one table. */
  static between($anchor: ResolvedPos, $head: ResolvedPos): CellsSelection | null {
    const [from, to] = [cellAround($anchor), cellAround($head)];
    if (from === null || to === null || from === to) return null;
    return tableOf($anchor.doc, from) === tableOf($head.doc, to) ? new CellsSelection($anchor.doc, from, to) : null;
  }

  /** The same block of the table that is `nth` in the document, as it is now. */
  static again(doc: PMNode, table: number, block: CellBlock): CellsSelection | null {
    const all = cellsOf(doc, table);
    const at = (row: number, column: number) => all.find((c) => covers({ rows: [row, row], columns: [column, column] }, c));
    const [from, to] = [at(block.rows[0], block.columns[0]), at(block.rows[1], block.columns[1])];
    return from && to && from !== to ? new CellsSelection(doc, from.pos, to.pos) : null;
  }

  /** All of the rows, or of the columns, that `sel` is in, or the whole of its table. */
  static whole(doc: PMNode, sel: Selection, what: 'rows' | 'columns' | 'table'): CellsSelection | null {
    const here = cellAround(sel.$from);
    if (here === null) return null;
    const table = tableOf(doc, here);
    const all = cellsOf(doc, table);
    const block = sel instanceof CellsSelection ? sel.block : blockOf(all, all.filter((c) => c.pos === here));
    const most = blockOf(all, all);
    return CellsSelection.again(doc, table, { rows: what === 'rows' ? block.rows : most.rows, columns: what === 'columns' ? block.columns : most.columns });
  }

  /** With its far end one cell on, or null at the edge of the table. */
  extended(doc: PMNode, key: string): CellsSelection | null {
    const to = cellBeside(doc, this.headCell, key);
    return to === null ? null : new CellsSelection(doc, this.anchorCell, to);
  }

  eq(other: Selection) {
    return other instanceof CellsSelection && other.anchorCell === this.anchorCell && other.headCell === this.headCell;
  }

  map(doc: PMNode, mapping: Parameters<Selection['map']>[1]): Selection {
    return Selection.near(doc.resolve(mapping.map(this.from)));
  }

  override content(): Slice {
    const table = this.$from.node(-2);
    const rows: PMNode[] = [];
    for (let row = this.block.rows[0]; row <= this.block.rows[1]; row += 1) {
      const cells = this.cells.filter((c) => c.node.attrs['row'] === row).map((c) => c.node);
      if (cells.length > 0) rows.push(this.$from.node(-1).type.create(null, cells));
    }
    return new Slice(Fragment.from(table.type.create(table.attrs, rows)), 0, 0);
  }

  toJSON() {
    return { type: 'cells', anchor: this.anchorCell, head: this.headCell };
  }

  static override fromJSON(doc: PMNode, json: { anchor: number; head: number }) {
    return new CellsSelection(doc, json.anchor, json.head);
  }
}
Selection.jsonID('cells', CellsSelection);
CellsSelection.prototype.visible = false;

/** Just before the cell above, below or beside the one at `pos`, or null at the edge of the table. */
export function cellBeside(doc: PMNode, pos: number, key: string): number | null {
  const here = spot(doc.nodeAt(pos)!);
  const row = key === 'ArrowUp' ? here.row - 1 : key === 'ArrowDown' ? here.row + here.deep : here.row;
  const column = key === 'ArrowLeft' ? here.column - 1 : key === 'ArrowRight' ? here.column + here.span : here.column;
  return cellsOf(doc, tableOf(doc, pos)).find((c) => covers({ rows: [row, row], columns: [column, column] }, c))?.pos ?? null;
}

/** The cursor at the start of the block, or at its end. */
export function leaving(doc: PMNode, sel: CellsSelection, back: boolean): Selection {
  const cell = sel.cells.at(back ? 0 : -1)!;
  return TextSelection.create(doc, cell.pos + 1 + (back ? 0 : cell.node.content.size));
}

/** What the cells above the one at `pos` say, from the top and with no headings, and those before it in its row. */
export function saidBeside(doc: PMNode, pos: number): { above: string[]; before: string[] } {
  const here = spot(doc.nodeAt(pos)!);
  const all = cellsOf(doc, tableOf(doc, pos)).filter((c) => c.pos !== pos && !c.node.attrs['header']);
  return {
    above: all.filter((c) => c.row < here.row && c.column <= here.column && c.column + c.span > here.column).map(says),
    before: all.filter((c) => c.column < here.column && c.row <= here.row && c.row + c.deep > here.row).map(says),
  };
}

/** What every cell of the table at `pos` says, by row and column. One that is merged is in the first place it has. */
export function rowsOf(doc: PMNode, pos: number): { rows: string[][]; headed: boolean } {
  const cells = cellsOf(doc, tableOf(doc, pos));
  const rows: string[][] = [];
  for (const c of cells) {
    const row = (rows[c.row] ??= []);
    while (row.length < c.column) row.push('');
    row[c.column] = says(c).trim().replace(/\s+/g, ' ');
  }
  return { rows: Array.from(rows, (r) => Array.from(r ?? [], (c) => c ?? '')), headed: cells.some((c) => c.row === 0 && c.node.attrs['header'] === true) };
}

/** What `cell` says. Live data and the like are one node each, and show what they say. */
const says = (cell: Found) => cell.node.textBetween(0, cell.node.content.size, ' ', (leaf) => String(leaf.attrs['label'] ?? ''));

/**
 * What the last filled cells up to the one at `pos` say, down its column or
 * along its row, and the empty ones that come right after them.
 */
export function onwards(doc: PMNode, pos: number, along: boolean): { table: PMNode; said: string[]; empty: { row: number; column: number }[] } {
  const here = spot(doc.nodeAt(pos)!);
  const table = tableOf(doc, pos);
  // The headings over a column are not of it, and those beside a row are.
  const line = cellsOf(doc, table)
    .filter((c) => c.span === 1 && c.deep === 1 && (along ? c.row === here.row : c.column === here.column && !c.node.attrs['header']))
    .sort((a, b) => a.row - b.row || a.column - b.column);
  const words = line.map((c) => says(c).trim());
  const at = (c: Found) => (along ? c.column : c.row);
  let last = line.findLastIndex((c, i) => at(c) <= (along ? here.column : here.row) && words[i] !== '');
  const beside = (i: number) => i > 0 && at(line[i]!) === at(line[i - 1]!) + 1;
  let first = last;
  while (beside(first) && words[first - 1] !== '') first -= 1;
  const said = last < 0 ? [] : words.slice(first, last + 1);
  const empty: { row: number; column: number }[] = [];
  while (last >= 0 && last + 1 < line.length && beside(last + 1) && words[last + 1] === '') {
    last += 1;
    empty.push({ row: line[last]!.row, column: line[last]!.column });
  }
  return { table: doc.nodeAt(table)!, said, empty };
}

/** The cells of the column of the one at `pos` that are not headings or merged, with what the two before each say. */
export function columnOf(doc: PMNode, pos: number): { table: PMNode; column: number; rows: { row: number; said: string; before: [string, string] }[] } {
  const { column } = spot(doc.nodeAt(pos)!);
  const table = tableOf(doc, pos);
  const single = cellsOf(doc, table).filter((c) => c.span === 1 && c.deep === 1 && !c.node.attrs['header']);
  const at = (row: number, column: number) => single.find((c) => c.row === row && c.column === column);
  const rows = single.flatMap((c) => {
    const before = [at(c.row, column - 2), at(c.row, column - 1)];
    return c.column === column && before[0] && before[1] ? [{ row: c.row, said: says(c), before: [says(before[0]), says(before[1])] as [string, string] }] : [];
  });
  return { table: doc.nodeAt(table)!, column, rows };
}
