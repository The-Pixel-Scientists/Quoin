// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Line icons on a 16px grid at Fairfold's 1.5 stroke. Decoration only: every
// one sits beside words that say the same.

import type { ReactNode } from 'react';

import { cx } from '../fairfold/cx.ts';

const paths = {
  search: (
    <>
      <circle cx="7" cy="7" r="4.25" />
      <path d="m10.25 10.25 3.5 3.5" />
    </>
  ),
  open: <path d="M2 4.25A1.25 1.25 0 0 1 3.25 3H6.5l1.5 1.5h4.75A1.25 1.25 0 0 1 14 5.75V12a1.25 1.25 0 0 1-1.25 1.25h-9.5A1.25 1.25 0 0 1 2 12z" />,
  file: (
    <>
      <path d="M4 1.75h5.5L12.5 4.75v9.5H4z" />
      <path d="M9.25 1.75v3.25h3.25" />
    </>
  ),
  text: (
    <>
      <path d="M4 1.75h5.5L12.5 4.75v9.5H4z" />
      <path d="M9.25 1.75v3.25h3.25M6.25 8.5h4M6.25 11h4" />
    </>
  ),
  page: (
    <>
      <rect x="3.5" y="1.75" width="9" height="12.5" rx="1" />
      <path d="M5.75 5h4.5M5.75 7.5h4.5M5.75 10h2.5" />
    </>
  ),
  save: <path d="M3 2.5h8l2 2v9H3zM5.5 2.5v3h4.5v-3M5 13.5V9.5h6v4" />,
  export: <path d="M8 2.5v8M4.75 5.75 8 2.5l3.25 3.25M3 10.5v3h10v-3" />,
  import: <path d="M8 2.5v8M4.75 7.25 8 10.5l3.25-3.25M3 10.5v3h10v-3" />,
  history: (
    <>
      <circle cx="8" cy="8" r="5.75" />
      <path d="M8 4.75V8l2.25 1.5" />
    </>
  ),
  close: <path d="M4 4l8 8M12 4l-8 8" />,
  plus: <path d="M8 3.5v9M3.5 8h9" />,
  minus: <path d="M3.5 8h9" />,
  chevron: <path d="m6 3.5 4.5 4.5L6 12.5" />,
  check: <path d="m3.5 8.5 3 3 6-7" />,
  alert: <path d="M8 2.5 14 13H2zM8 6.5v3M8 11.25v.25" />,
  info: (
    <>
      <circle cx="8" cy="8" r="5.75" />
      <path d="M8 7.25v3.75M8 5v.25" />
    </>
  ),
  code: <path d="m5.5 4.5-3.5 3.5 3.5 3.5M10.5 4.5l3.5 3.5-3.5 3.5" />,
} as const satisfies Record<string, ReactNode>;

export type IconName = keyof typeof paths;

export function Icon({ name, className }: { name: IconName; className?: string }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 16 16"
      className={cx('size-4 shrink-0', className)}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {paths[name]}
    </svg>
  );
}

/** A keyboard shortcut, as the system writes it. */
export function Kbd({ children }: { children: ReactNode }) {
  return (
    <kbd className="inline-flex min-w-5 items-center justify-center rounded-sm border border-divider bg-surface px-1 font-sans text-xs text-muted shadow-(--shadow-raised)">
      {children}
    </kbd>
  );
}

export const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
export const isWindows = typeof navigator !== 'undefined' && /Win/.test(navigator.platform || navigator.userAgent);
export const modKey = isMac ? '⌘' : 'Ctrl';

/** A shortcut as words, such as Ctrl+1, or ⌘1 on a Mac. */
export const shortcut = (key: string) => (isMac ? `⌘${key}` : `Ctrl+${key}`);
