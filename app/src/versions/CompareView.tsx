// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What changed between two versions (issue #40): the later one's pages with
// added words underlined and removed words struck through, and beside them
// every change as a list. The list also holds what a page cannot show.

import { Dialog as Primitive } from 'radix-ui';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';

import { useStore } from '../app/store.tsx';
import type { PagePoint } from '../app/backend.ts';
import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { shareStyleNonce } from '../fairfold/dialog/nonce.ts';
import { PagePreview } from '../preview/PagePreview.tsx';
import { pickSavePath } from '../shell/desktop.ts';
import { shorten, WHAT } from './comparing.ts';
import type { Comparison, Part, TextChange } from './comparing.ts';
import { when } from './versions.ts';
import type { Version } from './versions.ts';

const NOW = 'now';
const NO_CARETS: PagePoint[] = [];

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));
const named = (v: Version) => `${v.note || 'No note'}, ${when(v.at)}`;

function Words({ part }: { part: Part }) {
  if (part.did === 'kept') return <>{part.text}</>;
  const added = part.did === 'added';
  const Tag = added ? 'ins' : 'del';
  return (
    <Tag className={cx(added ? 'text-info underline' : 'text-danger line-through')}>
      <span className="sr-only">{added ? ' added: ' : ' removed: '}</span>
      {part.text}
      <span className="sr-only">, </span>
    </Tag>
  );
}

function ChangeItem({ change, current, onShow }: { change: TextChange; current: boolean; onShow: () => void }) {
  const code = change.what === 'code' || change.what === 'picture';
  const body = (
    <>
      <span className="block text-xs text-muted">
        {WHAT[change.what]} {change.did}
        {!change.drawn && ', not marked on the pages'}
      </span>
      <span className={cx('block text-sm break-words', code && 'font-mono text-xs whitespace-pre-wrap')}>
        {shorten(change.parts).map((p, i) => (
          <Words key={i} part={p} />
        ))}
      </span>
    </>
  );
  return change.at ? (
    <button type="button" aria-current={current || undefined} onClick={onShow} className={cx('w-full rounded-md px-2.5 py-2 text-left hover:bg-accent-soft', current && 'bg-accent-soft')}>
      {body}
    </button>
  ) : (
    <div className="px-2.5 py-2">{body}</div>
  );
}

const FILE_DID = { added: 'New file', changed: 'Changed file', removed: 'Removed file' } as const;

function Changes({ comparison, current, onShow }: { comparison: Comparison; current: number | null; onShow: (i: number) => void }) {
  const { changes, files } = comparison;
  const several = new Set(changes.map((c) => c.file)).size > 1;
  if (changes.length === 0 && files.length === 0) return <p className="px-2.5 text-sm text-muted">Nothing differs between these two.</p>;
  return (
    <ol className="flex flex-col gap-0.5">
      {changes.map((c, i) => (
        <li key={i}>
          {several && c.file !== changes[i - 1]?.file && <h3 className="px-2.5 pt-3 pb-1 text-xs font-semibold break-all text-muted">{c.file}</h3>}
          <ChangeItem change={c} current={current === i} onShow={() => onShow(i)} />
        </li>
      ))}
      {files.map((f) => (
        <li key={f.path} className="px-2.5 py-2 text-sm break-all">
          <span className="block text-xs text-muted">{FILE_DID[f.kind]}</span>
          {f.path}
        </li>
      ))}
    </ol>
  );
}

const NONE: Version[] = [];

/** `versions` is newest first, as the list has them. With `kept`, the other version of one file is compared with that file (#266). */
export function CompareView({ onClose, ...what }: { onClose: () => void } & ({ from: Version; versions: Version[]; kept?: undefined } | { kept: { file: string; of: string; name: string }; from?: undefined; versions?: undefined })) {
  const { kept, versions = NONE } = what;
  const { backend, doc, say } = useStore();
  const api = backend.comparing;
  const [from, setFrom] = useState(what.from?.id ?? '');
  const [to, setTo] = useState(NOW);
  const [marked, setMarked] = useState(true);
  const [found, setFound] = useState<Comparison | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [current, setCurrent] = useState<number | null>(null);
  const pages = useRef<HTMLDivElement>(null);
  const { file: keptFile, of: keptOf } = kept ?? {};
  const opener = useRef<Element | null>(null);
  useLayoutEffect(() => {
    opener.current = document.activeElement;
    shareStyleNonce();
  }, []);

  useEffect(() => {
    let wanted = true;
    setProblem(null);
    (keptFile !== undefined ? api?.compareKept?.(keptFile, keptOf!, marked) : api?.compare(from, to === NOW ? null : to, marked))?.then(
      (c) => {
        if (!wanted) return;
        setFound(c);
        setCurrent(null);
      },
      (e: unknown) => {
        if (!wanted) return;
        setFound(null);
        setProblem(words(e));
      },
    );
    return () => {
      wanted = false;
    };
  }, [api, from, to, marked, keptFile, keptOf]);
  useEffect(() => () => void api?.close(), [api]);

  const at = current === null ? undefined : found?.changes[current]?.at;
  useEffect(() => {
    if (at) pages.current?.querySelector('[data-caret]')?.scrollIntoView?.({ block: 'center' });
  }, [at]);

  const place = versions.findIndex((v) => v.id === from);
  const older = (id: string) => {
    setFrom(id);
    // The later one has to stay later.
    if (to !== NOW && versions.findIndex((v) => v.id === to) >= versions.findIndex((v) => v.id === id)) setTo(NOW);
  };
  const savePdf = async () => {
    try {
      const path = await pickSavePath('Save the changes as a PDF', `${doc?.name ?? 'Document'}, changes.pdf`, [{ name: 'PDF', extensions: ['pdf'] }]);
      if (!path) return;
      await api!.exportPdf(path);
      say('Saved the marked pages as a PDF.', 'success');
    } catch (e) {
      say(`The PDF was not saved: ${words(e)}`, 'danger');
    }
  };
  const select = 'min-h-control w-full min-w-0 rounded-md border border-divider bg-surface px-2 text-sm font-normal';
  const drawn = found?.pages?.map((p) => ({ ...p, svg: p.svg ?? '' }));
  return (
    <Primitive.Root open onOpenChange={(o) => !o && onClose()}>
      <Primitive.Portal>
        <Primitive.Overlay className="fixed inset-0 z-50 bg-[rgb(10_11_13/0.5)]" />
        <Primitive.Content
          aria-describedby={undefined}
          onCloseAutoFocus={(e) => {
            if (!(opener.current instanceof HTMLElement) || !opener.current.isConnected) return;
            e.preventDefault();
            opener.current.focus();
          }}
          className="fixed inset-2 z-50 flex flex-col overflow-hidden rounded-lg border border-divider bg-surface shadow-(--shadow-overlay) sm:inset-4"
        >
          <header className="flex flex-wrap items-end gap-3 border-b border-divider p-3">
            <Primitive.Title className="self-center pr-2 text-base font-semibold">{kept ? 'What differs' : 'What changed'}</Primitive.Title>
            {kept && (
              <p className="min-w-40 flex-1 self-center text-sm">
                <ins className="text-info underline">Underlined</ins> is only in yours. <del className="text-danger line-through">Struck through</del> is only in {kept.name}.
              </p>
            )}
            {!kept && (
              <>
                <label className="flex min-w-40 flex-1 flex-col gap-1 text-xs font-semibold">
                  From
                  <select className={select} value={from} onChange={(e) => older(e.target.value)}>
                    {versions.map((v) => (
                      <option key={v.id} value={v.id}>
                        {named(v)}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="flex min-w-40 flex-1 flex-col gap-1 text-xs font-semibold">
                  To
                  <select className={select} value={to} onChange={(e) => setTo(e.target.value)}>
                    <option value={NOW}>The document now</option>
                    {versions.slice(0, Math.max(place, 0)).map((v) => (
                      <option key={v.id} value={v.id}>
                        {named(v)}
                      </option>
                    ))}
                  </select>
                </label>
              </>
            )}
            <label className="flex min-h-control items-center gap-2 text-sm">
              <input type="checkbox" checked={marked} onChange={(e) => setMarked(e.target.checked)} />
              Mark the changes
            </label>
            <Button onClick={() => void savePdf()} disabled={!drawn}>
              Save as PDF
            </Button>
            <Button onClick={onClose}>Close</Button>
          </header>
          <div className="flex min-h-0 flex-1 flex-col md:flex-row">
            <section aria-label="Changes" className="max-h-[40%] min-h-0 shrink-0 overflow-y-auto border-divider p-2 max-md:border-b md:max-h-none md:w-80 md:border-r">
              {problem ? (
                <p role="alert" className="px-2.5 text-sm text-danger">
                  {problem}
                </p>
              ) : found ? (
                <>
                  {!drawn && <p className="px-2.5 pb-2 text-sm">{kept ? 'Your version' : 'The later version'} has a mistake in it, so its pages cannot be drawn. The changes are listed here.</p>}
                  <Changes comparison={found} current={current} onShow={setCurrent} />
                </>
              ) : (
                <p role="status" className="px-2.5 text-sm text-muted">
                  Comparing…
                </p>
              )}
            </section>
            <div ref={pages} className="flex min-h-0 min-w-0 flex-1">
              {drawn && <PagePreview pages={drawn} zoom={null} stale={false} carets={at ? [at] : NO_CARETS} />}
            </div>
          </div>
        </Primitive.Content>
      </Primitive.Portal>
    </Primitive.Root>
  );
}
