// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Controls for figures and tables in the visual editor (issue #18): the
// alt text dialog every picture asks for, and the table controls that
// show while the cursor is in a cell. Each sends one edit to the shell,
// which writes the Typst; nothing here touches the source itself.

import { useEffect, useState, type ReactNode } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { onEnter } from '../../ui/onEnter.ts';
import { ToolRow, type Tool } from '../../ui/ToolRow.tsx';
import { isWide, widthsOf } from './columns.ts';
import type { CellBlock, CellsChange, CellPlace, Edit, FramePlace, Picture, Side, Stands, TableChange } from './model.ts';

/** The sizes there are to choose from, as shares of the width of the text. */
const SIZES = [
  ['', 'Its own size, or the width of the text'],
  ['25%', 'A quarter of the width of the text'],
  ['50%', 'Half the width of the text'],
  ['75%', 'Three quarters of the width of the text'],
  ['100%', 'The whole width of the text'],
] as const;
const SIDES = [
  ['left', 'Left'],
  ['middle', 'Middle'],
  ['right', 'Right'],
] as const;
const EXACT = 'exact';
const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

/** The centimetres of `6.5cm`, or null for another width. */
const centimetres = (width: string) => /^(\d+(?:\.\d+)?)cm$/.exec(width)?.[1] ?? null;

/** A picture's alt text, and how large it is and where it goes (issue #276). */
export function ChangePictureDialog({ picture, at = 'alt', apply, onClose }: { picture: Picture | null; at?: 'alt' | 'size' | undefined; apply: (edit: Edit) => Promise<string | null>; onClose: () => void }) {
  const [text, setText] = useState('');
  const [size, setSize] = useState('');
  const [exact, setExact] = useState('');
  const [stands, setStands] = useState<Stands>('middle');
  const [across, setAcross] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  const look = picture?.look;
  useEffect(() => {
    const width = picture?.look?.width ?? '';
    const cm = centimetres(width);
    setText(picture?.alt ?? '');
    setSize(cm === null ? width : EXACT);
    setExact(cm ?? '');
    setStands(picture?.look?.stands ?? 'middle');
    setAcross(picture?.look?.across ?? false);
    setRefused(null);
  }, [picture]);

  /** One of its own size grows to go across them all, and back. */
  const over = (on: boolean) => {
    setAcross(on);
    if (on && size === '') setSize('100%');
    if (!on && size === '100%' && !look?.width) setSize('');
  };

  const width = size === EXACT ? `${Number(exact.trim().replace(',', '.'))}cm` : size;
  const wrong = size === EXACT && !(Number(exact.trim().replace(',', '.')) > 0) ? 'Give the width in centimetres, such as 6.5.' : null;
  const words = text.trim();
  const edit: Edit | null = picture && {
    op: 'setPicture',
    from: picture.call.start,
    to: picture.call.end,
    ...(words !== '' && words !== picture.alt ? { alt: words } : {}),
    ...(look && width !== (look.width ?? '') ? { width } : {}),
    ...(look && !across && stands !== look.stands ? { stands } : {}),
    ...(look && across !== (look.across ?? false) ? { across } : {}),
  };
  const changes = edit !== null && Object.keys(edit).length > 3;
  // A chart's words go on the figure around it.
  const chart = picture !== null && !look;
  const save = async () => {
    if (!picture || !edit || wrong || (chart ? words === '' : !changes)) return;
    const why = await apply(chart ? { op: 'setText', from: picture.call.start, to: picture.call.end, name: 'alt', text: words } : edit);
    if (why) setRefused(why);
    else onClose();
  };
  const name = picture?.path.replace(/^\//, '') ?? 'the picture';
  return (
    <Dialog
      open={picture !== null}
      onOpenChange={(open) => !open && onClose()}
      title={at === 'size' ? 'Size of the picture' : picture?.alt ? 'Change alt text' : 'Add alt text'}
      description={at === 'size' ? name : `Say what ${name} shows, for readers who cannot see it. A sentence or two is plenty.${picture?.altFrom ? ' These words are from the figures and change with them. If you write your own, they stay as you write them.' : ''}`}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void save()} disabled={chart ? words === '' : !changes || wrong !== null}>
            {at === 'size' ? 'Save' : 'Save alt text'}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <div className="flex flex-col gap-1.5 text-sm">
          <label htmlFor="picture-alt" className="font-semibold">
            Alt text
          </label>
          <textarea
            id="picture-alt"
            data-autofocus={at === 'alt' ? true : undefined}
            value={text}
            rows={3}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                void save();
              }
            }}
            className={field}
          />
        </div>
        {look && !look.beside && (
          <>
            <div className="flex flex-wrap items-end gap-3 text-sm font-semibold">
              <label className="flex flex-1 flex-col gap-1.5">
                Size
                <select data-autofocus={at === 'size' ? true : undefined} value={size} onChange={(e) => setSize(e.target.value)} className={field}>
                  {SIZES.map(([value, label]) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                  {size !== EXACT && !SIZES.some(([value]) => value === size) && <option value={size}>{`As it is now (${size})`}</option>}
                  <option value={EXACT}>An exact width</option>
                </select>
              </label>
              {size === EXACT && (
                <label className="flex w-40 flex-col gap-1.5">
                  Width in centimetres
                  <input inputMode="decimal" value={exact} onChange={(e) => setExact(e.target.value)} aria-describedby={wrong ? 'picture-wrong' : undefined} className={field} />
                </label>
              )}
            </div>
            {wrong && (
              <p id="picture-wrong" className="text-sm text-muted">
                {wrong}
              </p>
            )}
            {look.across !== undefined && (
              <div className="text-sm">
                <label className="flex min-h-control items-center gap-2 font-semibold">
                  <input type="checkbox" checked={across} onChange={(e) => over(e.target.checked)} aria-describedby="picture-across" />
                  Run across all the columns
                </label>
                <p id="picture-across" className="text-muted">
                  It goes to the top or the foot of a page, and its size is a share of the whole page of text.
                </p>
              </div>
            )}
            {across || look.onLine ? null : look.fixed ? (
              <p className="text-sm text-muted">A picture with a caption stands in the middle, over its words.</p>
            ) : (
              <fieldset className="flex flex-wrap items-center gap-x-5 text-sm">
                <legend className="font-semibold">Where it goes when it is narrower than the text</legend>
                {SIDES.map(([value, label]) => (
                  <label key={value} className="flex min-h-control items-center gap-2">
                    <input type="radio" name="stands" checked={stands === value} onChange={() => setStands(value)} />
                    {label}
                  </label>
                ))}
              </fieldset>
            )}
          </>
        )}
        {refused && (
          <p role="alert" className="text-sm text-danger">
            {refused}
          </p>
        )}
      </div>
    </Dialog>
  );
}

/** The caption of a picture among words, such as in a step (issue #420). Any other has its caption on the page. */
export function CaptionDialog({ picture, apply, onClose }: { picture: Picture | null; apply: (edit: Edit) => Promise<string | null>; onClose: () => void }) {
  const [words, setWords] = useState('');
  const [refused, setRefused] = useState<string | null>(null);
  const was = picture?.caption ?? '';
  useEffect(() => {
    setWords(picture?.caption ?? '');
    setRefused(null);
  }, [picture]);
  const text = words.trim();
  const save = async () => {
    if (!picture || text === was) return;
    const why = await apply({ op: 'setCaption', from: picture.call.start, to: picture.call.end, text });
    if (why) setRefused(why);
    else onClose();
  };
  return (
    <Dialog
      open={picture !== null}
      onOpenChange={(open) => !open && onClose()}
      title={was ? 'Change caption' : 'Add a caption'}
      description={was ? 'It stands under the picture, with its number. Leave it empty to take it off.' : 'It stands under the picture, with a number.'}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void save()} disabled={text === was}>
            Save caption
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Caption
        <input data-autofocus value={words} onChange={(e) => setWords(e.target.value)} onKeyDown={onEnter(() => void save())} className={field} />
      </label>
      {refused && (
        <p role="alert" className="mt-3 text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}

/** Writes the sum of a column in the cell the cursor is in (issue #426). */
export const ADD_UP = 'Add up the numbers above';
/** Quantity times price, for every row (issue #466). */
export const MULTIPLY = 'Multiply the two columns before it';
/** Makes a paragraph of each row, with tabs between its cells (issue #440). */
export const TO_LINES = 'Turn the table into lines';
/** The other way round (issue #468). */
export const TURN = 'Swap rows and columns';

/** What can be done to the table the cursor is in, by name, and what cannot just there. */
export function tableChanges({ row, column, span, deep, part, rows, columns, widths, hasHeader }: CellPlace, fromRight = false): { id: TableChange; name: string; words: string; not?: boolean }[] {
  const last = column + span >= columns;
  const now = widthsOf({ widths, columns });
  return [
    { id: 'rowBelow', name: 'Add row below', words: 'insert new' },
    { id: 'columnAfter', name: 'Add column after', words: 'insert new right' },
    { id: 'mergeRight', name: 'Merge with next cell', words: 'cells join span', not: last },
    { id: 'split', name: 'Split cell', words: 'unmerge separate', not: span < 2 && deep < 2 },
    { id: 'header', name: 'Header row', words: hasHeader ? 'take off heading top' : 'heading top repeat freeze on every page' },
    { id: 'rowAbove', name: 'Add row above', words: 'insert new' },
    { id: 'copyRow', name: 'Copy the row under it', words: 'duplicate repeat same again', not: part.name !== 'body' || deep > 1 },
    { id: 'rowUp', name: 'Move row up', words: 'order', not: row === part.from },
    { id: 'rowDown', name: 'Move row down', words: 'order', not: row + 1 >= part.to },
    { id: 'deleteRow', name: 'Delete row', words: 'remove', not: rows < 2 },
    { id: 'columnBefore', name: 'Add column before', words: 'insert new left' },
    { id: 'columnLeft', name: fromRight ? 'Move column right' : 'Move column left', words: 'order', not: column === 0 },
    { id: 'columnRight', name: fromRight ? 'Move column left' : 'Move column right', words: 'order', not: last },
    { id: 'sortUp', name: 'Sort rows by it, A to Z', words: 'order column ascending numbers' },
    { id: 'sortDown', name: 'Sort rows by it, Z to A', words: 'order column descending numbers' },
    { id: 'deleteColumn', name: 'Delete column', words: 'remove', not: columns < 2 },
    { id: 'wide', name: 'Table as wide as the text', words: 'full width of the page autofit window stretch even columns wider', not: isWide(now) },
    { id: 'suit', name: 'Columns to suit their words', words: 'autofit automatic width balance best contents table wider narrower', not: columns < 2 },
    { id: 'even', name: 'Columns all the same width', words: 'distribute columns evenly equal same width', not: columns < 2 || (now.every((w) => w === now[0]) && now[0] !== 'auto') },
    { id: 'fit', name: 'Table as wide as its words', words: 'autofit contents fit narrow shrink columns width', not: now.every((w) => w === 'auto') },
    { id: 'mergeDown', name: 'Merge with cell below', words: 'cells join span', not: row + deep >= part.to },
  ];
}

/** What can be done to a block of cells, with what other programs call it. `not` is for what they are in the way of. */
export function cellsChanges({ rows, columns, part }: CellPlace, block: CellBlock): { id: CellsChange; name: string; words: string; not?: boolean }[] {
  const [deep, wide] = [block.rows, block.columns].map(([first, last]) => last! - first! + 1) as [number, number];
  const some = (n: number, what: string) => (n > 1 ? `${n} ${what}s` : what);
  return [
    { id: 'rowsBelow', name: `Add ${some(deep, 'row')} below`, words: 'insert new' },
    { id: 'columnsAfter', name: `Add ${some(wide, 'column')} after`, words: 'insert new right' },
    { id: 'merge', name: 'Merge the cells', words: 'join span combine', not: block.rows[0] < part.from || block.rows[1] >= part.to },
    { id: 'clear', name: 'Empty the cells', words: 'clear delete contents words' },
    { id: 'deleteRows', name: `Delete ${some(deep, 'row')}`, words: 'remove', not: deep >= rows },
    { id: 'deleteColumns', name: `Delete ${some(wide, 'column')}`, words: 'remove', not: wide >= columns },
    { id: 'rowsAbove', name: `Add ${some(deep, 'row')} above`, words: 'insert new' },
    { id: 'columnsBefore', name: `Add ${some(wide, 'column')} before`, words: 'insert new left' },
  ];
}

/** What turns the words of a cell on their side, or back (issue #542). */
export const turnChanges = ({ turned }: CellPlace): { id: CellsChange; name: string; words: string }[] => [
  ...(turned === 'up' ? [] : [{ id: 'turnUp' as const, name: 'Turn the words on their side', words: 'text direction rotate vertical sideways upwards narrow column heading 90 degrees' }]),
  ...(turned === 'down' ? [] : [{ id: 'turnDown' as const, name: 'Turn the words to read downwards', words: 'text direction rotate vertical sideways narrow column heading 90 degrees' }]),
  ...(turned ? [{ id: 'upright' as const, name: 'Put the words upright', words: 'text direction rotate back horizontal straight level' }] : []),
];

/** The cell alone, as a block of them. */
export const alone = ({ row, column, span, deep }: CellPlace): CellBlock => ({ rows: [row, row + deep - 1], columns: [column, column + span - 1] });

/** The button that asks for a colour behind the cells. */
const behindTool = (cell: CellPlace, ask: (what: 'behind') => void): Tool => ({
  id: 'behind',
  group: 'Cells',
  fold: 4,
  node: (
    <Button variant="quiet" aria-pressed={cell.behind !== null} onClick={() => ask('behind')}>
      Colour behind
    </Button>
  ),
});

/** The buttons that turn the words. */
const turnTools = (cell: CellPlace, go: (change: CellsChange) => void): Tool[] =>
  turnChanges(cell).map(({ id, name }) => ({
    id,
    group: 'Cells',
    fold: Infinity,
    node: (
      <Button variant="quiet" onClick={() => go(id)}>
        {name}
      </Button>
    ),
  }));

/** Controls for the cells that are selected, when they are more than one. */
export function CellsTools({ cell, block, apply, ask }: { cell: CellPlace; block: CellBlock; apply: (edit: Edit) => void; ask: (what: 'lines' | 'behind') => void }) {
  const go = (change: CellsChange) => apply({ op: 'changeCells', from: cell.table.start, to: cell.table.end, block, change });
  const side = (id: CellsChange, name: string): Tool => ({
    id,
    fold: 1,
    group: 'Columns',
    node: (
      <Button variant="quiet" onClick={() => go(id)} title={`Has the words of ${block.columns[0] === block.columns[1] ? 'this column' : 'these columns'} stand ${name === 'Centre' ? 'in the middle' : `on the ${name.toLowerCase()}`}`}>
        {name}
      </Button>
    ),
  });
  const later: CellsChange[] = ['rowsAbove', 'columnsBefore'];
  const tools = cellsChanges(cell, block).map(({ id, name, not }): Tool => ({
    id,
    ...(later.includes(id) && { fold: Infinity, group: id === 'rowsAbove' ? 'Rows' : 'Columns' }),
    node: (
      <Button variant="quiet" onClick={() => go(id)} disabled={not === true}>
        {name}
      </Button>
    ),
  }));
  tools.push(...turnTools(cell, go));
  tools.splice(4, 0, side('alignLeft', 'Left'), side('alignCentre', 'Centre'), side('alignRight', 'Right'), behindTool(cell, ask));
  return <ToolRow label="Cells" more="More for the cells" bare tools={tools} />;
}

/** Row and column controls for the table the cursor is in. */
export function TableTools({ cell, fromRight = false, apply, addUp, multiply, ask }: { cell: CellPlace; /** The first column is at the right. */ fromRight?: boolean; apply: (edit: Edit) => void; addUp: () => void; multiply: () => void; ask: (what: 'lines' | 'behind' | 'widths') => void }) {
  const t = { from: cell.table.start, to: cell.table.end };
  const { row, column } = cell;
  const changes = new Map(tableChanges(cell, fromRight).map((c) => [c.id, c]));
  const go = (change: TableChange) => apply({ op: 'changeTable', ...t, row, column, change });
  const tool = (id: TableChange): ReactNode => (
    <Button variant="quiet" onClick={() => go(id)} disabled={changes.get(id)?.not === true}>
      {changes.get(id)?.name}
    </Button>
  );
  const under = (group: string, id: TableChange): Tool => ({ id, group, fold: Infinity, node: tool(id) });
  const side = (id: TableChange, name: string, is: Side): Tool => ({
    id,
    fold: 1,
    group: 'Columns',
    node: (
      <Button variant="quiet" aria-pressed={cell.side === is} onClick={() => go(id)} title={`Has the words of this column stand ${name === 'Centre' ? 'in the middle' : `on the ${name.toLowerCase()}`}`}>
        {name}
      </Button>
    ),
  });
  const tools: Tool[] = [
    { id: 'rowBelow', node: tool('rowBelow') },
    { id: 'columnAfter', node: tool('columnAfter') },
    { id: 'mergeRight', fold: 2, group: 'Cells', node: tool('mergeRight') },
    ...(changes.get('split')?.not ? [] : [{ id: 'split', fold: 3, group: 'Cells', node: tool('split') }]),
    side('alignLeft', 'Left', 'left'),
    side('alignCentre', 'Centre', 'center'),
    side('alignRight', 'Right', 'right'),
    {
      id: 'header',
      fold: 4,
      group: 'Rows',
      node: (
        <Button variant="quiet" aria-pressed={cell.hasHeader} onClick={() => go('header')}>
          Header row
        </Button>
      ),
    },
    under('Rows', 'rowAbove'),
    under('Rows', 'copyRow'),
    under('Rows', 'rowUp'),
    under('Rows', 'rowDown'),
    under('Rows', 'deleteRow'),
    under('Columns', 'columnBefore'),
    under('Columns', 'columnLeft'),
    under('Columns', 'columnRight'),
    under('Columns', 'sortUp'),
    under('Columns', 'sortDown'),
    {
      id: 'widths',
      group: 'Columns',
      fold: Infinity,
      node: (
        <Button variant="quiet" onClick={() => ask('widths')}>
          Column widths
        </Button>
      ),
    },
    under('Columns', 'suit'),
    under('Columns', 'even'),
    under('Columns', 'wide'),
    under('Columns', 'fit'),
    under('Columns', 'deleteColumn'),
    under('Cells', 'mergeDown'),
    ...turnTools(cell, (change) => apply({ op: 'changeCells', ...t, block: alone(cell), change })),
    {
      id: 'addUp',
      group: 'Cells',
      fold: Infinity,
      node: (
        <Button variant="quiet" onClick={addUp}>
          {ADD_UP}
        </Button>
      ),
    },
    {
      id: 'multiply',
      group: 'Cells',
      fold: Infinity,
      node: (
        <Button variant="quiet" onClick={multiply} disabled={cell.column < 2}>
          {MULTIPLY}
        </Button>
      ),
    },
    behindTool(cell, ask),
    {
      id: 'lines',
      group: 'Table',
      fold: 4,
      node: (
        <Button variant="quiet" onClick={() => ask('lines')}>
          Lines and shading
        </Button>
      ),
    },
    ...(cell.bare
      ? [
          {
            id: 'caption',
            group: 'Table',
            fold: 6,
            node: (
              <Button variant="quiet" onClick={() => apply({ op: 'addCaption', ...t })} title="Words over or under the table, with a number that the text can point at">
                Add a caption
              </Button>
            ),
          },
        ]
      : []),
    ...(cell.across === undefined
      ? []
      : [
          {
            id: 'across',
            group: 'Table',
            fold: 5,
            node: (
              <Button variant="quiet" aria-pressed={cell.across} onClick={() => apply({ op: 'setAcross', ...t, across: !cell.across })} title="Runs the table across all the columns, at the top or the foot of a page">
                Across all columns
              </Button>
            ),
          },
        ]),
    {
      id: 'turn',
      group: 'Table',
      fold: Infinity,
      node: (
        <Button variant="quiet" onClick={() => apply({ op: 'turnTable', ...t, row: cell.row, column: cell.column })} title="Each row becomes a column, and each column a row">
          {TURN}
        </Button>
      ),
    },
    {
      id: 'toLines',
      group: 'Table',
      fold: Infinity,
      node: (
        <Button variant="quiet" onClick={() => apply({ op: 'tableToLines', ...t })} title="A paragraph for each row, with tabs between its cells">
          {TO_LINES}
        </Button>
      ),
    },
    {
      id: 'delete',
      group: 'Table',
      fold: Infinity,
      node: (
        <Button variant="quiet" onClick={() => apply({ op: 'removePiece', block: cell.block })}>
          Delete table
        </Button>
      ),
    },
  ];
  return <ToolRow label="Table" more="More for the table" bare tools={tools} />;
}

/** Settings each layout call commonly takes, with what to call them (issue #58). */
const FRAME_SETTINGS: Record<string, { name: string; label: string; hint: string }[]> = {
  block: [
    { name: 'fill', label: 'Background', hint: 'A colour, such as luma(230) or blue' },
    { name: 'inset', label: 'Space inside', hint: 'A length, such as 8pt or 1em' },
    { name: 'stroke', label: 'Border', hint: 'Such as 1pt or 0.5pt + gray' },
    { name: 'radius', label: 'Rounded corners', hint: 'A length, such as 4pt' },
    { name: 'width', label: 'Width', hint: 'A length or share, such as 100% or 8cm' },
  ],
  box: [
    { name: 'fill', label: 'Background', hint: 'A colour, such as luma(230)' },
    { name: 'inset', label: 'Space inside', hint: 'A length, such as 2pt' },
    { name: 'stroke', label: 'Border', hint: 'Such as 1pt' },
  ],
  grid: [
    { name: 'columns', label: 'Columns', hint: 'A count, such as 2, or widths, such as (1fr, 2fr)' },
    { name: 'gutter', label: 'Gap', hint: 'A length, such as 1em' },
  ],
  columns: [{ name: 'gutter', label: 'Gap', hint: 'A length, such as 4%' }],
  place: [{ name: 'dx', label: 'Move across', hint: 'A length, such as 1cm' }, { name: 'dy', label: 'Move down', hint: 'A length, such as 1cm' }],
  stack: [{ name: 'spacing', label: 'Spacing', hint: 'A length, such as 1em' }],
  pad: [
    { name: 'x', label: 'Left and right', hint: 'A length, such as 1em' },
    { name: 'y', label: 'Top and bottom', hint: 'A length, such as 1em' },
  ],
  align: [],
  frame: [
    { name: 'x', label: 'Across', hint: 'From the page’s left edge, such as 20mm' },
    { name: 'y', label: 'Down', hint: 'From the page’s top edge, such as 35mm' },
    { name: 'width', label: 'Width', hint: 'A length, such as 60mm' },
    { name: 'height', label: 'Height', hint: 'A length, such as 40mm' },
    { name: 'rotate', label: 'Turn', hint: 'An angle, such as 5deg' },
  ],
};

/** The frame's settings, as a dialog: each sends one edit, and the shell checks it. */
export function FrameTools({ frame, apply }: { frame: FramePlace; apply: (edit: Edit) => Promise<string | null> }) {
  const [open, setOpen] = useState(false);
  const [values, setValues] = useState<Record<string, string>>({});
  const [refused, setRefused] = useState<string | null>(null);
  const known = FRAME_SETTINGS[frame.callee] ?? [];
  const rows = [...known.map((k) => ({ ...k, setting: frame.settings.find((s) => s.name === k.name) })), ...frame.settings.filter((s) => !known.some((k) => k.name === s.name)).map((s) => ({ name: s.name, label: s.name, hint: '', setting: s }))];
  const start = () => {
    setValues(Object.fromEntries(rows.map((r) => [r.name, r.setting?.source ?? ''])));
    setRefused(null);
    setOpen(true);
  };
  const save = async () => {
    for (const r of rows) {
      const now = values[r.name]?.trim() ?? '';
      if (r.setting?.source === null || now === (r.setting?.source ?? '') || now === '') continue;
      const why = await apply({ op: 'setArg', from: frame.call.start, to: frame.call.end, name: r.name, value: now });
      if (why) {
        setRefused(`${r.label}: ${why}`);
        return;
      }
    }
    setOpen(false);
  };
  return (
    <div role="group" aria-label="Frame" className="flex flex-wrap items-center gap-1.5">
      <Button onClick={start}>Frame settings</Button>
      <Dialog
        open={open}
        onOpenChange={(o) => !o && setOpen(false)}
        title="Frame settings"
        description="Values are written as Typst. Leave one empty to keep it as it is."
        actions={
          <>
            <Button onClick={() => setOpen(false)}>Cancel</Button>
            <Button variant="primary" onClick={() => void save()}>
              Save settings
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          {rows.map((r) => (
            <label key={r.name} className="flex flex-col gap-1 text-sm font-semibold">
              {r.label}
              <input
                value={r.setting?.source === null ? 'Typst the editor leaves alone' : (values[r.name] ?? '')}
                disabled={r.setting?.source === null}
                placeholder={r.hint || undefined}
                onChange={(e) => setValues({ ...values, [r.name]: e.target.value })}
                className="rounded-md border border-divider bg-surface px-2.5 py-1.5 font-mono font-normal disabled:opacity-60"
              />
            </label>
          ))}
          {rows.length === 0 && <p className="text-sm text-muted">This frame has no settings to change here.</p>}
          {refused && (
            <p role="alert" className="text-sm text-danger">
              {refused}
            </p>
          )}
        </div>
      </Dialog>
    </div>
  );
}

/** Who or what the quotation the cursor is in comes from (issue #198). `from` is null where that is more than words. */
export function QuoteTools({ from, block, apply }: { from: string | null; block: number; apply: (edit: Edit) => Promise<string | null> }) {
  const [open, setOpen] = useState(false);
  const [words, setWords] = useState('');
  const [refused, setRefused] = useState<string | null>(null);
  // The bar goes when the cursor leaves the quotation, so the block is the one it opened on.
  const save = async () => {
    const why = words.trim() === from ? null : await apply({ op: 'setQuotationSource', block, words: words.trim() });
    setRefused(why);
    if (!why) setOpen(false);
  };
  return (
    <div role="group" aria-label="Quotation" className="flex flex-wrap items-center gap-1.5">
      <Button
        disabled={from === null}
        title={from === null ? 'Who this is from is more than words, so change it in its Typst.' : undefined}
        onClick={() => {
          setWords(from ?? '');
          setRefused(null);
          setOpen(true);
        }}
      >
        {from === '' ? 'Say who it is from' : 'Change who it is from'}
      </Button>
      <Dialog
        open={open}
        onOpenChange={(o) => !o && setOpen(false)}
        title="Who the quotation is from"
        description="A person, a book or a speech. It prints under the quotation, after a dash."
        actions={
          <>
            <Button onClick={() => setOpen(false)}>Cancel</Button>
            <Button variant="primary" onClick={() => void save()}>
              Save
            </Button>
          </>
        }
      >
        <label className="flex flex-col gap-1 text-sm font-semibold">
          From
          <input
            value={words}
            onChange={(e) => setWords(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                e.preventDefault();
                void save();
              }
            }}
            data-autofocus
            className="min-h-control rounded-md border border-divider bg-surface px-2.5 font-normal"
          />
        </label>
        {refused && (
          <p role="alert" className="mt-3 text-sm text-danger">
            {refused}
          </p>
        )}
      </Dialog>
    </div>
  );
}
