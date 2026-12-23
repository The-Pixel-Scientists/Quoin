// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The picture in a frame (issue #189): what it shows, for people who cannot
// see it, and whether it all fits or fills the frame. The file is in the
// document's folder by the time this opens.

import { useEffect, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import type { FramePicture } from '../app/backend.ts';

const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

export function FramePictureDialog({ picture, had, onChoose, onSave, onClose }: {
  /** The picture to put in, or null while there is nothing to ask. */
  picture: FramePicture | null;
  /** The frame holds a picture already. */
  had: boolean;
  /** Asks for another file. */
  onChoose: () => void;
  onSave: (picture: FramePicture) => void;
  onClose: () => void;
}) {
  const [alt, setAlt] = useState('');
  const [crop, setCrop] = useState(false);
  useEffect(() => {
    setAlt(picture?.alt ?? '');
    setCrop(picture?.crop ?? false);
  }, [picture]);
  const save = () => picture && onSave({ path: picture.path, alt: alt.trim(), crop });
  return (
    <Dialog
      open={picture !== null}
      onOpenChange={(open) => !open && onClose()}
      title={had ? 'Change the picture' : 'Add a picture to the frame'}
      description={picture ? `The picture is in the document's folder as ${picture.path}.` : undefined}
      actions={
        <>
          {had && (
            <Button className="mr-auto" onClick={onChoose}>
              Choose another file
            </Button>
          )}
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={save}>
            {had ? 'Save picture' : 'Add picture'}
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        What it shows
        <span className="font-normal text-muted">For people who cannot see it. A screen reader reads this out.</span>
        <textarea
          data-autofocus
          rows={2}
          value={alt}
          onChange={(e) => setAlt(e.target.value.replace(/[\r\n]+/g, ' '))}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              save();
            }
          }}
          className={field}
        />
      </label>
      <p className={`text-sm text-muted ${alt.trim() === '' ? '' : 'invisible'}`}>Without these words the picture is silent to a screen reader, and an accessible PDF export will ask for them.</p>
      <fieldset className="flex flex-wrap items-center gap-x-5 text-sm">
        <legend className="mb-1 font-semibold">In the frame</legend>
        {[
          { fills: false, label: 'Show all of it' },
          { fills: true, label: 'Fill the frame, and cut off what is outside' },
        ].map((way) => (
          <label key={way.label} className="flex min-h-9 cursor-pointer items-center gap-2">
            <input type="radio" name="fit" checked={crop === way.fills} onChange={() => setCrop(way.fills)} />
            {way.label}
          </label>
        ))}
      </fieldset>
    </Dialog>
  );
}
