// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The quiet line that names a shortcut after the person clicked the slower
// way (src/app/hints.ts). It sits at the foot of the side column, takes no
// focus, is read out politely and fades by itself.

import { dismissHint, useHint } from '../app/hints.ts';
import { Icon, Kbd } from '../ui/icons.tsx';

export function ShortcutHint() {
  const hint = useHint();
  return (
    <div role="status" aria-live="polite" className="min-h-0">
      {hint && (
        <p key={hint.at} className="flex animate-rise items-start gap-2 rounded-md bg-sunken px-2.5 py-2 text-xs text-muted">
          <span className="flex-1">
            Next time,{' '}
            <span className="inline-flex gap-0.5 align-baseline">
              {hint.keys.map((k) => (
                <Kbd key={k}>{k}</Kbd>
              ))}
            </span>{' '}
            will {hint.does}.
          </span>
          <button type="button" onClick={dismissHint} className="-m-0.5 inline-flex size-5 items-center justify-center rounded-sm hover:bg-surface hover:text-ink">
            <Icon name="close" className="size-3" />
            <span className="sr-only">Dismiss the tip</span>
          </button>
        </p>
      )}
    </div>
  );
}
