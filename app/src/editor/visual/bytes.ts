// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The places in a document count its bytes. Drawing it after a letter asks for
// them several times over, for the text before and after (issue #526).

const encoder = new TextEncoder();
let kept: readonly (readonly [text: string, bytes: Uint8Array])[] = [];

/** The bytes of `text`, which are not to be changed. The last two texts are kept. */
export function bytesOf(text: string): Uint8Array {
  const known = kept.find(([t]) => t === text);
  if (known) return known[1];
  const bytes = encoder.encode(text);
  kept = [[text, bytes], ...kept.slice(0, 1)];
  return bytes;
}
