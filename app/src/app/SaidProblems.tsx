// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Tells a screen reader when the document stops drawing, and when it draws
// again. The counts at the foot of the window change with every word typed,
// so they are there to be read but are not read out (issue #265).

import { useEffect, useState } from 'react';

import type { Diagnostic } from './backend.ts';

/** How long the errors stay the same before they are said. Half-typed Typst is wrong at every other letter. */
export const SETTLED_MS = 1500;

export function SaidProblems({ problems }: { problems: readonly Diagnostic[] }) {
  const [said, setSaid] = useState('');
  const words = problems.length === 0 ? '' : `${problems.length === 1 ? '1 error' : `${problems.length} errors`}: ${problems[0]!.message}`;
  useEffect(() => {
    const timer = setTimeout(() => setSaid((was) => words || (was ? 'No errors now.' : '')), SETTLED_MS);
    return () => clearTimeout(timer);
  }, [words]);
  return (
    <p role="status" className="sr-only">
      {said}
    </p>
  );
}
