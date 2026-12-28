// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Pulling a lower corner of a picture to size it (issue #462). The picture
// follows the pointer, and the document hears of it once, when the button is
// let go.

import { follow } from './follow.ts';
import type { Stands } from './model.ts';

/** The least that a picture is pulled to, in pixels. */
const LEAST = 24;
/** So near the width of the text, in per cent, a picture is as wide as that. */
const FULL = 98;

/** The pixels in one of each measure, and the decimals it is worth writing with. */
const MEASURES: Record<string, { px: number; decimals: number }> = {
  cm: { px: 96 / 2.54, decimals: 1 },
  mm: { px: 96 / 25.4, decimals: 0 },
  in: { px: 96, decimals: 2 },
  pt: { px: 96 / 72, decimals: 0 },
};

/**
 * How a picture `px` wide is written, where the text is `room` wide: in the
 * measure that it `was` written in, or else as a share of the text.
 */
export function widthAs(was: string | null, px: number, room: number): string {
  const unit = /^[\d.]+(cm|mm|in|pt)$/.exec(was ?? '')?.[1];
  const measure = unit ? MEASURES[unit] : undefined;
  if (measure) return `${Number((px / measure.px).toFixed(measure.decimals))}${unit}`;
  const share = Math.round((px / room) * 100);
  return `${share >= FULL ? 100 : Math.max(share, 1)}%`;
}

/** Follows the pointer from `e`, on the handle of `frame` at its `side`. `done` gets the width then, and answers whether the document took it. */
export function dragCorner(frame: HTMLElement, side: 'left' | 'right', stands: Stands, was: string | null, e: MouseEvent, done: (width: string) => Promise<boolean>) {
  const box = getComputedStyle(frame.parentElement!);
  const room = frame.parentElement!.clientWidth - parseFloat(box.paddingLeft) - parseFloat(box.paddingRight);
  const before = frame.getBoundingClientRect().width;
  const style = frame.getAttribute('style') ?? '';
  const sized = frame.hasAttribute('data-sized');
  // One in the middle grows at both sides, so its corner keeps up with the
  // pointer only when it grows twice as much.
  const each = (side === 'left' ? -1 : 1) * (stands === 'middle' ? 2 : 1);
  let now = was ?? '';
  const back = () => {
    frame.setAttribute('style', style);
    frame.toggleAttribute('data-sized', sized);
  };
  follow(
    e,
    `q-sizing-${side}`,
    (by) => {
      now = widthAs(was, Math.max(Math.min(LEAST, room), Math.min(room, before + by * each)), room);
      frame.style.width = now;
      frame.toggleAttribute('data-sized', true);
      frame.dataset['width'] = now.replace(/(\d)([a-z%])/, '$1 $2').replace(' %', '%');
    },
    (moved, keep) => {
      delete frame.dataset['width'];
      if (!moved || !keep || now === was) back();
      else void done(now).then((taken) => taken || back());
    },
  );
}
