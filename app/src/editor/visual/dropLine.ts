// SPDX-License-Identifier: AGPL-3.0-or-later

/** The line that shows where a file dropped on the writing would go. */
export class DropLine {
  private readonly line = document.createElement('div');
  constructor(private readonly host: HTMLElement) {
    this.line.className = 'q-drop-line';
    this.line.setAttribute('aria-hidden', 'true');
  }
  show({ left, top, bottom }: { left: number; top: number; bottom: number }) {
    Object.assign(this.line.style, { left: `${left}px`, top: `${top}px`, height: `${bottom - top}px` });
    if (!this.line.isConnected) this.host.append(this.line);
  }
  hide() {
    this.line.remove();
  }
}
