// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The pages of a PDF that go in a document, such as a paper that goes with a
// set of minutes (issue #531): which of them, and whether each has a page of
// its own.

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { onEnter } from '../../ui/onEnter.ts';
import { pagesShort, whatIs } from './model.ts';
import type { Edit, Papers } from './model.ts';
import { suggestName } from './InsertTools.tsx';

/** The most that the shell puts in at once. */
export const MOST_PAPERS = 300;

const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

/** The pages that `words` means, such as `1-3, 5`, in that order, or null where it is no such thing or there is no such page. */
export function pagesIn(words: string, count: number): number[] | null {
  const out: number[] = [];
  const parts = words.split(/[,;]|\band\b/).map((part) => part.trim()).filter((part) => part !== '');
  for (const part of parts) {
    const m = /^(\d{1,5})(?:\s*(?:-|–|to)\s*(\d{1,5}))?$/.exec(part);
    if (!m) return null;
    const [first, last] = [Number(m[1]), Number(m[2] ?? m[1])];
    if (first < 1 || last < 1 || first > count || last > count) return null;
    const step = last < first ? -1 : 1;
    for (let n = first; n !== last + step; n += step) out.push(n);
  }
  return out.length > 0 ? out : null;
}

/** What a file is called, as words: `budget-paper_2.pdf` is Budget paper 2. */
export function nameOf(path: string): string {
  const name = (path.split('/').pop() ?? path).replace(/\.pdf$/i, '').replace(/[-_\s]+/g, ' ').trim();
  return name.charAt(0).toUpperCase() + name.slice(1);
}

interface Props {
  /** The file, for new ones, and where they go. */
  path: string | null;
  at: number;
  /** Those to change, which are block `block`. */
  now?: { block: number } & Papers;
  /** Whether the document has a table of contents. */
  contents: boolean;
  /** The names that cross-references have for other things. */
  taken: readonly string[];
  /** Whether the document is in English, so that a page can be called one. */
  english: boolean;
  /** How wide and high each page of a PDF is. */
  sizesOf: (path: string) => Promise<[number, number][]>;
  refused: string | null;
  send: (edit: Edit) => Promise<unknown>;
  onClose: () => void;
}

/** Drawn only while it is open. */
export function PapersDialog({ path, at, now, contents, taken, english, sizesOf, refused, send, onClose }: Props) {
  const file = now?.path ?? path ?? '';
  const [sizes, setSizes] = useState<[number, number][] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [what, setWhat] = useState(now ? whatIs(now.said) : nameOf(file));
  const [which, setWhich] = useState(now ? pagesShort(now.pages) : '');
  const [own, setOwn] = useState(now?.own ?? true);
  const [listed, setListed] = useState(now ? now.listed !== null : contents);
  useEffect(() => {
    let live = true;
    sizesOf(file).then(
      (all) => {
        if (!live) return;
        setSizes(all);
        setWhich((w) => w || pagesShort(all.map((_, i) => i + 1)));
      },
      (e: unknown) => live && setProblem(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      live = false;
    };
  }, [file, sizesOf]);
  const count = sizes?.length ?? 0;
  const pages = sizes && pagesIn(which, count);
  const many = pages !== null && pages.length > MOST_PAPERS;
  const go = () => {
    if (!sizes || !pages || many) return;
    const wide = [...new Set(pages)].filter((n) => sizes[n - 1]![0] > sizes[n - 1]![1]);
    const said = `${what.trim() || nameOf(file)}, ${english ? 'page ' : ''}`;
    const name = own && listed ? (now?.listed ?? suggestName('heading', what.trim() || nameOf(file), taken)) : null;
    void send({ ...(now ? { op: 'setPapers', block: now.block } : { op: 'insertPapers', at }), path: file, pages, wide, said, own, name });
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={now ? 'Pages of a PDF' : 'Add the pages of a PDF'}
      description={now ? `They are from ${file.replace(/^\//, '')}.` : `The file goes into the document’s folder as ${file.replace(/^\//, '')}.`}
      actions={
        <>
          {now && (
            <Button className="mr-auto" onClick={() => void send({ op: 'removePiece', block: now.block })}>
              Remove
            </Button>
          )}
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={!pages || many} onClick={go}>
            {now ? 'Save' : pages?.length === 1 ? 'Add the page' : 'Add the pages'}
          </Button>
        </>
      }
    >
      {problem ? (
        <p role="alert" className="text-sm text-danger">
          {problem}
        </p>
      ) : (
        <div className="contents" onKeyDown={onEnter(go)}>
          <label className="flex flex-col gap-1.5 text-sm font-semibold">
            What it is
            <span className="font-normal text-muted">For people who cannot see the pages. A screen reader says it for each, with its number.</span>
            <input data-autofocus value={what} onFocus={(e) => e.target.select()} onChange={(e) => setWhat(e.target.value)} className={field} />
          </label>
          {count !== 1 && (
            <label className="flex flex-col gap-1.5 text-sm font-semibold">
              Which pages
              <span className="font-normal text-muted">{sizes ? `It has ${count}. Write some of them like 1-3, 5.` : 'Counting them…'}</span>
              <input value={which} disabled={!sizes} aria-invalid={(sizes !== null && (pages === null || many)) || undefined} onChange={(e) => setWhich(e.target.value)} className={`${field} w-48`} />
            </label>
          )}
          {sizes && (pages === null || many) && <p className="text-sm text-danger">{many ? `No more than ${MOST_PAPERS} pages go in at a time. Add the rest after them.` : `Choose from pages 1 to ${count}, such as 1-3, 5.`}</p>}
          <fieldset className="flex flex-col gap-2 text-sm">
            <legend className="mb-1.5 font-semibold">Where</legend>
            {[true, false].map((alone) => (
              <label key={String(alone)} className="flex items-start gap-2">
                <input type="radio" name="papers" checked={own === alone} onChange={() => setOwn(alone)} className="mt-0.5 size-4 accent-(--color-accent)" />
                <span>
                  {alone ? (count === 1 ? 'On a page of its own' : 'Each on a page of its own') : 'In the text, as pictures'}
                  <span className="block text-muted">{alone ? 'It fills the page, with nothing else on it. The page numbers go on counting.' : 'Each is as wide as the words at most, inside the edges of the page.'}</span>
                </span>
              </label>
            ))}
          </fieldset>
          {own && (
            <label className="flex items-start gap-2 text-sm">
              <input type="checkbox" checked={listed} onChange={(e) => setListed(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
              <span>
                List {count === 1 ? 'it' : 'them'} in the table of contents
                <span className="block text-muted">As “{what.trim() || nameOf(file)}”, at the first of these pages. A cross-reference can point there too.</span>
              </span>
            </label>
          )}
        </div>
      )}
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
