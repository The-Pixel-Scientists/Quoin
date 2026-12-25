// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Typst's drawing of a page has an element for each letter, which uses the
// letter's shape from a list. A web view makes a copy of the shape for each,
// some three thousand to a page, and that held the window for a third of a
// second whenever a page was drawn again (issue #314). Here the letters of a
// run of words are one shape. It looks the same.

const SHAPE = /<symbol id="(g[0-9A-F]+)" overflow="visible"><path d="([^"]*)"[^>]*\/><\/symbol>/g;
// Only letters in one plain colour: a shade is worked out for each shape by itself.
const LETTER = /<use xlink:href="#(g[0-9A-F]+)" x="([^"]*)" y="([^"]*)" fill="(#[0-9a-f]+)" fill-rule="nonzero"\/>/g;
const RUN = /(?:<use xlink:href="#g[0-9A-F]+" x="[^"]*" y="[^"]*" fill="#[0-9a-f]+" fill-rule="nonzero"\/>){2,}/g;

/** Every shape starts from here, and goes on by steps from the point before. */
const ORIGIN = 'M 0 0';

export function inRuns(svg: string): string {
  const shapes = new Map<string, string>();
  for (const [, id, d] of svg.matchAll(SHAPE)) if (d!.startsWith(ORIGIN) && !/[A-Y]/.test(d!.slice(1))) shapes.set(id!, d!.slice(ORIGIN.length));
  if (shapes.size === 0) return svg;
  return svg.replace(RUN, (run) => {
    let out = '';
    let d = '';
    let colour = '';
    const end = () => {
      if (d) out += `<path fill="${colour}" fill-rule="nonzero" d="${d}"/>`;
      d = '';
    };
    for (const [, id, x, y, fill] of run.matchAll(LETTER)) {
      const shape = shapes.get(id!);
      if (shape === undefined) return run;
      if (fill !== colour) end();
      colour = fill!;
      d += `M ${x} ${y}${shape}`;
    }
    end();
    return out;
  });
}
