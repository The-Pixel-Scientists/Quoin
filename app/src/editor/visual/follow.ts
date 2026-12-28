// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Following the pointer while something in the writing is dragged, such as
// the edge of a column (issue #431) or the corner of a picture (issue #462).

/** Less than this is a click with an unsteady hand. */
const MOVED = 3;

/**
 * Follows the pointer from `e`, which pressed the button. `move` gets how far
 * it has gone sideways, in pixels, once it is clear that it moves. `end` is
 * told once whether it moved, and whether to keep that: Escape keeps nothing.
 * The whole window has the class `pointer` meanwhile.
 */
export function follow(e: MouseEvent, pointer: string, move: (by: number) => void, end: (moved: boolean, keep: boolean) => void) {
  let moved = false;
  const onMove = (m: MouseEvent) => {
    const by = m.clientX - e.clientX;
    if (!moved && Math.abs(by) < MOVED) return;
    moved = true;
    move(by);
  };
  const stop = (keep: boolean) => {
    window.removeEventListener('mousemove', onMove);
    window.removeEventListener('mouseup', onUp);
    window.removeEventListener('keydown', onKey, true);
    document.documentElement.classList.remove(pointer);
    end(moved, keep);
  };
  const onUp = (m: MouseEvent) => {
    onMove(m);
    stop(true);
  };
  const onKey = (k: KeyboardEvent) => {
    if (k.key !== 'Escape') return;
    k.preventDefault();
    k.stopPropagation();
    stop(false);
  };
  window.addEventListener('mousemove', onMove);
  window.addEventListener('mouseup', onUp);
  window.addEventListener('keydown', onKey, true);
  document.documentElement.classList.add(pointer);
}
