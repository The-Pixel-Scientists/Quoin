// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The sheet for an open document: a header with the file and its actions,
// the editor and the page preview side by side, and a status line with the
// problems Typst found. Panels keep their places (principle 2): each has one
// registered spot on its side (src/layout/presets.ts), so hiding or showing
// one never moves another.

import { useCallback, useRef, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Notice } from '../fairfold/layout/Notice.tsx';
import { byteOffset, charRange, SourceEditor } from '../editor/SourceEditor.tsx';
import { hintAfterClick } from './hints.ts';
import { Outline } from '../layout/Outline.tsx';
import { panelsAt } from '../layout/presets.ts';
import type { Layout, PanelId } from '../layout/presets.ts';
import { PagePreview } from '../preview/PagePreview.tsx';
import type { Zoom } from '../preview/PagePreview.tsx';
import { Icon } from '../ui/icons.tsx';
import { useStore } from './store.tsx';
import type { Diagnostic, PagePoint, Target } from './backend.ts';

/** A time for the status line: tenths below 10 ms, whole numbers above. */
const ms = (n: number) => `${n < 10 ? n.toFixed(1) : Math.round(n)} ms`;

export function DocumentView({ layout, zoom, onFit, onExport, canExport }: { layout: Layout; zoom: Zoom; onFit: (zoom: number) => void; onExport: () => void; canExport: boolean }) {
  const { doc, file, text, edit, save, unsaved, pages, diagnostics, millis, latency, stale, prefs, openFile, backend, say } = useStore();
  const editor = useRef<HTMLTextAreaElement>(null);
  const [carets, setCarets] = useState<PagePoint[]>([]);
  /** Only the newest caret question counts; older answers are dropped. */
  const asked = useRef(0);
  const expert = prefs.mode === 'expert';

  /** Opens `target` in the editor and selects from `from` to `to`, both byte offsets. */
  const select = useCallback(
    async (target: string, from: number, to: number) => {
      if (target !== file) await openFile(target);
      requestAnimationFrame(() => {
        const el = editor.current;
        if (!el) return;
        const [a, b] = charRange(el.value, [from, to]);
        el.focus();
        el.setSelectionRange(a, b);
      });
    },
    [file, openFile],
  );

  const onCaret = useCallback(
    (index: number) => {
      if (!file) return;
      const n = ++asked.current;
      void backend.jumpFromCursor(file, byteOffset(text, index)).then(
        (points) => n === asked.current && setCarets(points),
        () => n === asked.current && setCarets([]),
      );
    },
    [backend, file, text],
  );

  const follow = useCallback(
    (target: Target | null) => {
      if (!target) return;
      if (target.kind === 'source') void select(target.file, target.offset, target.offset);
      else if (target.kind === 'page') document.querySelector(`[data-page="${target.page}"]`)?.scrollIntoView({ block: 'start' });
      else say(`That is a link to ${target.url}.`);
    },
    [select, say],
  );

  const onPoint = useCallback(
    (p: PagePoint) => void backend.jumpFromClick(p.page, p.x, p.y).then(follow, () => {}),
    [backend, follow],
  );

  if (!doc || !file) return null;

  const columns: (PanelId | 'source')[] = [...panelsAt(layout, 'start'), 'source', ...panelsAt(layout, 'end')];
  const errors = diagnostics.filter((d) => d.severity === 'error');
  const warnings = diagnostics.filter((d) => d.severity === 'warning');

  const goTo = (d: Diagnostic) => {
    if (d.file && d.range) void select(d.file, d.range[0], d.range[1]);
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 border-b border-divider px-7 py-3">
        <div className="flex min-w-0 flex-col">
          <p className="text-xs font-semibold tracking-wide text-muted uppercase">{doc.name}</p>
          <h1 className="flex items-center gap-2 truncate text-xl font-semibold tracking-tight">
            {file}
            {unsaved.includes(file) && <span className="text-sm font-normal text-muted">Not saved</span>}
          </h1>
        </div>
        <div className="flex items-center gap-2">
          <Button
            onClick={(e) => {
              hintAfterClick('save', e);
              void save();
            }}
            aria-keyshortcuts="Control+S Meta+S"
          >
            <Icon name="save" />
            Save
          </Button>
          {canExport && (
            <Button
              onClick={(e) => {
                hintAfterClick('export', e);
                onExport();
              }}
              aria-keyshortcuts="Control+E Meta+E"
            >
              <Icon name="export" />
              Export PDF
            </Button>
          )}
        </div>
      </header>

      {backend.kind === 'sample' && (
        <Notice tone="info" title="This is a sample" className="mx-7 mt-3">
          In a browser there is no compiler, so the page stays as it was recorded. Open Quoin on your computer to see every change drawn at once.
        </Notice>
      )}

      <div className="grid min-h-0 flex-1" style={{ gridTemplateColumns: columns.map((c) => (c === 'outline' ? 'minmax(10rem,15rem)' : 'minmax(0,1fr)')).join(' ') }}>
        {columns.map((c, i) => {
          const edge = cx('flex min-h-0 flex-col', i < columns.length - 1 && 'border-r border-divider');
          if (c === 'source')
            return (
              <div key={c} data-panel="source" className={edge}>
                <SourceEditor ref={editor} file={file} text={text} onChange={edit} onCaret={onCaret} />
              </div>
            );
          if (c === 'outline')
            return (
              <div key={c} data-panel="outline" className={cx(edge, 'bg-canvas/40')}>
                <Outline text={text} onChoose={(offset) => void select(file, offset, offset)} />
              </div>
            );
          return (
            <div key={c} data-panel="preview" className={edge}>
              <PagePreview pages={pages} zoom={zoom} stale={stale} onFit={onFit} onPoint={onPoint} carets={carets} />
            </div>
          );
        })}
      </div>

      <footer className="flex max-h-40 min-h-9 flex-col gap-1 overflow-y-auto border-t border-divider px-7 py-2 text-sm">
        <p role="status" className="flex flex-wrap items-center gap-x-4 text-muted">
          <span>
            {errors.length === 0 ? (pages.length === 1 ? '1 page' : `${pages.length} pages`) : errors.length === 1 ? '1 error' : `${errors.length} errors`}
            {warnings.length > 0 && `, ${warnings.length === 1 ? '1 warning' : `${warnings.length} warnings`}`}
          </span>
          {expert && millis !== null && <span>Drawn in {ms(millis)}</span>}
          {expert && latency !== null && <span title="From a keystroke to its page being ready. The budget is 100 ms.">Typing to page {ms(latency)}</span>}
        </p>
        {diagnostics.length > 0 && (
          <ul aria-label="Problems" className="flex flex-col gap-0.5">
            {diagnostics.map((d, i) => (
              <li key={i} className="flex items-start gap-2">
                <Icon name="alert" className={cx('mt-0.5', d.severity === 'error' ? 'text-danger' : 'text-warning')} />
                <span className="flex-1">
                  <span className="sr-only">{d.severity === 'error' ? 'Error: ' : 'Warning: '}</span>
                  {d.message}
                  {d.hints?.map((h, j) => (
                    <span key={j} className="block text-muted">
                      {h}
                    </span>
                  ))}
                </span>
                {d.file && d.range && (
                  <button type="button" onClick={() => goTo(d)} className="shrink-0 rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
                    {expert ? `Go to ${d.file}` : 'Show me'}
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
      </footer>
    </div>
  );
}
