// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Styles a person makes while writing (#305): a name, how it looks, and
// whether it is for a whole paragraph or some words. Changing one changes it
// wherever it is used.

import { useEffect, useId, useState } from 'react';
import type { CSSProperties } from 'react';

import type { FontFamily } from '../../app/backend.ts';
import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { cleanColour, hardToRead } from '../../template/look.ts';
import { FontRow } from '../../ui/FontRow.tsx';
import type { Style } from './model.ts';
import { HANGING, PLAIN_LOOK, lookRules } from './styleLook.ts';
import type { StyleLook } from './styleLook.ts';

/** A style to keep: `name` is the function's, for one that is there already. */
export interface WantedStyle {
  name: string | null;
  label: string;
  paragraph: boolean;
  look: StyleLook;
  /** The one Return goes on with after a paragraph in it, or `none`. Without one it is the same again. */
  next?: string;
}

interface Props {
  /** The document's styles. Only its own have a look, and can be changed. */
  styles: { paragraph: readonly Style[]; character: readonly Style[] };
  /** The style the cursor is in, by its name. */
  now: string | null;
  /** What a new one can be used on at once: the paragraph, and the selected words. */
  use: { paragraph: boolean; words: boolean };
  /** How high the document's text is, in points. */
  points?: number;
  families?: (() => Promise<FontFamily[]>) | undefined;
  /** Keeps it, and uses a new one where the cursor is. Answers why it could not, or null. */
  save: (style: WantedStyle) => Promise<string | null>;
  onClose: () => void;
}

const field = 'min-h-control rounded-md border border-divider bg-surface px-2 text-sm text-ink';
const NEW = '';
const SIZES = [8, 9, 10, 11, 12, 13, 14, 16, 18, 20, 24, 28, 36];
const INDENTS = [0.5, 1, 1.5, 2, 3];
const HANGS = [0.5, 1, HANGING, 2, 3];
const TICKS = [
  ['bold', 'Bold'],
  ['italic', 'Italic'],
  ['underline', 'Underline'],
  ['smallCaps', 'Small capitals'],
] as const;

/** The page, which is white however the window looks. */
const PAPER: CSSProperties = { background: '#fff', color: '#1a1a1a' };

/** A colour that can also be none. */
function Colour({ label, start, value, onChange }: { label: string; /** What ticking it starts from. */ start: string; value: string | null; onChange: (colour: string | null) => void }) {
  return (
    <div className="flex min-h-control items-center gap-2 text-sm">
      <label className="flex flex-1 items-center gap-2">
        <input type="checkbox" checked={value !== null} onChange={(e) => onChange(e.target.checked ? start : null)} />
        {label}
      </label>
      {value !== null && (
          <input type="color" aria-label={`Pick a colour for ${label.toLowerCase()}`} value={cleanColour(value) ?? start} onChange={(e) => onChange(e.target.value)} className="size-8 cursor-pointer rounded-md border border-edge bg-surface p-0.5" />
      )}
    </div>
  );
}

/** Drawn only while it is open. */
export function StyleDialog({ styles, now, use, points, families, save, onClose }: Props) {
  const id = useId();
  const own = [...styles.paragraph.map((s) => ({ ...s, paragraph: true })), ...styles.character.map((s) => ({ ...s, paragraph: false }))].filter((s) => s.look);
  const [name, setName] = useState(() => (own.some((s) => s.name === now) ? now! : NEW));
  const chosen = own.find((s) => s.name === name);
  const [label, setLabel] = useState('');
  const [paragraph, setParagraph] = useState(chosen?.paragraph ?? !use.words);
  const [look, setLook] = useState<StyleLook>(chosen?.look ?? PLAIN_LOOK);
  const [after, setAfter] = useState(chosen?.next ?? '');
  const [fonts, setFonts] = useState<FontFamily[]>([]);
  const [refused, setRefused] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    let live = true;
    families?.().then(
      (f) => live && setFonts(f),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [families]);

  const choose = (next: string) => {
    const style = own.find((s) => s.name === next);
    setName(next);
    setRefused(null);
    setLook(style?.look ?? PLAIN_LOOK);
    setAfter(style?.next ?? '');
    setParagraph(style?.paragraph ?? !use.words);
  };
  const put = (part: Partial<StyleLook>) => setLook((l) => ({ ...l, ...part }));
  const used = paragraph ? use.paragraph : use.words;
  const ready = !saving && (chosen !== undefined || label.trim() !== '');
  const go = async () => {
    if (!ready) return;
    setSaving(true);
    const why = await save({ name: chosen?.name ?? null, label: label.trim(), paragraph, look, ...(paragraph && after ? { next: after } : {}) });
    setSaving(false);
    if (why) setRefused(why);
    else onClose();
  };
  const warning = look.colour && hardToRead({ text: look.colour, ...(paragraph && look.fill ? { tint: look.fill } : {}) }, 'text');
  const rules = lookRules(look, paragraph, points);
  const shown: CSSProperties = Object.fromEntries(Object.entries(rules).map(([k, v]) => [k.replace(/-(\w)/g, (_, c: string) => c.toUpperCase()), v]));

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title="Styles of your own"
      description="Give a look a name, and use it wherever it is wanted. Change the style, and everything in it changes too."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void go()} disabled={!ready}>
            {chosen ? 'Change it everywhere' : used ? 'Make it and use it here' : 'Make this style'}
          </Button>
        </>
      }
    >
      {own.length > 0 && (
        <label className="flex flex-col gap-1 text-sm font-semibold">
          Style
          <select value={name} onChange={(e) => choose(e.target.value)} className={field}>
            <option value={NEW}>A new one</option>
            {own.map((s) => (
              <option key={s.name} value={s.name}>
                {s.label}
              </option>
            ))}
          </select>
        </label>
      )}
      {!chosen && (
        <>
          <label className="flex flex-col gap-1 text-sm font-semibold">
            Name
            <input
              data-autofocus
              value={label}
              placeholder="Key finding"
              autoComplete="off"
              onChange={(e) => {
                setLabel(e.target.value);
                setRefused(null);
              }}
              onKeyDown={(e) => {
                if (e.key !== 'Enter') return;
                e.preventDefault();
                void go();
              }}
              className={field}
            />
          </label>
          <div role="radiogroup" aria-label="What it is for" className="flex flex-wrap gap-x-5 text-sm">
            {[true, false].map((whole) => (
              <label key={String(whole)} className="flex min-h-control items-center gap-2">
                <input type="radio" name={`${id}-for`} checked={paragraph === whole} onChange={() => setParagraph(whole)} />
                {whole ? 'A whole paragraph' : 'Some words'}
              </label>
            ))}
          </div>
        </>
      )}
      <div className="grid grid-cols-1 gap-x-5 gap-y-2 sm:grid-cols-2">
        <FontRow label="Font" value={look.font ?? ''} fonts={fonts} none="The same as the text" onChange={(font) => put({ font: font || null })} />
        <label className="flex flex-col gap-1 text-sm">
          Size
          <select value={look.size ?? ''} onChange={(e) => put({ size: Number(e.target.value) || null })} className={field}>
            <option value="">The same as the text</option>
            {[...new Set([...SIZES, ...(look.size ? [look.size] : [])])]
              .sort((a, b) => a - b)
              .map((s) => (
                <option key={s} value={s}>
                  {s} pt
                </option>
              ))}
          </select>
        </label>
        <div role="group" aria-label="Letters" className="flex flex-wrap gap-x-4 text-sm sm:col-span-2">
          {TICKS.map(([key, name]) => (
            <label key={key} className="flex min-h-control items-center gap-2">
              <input type="checkbox" checked={look[key]} onChange={(e) => put({ [key]: e.target.checked })} />
              {name}
            </label>
          ))}
        </div>
        <Colour label="Text colour" start="#1f5fa8" value={look.colour} onChange={(colour) => put({ colour })} />
        {paragraph && (
          <>
            <Colour label="Shading behind it" start="#eef4fb" value={look.fill} onChange={(fill) => put({ fill })} />
            <Colour label="Line down the left" start="#1f5fa8" value={look.bar} onChange={(bar) => put({ bar })} />
            <label className="flex flex-col gap-1 text-sm">
              Set to the
              <select value={look.align ?? ''} onChange={(e) => put({ align: (e.target.value || null) as StyleLook['align'] })} className={field}>
                <option value="">Left</option>
                <option value="center">Centre</option>
                <option value="right">Right</option>
              </select>
            </label>
            <label className="flex flex-col gap-1 text-sm">
              In from the left
              <select value={look.indent ?? ''} onChange={(e) => put({ indent: Number(e.target.value) || null })} className={field}>
                <option value="">Not at all</option>
                {[...new Set([...INDENTS, ...(look.indent ? [look.indent] : [])])]
                  .sort((a, b) => a - b)
                  .map((cm) => (
                    <option key={cm} value={cm}>
                      {cm} cm
                    </option>
                  ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-sm">
              Lines after the first
              <select value={look.hang ?? ''} onChange={(e) => put({ hang: Number(e.target.value) || null })} className={field}>
                <option value="">Where the first starts</option>
                {[...new Set([...HANGS, ...(look.hang ? [look.hang] : [])])]
                  .sort((a, b) => a - b)
                  .map((cm) => (
                    <option key={cm} value={cm}>
                      {cm} cm further in
                    </option>
                  ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-sm">
              Return at its end starts
              <select value={after} onChange={(e) => setAfter(e.target.value)} className={field}>
                <option value="">Another like it</option>
                <option value="none">A plain paragraph</option>
                {styles.paragraph
                  .filter((s) => s.name !== name)
                  .map((s) => (
                    <option key={s.name} value={s.name}>
                      {s.label}
                    </option>
                  ))}
              </select>
            </label>
          </>
        )}
      </div>
      {warning && <p className="text-sm text-warning">{warning}</p>}
      <div role="img" aria-label="How it looks" className="overflow-hidden rounded-md border border-divider px-4 py-3 text-base" style={PAPER}>
        {paragraph ? <p style={shown}>The quay was dry for nine days in all{look.hang ? ', and the boats lay on the mud until the wind went round to the west' : ''}.</p> : <p>The quay was <span style={shown}>dry for nine days</span> in all.</p>}
      </div>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
