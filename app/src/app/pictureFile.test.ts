// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, renderHook, waitFor } from '@testing-library/react';
import { expect, it, vi } from 'vitest';

import type { Edit, Picture } from '../editor/visual/model.ts';
import type { VisualEditorHandle } from '../editor/visual/VisualEditor.tsx';
import { usePictureFile } from './pictureFile.ts';

const quay = (more: Partial<Picture> = {}): Picture => ({ call: { start: 8, end: 60 }, path: '/assets/quay.jpg', alt: 'A quay', look: { width: '80%', stands: 'middle', fixed: true }, ...more });

/** The writing with one picture in it, which takes on what is sent. */
function setup(picture: Picture, refuses: string | null = null, picked: string | null = 'assets/new.png') {
  let now = picture;
  const sent: Edit[] = [];
  const pane = {
    current: {
      reveal: () => {},
      picture: (at?: number) => (at === now.call.start ? now : null),
      apply: async (e: Edit) => {
        sent.push(e);
        if (refuses === null && e.op === 'setPicture') now = { ...now, path: `/${e.path}`, look: { ...now.look!, ...(e.width ? { width: e.width } : {}) } };
        return refuses;
      },
    } as unknown as VisualEditorHandle,
  };
  const turnPicture = vi.fn(async (_file: string, path: string) => ({ path: `${path.slice(1)}+`, wider: path.endsWith('+') ? 2 : 0.5 }));
  const [say, takeBack] = [vi.fn(), vi.fn()];
  const pick = async () => picked;
  const { result } = renderHook(() => usePictureFile({ pane, file: 'main.typ', backend: { turnPicture }, pick, takeBack, say }));
  return { sent, turnPicture, say, takeBack, does: result.current };
}

it('turns a picture once for each click, and keeps it as large as it was (issue #496)', async () => {
  const { sent, turnPicture, does } = setup(quay());
  // The second before the first is done.
  act(() => (does.turn(quay()), does.turn(quay(), 3)));
  await waitFor(() => expect(sent).toHaveLength(2));
  expect(turnPicture.mock.calls).toEqual([
    ['main.typ', '/assets/quay.jpg', 1],
    ['main.typ', '/assets/quay.jpg+', 3],
  ]);
  expect(sent).toEqual([
    { op: 'setPicture', from: 8, to: 60, path: 'assets/quay.jpg+', width: '40%' },
    { op: 'setPicture', from: 8, to: 60, path: 'assets/quay.jpg++', width: '80%' },
  ]);
});

it('gives no width to one that has none or stands beside another, and says why a drawing stays', async () => {
  for (const look of [{ stands: 'middle' }, { width: '100%', stands: 'middle', beside: true }] as Picture['look'][]) {
    const { sent, does } = setup(quay({ look }));
    act(() => does.turn(quay({ look })));
    await waitFor(() => expect(sent).toEqual([{ op: 'setPicture', from: 8, to: 60, path: 'assets/quay.jpg+' }]));
  }
  const { say, turnPicture, does } = setup(quay());
  act(() => does.turn(quay({ path: 'map.svg' })));
  expect(say).toHaveBeenCalledWith(expect.stringMatching(/another kind/));
  expect(turnPicture).not.toHaveBeenCalled();
});

it('puts another picture in the place of one, and asks after its alt text (issue #495)', async () => {
  const { sent, say, does } = setup(quay());
  await act(() => does.replace(quay()));
  expect(sent).toEqual([{ op: 'setPicture', from: 8, to: 60, path: 'assets/new.png' }]);
  expect(say).toHaveBeenCalledWith(expect.stringMatching(/alt text/));

  // Nobody picked one.
  const none = setup(quay(), null, null);
  await act(() => none.does.replace(quay()));
  expect(none.sent).toEqual([]);

  // One that could not go in is not left in the folder.
  const refused = setup(quay(), 'The document is still loading.');
  await act(() => refused.does.replace(quay()));
  expect(refused.takeBack).toHaveBeenCalledWith('assets/new.png');
  expect(refused.say).toHaveBeenCalledWith('The document is still loading.', 'danger');
});
