// SPDX-License-Identifier: AGPL-3.0-or-later

/**
 * What acts on the cursor waits for the letters typed before it.
 *
 * Each letter goes to the shell and comes back in the page, which takes a
 * moment in a very long document or on a slow computer. A key such as an
 * arrow or Enter that did its work at once would leave the letters behind it
 * to land in the place it went to (issue #323). So while any are on their
 * way, such a key is held, and pressed again once they are in.
 */

import { AllSelection, TextSelection } from 'prosemirror-state';
import type { EditorView } from 'prosemirror-view';

import { CellsSelection } from './cells.ts';
import { matches, moveOf } from '../../shell/shortcuts.ts';
import type { ShortcutCommand } from '../../shell/shortcuts.ts';
import { isMac } from '../../ui/icons.tsx';

const MOVES: readonly string[] = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'];

const COMMANDS: readonly ShortcutCommand[] = ['bold', 'italic', 'underline', 'highlight', 'strike', 'superscript', 'subscript', 'capitals', 'larger', 'smaller', 'copy-look', 'give-look', 'quotation', 'heading-1', 'heading-2', 'heading-3', 'plain', 'spelling', 'footnote', 'reference', 'citation', 'link', 'math', 'comment'];

const isMod = (e: KeyboardEvent) => e.metaKey || e.ctrlKey;
const isSelectAll = (e: KeyboardEvent) => isMod(e) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'a';

/** Whether a key does its work where the cursor is, other than writing or taking away letters. */
export function actsOnCursor(e: KeyboardEvent, key: string, shortcuts: Record<ShortcutCommand, string>): boolean {
  if (key === 'Enter' || MOVES.includes(key) || isSelectAll(e)) return true;
  // Ctrl+Space, and with Shift.
  if (key === ' ') return e.ctrlKey;
  if (key === 'Tab') return !isMod(e) && !e.altKey;
  return moveOf(e) !== null || COMMANDS.some((c) => matches(e, shortcuts[c]));
}

/** The step a browser takes for a key, as `Selection.modify` names it. */
function stepOf(e: KeyboardEvent): [direction: string, by: string] | null {
  const byWord = isMac ? e.altKey : e.ctrlKey;
  const toEnd = isMac && e.metaKey;
  switch (e.key) {
    case 'ArrowLeft':
      return ['left', toEnd ? 'lineboundary' : byWord ? 'word' : 'character'];
    case 'ArrowRight':
      return ['right', toEnd ? 'lineboundary' : byWord ? 'word' : 'character'];
    case 'ArrowUp':
      return ['backward', toEnd ? 'documentboundary' : byWord ? 'paragraph' : 'line'];
    case 'ArrowDown':
      return ['forward', toEnd ? 'documentboundary' : byWord ? 'paragraph' : 'line'];
    // On a Mac these scroll, and leave the cursor.
    case 'Home':
      return isMac ? null : ['backward', e.ctrlKey ? 'documentboundary' : 'lineboundary'];
    case 'End':
      return isMac ? null : ['forward', e.ctrlKey ? 'documentboundary' : 'lineboundary'];
    default:
      return null;
  }
}

/** Presses a key that was held. What the editor leaves to the browser is done here, as a browser does it only for a real key. */
export function pressAgain(view: EditorView, e: KeyboardEvent): void {
  const { key, code, keyCode, shiftKey, ctrlKey, altKey, metaKey } = e;
  // It has been through the rest of the window once.
  const again = new KeyboardEvent('keydown', { key, code, keyCode, shiftKey, ctrlKey, altKey, metaKey, cancelable: true, bubbles: false });
  if (!view.dom.dispatchEvent(again)) return;
  if (isSelectAll(e)) return view.dispatch(view.state.tr.setSelection(new AllSelection(view.state.doc)));
  const step = stepOf(e);
  const chosen = view.dom.ownerDocument.getSelection();
  if (!step || !chosen || !view.hasFocus() || typeof chosen.modify !== 'function') return;
  chosen.modify(shiftKey ? 'extend' : 'move', ...step);
  const { anchorNode, anchorOffset, focusNode, focusOffset } = chosen;
  if (!anchorNode || !focusNode || !view.dom.contains(anchorNode) || !view.dom.contains(focusNode)) return;
  const { doc } = view.state;
  const at = (node: Node, offset: number) => doc.resolve(view.posAtDOM(node, offset));
  const [from, to] = [at(anchorNode, anchorOffset), at(focusNode, focusOffset)];
  view.dispatch(view.state.tr.setSelection(CellsSelection.between(from, to) ?? TextSelection.between(from, to)).scrollIntoView());
}
