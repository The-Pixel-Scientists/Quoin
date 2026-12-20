// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Short messages after an action, at the foot of the window. A failure is
// announced at once; anything else politely. Each closes itself after a while
// unless the pointer or focus is on it. While a dialog is open they move to
// the top of the window, clear of the dialog's buttons at its foot.

import { useEffect, useState } from 'react';

import { cx } from '../fairfold/cx.ts';
import { useStore } from '../app/store.tsx';
import type { Toast } from '../app/store.tsx';
import { Icon } from '../ui/icons.tsx';

function One({ toast, onDone }: { toast: Toast; onDone: () => void }) {
  const [held, setHeld] = useState(false);
  useEffect(() => {
    if (held) return;
    const t = setTimeout(onDone, toast.tone === 'danger' ? 9000 : 5000);
    return () => clearTimeout(t);
  }, [held, onDone, toast.tone]);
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
      <Icon name={toast.tone === 'danger' ? 'close' : 'check'} className={cx('mt-0.5', toast.tone === 'danger' ? 'text-danger' : toast.tone === 'success' ? 'text-success' : 'text-muted')} />
      <p className="flex-1">{toast.text}</p>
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

export function Toasts() {
  const dialogOpen = useDialogOpen();
  const { toasts, dismiss } = useStore();
  const failures = toasts.filter((t) => t.tone === 'danger');
  const others = toasts.filter((t) => t.tone !== 'danger');
  return (
    <div
      data-placement={dialogOpen ? 'top' : 'bottom'}
      className={cx('pointer-events-none fixed right-5 z-[60] flex flex-col items-end gap-2 [&_li]:pointer-events-auto', dialogOpen ? 'top-5' : 'bottom-5')}
    >
      <div role="alert">
        <ul className="flex flex-col gap-2">
          {failures.map((t) => (
            <One key={t.id} toast={t} onDone={() => dismiss(t.id)} />
          ))}
        </ul>
      </div>
      <div role="status">
        <ul className="flex flex-col gap-2">
          {others.map((t) => (
            <One key={t.id} toast={t} onDone={() => dismiss(t.id)} />
          ))}
        </ul>
      </div>
    </div>
  );
}
