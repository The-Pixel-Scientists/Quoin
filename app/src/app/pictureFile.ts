// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Gives a picture of the writing another file: one that somebody picks
// (issue #495), or the same picture turned by a quarter (issue #496).

import { useCallback, useRef, type RefObject } from 'react';

import { widthAfter } from '../editor/visual/CropDialog.tsx';
import type { Picture } from '../editor/visual/model.ts';
import { canCrop } from '../editor/visual/pictures.ts';
import type { VisualEditorHandle } from '../editor/visual/VisualEditor.tsx';
import type { Backend } from './backend.ts';

interface Given {
  pane: RefObject<VisualEditorHandle | null>;
  /** The file that is open. */
  file: string | null;
  backend: Pick<Backend, 'turnPicture'>;
  /** Asks for a picture and copies it into the folder. */
  pick: () => Promise<string | null>;
  takeBack: (path: string) => void;
  say: (words: string, tone?: 'neutral' | 'danger') => void;
}

export function usePictureFile({ pane, file, backend, pick, takeBack, say }: Given) {
  /** The last turn, as two clicks turn it twice. */
  const turning = useRef<Promise<void>>(Promise.resolve());

  const turn = useCallback(
    (picture: Picture, quarters: 1 | 3 = 1) => {
      if (!canCrop(picture.path)) return say('Quoin can turn PNG, JPEG, GIF and WebP pictures. This one is of another kind.');
      const once = async () => {
        const now = pane.current?.picture(picture.call.start);
        if (!now || !file) return;
        // It is the one that Find anything and the keyboard are for from here on.
        pane.current?.reveal(now.call.start);
        try {
          const turned = await backend.turnPicture?.(file, now.path, quarters);
          if (!turned) return;
          // It lies on its side now, so what was its height is its width.
          const width = now.look?.width && !now.look.beside && turned.wider !== 1 ? { width: widthAfter(now.look.width, turned.wider) } : {};
          const why = await pane.current?.apply({ op: 'setPicture', from: now.call.start, to: now.call.end, path: turned.path, ...width }, true);
          if (why) say(why, 'danger');
        } catch (e) {
          say(String(e), 'danger');
        }
      };
      turning.current = turning.current.then(once);
    },
    [pane, file, backend, say],
  );

  const replace = useCallback(
    async (picture: Picture) => {
      pane.current?.reveal(picture.call.start);
      const path = await pick();
      const now = path && pane.current?.picture(picture.call.start);
      if (!now || now.path.replace(/^\//, '') === path) return;
      const why = await pane.current?.apply({ op: 'setPicture', from: now.call.start, to: now.call.end, path }, true);
      if (why) {
        takeBack(path);
        say(why, 'danger');
      } else if (now.alt) say('The alt text is as it was. Check that it says what the new picture shows.');
    },
    [pane, pick, takeBack, say],
  );

  return { turn, replace };
}
