// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Short messages after an action, at the foot of the window. A failure is
// announced at once; anything else politely. Each closes itself after a while
// unless the pointer or focus is on it. While a dialog is open they move to
// the top of the window, clear of the dialog's buttons at its foot.
//
// Nothing new appears while the person is typing (principle 8): a message
// waits until two seconds pass without a keystroke. In focus view none show;
// they wait, with their full time to read, until the person leaves it. The
// exception is an urgent message (see Toast in store.tsx): a failure, or
// work at risk, shows at once wherever the person is.

import { useEffect, useRef, useState } from 'react';

import { cx } from '../fairfold/cx.ts';
import { useStore } from '../app/store.tsx';
import type { Toast } from '../app/store.tsx';
import { Icon } from '../ui/icons.tsx';

function One({ toast, onDone }: { toast: Toast; onDone: () => void }) {
  const [held, setHeld] = useState(false);
  // The page is drawn again on every change to the document; that must not
  // start the wait over, or a message never closes while someone types.
  const done = useRef(onDone);
  useEffect(() => {
    done.current = onDone;
  });
  // Long enough to read, about ten letters a second and time to look there.
  const wait = Math.max(toast.tone === 'danger' || toast.action ? 9000 : 5000, Math.min(2500 + toast.text.length * 100, 20_000));
  useEffect(() => {
    if (held) return;
    const t = setTimeout(() => done.current(), wait);
    return () => clearTimeout(t);
  }, [held, wait]);
  return (
    <li
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
      className={cx(
        'flex w-[min(28rem,calc(100vw-2rem))] animate-rise items-start gap-3 rounded-lg border bg-surface p-3.5 text-sm shadow-(--shadow-overlay)',
        toast.tone === 'danger' ? 'border-danger/40' : 'border-divider',
      )}
    >
      <Icon name={toast.tone === 'danger' ? 'close' : toast.tone === 'success' ? 'check' : 'info'} className={cx('mt-0.5', toast.tone === 'danger' ? 'text-danger' : toast.tone === 'success' ? 'text-success' : 'text-muted')} />
      <p className="flex-1">{toast.text}</p>
      {toast.action && (
        <button
          type="button"
          onClick={() => {
            toast.action!.run();
            onDone();
          }}
          className="shrink-0 rounded-sm px-1 font-medium text-accent underline-offset-2 hover:underline"
        >
          {toast.action.label}
        </button>
      )}
      <button type="button" onClick={onDone} className="-m-1 inline-flex size-6 items-center justify-center rounded-sm text-muted hover:bg-sunken hover:text-ink">
        <Icon name="close" className="size-3.5" />
        <span className="sr-only">Dismiss</span>
      </button>
    </li>
  );
}

/** Whether a dialog is open: watched on the page, since dialogs open from many places. */
function useDialogOpen(): boolean {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const look = () => setOpen(document.querySelector('[role="dialog"], [role="alertdialog"]') !== null);
    look();
    const watch = new MutationObserver(look);
    watch.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['role'] });
    return () => watch.disconnect();
  }, []);
  return open;
}

/** How long after the last keystroke a new message may appear. */
export const TYPING_PAUSE_MS = 2000;

/**
 * Whether the person has typed within the last two seconds. What is typed in a
 * dialog does not count: messages wait for that to close, and what comes then
 * is mostly the answer to it.
 */
function useTyping(): boolean {
  const [typing, setTyping] = useState(false);
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const onInput = (e: Event) => {
      if (e.target instanceof Element && e.target.closest('[role="dialog"]')) return;
      setTyping(true);
      clearTimeout(timer);
      timer = setTimeout(() => setTyping(false), TYPING_PAUSE_MS);
    };
    document.addEventListener('input', onInput, true);
    return () => {
      document.removeEventListener('input', onInput, true);
      clearTimeout(timer);
    };
  }, []);
  return typing;
}

export function Toasts({ hidden = false }: { hidden?: boolean }) {
  const dialogOpen = useDialogOpen();
  const typing = useTyping();
  const { toasts, dismiss } = useStore();
  // Messages already on screen stay; new ones wait for a pause in the typing.
  const [shown, setShown] = useState<ReadonlySet<number>>(new Set());
  const free = !typing && !hidden;
  useEffect(() => {
    if (free && toasts.some((t) => !shown.has(t.id))) setShown(new Set(toasts.map((t) => t.id)));
  }, [free, toasts, shown]);
  const visible = toasts.filter((t) => t.urgent || (!hidden && (shown.has(t.id) || free)));
  const failures = visible.filter((t) => t.tone === 'danger');
  const others = visible.filter((t) => t.tone !== 'danger');
  return (
    <div
      data-part="messages"
      data-placement={dialogOpen ? 'top' : 'bottom'}
      className={cx('pointer-events-none fixed right-5 z-[60] flex flex-col items-end gap-2 [&_li]:pointer-events-auto', dialogOpen ? 'top-5' : 'bottom-5')}
    >
      {/* A dialog hides the rest of the window from a screen reader, except what says it is live. */}
      <div role="alert" aria-live="assertive">
        <ul className="flex flex-col gap-2">
          {failures.map((t) => (
            <One key={t.id} toast={t} onDone={() => dismiss(t.id)} />
          ))}
        </ul>
      </div>
      <div role="status" aria-live="polite">
        <ul className="flex flex-col gap-2">
          {others.map((t) => (
            <One key={t.id} toast={t} onDone={() => dismiss(t.id)} />
          ))}
        </ul>
      </div>
    </div>
  );
}
