// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { CropDialog, widthAfter } from './CropDialog.tsx';
import type { Picture } from './model.ts';
import { canCrop } from './pictures.ts';

const boat: Picture = { call: { start: 8, end: 60 }, path: '/assets/boat.jpg', alt: 'A boat', look: { width: '80%', stands: 'middle', fixed: true } };

describe('cropping a picture (issue #410)', () => {
  beforeEach(() => {
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL: () => 'blob:whole', revokeObjectURL: () => {} }));
    // The events made here have no pointer behind them to hold.
    vi.spyOn(HTMLElement.prototype, 'setPointerCapture').mockImplementation(() => {});
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({ x: 0, y: 0, width: 200, height: 100 } as DOMRect);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  const open = (picture = boat, whole: { path: string; wider: number } | null = null, refuses: string | null = null) => {
    const sent: unknown[] = [];
    const cropPicture = vi.fn(async (_file: string, _path: string, _area: object) => 'assets/boat-cropped.jpg');
    const takeBack = vi.fn(async () => true);
    const onClose = vi.fn();
    const backend = { picture: async () => new ArrayBuffer(1), cropPicture, takeBack, wholePicture: async () => whole };
    const apply = async (e: unknown) => {
      sent.push(e);
      return refuses;
    };
    render(<CropDialog picture={picture} url="blob:shown" file="main.typ" backend={backend} apply={apply} onClose={onClose} />);
    return { sent, cropPicture, takeBack, onClose };
  };
  const box = (name: string) => screen.getByRole<HTMLInputElement>('spinbutton', { name });

  it('cuts off what the boxes say, and keeps what is left as large as it was', async () => {
    const { sent, cropPicture, onClose } = open();
    const crop = screen.getByRole<HTMLButtonElement>('button', { name: 'Crop' });
    expect(crop.disabled).toBe(true);
    fireEvent.change(box('Left'), { target: { value: '25' } });
    fireEvent.change(box('Bottom'), { target: { value: '10' } });
    expect(crop.disabled).toBe(false);
    // Enter in a box crops.
    fireEvent.keyDown(box('Bottom'), { key: 'Enter' });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(cropPicture).toHaveBeenCalledWith('main.typ', '/assets/boat.jpg', { left: 0.25, top: 0, right: 1, bottom: 0.9 });
    expect(sent).toEqual([{ op: 'setPicture', from: 8, to: 60, path: 'assets/boat-cropped.jpg', width: '60%' }]);
  });

  it('follows the mouse, and always leaves something', () => {
    open();
    const frame = document.querySelector<HTMLElement>('.q-crop-frame')!;
    const drag = (on: Element, x: number, y: number) => {
      fireEvent.pointerDown(on, { button: 0, clientX: 0, clientY: 0 });
      fireEvent.pointerMove(on, { clientX: x, clientY: y });
      fireEvent.pointerUp(on);
    };
    const cuts = () => ['Left', 'Top', 'Right', 'Bottom'].map((n) => Number(box(n).value));
    drag(frame.querySelector('[data-edges="left top"]')!, 40, 10);
    drag(frame.querySelector('[data-edges="right"]')!, -20, 50);
    expect(cuts()).toEqual([20, 10, 10, 0]);
    // The whole frame goes no further than the picture does.
    drag(frame, 100, -100);
    expect(cuts()).toEqual([30, 0, 0, 10]);
    drag(frame.querySelector('[data-edges="left"]')!, 900, 0);
    expect(cuts()).toEqual([98, 0, 0, 10]);
    // Once let go, it stays.
    fireEvent.pointerMove(frame, { clientX: 5, clientY: 5 });
    expect(cuts()).toEqual([98, 0, 0, 10]);
  });

  it('goes back to the whole picture', async () => {
    const cropped = { ...boat, path: '/assets/boat-cropped.jpg', look: { ...boat.look!, width: '40%' } };
    const { sent, cropPicture, onClose } = open(cropped, { path: 'assets/boat.jpg', wider: 2 });
    fireEvent.click(await screen.findByRole('button', { name: 'Show the whole picture' }));
    const use = await screen.findByRole('button', { name: 'Use the whole picture' });
    expect(document.querySelector<HTMLImageElement>('.q-crop img')!.src).toBe('blob:whole');
    expect(document.activeElement).toBe(box('Left'));
    fireEvent.click(use);
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(cropPicture).not.toHaveBeenCalled();
    expect(sent).toEqual([{ op: 'setPicture', from: 8, to: 60, path: 'assets/boat.jpg', width: '80%' }]);
  });

  it('leaves no file behind when the change is refused', async () => {
    const { takeBack, onClose } = open(boat, null, 'The document is still loading.');
    fireEvent.change(box('Top'), { target: { value: '50' } });
    fireEvent.click(screen.getByRole('button', { name: 'Crop' }));
    expect((await screen.findByRole('alert')).textContent).toBe('The document is still loading.');
    await waitFor(() => expect(takeBack).toHaveBeenCalledWith('assets/boat-cropped.jpg'));
    expect(onClose).not.toHaveBeenCalled();
  });

  it('knows which pictures it is for, and how wide one is then', () => {
    expect(['a.png', 'B.JPG', 'c.webp', 'd.svg', 'e.pdf', 'f'].map(canCrop)).toEqual([true, true, true, false, false, false]);
    expect([widthAfter('80%', 0.5), widthAfter('6cm', 1 / 3), widthAfter('80%', 2), widthAfter('auto', 0.5)]).toEqual(['40%', '2cm', '100%', 'auto']);
  });
});
