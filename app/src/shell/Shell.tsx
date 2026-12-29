// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The window, laid out as our other desktop apps lay theirs out: a side
// column with search, the document's files and the preferences, and the
// work on a sheet beside it. It fills the window and never scrolls itself.
//
// Basic and Expert show the same controls in the same places; Expert only
// adds to them (principle 4): every file in the folder, not just the
// chapters, and the drawing time in the status line.
//
// Focus view (principle 8) hides the side column, leaving only the writing
// and, if the person keeps it, the page. One quiet button brings it back.

import type { ReactNode } from 'react';

import { cx } from '../fairfold/cx.ts';
import { ColourSchemeSwitch } from '../fairfold/scheme/ColourSchemeSwitch.tsx';
import { SkipLink } from '../fairfold/SkipLink.tsx';
import { hintAfterClick } from '../app/hints.ts';
import { TEXT_FILE, basicFiles, fileNames, useStore } from '../app/store.tsx';
import { setHeadingsPlace } from '../layout/Outline.tsx';
import type { Workspace } from '../layout/useWorkspace.ts';
import { ShortcutHint } from './ShortcutHint.tsx';
import { Icon, Kbd, modKey } from '../ui/icons.tsx';
import { QuoinMark } from '../ui/QuoinMark.tsx';

export const MAIN_ID = 'workspace';

export function Shell({ children, guide, workspace, focus = false, onLeaveFocus, onPalette, onNew, onOpen, onGuide, onShortcuts, onPreferences }: { children: ReactNode; /** The guide, beside the work or over it in a small window. */ guide?: ReactNode; workspace?: Workspace | undefined; focus?: boolean; onLeaveFocus?: () => void; onPalette: () => void; onNew?: (() => void) | undefined; onOpen?: (() => void) | undefined; onGuide: () => void; onShortcuts: () => void; onPreferences: () => void }) {
  const { doc, chapters, file, visit, unsaved, prefs } = useStore();
  const expert = prefs.mode === 'expert';
  const files = !doc ? [] : expert ? doc.files : basicFiles(doc, chapters);
  const nameOf = doc && !expert ? fileNames(doc, chapters) : (f: string) => f;

  return (
    <div data-density="compact" data-focus={focus || undefined} className={cx('fixed inset-0 grid bg-canvas text-ink', guide
          ? focus ? 'grid-cols-[minmax(0,1fr)] min-[1100px]:grid-cols-[minmax(0,1fr)_23rem]' : 'grid-cols-[var(--sidebar-width)_minmax(0,1fr)] min-[1100px]:grid-cols-[var(--sidebar-width)_minmax(0,1fr)_23rem]'
          : focus ? 'grid-cols-[minmax(0,1fr)]' : 'grid-cols-[var(--sidebar-width)_minmax(0,1fr)]')}>
      <SkipLink targetId={MAIN_ID}>Skip to the document</SkipLink>
      <aside data-part="files" hidden={focus} className="flex min-h-0 flex-col gap-5 px-3 pt-3 pb-3">
        <p className="flex items-center gap-2.5 px-2 pt-1 text-lg font-semibold tracking-tight">
          <QuoinMark />
          Quoin
        </p>

        <button
          type="button"
          onClick={(e) => {
            hintAfterClick('find', e);
            onPalette();
          }}
          className="flex min-h-control items-center gap-2 rounded-md border border-divider bg-surface px-2.5 text-left text-sm text-muted shadow-(--shadow-raised) transition-colors duration-(--motion-fast) hover:border-edge hover:text-ink"
        >
          <Icon name="search" />
          <span className="flex-1">Find anything</span>
          <span className="flex gap-0.5">
            <Kbd>{modKey}</Kbd>
            <Kbd>K</Kbd>
          </span>
        </button>

        <section aria-labelledby="files-heading" className="flex min-h-0 flex-1 flex-col gap-1.5">
          <div className="flex items-center justify-between px-2.5">
            <h2 id="files-heading" className="truncate text-xs font-semibold tracking-wide text-muted uppercase">
              {doc ? doc.name : 'Document'}
            </h2>
            <span className="flex">
              {onNew && (
                <button
                  type="button"
                  onClick={(e) => {
                    hintAfterClick('new', e);
                    onNew();
                  }}
                  className="inline-flex min-h-target min-w-target items-center justify-center rounded-md text-muted hover:bg-sunken hover:text-ink">
                  <Icon name="plus" />
                  <span className="sr-only">New document</span>
                </button>
              )}
              {onOpen && (
                <button
                  type="button"
                  onClick={(e) => {
                    hintAfterClick('open', e);
                    onOpen();
                  }}
                  className="inline-flex min-h-target min-w-target items-center justify-center rounded-md text-muted hover:bg-sunken hover:text-ink">
                  <Icon name="open" />
                  <span className="sr-only">Open a document</span>
                </button>
              )}
            </span>
          </div>
          {doc && (
            <ul aria-label="Files" className="-m-1 flex min-h-0 flex-col gap-0.5 overflow-y-auto p-1">
              {files.map((f) => {
                const current = f === file;
                const text = TEXT_FILE.test(f);
                const changed = unsaved.includes(f);
                return (
                  <li key={f}>
                    <button
                      type="button"
                      disabled={!text}
                      title={expert ? undefined : f}
                      aria-current={current ? 'page' : undefined}
                      onClick={() => visit(f)}
                      className={cx(
                        'flex min-h-control w-full items-center gap-2.5 rounded-md px-2.5 text-left text-sm transition-colors duration-(--motion-fast)',
                        current ? 'bg-accent-soft font-semibold text-ink' : 'text-muted enabled:hover:bg-sunken enabled:hover:text-ink',
                        !text && 'cursor-default opacity-70',
                      )}
                    >
                      <Icon name={f.endsWith('.typ') ? 'text' : 'file'} />
                      <span className="flex-1 truncate">{nameOf(f)}</span>
                      {changed && (
                        <span className="size-2 shrink-0 rounded-full bg-quoin-red">
                          <span className="sr-only"> (not saved)</span>
                        </span>
                      )}
                    </button>
                    {current && <div ref={setHeadingsPlace} className="pl-4 contain-content empty:hidden" />}
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        <ShortcutHint />

        {expert && workspace && (
          <label className="flex flex-col gap-1 px-2.5 text-xs text-muted">
            <span className="font-semibold tracking-wide uppercase">Workspace</span>
            <select
              value={workspace.current.id}
              onChange={(e) => workspace.choose(e.target.value)}
              className="min-h-control rounded-md border border-divider bg-surface px-2 text-sm text-ink"
            >
              {workspace.presets.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                  {p.document ? ' (this document)' : ''}
                  {p.id === workspace.current.id && workspace.changed ? ' (changed)' : ''}
                </option>
              ))}
            </select>
          </label>
        )}

        <div className="flex flex-col gap-3 px-1">
          <button
            type="button"
            onClick={(e) => {
              hintAfterClick('guide', e);
              onGuide();
            }}
            aria-keyshortcuts="F1" className="flex min-h-target items-center gap-2 px-1.5 text-left text-xs text-muted hover:text-ink">
            <Kbd>F1</Kbd>
            Guide
          </button>
          <button
            type="button"
            onClick={(e) => {
              hintAfterClick('shortcuts', e);
              onShortcuts();
            }}
            aria-keyshortcuts="Control+Slash Meta+Slash" className="flex min-h-target items-center gap-2 px-1.5 text-left text-xs text-muted hover:text-ink">
            <Kbd>{modKey}</Kbd>
            <Kbd>/</Kbd>
            Keyboard shortcuts
          </button>
          <button
            type="button"
            onClick={(e) => {
              hintAfterClick('preferences', e);
              onPreferences();
            }}
            aria-keyshortcuts="Control+Comma Meta+Comma" className="flex min-h-target items-center gap-2 px-1.5 text-left text-xs text-muted hover:text-ink">
            <Kbd>{modKey}</Kbd>
            <Kbd>,</Kbd>
            Preferences
          </button>
          {/* Fairfold's switch, fitted to the side column: the legend is read out but not shown. */}
          <ColourSchemeSwitch className="[&_label]:gap-1 [&_label]:px-1.5 [&_label]:text-xs [&_legend]:sr-only" />
        </div>
      </aside>

      <div className={cx('relative flex min-h-0 min-w-0 flex-col py-3 pr-3', focus && 'pl-3')}>
        {focus && onLeaveFocus && (
          <button
            type="button"
            onClick={onLeaveFocus}
            aria-keyshortcuts="Control+Shift+F Meta+Shift+F"
            className="absolute top-0 left-1/2 z-10 -translate-x-1/2 rounded-b-md px-3 py-0.5 text-xs text-muted opacity-60 transition-opacity duration-(--motion-fast) hover:bg-sunken hover:text-ink hover:opacity-100 focus-visible:opacity-100"
          >
            Leave focus view
          </button>
        )}
        <main id={MAIN_ID} tabIndex={-1} className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border border-divider bg-surface shadow-(--shadow-raised)">
          {children}
        </main>
      </div>
      {guide}
    </div>
  );
}
