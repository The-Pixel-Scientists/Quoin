// SPDX-License-Identifier: AGPL-3.0-or-later

import { cx } from '../fairfold/cx.ts';

/**
 * Quoin's mark, as the small app icon draws it (src-tauri/icons/source):
 * lines of type set right aligned against a printer's-red wedge. The lines
 * are the text colour, so they follow the scheme. Decoration only.
 */
export function QuoinMark({ className }: { className?: string }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 1024 1024" className={cx('h-5 w-5 shrink-0', className)}>
      <g fill="currentColor">
        <rect x="100" y="230" width="560" height="120" rx="60" />
        <rect x="230" y="440" width="430" height="120" rx="60" />
        <rect x="100" y="650" width="560" height="120" rx="60" />
      </g>
      <path d="M720 230 L924 230 L720 794 Z" fill="var(--color-quoin-red)" stroke="var(--color-quoin-red)" strokeWidth="24" strokeLinejoin="round" />
    </svg>
  );
}
