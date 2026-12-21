// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The sheet for an open document: a header with the file and its actions,
// the editor and the page preview side by side, and a status line with the
// problems Typst found. Panels keep their places (principle 2): hiding the
// preview leaves the editor where it was.

import { useRef } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Notice } from '../fairfold/layout/Notice.tsx';
import { charRange, SourceEditor } from '../editor/SourceEditor.tsx';
import { PagePreview } from '../preview/PagePreview.tsx';
import type { Zoom } from '../preview/PagePreview.tsx';
import { Icon } from '../ui/icons.tsx';
import { useStore } from './store.tsx';
import type { Diagnostic } from './backend.ts';

export function DocumentView({ preview, zoom, onFit, onExport, canExport }: { preview: boolean; zoom: Zoom; onFit: (zoom: number) => void; onExport: () => void; canExport: boolean }) {
  const { doc, file, text, edit, save, unsaved, pages, diagnostics, millis, stale, prefs, openFile, backend } = useStore();
  const editor = useRef<HTMLTextAreaElement>(null);
  const expert = prefs.mode === 'expert';
  if (!doc || !file) return null;

  const errors = diagnostics.filter((d) => d.severity === 'error');
  const warnings = diagnostics.filter((d) => d.severity === 'warning');

  const goTo = async (d: Diagnostic) => {
    if (!d.file || !d.range) return;
    if (d.file !== file) await openFile(d.file);
    requestAnimationFrame(() => {
      const el = editor.current;
      if (!el) return;
      const [from, to] = charRange(el.value, d.range!);
      el.focus();
      el.setSelectionRange(from, to);
    });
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
          <Button onClick={() => void save()} aria-keyshortcuts="Control+S Meta+S">
            <Icon name="save" />
            Save
          </Button>
          {canExport && (
            <Button onClick={onExport}>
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

      <div className={cx('grid min-h-0 flex-1', preview ? 'grid-cols-[minmax(0,1fr)_minmax(0,1fr)]' : 'grid-cols-[minmax(0,1fr)]')}>
        <div className="flex min-h-0 flex-col border-r border-divider">
          <SourceEditor ref={editor} file={file} text={text} onChange={edit} />
        </div>
        {preview && <PagePreview pages={pages} zoom={zoom} stale={stale} onFit={onFit} />}
      </div>

      <footer className="flex max-h-40 min-h-9 flex-col gap-1 overflow-y-auto border-t border-divider px-7 py-2 text-sm">
        <p role="status" className="flex flex-wrap items-center gap-x-4 text-muted">
          <span>
            {errors.length === 0 ? (pages.length === 1 ? '1 page' : `${pages.length} pages`) : errors.length === 1 ? '1 error' : `${errors.length} errors`}
            {warnings.length > 0 && `, ${warnings.length === 1 ? '1 warning' : `${warnings.length} warnings`}`}
          </span>
          {expert && millis !== null && <span>Drawn in {millis < 10 ? millis.toFixed(1) : Math.round(millis)} ms</span>}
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
                  <button type="button" onClick={() => void goTo(d)} className="shrink-0 rounded-sm px-1.5 text-accent underline-offset-2 hover:underline">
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
