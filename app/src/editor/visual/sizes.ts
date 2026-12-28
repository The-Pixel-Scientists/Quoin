// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Sizes for some words among others (issue #475). Each is a share of the size
// around them, so they go together still when that changes.

/** In hundredths, with what each is called. */
export const SIZES = [
  [65, 'Very small'],
  [80, 'Small'],
  [100, 'As the words around it'],
  [125, 'Large'],
  [150, 'Larger'],
  [200, 'Twice as large'],
  [300, 'Three times as large'],
] as const;

/** `#text(size: ..)` as a style sheet has it, or null for what Typst works out. */
export const sizeOf = (typst: string): string | null => (/^\d+(\.\d+)?(em|pt|mm|cm|in)$/.test(typst) ? typst : null);

/** The hundredths of a size like `1.5em`. One in points is none of ours, and starts from the words around it. */
export const shareOf = (size: string | null): number => (size?.endsWith('em') ? Math.round(parseFloat(size) * 100) : 100);

/** The next size up or down, or the same at the end of them. */
export function nextSize(now: number, up: boolean): number {
  const all: number[] = SIZES.map(([n]) => n);
  return (up ? all.find((n) => n > now) : all.findLast((n) => n < now)) ?? now;
}
