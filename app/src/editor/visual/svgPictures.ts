// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Charts as pictures for the clipboard (issue #560). Word takes no SVG from a
// copy, and a copy cannot wait for one to be turned into a PNG, so each is
// loaded ahead of time and drawn when it is wanted.

/** The most kept ready at once. */
const MOST = 60;
/** How much sharper than the screen it is, for a page on paper. */
const FINER = 2;

export interface Drawn {
  /** A PNG, as an address. */
  src: string;
  /** How wide it is on the page, in pixels. */
  width: number;
}

export class SvgPictures {
  private readonly held = new Map<string, HTMLImageElement>();

  /** Loads what is not loaded yet, and lets go of the rest. */
  ready(svgs: readonly string[]) {
    const wanted = new Set(svgs.slice(0, MOST));
    for (const svg of this.held.keys()) if (!wanted.has(svg)) this.held.delete(svg);
    for (const svg of wanted) {
      if (this.held.has(svg)) continue;
      const image = new Image();
      image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
      this.held.set(svg, image);
    }
  }

  /** `svg` as a picture, or null when it is not to be had. */
  drawn(svg: string): Drawn | null {
    const image = this.held.get(svg);
    if (!image?.complete || !image.naturalWidth) return null;
    const canvas = document.createElement('canvas');
    canvas.width = image.naturalWidth * FINER;
    canvas.height = image.naturalHeight * FINER;
    try {
      const on = canvas.getContext('2d');
      if (!on) return null;
      // Paper is white, and Word shows what has no ground in grey while it is selected.
      on.fillStyle = 'white';
      on.fillRect(0, 0, canvas.width, canvas.height);
      on.drawImage(image, 0, 0, canvas.width, canvas.height);
      return { src: canvas.toDataURL('image/png'), width: image.naturalWidth };
    } catch {
      // Some web views will not hand over a drawing made from an SVG.
      return null;
    }
  }
}
