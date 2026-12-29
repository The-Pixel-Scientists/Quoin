// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The maths editor (issue #20): a drawn field (MathLive) and the Typst it
// writes, side by side, kept in step. Either can be typed in. What is saved
// is the Typst box, through the mapper, which refuses maths that does not
// parse. MathLive loads the first time the dialog opens, so it costs
// nothing for documents with no maths.

import { useEffect, useRef, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { drawable, toTex, toTypst, unwrapMath, wrapMath } from './mathConvert.ts';
import type { Edit, SourceRange } from './model.ts';

/** The maths being edited: an equation's whole `$...$`, or a place to add one. */
export type MathTarget = { range: SourceRange; source: string; alt?: string; /** Start in the words, which is what was asked for. */ describe?: boolean } | { at: number; /** The line is empty, so it starts as one of its own. */ alone?: boolean };

/** What the dialog needs of MathLive: the custom element defined, and its settings. */
type Loader = () => Promise<unknown>;

const loadMathLive: Loader = async () => {
  const ml = await import('mathlive');
  // In full: MathLive works out a short one from where its own file is, which
  // it cannot tell in a desktop window.
  ml.MathfieldElement.fontsDirectory = new URL('/mathlive/fonts', location.href).href;
  ml.MathfieldElement.soundsDirectory = null;
};

interface FieldElement extends HTMLElement {
  value: string;
}

interface Props {
  target: MathTarget | null;
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
  /** An equation in words, for a document in English (issue #570). */
  inWords?: ((math: string) => Promise<string | null>) | undefined;
  /** Without it the drawn field comes first, and the Typst is a click away (#299). */
  expert?: boolean;
  /** Loads the drawn field; tests pass their own. */
  load?: Loader;
}

const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-mono text-sm font-normal';

export function MathDialog({ target, apply, onClose, inWords, expert = true, load = loadMathLive }: Props) {
  const [typst, setTypst] = useState('');
  const [block, setBlock] = useState(false);
  const [alt, setAlt] = useState('');
  const [noWords, setNoWords] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  const [drawn, setDrawn] = useState<'loading' | 'ready' | 'failed'>('loading');
  /** The drawn field holds something that has no Typst, so what would be saved is not what is drawn. */
  const [unread, setUnread] = useState(false);
  /** Whether the Typst was asked for, or is needed from the start: what the drawn field cannot hold is there to be read. */
  const [typstAsked, setTypstAsked] = useState(false);
  const host = useRef<HTMLDivElement>(null);
  const mf = useRef<FieldElement | null>(null);
  /** The field is being typed in, so its own input is not written back to it. */
  const fromField = useRef(false);

  const open = target !== null;
  const describing = target !== null && 'range' in target && target.describe === true;
  useEffect(() => {
    if (!target) return;
    const { body, block: b } = 'range' in target ? unwrapMath(target.source) : { body: '', block: target.alone === true };
    setTypst(body);
    setBlock(b);
    setAlt('range' in target ? (target.alt ?? '') : '');
    setNoWords(false);
    setRefused(null);
    setUnread(false);
    setTypstAsked(!drawable(body));
  }, [target]);

  const typstShown = expert || typstAsked || drawn === 'failed' || refused !== null;
  const fieldFirst = useRef(false);
  fieldFirst.current = !typstShown && !describing;

  // Make the drawn field once the dialog is open and its host is there.
  useEffect(() => {
    if (!open) return;
    let live = true;
    setDrawn('loading');
    load().then(
      () => {
        if (!live || !host.current) return;
        const el = document.createElement('math-field') as FieldElement;
        el.setAttribute('aria-label', 'Equation, drawn');
        el.className = 'q-mathfield';
        el.addEventListener('input', () => {
          const t = toTypst(el.value);
          setUnread(t === null);
          if (t === null) return;
          fromField.current = true;
          setTypst(t);
        });
        // Enter adds the equation, except in a matrix, where it makes a row.
        // The field says `change` for both, and also when it is left.
        let entered = false;
        el.addEventListener('keydown', (e) => (entered = e.key === 'Enter'), true);
        el.addEventListener('change', () => {
          if (!entered) return;
          entered = false;
          const now = el.value;
          setTimeout(() => live && el.value === now && saving.current());
        });
        host.current.replaceChildren(el);
        mf.current = el;
        setDrawn('ready');
        if (fieldFirst.current) el.focus();
      },
      () => live && setDrawn('failed'),
    );
    return () => {
      live = false;
      mf.current = null;
    };
  }, [open, load]);

  // Typing in the Typst box redraws the field.
  useEffect(() => {
    const el = mf.current;
    if (!el || drawn !== 'ready') return;
    if (fromField.current) {
      fromField.current = false;
      return;
    }
    const tex = toTex(typst);
    if (tex !== null) el.value = tex;
  }, [typst, drawn]);

  const save = async () => {
    if (!target || !typst.trim() || unread) return;
    const math = wrapMath(typst, block);
    const why = await apply('range' in target ? { op: 'replaceMath', from: target.range.start, to: target.range.end, math, alt: alt.trim() } : { op: 'insertMath', at: target.at, math, alt: alt.trim() });
    if (why) setRefused(why === 'That would not fit with what is around it, so nothing changed.' ? 'Typst cannot read that maths. Check the Typst box.' : why);
    else onClose();
  };

  const words = async () => {
    const said = await inWords!(wrapMath(typst, block)).catch(() => null);
    setNoWords(said === null);
    if (said !== null) setAlt(said);
  };

  const saving = useRef(() => {});
  saving.current = () => void save();

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={target && 'range' in target ? 'Edit equation' : 'Add an equation'}
      description={expert ? 'Write in the drawn field or in Typst; each follows the other. The Typst is what is saved.' : 'Type it in the box. Try x^2, 1/2 or sqrt.'}
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void save()} disabled={!typst.trim() || unread}>
            {target && 'range' in target ? 'Save equation' : 'Add equation'}
          </Button>
        </>
      }
    >
      <div ref={host} {...(typstShown || describing ? {} : { tabIndex: -1, 'data-autofocus': true })} className="min-h-12 rounded-md border border-divider bg-surface px-2 py-1 text-lg" />
      {drawn === 'loading' && <p className="text-sm text-muted">Loading the drawn editor…</p>}
      {drawn === 'failed' && <p className="text-sm text-muted">The drawn editor could not load. The Typst box still works.</p>}
      <p role="status" className={unread ? 'text-sm' : 'sr-only'}>
        {unread ? 'Part of this is not finished, or cannot be read. Finish it, or take it out.' : ''}
      </p>
      {!typstShown && (
        <Button variant="quiet" className="self-start" onClick={() => setTypstAsked(true)}>
          Show the Typst
        </Button>
      )}
      {typstShown && (
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Typst
          <textarea
            data-autofocus={describing ? undefined : true}
            autoFocus={typstAsked}
            rows={3}
            value={typst}
            onChange={(e) => {
              fromField.current = false;
              setUnread(false);
              // Once written in, it stays.
              setTypstAsked(true);
              setTypst(e.target.value);
            }}
            spellCheck={false}
            className={field}
          />
        </label>
      )}
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={block} onChange={(e) => setBlock(e.target.checked)} className="size-4 accent-(--color-accent)" />
        On its own line
      </label>
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        In words (optional)
        <textarea data-autofocus={describing ? true : undefined} aria-describedby="math-in-words" rows={2} value={alt} onChange={(e) => setAlt(e.target.value)} className="rounded-md border border-divider bg-surface px-2.5 py-2 text-sm font-normal" />
        <span id="math-in-words" className="font-normal text-muted">
          What a screen reader says, such as “x squared plus one”. An accessible PDF export asks for it.
        </span>
      </label>
      {inWords && (
        <div className="flex flex-wrap items-center gap-x-3">
          <Button variant="quiet" className="self-start" onClick={() => void words()} disabled={!typst.trim() || unread}>
            Put it in words
          </Button>
          <p role="status" className="text-sm text-muted">
            {noWords ? 'Quoin has no words for this one. Type them above.' : ''}
          </p>
        </div>
      )}
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
