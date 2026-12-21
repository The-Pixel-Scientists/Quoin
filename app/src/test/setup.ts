// SPDX-License-Identifier: AGPL-3.0-or-later

import { cleanup } from '@testing-library/react';
import { afterEach } from 'vitest';

afterEach(() => {
  cleanup();
});

// jsdom has no layout, so nothing resizes; the preview only needs the constructor.
if (!('ResizeObserver' in globalThis)) {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}

// jsdom has no layout either for ProseMirror's scrolling into view: every
// rectangle is empty.
const noRects = function (this: unknown) {
  return [] as unknown as DOMRectList;
};
const emptyRect = () => new DOMRect(0, 0, 0, 0);
for (const proto of [Range.prototype, Text.prototype, Element.prototype] as { getClientRects?: unknown; getBoundingClientRect?: unknown }[]) {
  proto.getClientRects ??= noRects;
  proto.getBoundingClientRect ??= emptyRect;
}
