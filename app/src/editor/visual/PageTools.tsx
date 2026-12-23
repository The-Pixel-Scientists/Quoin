// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A table of contents and a page break (issue #199): adding the first from
// the Insert bar, and changing or taking out either from the writing.

import { useState } from 'react';
import type { ReactNode } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { Edit, NextPage, Piece } from './model.ts';

const DEPTHS = ['Heading 1 only', 'Down to heading 2', 'Down to heading 3', 'Down to heading 4', 'Down to heading 5', 'Down to heading 6'];
const PAGES: readonly { next: NextPage; title: string }[] = [
  { next: 'any', title: 'The next page' },
  { next: 'odd', title: 'The next right-hand page' },
  { next: 'even', title: 'The next left-hand page' },
];
const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

interface Props<P extends Piece | null> {
  piece: P;
  refused: string | null;
  send: (edit: Edit) => Promise<void>;
  onClose: () => void;
}

/** The dialog to change a page break or a table of contents, or to add one of those at `at`. Drawn only while it is open. */
export function PieceDialog({ piece, at, ...rest }: Props<Piece | null> & { at: number }) {
  return piece?.name === 'pagebreak' ? <PageBreakForm piece={piece} {...rest} /> : <ContentsForm piece={piece} at={at} {...rest} />;
}

function Frame({ title, description, done, by, piece, refused, send, onClose, children }: { title: string; description?: string; done: string; by: Edit; children: ReactNode } & Props<Piece | null>) {
  const byHand = piece?.plain === false;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={title}
      description={description}
      actions={
        <>
          {piece && (
            <Button className="mr-auto" onClick={() => void send({ op: 'removePiece', block: piece.block })}>
              Remove
            </Button>
          )}
          <Button onClick={onClose}>Cancel</Button>
          {!byHand && (
            <Button variant="primary" onClick={() => void send(by)}>
              {done}
            </Button>
          )}
        </>
      }
    >
      {byHand ? <p className="text-sm text-muted">This one has settings written by hand in Typst. Change them in the Typst view.</p> : children}
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}

function ContentsForm({ at, ...rest }: Props<Extract<Piece, { name: 'outline' }> | null> & { at: number }) {
  const { piece } = rest;
  const [titled, setTitled] = useState(piece?.title !== '');
  const [title, setTitle] = useState(piece?.title ?? '');
  const [depth, setDepth] = useState(piece?.depth ?? null);
  const words = titled ? title.trim() || undefined : '';
  const what = { ...(words === undefined ? {} : { title: words }), ...(depth === null ? {} : { depth }) };
  const by: Edit = piece ? { op: 'setContents', block: piece.block, ...what } : { op: 'insertContents', at, ...what };
  return (
    <Frame {...rest} title={piece ? 'Table of contents' : 'Add a table of contents'} description="It lists the document’s headings with their page numbers, and keeps up as they change." done={piece ? 'Save' : 'Add contents'} by={by}>
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={titled} onChange={(e) => setTitled(e.target.checked)} className="size-4 accent-(--color-accent)" />
        Show a title above it
      </label>
      {titled && (
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Title
          <span className="font-normal text-muted">Left empty, it says “Contents” in the document’s language.</span>
          <input
            data-autofocus
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
              e.preventDefault();
              void rest.send(by);
            }}
            className={field}
          />
        </label>
      )}
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Headings to list
        <select value={depth ?? ''} onChange={(e) => setDepth(e.target.value === '' ? null : Number(e.target.value))} className={field}>
          <option value="">All of them</option>
          {DEPTHS.map((name, i) => (
            <option key={name} value={i + 1}>
              {name}
            </option>
          ))}
        </select>
      </label>
    </Frame>
  );
}

function PageBreakForm(rest: Props<Extract<Piece, { name: 'pagebreak' }>>) {
  const { piece } = rest;
  const [next, setNext] = useState(piece.next);
  return (
    <Frame {...rest} title="Page break" done="Save" by={{ op: 'setPageBreak', block: piece.block, next }}>
      <fieldset className="flex flex-col gap-2 text-sm">
        <legend className="mb-1.5 font-semibold">What follows starts on</legend>
        {PAGES.map((p) => (
          <label key={p.next} className="flex items-center gap-2">
            <input type="radio" name="next-page" {...(next === p.next ? { 'data-autofocus': true } : {})} checked={next === p.next} onChange={() => setNext(p.next)} className="size-4 accent-(--color-accent)" />
            {p.title}
          </label>
        ))}
      </fieldset>
      <p className="text-sm text-muted">A page is left blank where one is needed to get there.</p>
    </Frame>
  );
}
