// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Words at the right of a line whose first words are at the left (issue #424).
// CSS has nothing that fills up a line among words, so what stands between the
// two is made as wide as the room that the line has left.

/** The room each gap in `root` gets: a line shares what it has left among those in it. */
export function fitGaps(root: HTMLElement) {
  const gaps = [...root.querySelectorAll<HTMLElement>('.q-chip-gap')];
  // Not in jsdom, which lays nothing out.
  if (gaps.length === 0 || typeof Range.prototype.getClientRects !== 'function') return;
  for (const gap of gaps) gap.style.width = '0';
  const lines: { block: HTMLElement; middle: number; gaps: HTMLElement[] }[] = [];
  for (const gap of gaps) {
    const block = blockOf(gap, root);
    const { top, bottom } = gap.getBoundingClientRect();
    const middle = (top + bottom) / 2;
    const same = lines.at(-1);
    if (same?.block === block && middle > top && Math.abs(same.middle - middle) < (bottom - top) / 2) same.gaps.push(gap);
    else lines.push({ block, middle, gaps: [gap] });
  }
  const left = lines.map(roomIn);
  lines.forEach((line, n) => {
    for (const gap of line.gaps) gap.style.width = `${left[n]! / line.gaps.length}px`;
  });
}

function blockOf(gap: HTMLElement, root: HTMLElement): HTMLElement {
  let at = gap.parentElement;
  while (at && at !== root && getComputedStyle(at).display.startsWith('inline')) at = at.parentElement;
  return at ?? root;
}

/** How much of the line is empty after its last words. */
function roomIn({ block, middle, gaps }: { block: HTMLElement; middle: number; gaps: HTMLElement[] }): number {
  const style = getComputedStyle(block);
  const box = block.getBoundingClientRect();
  const toLeft = style.direction === 'rtl';
  const edge = toLeft ? box.left + parseFloat(style.borderLeftWidth) + parseFloat(style.paddingLeft) : box.right - parseFloat(style.borderRightWidth) - parseFloat(style.paddingRight);
  const last = gaps.at(-1)!;
  const range = document.createRange();
  range.setStartBefore(last);
  range.setEndAfter(block.lastChild!);
  let room = Infinity;
  for (const r of range.getClientRects()) {
    if (r.top > middle || r.bottom < middle) continue;
    room = Math.min(room, toLeft ? r.left - edge : edge - r.right);
  }
  // A little less, so that rounding never puts the last word on a new line.
  return Number.isFinite(room) ? Math.max(0, room - 1) : 0;
}
