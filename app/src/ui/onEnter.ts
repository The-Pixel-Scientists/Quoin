// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Enter in a one-line box of a dialog, or on a choice in it, does what its main button does.

import type { KeyboardEvent } from 'react';

const PRESSED = ['button', 'submit'];

/** For the `onKeyDown` of what holds the boxes. Enter in a longer box, on a button or while an input method composes is left alone. */
export const onEnter = (go: () => void) => (e: KeyboardEvent) => {
  if (e.key !== 'Enter' || e.defaultPrevented || e.nativeEvent.isComposing) return;
  if (!(e.target instanceof HTMLInputElement) || PRESSED.includes(e.target.type)) return;
  e.preventDefault();
  // A key held down asks once.
  if (!e.repeat) go();
};
