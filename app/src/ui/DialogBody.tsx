// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The scrolling middle of a long dialog. The shared dialog scrolls as a
// whole, so in a short window its buttons fell below the edge, and focusing
// a button at the foot opened it scrolled to the end (#116). Content in
// here scrolls on its own and the title and buttons stay in view.

import type { ReactNode } from 'react';

export function DialogBody({ children }: { children: ReactNode }) {
  return (
    // Its controls take focus, and focus scrolls them into view, so the
    // keyboard reaches everything without the region itself taking focus.
    // `relative` keeps visually hidden inputs, which are placed absolutely,
    // inside the scrolling box rather than stretching the dialog.
    <div className="relative -mx-1 min-h-0 shrink overflow-y-auto px-1 py-0.5">{children}</div>
  );
}
