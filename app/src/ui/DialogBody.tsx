// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The scrolling middle of a long dialog. The shared dialog scrolls as a
// whole, so in a short window its buttons fell below the edge, and focusing
// a button at the foot opened it scrolled to the end (#116). Content in
// here scrolls on its own and the title and buttons stay in view.

import type { KeyboardEventHandler, ReactNode } from 'react';

export function DialogBody({ children, label, onKeyDown }: { children: ReactNode; onKeyDown?: KeyboardEventHandler; /** Names a body with no controls, which takes the keyboard itself so that it can be scrolled. */ label?: string }) {
  return (
    // Its controls take focus, so the keyboard reaches everything without the
    // region itself taking focus. When Tab goes round from the last control
    // to the first, Radix asks for no scrolling, so that is done here.
    // `relative` keeps visually hidden inputs, which are placed absolutely,
    // inside the scrolling box rather than stretching the dialog. The room on
    // the right is for a scroll bar that is drawn over the content, as on
    // Linux, where it took the clicks meant for what was under it.
    <div {...(label === undefined ? {} : { role: 'region', 'aria-label': label, tabIndex: 0, 'data-autofocus': true })} onKeyDown={onKeyDown} onFocus={(e) => e.target !== e.currentTarget && e.target.scrollIntoView?.({ block: 'nearest' })} className="relative -mr-4 -ml-1 min-h-0 shrink overflow-y-auto pr-4 pl-1 py-0.5">{children}</div>
  );
}
