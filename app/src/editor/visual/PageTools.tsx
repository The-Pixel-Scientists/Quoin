// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A table of contents and a page break (issue #199): adding the first from
// the Insert bar, and changing or taking out either from the writing. And
// adding a chapter (issue #207).

import { useState } from 'react';
import type { ReactNode } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { chordKeys } from '../../shell/shortcuts.ts';
import { onEnter } from '../../ui/onEnter.ts';
import { LINE } from './model.ts';
import type { Edit, Listed, NextPage, Piece, Running } from './model.ts';

const DEPTHS = ['Heading 1 only', 'Down to heading 2', 'Down to heading 3', 'Down to heading 4', 'Down to heading 5', 'Down to heading 6'];
const LISTS: readonly { of: Listed; label: string; title: string }[] = [
  { of: 'headings', label: 'Headings', title: '' },
  { of: 'figures', label: 'Figures that have a caption', title: 'Figures' },
  { of: 'tables', label: 'Tables that have a caption', title: 'Tables' },
  { of: 'index', label: 'Index of the words you marked', title: 'Index' },
  { of: 'glossary', label: 'Glossary of the words you marked', title: 'Glossary' },
];
/** Whether a list is of marked words (issue #307). */
const isMarked = (of: Listed) => of === 'index' || of === 'glossary';
const PAGES: readonly { next: NextPage; title: string }[] = [
  { next: 'any', title: 'The next page' },
  { next: 'odd', title: 'The next right-hand page' },
  { next: 'even', title: 'The next left-hand page' },
];
const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

interface Props<P extends Piece | null> {
  piece: P;
  refused: string | null;
  /** `also` is for the whole document, once the first is done. */
  send: (edit: Edit, also?: Edit) => Promise<unknown>;
  onClose: () => void;
}

/** The dialog to change a page break or a table of contents, or to add one of those at `at`. Drawn only while it is open. */
export function PieceDialog({ piece, at, expert = false, first = 'headings', onSide = false, running, ...rest }: Props<Piece | null> & { at: number; /** Whether it offers an index and a glossary. */ expert?: boolean; /** What a new one lists until something else is chosen, empty space, or pages that count again. */ first?: Listed | 'space' | 'pages'; /** Whether the pages before a page break lie on their side. */ onSide?: boolean; /** What is on every page of the document. */ running?: Running }) {
  if (piece?.name === 'line' || piece?.name === 'column' || piece?.name === 'papers') return null;
  if (piece ? piece.name === 'space' : first === 'space') return <SpaceForm piece={piece as Extract<Piece, { name: 'space' }> | null} at={at} {...rest} />;
  if (first === 'space' || piece?.name === 'space') return null;
  if (piece ? piece.name === 'pagebreak' : first === 'pages') return <PageBreakForm piece={piece as Extract<Piece, { name: 'pagebreak' }> | null} at={at} onSide={onSide} running={running} {...rest} />;
  if (first === 'pages' || piece?.name === 'pagebreak') return null;
  return <ContentsForm piece={piece} at={at} first={first} expert={expert || isMarked(first)} {...rest} />;
}

function Frame({ title, description, done, by, also, piece, refused, send, onClose, children }: { title: string; description?: string; done: string; by: Edit; also?: Edit; children: ReactNode } & Props<Piece | null>) {
  const byHand = piece?.plain === false;
  const go = () => void (also ? send(by, also) : send(by));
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
            <Button variant="primary" onClick={go}>
              {done}
            </Button>
          )}
        </>
      }
    >
      {byHand ? <p className="text-sm text-muted">This one has settings written by hand in Typst. Change them in the Typst view.</p> : <div className="contents" onKeyDown={onEnter(go)}>{children}</div>}
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}

/** Adds a chapter at `at`: a new one, or one of the files in `here`. Drawn only while it is open. */
export function ChapterDialog({ at, here, lettered = false, main = true, refused, send, onClose }: Omit<Props<null>, 'piece'> & { at: number; here: readonly { file: string; title: string | null }[]; /** Whether the headings at `at` are lettered already. */ lettered?: boolean; /** Whether this is the main file, where appendices start. */ main?: boolean }) {
  const [name, setName] = useState('');
  const [appendix, setAppendix] = useState(false);
  const [chosen, setChosen] = useState<string | null>(null);
  const chapter = chosen ?? name.trim();
  const add = () => void (chapter && send({ op: 'addChapter', at, chapter, new: chosen === null, ...(appendix ? { appendix } : {}) }));
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title="Add a chapter"
      description="A chapter is a file of its own, which prints where you put it. Click it in the writing to open it."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={!chapter} onClick={add}>
            Add chapter
          </Button>
        </>
      }
    >
      {here.length > 0 && (
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Which chapter
          <select value={chosen ?? ''} onChange={(e) => setChosen(e.target.value || null)} className={field}>
            <option value="">A new one</option>
            {here.map((c) => (
              <option key={c.file} value={c.file}>
                {c.title ? `${c.title} (${c.file})` : c.file}
              </option>
            ))}
          </select>
        </label>
      )}
      {chosen === null && (
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Name
          <span className="font-normal text-muted">It is the chapter’s first heading, which you can change later.</span>
          <input
            data-autofocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
              e.preventDefault();
              add();
            }}
            className={field}
          />
        </label>
      )}
      {lettered ? (
        <p className="text-sm text-muted">It goes after the start of the appendices, so it gets a letter.</p>
      ) : main && (
        <label className="flex items-start gap-2 text-sm">
          <input type="checkbox" checked={appendix} onChange={(e) => setAppendix(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
          <span>
            It is an appendix
            <span className="block text-muted">Its heading gets the letter A, and every chapter after it the next one.</span>
          </span>
        </label>
      )}
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}

function ContentsForm({ at, first, expert, ...rest }: Props<Extract<Piece, { name: 'outline' }> | null> & { at: number; first: Listed; expert: boolean }) {
  const { piece } = rest;
  const [of, setOf] = useState<Listed>(piece?.of ?? first);
  const [titled, setTitled] = useState(piece?.title !== '');
  const [title, setTitle] = useState(piece?.title ?? LISTS.find((l) => l.of === first)!.title);
  const [depth, setDepth] = useState(piece?.depth ?? null);
  const words = titled ? title.trim() || undefined : '';
  const list = (next: Listed) => {
    // Typst calls every list "Contents", so one of figures starts with a title of its own.
    if (LISTS.some((l) => l.title === title.trim())) setTitle(LISTS.find((l) => l.of === next)!.title);
    setOf(next);
  };
  const what = { ...(of === (piece?.of ?? 'headings') ? {} : { of }), ...(words === undefined ? {} : { title: words }), ...(depth === null || of !== 'headings' ? {} : { depth }) };
  const marked = isMarked(of);
  // One that is there lists what comes from the same place.
  const lists = LISTS.filter((l) => (piece ? (marked ? l.of === of : !isMarked(l.of)) : expert || !isMarked(l.of)));
  const by: Edit = piece ? { op: 'setContents', block: piece.block, ...what } : { op: 'insertContents', at, ...what };
  return (
    <Frame {...rest} title={of === 'index' ? (piece ? 'Index' : 'Add an index') : of === 'glossary' ? (piece ? 'Glossary' : 'Add a glossary') : piece ? 'Table of contents' : 'Add a table of contents'} description={marked ? `It lists the words marked for it, in every chapter, and keeps up as they change. To mark one, select it, press ${chordKeys('Mod+K').join('+')} and type “index”.` : 'It lists the document’s headings, figures or tables with their page numbers, and keeps up as they change.'} done={piece ? 'Save' : of === 'index' ? 'Add index' : of === 'glossary' ? 'Add glossary' : 'Add contents'} by={by}>
      {lists.length > 1 && (
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        What to list
        <select value={of} onChange={(e) => list(e.target.value as Listed)} className={field}>
          {lists.map((l) => (
            <option key={l.of} value={l.of}>
              {l.label}
            </option>
          ))}
        </select>
      </label>
      )}
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={titled} onChange={(e) => setTitled(e.target.checked)} className="size-4 accent-(--color-accent)" />
        Show a title above it
      </label>
      {titled && (
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Title
          <span className="font-normal text-muted">{marked ? `Left empty, it says “${of === 'index' ? 'Index' : 'Glossary'}”.` : 'Left empty, it says “Contents” in the document’s language.'}</span>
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
      {of === 'headings' && (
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
      )}
    </Frame>
  );
}

/** How page numbers can look from a place on. */
const LOOKS = [
  ['"1"', '1, 2, 3'],
  ['"i"', 'i, ii, iii'],
  ['"I"', 'I, II, III'],
  ['"A"', 'A, B, C'],
] as const;

/** Puts numbers on the pages, with all else on them as it is. */
const numbered = (r: Running, numbers: string): Edit => ({ op: 'setRunning', numbers, top: r.top, side: r.side, header: r.header, footer: r.footer, mark: r.mark ?? '', frame: r.frame ?? null, ...(r.frameColour && { frameColour: r.frameColour }), behind: r.behind ?? null, bareFirst: r.bareFirst ?? false, chapter: r.chapter ?? false, beside: r.beside ?? false });

/** A page break, or a new one after which the pages count again (issue #447). */
function PageBreakForm({ at, onSide, running, ...rest }: Props<Extract<Piece, { name: 'pagebreak' }> | null> & { at: number; onSide: boolean; running?: Running }) {
  const { piece } = rest;
  const [next, setNext] = useState<NextPage>(piece?.next ?? 'any');
  const [turned, setTurned] = useState(piece !== null && piece.side !== null && piece.side !== onSide);
  const [again, setAgain] = useState(piece === null || piece.restart !== undefined);
  const [from, setFrom] = useState(String(piece?.restart?.from ?? 1));
  const [look, setLook] = useState(piece?.restart?.look ?? '');
  const [front, setFront] = useState(false);
  const n = /^\d{1,4}$/.test(from.trim()) ? Number(from) : null;
  // A design, or Typst of the document's own, has the say over its numbers.
  const ours = running && !running.look && !(running.top ? running.headerByHand : running.footerByHand);
  const none = ours && running.numbers === undefined;
  const offered = ours && running.numbers !== '"i"' && piece?.restart === undefined;
  const roman = offered && front;
  const restart = again && n !== null ? { from: n, ...(look || roman ? { look: look || '"1"' } : {}) } : undefined;
  const by: Edit = turned && piece ? { op: 'setPageBreak', block: piece.block, next: 'any', side: !onSide } : { ...(piece ? { op: 'setPageBreak', block: piece.block } : { op: 'insertPageBreak', at }), next, ...(restart ? { restart } : {}) };
  const also = !turned && restart && ours && (roman || none) ? numbered(running, roman ? '"i"' : '"1"') : undefined;
  const send = async (edit: Edit, more?: Edit) => {
    // The number is put right first, though one can always be taken out.
    if (edit !== by || turned || !again || n !== null) await (more ? rest.send(edit, more) : rest.send(edit));
  };
  return (
    <Frame {...rest} send={send} title={piece ? 'Page break' : 'Start counting the pages again'} description={piece ? undefined : 'What comes next goes on a new page, and the numbers start again there.'} done={piece ? 'Save' : 'Add'} by={by} also={also}>
      {piece && (
        <label className="flex items-start gap-2 text-sm">
          <input type="checkbox" checked={turned} onChange={(e) => setTurned(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
          <span>
            {onSide ? 'Turn the pages after it upright again' : 'Turn the pages after it on their side'}
            {!onSide && <span className="block text-muted">For a wide table or picture. A page break further on turns them upright again.</span>}
          </span>
        </label>
      )}
      {!turned && (
        <>
          {piece && (
            <label className="flex items-start gap-2 text-sm">
              <input type="checkbox" checked={again} onChange={(e) => setAgain(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
              Start the page numbers again after it
            </label>
          )}
          {again && (
            <>
              <div className="flex flex-wrap gap-4">
                <label className="flex flex-col gap-1.5 text-sm font-semibold">
                  First number
                  <input inputMode="numeric" {...(piece ? {} : { 'data-autofocus': true })} value={from} aria-invalid={n === null || undefined} onChange={(e) => setFrom(e.target.value)} className={`${field} w-28`} />
                </label>
                <label className="flex min-w-40 flex-1 flex-col gap-1.5 text-sm font-semibold">
                  How they look from there
                  <select value={look || (roman ? '"1"' : '')} onChange={(e) => setLook(e.target.value)} className={field}>
                    {!roman && <option value="">As before</option>}
                    {LOOKS.map(([value, name]) => (
                      <option key={value} value={value}>
                        {name}
                      </option>
                    ))}
                    {look && !LOOKS.some(([value]) => value === look) && <option value={look}>{look.slice(1, -1)}</option>}
                  </select>
                </label>
              </div>
              {n === null && <p className="text-sm text-danger">Give the first number in figures, from 0 to 9999.</p>}
              {offered && (
                <label className="flex items-start gap-2 text-sm">
                  <input type="checkbox" checked={front} onChange={(e) => setFront(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
                  <span>
                    Number the pages before it i, ii, iii
                    <span className="block text-muted">As books do for the contents and the preface.</span>
                  </span>
                </label>
              )}
              {none && <p className="text-sm text-muted">The pages have no numbers yet, so this puts them at the {running.top ? 'top' : 'foot'} of each.</p>}
            </>
          )}
          <fieldset className="flex flex-col gap-2 text-sm">
            <legend className="mb-1.5 font-semibold">What follows starts on</legend>
            {PAGES.map((p) => (
              <label key={p.next} className="flex items-center gap-2">
                <input type="radio" name="next-page" {...(piece && next === p.next ? { 'data-autofocus': true } : {})} checked={next === p.next} onChange={() => setNext(p.next)} className="size-4 accent-(--color-accent)" />
                {p.title}
              </label>
            ))}
          </fieldset>
          <p className="text-sm text-muted">A page is left blank where one is needed to get there.</p>
        </>
      )}
    </Frame>
  );
}

const UNITS = { lines: 'em', cm: 'cm' } as const;
type Unit = keyof typeof UNITS;

/** How much is in a space, in lines or centimetres. */
function amountIn(high: string): { much: string; unit: Unit } {
  const n = parseFloat(high);
  const [much, unit]: [number, Unit] = high.endsWith('em') ? [n / LINE, 'lines'] : [n * ({ cm: 1, mm: 0.1, in: 2.54, pt: 2.54 / 72 }[/[a-z]+$/.exec(high)![0]] ?? 1), 'cm'];
  return { much: String(Math.round(much * 100) / 100), unit };
}

/** Empty space (issue #427): so many lines, or all that the page has left. */
function SpaceForm({ at, ...rest }: Props<Extract<Piece, { name: 'space' }> | null> & { at: number }) {
  const { piece } = rest;
  const now = piece && !piece.high.endsWith('fr') ? amountIn(piece.high) : { much: '3', unit: 'lines' as Unit };
  const [left, setLeft] = useState(piece?.high.endsWith('fr') ?? false);
  const [much, setMuch] = useState(now.much);
  const [unit, setUnit] = useState<Unit>(now.unit);
  const n = /^\d*[.,]?\d+$/.test(much.trim()) ? Number(much.trim().replace(',', '.')) : NaN;
  const fits = left || (n > 0 && n <= (unit === 'cm' ? 100 : 200));
  // One that already takes a larger share of the page keeps it.
  const high = left ? (piece?.high.endsWith('fr') ? piece.high : '1fr') : `${Math.round(n * (unit === 'lines' ? LINE : 1) * 1000) / 1000}${UNITS[unit]}`;
  const by: Edit = piece ? { op: 'setSpace', block: piece.block, high } : { op: 'insertSpace', at, high };
  const send = async (edit: Edit) => {
    if (fits || edit.op === 'removePiece') await rest.send(edit);
  };
  return (
    <Frame {...rest} send={send} title={piece ? 'Empty space' : 'Add empty space'} done={piece ? 'Save' : 'Add space'} by={by}>
      <fieldset className="flex flex-col gap-3 text-sm">
        <legend className="mb-1.5 font-semibold">How much</legend>
        <div className="flex items-center gap-2">
          <input type="radio" name="space" aria-label="So many" checked={!left} onChange={() => setLeft(false)} className="size-4 accent-(--color-accent)" />
          <input {...(left ? {} : { 'data-autofocus': true })} aria-label="How much space" inputMode="decimal" value={much} onFocus={(e) => e.target.select()} onChange={(e) => (setMuch(e.target.value), setLeft(false))} className={`${field} w-20`} />
          <select aria-label="Counted in" value={unit} onChange={(e) => (setUnit(e.target.value as Unit), setLeft(false))} className={field}>
            <option value="lines">lines</option>
            <option value="cm">cm</option>
          </select>
        </div>
        <label className="flex items-start gap-2">
          <input type="radio" name="space" {...(left ? { 'data-autofocus': true } : {})} checked={left} onChange={() => setLeft(true)} className="mt-0.5 size-4 accent-(--color-accent)" />
          <span>
            All that the page has left
            <span className="block text-muted">What follows is at the foot of the page. With one of these above some words and one below, they are in the middle.</span>
          </span>
        </label>
      </fieldset>
      {!fits && <p className="text-sm text-muted">A number of lines or centimetres, such as 3.</p>}
    </Frame>
  );
}
