// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Controls for figures and tables in the visual editor (issue #18): the
// alt text dialog every picture asks for, and the table controls that
// show while the cursor is in a cell. Each sends one edit to the shell,
// which writes the Typst; nothing here touches the source itself.

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { CellPlace, Edit, Picture } from './model.ts';

/** Asks for a picture's alt text. Saving empty text is refused: say what the picture shows. */
export function AltTextDialog({ picture, onSave, onClose }: { picture: Picture | null; onSave: (edit: Edit) => void; onClose: () => void }) {
  const [text, setText] = useState('');
  useEffect(() => setText(picture?.alt ?? ''), [picture]);
  const ready = text.trim().length > 0;
  const save = () => {
    if (!picture || !ready) return;
    onSave({ op: 'setText', from: picture.call.start, to: picture.call.end, name: 'alt', text: text.trim() });
    onClose();
  };
  return (
    <Dialog
      open={picture !== null}
      onOpenChange={(open) => !open && onClose()}
      title={picture?.alt ? 'Change alt text' : 'Add alt text'}
      description={`Say what ${picture?.path ?? 'the picture'} shows, for readers who cannot see it. A sentence or two is plenty.`}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={save} disabled={!ready}>
            Save alt text
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Alt text
        <textarea
          data-autofocus
          value={text}
          rows={3}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault();
              save();
            }
          }}
          className="rounded-md border border-divider bg-surface px-2.5 py-2 font-normal"
        />
      </label>
    </Dialog>
  );
}

/** The widths the column dialog offers, as Typst writes them. */
const WIDTHS: { value: string; label: string }[] = [
  { value: 'auto', label: 'Fit its contents' },
  { value: '1fr', label: 'Share the space' },
  { value: '2fr', label: 'Twice the share' },
  { value: '3fr', label: 'Three times the share' },
];

/** The width of each column as written: `columns: 3` means three `auto` columns. */
export function widthsOf(cell: CellPlace): string[] {
  const t = cell.widths?.trim() ?? '';
  if (t.startsWith('(') && t.endsWith(')')) {
    const parts = t
      .slice(1, -1)
      .split(',')
      .map((p) => p.trim())
      .filter((p) => p !== '');
    if (parts.length === cell.columns) return parts;
  }
  return Array.from({ length: cell.columns }, () => 'auto');
}

/** Row and column controls for the table the cursor is in. */
export function TableTools({ cell, apply }: { cell: CellPlace; apply: (edit: Edit) => void }) {
  const [widths, setWidths] = useState<string[] | null>(null);
  const t = { from: cell.table.start, to: cell.table.end };
  const header = cell.row === null;
  // Rows and columns are counted one cell to a slot, so the mapper leaves
  // them alone while any cell spans columns; say so rather than fail.
  const fixed = cell.merged ? 'Split the merged cells first: rows and columns move one cell at a time.' : undefined;
  const place = header ? null : { ...t, row: cell.row!, column: cell.column };
  const lastInRow = cell.column + cell.span >= cell.columns;
  return (
    <div role="toolbar" aria-label="Table" className="flex flex-wrap items-center gap-1.5">
      <Button onClick={() => apply({ op: 'addRow', ...t, after: header ? null : cell.row })} disabled={cell.merged} title={fixed}>
        Add row below
      </Button>
      <Button onClick={() => !header && apply({ op: 'deleteRow', ...t, row: cell.row! })} disabled={header || cell.merged} title={fixed}>
        Delete row
      </Button>
      <Button onClick={() => apply({ op: 'addColumn', ...t, after: cell.column })} disabled={cell.merged} title={fixed}>
        Add column after
      </Button>
      <Button onClick={() => apply({ op: 'deleteColumn', ...t, column: cell.column })} disabled={cell.columns < 2 || cell.merged} title={fixed}>
        Delete column
      </Button>
      <Button aria-pressed={cell.hasHeader} onClick={() => apply({ op: 'setHeader', ...t, on: !cell.hasHeader })}>
        Header row
      </Button>
      <Button onClick={() => place && apply({ op: 'mergeRight', ...place })} disabled={!place || lastInRow}>
        Merge with next cell
      </Button>
      {cell.span > 1 && place && <Button onClick={() => apply({ op: 'splitCell', ...place })}>Split cell</Button>}
      <Button onClick={() => setWidths(widthsOf(cell))}>Column widths</Button>
      <Dialog
        open={widths !== null}
        onOpenChange={(open) => !open && setWidths(null)}
        title="Column widths"
        description="Shared columns split the room left after the ones that fit their contents."
        actions={
          <>
            <Button onClick={() => setWidths(null)}>Cancel</Button>
            <Button
              variant="primary"
              onClick={() => {
                if (widths) apply({ op: 'setArg', ...t, name: 'columns', value: `(${widths.join(', ')})` });
                setWidths(null);
              }}
            >
              Set widths
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          {widths?.map((w, i) => (
            <label key={i} className="flex items-center justify-between gap-4 text-sm">
              <span className="font-semibold">Column {i + 1}</span>
              <select
                value={w}
                onChange={(e) => setWidths(widths.map((x, j) => (j === i ? e.target.value : x)))}
                className="rounded-md border border-divider bg-surface px-2 py-1"
              >
                {!WIDTHS.some((o) => o.value === w) && <option value={w}>As written: {w}</option>}
                {WIDTHS.map((o) => (
                  <option key={o.value} value={o.value}>
                    {o.label}
                  </option>
                ))}
              </select>
            </label>
          ))}
        </div>
      </Dialog>
    </div>
  );
}
