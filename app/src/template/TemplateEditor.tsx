// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The template editor (issue #32): the document's colours, fonts, paper and
// grid as ordinary controls beside the page they change. Every change is
// written to the template in the document's folder and drawn at once, so
// there is no Apply; Undo takes it back. Expert adds the finer settings.

import { useEffect, useId, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import type { FontFamily } from '../app/backend.ts';
import { useStore } from '../app/store.tsx';
import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { setPanelEditCommands } from '../shell/editCommands.ts';
import { cleanColour, hardToRead } from './look.ts';
import type { LookValue } from './look.ts';
import { useLook } from './useLook.ts';

const COLOURS = [
  ['text', 'Text'],
  ['headings', 'Headings'],
  ['accent', 'Links and highlights'],
  ['tint', 'Panels'],
  ['rule', 'Thin lines'],
] as const;

const PAPERS = [
  ['a4', 'A4'],
  ['a5', 'A5'],
  ['a3', 'A3'],
  ['a2', 'A2'],
  ['a1', 'A1'],
  ['us-letter', 'US Letter'],
  ['us-legal', 'US Legal'],
] as const;

interface NumberField {
  table: string;
  key: string;
  label: string;
  unit?: string;
  min: number;
  max: number;
  step: number;
}

const SIZE: NumberField = { table: 'fonts', key: 'size', label: 'Text size', unit: 'pt', min: 6, max: 48, step: 0.5 };
const LEADING: NumberField = { table: 'fonts', key: 'leading', label: 'Space between lines', unit: '×', min: 0.3, max: 2, step: 0.02 };
const SCALE: NumberField = { table: 'fonts', key: 'scale', label: 'Each heading level', unit: '×', min: 1, max: 2, step: 0.01 };
const MARGINS: NumberField[] = [
  { table: 'page', key: 'top', label: 'Top', unit: 'mm', min: 0, max: 150, step: 1 },
  { table: 'page', key: 'bottom', label: 'Bottom', unit: 'mm', min: 0, max: 150, step: 1 },
  { table: 'page', key: 'left', label: 'Left', unit: 'mm', min: 0, max: 150, step: 1 },
  { table: 'page', key: 'right', label: 'Right', unit: 'mm', min: 0, max: 150, step: 1 },
];
const COLUMNS: NumberField = { table: 'page', key: 'columns', label: 'Columns of text', min: 1, max: 4, step: 1 };
const GRID: NumberField[] = [
  { table: 'grid', key: 'columns', label: 'Columns', min: 1, max: 24, step: 1 },
  { table: 'grid', key: 'rows', label: 'Rows', min: 1, max: 60, step: 1 },
  { table: 'grid', key: 'gutter', label: 'Gap', unit: 'mm', min: 0, max: 30, step: 0.5 },
];

const field = 'min-h-control rounded-md border border-divider bg-surface px-2 text-sm text-ink';

/** What is being typed, kept until the value turns into something else, as after Undo. */
function useDraft(value: LookValue, clean: (text: string) => LookValue | null) {
  const [draft, setDraft] = useState<string | null>(null);
  const read = useRef(clean);
  read.current = clean;
  useEffect(() => setDraft((d) => (d !== null && read.current(d) === value ? d : null)), [value]);
  return [draft, setDraft] as const;
}

/** A box to type a value in, which goes to the template only once it makes sense. */
function Typed({ id, value, clean, onChange, describedBy, invalid, className }: { id: string; value: string; clean: (text: string) => LookValue | null; onChange: (value: LookValue) => void; describedBy?: string | undefined; invalid: string; className?: string }) {
  const [draft, setDraft] = useDraft(value, clean);
  const wrong = draft !== null && clean(draft) === null;
  const error = `${id}-wrong`;
  return (
    <>
      <input
        id={id}
        value={draft ?? value}
        spellCheck={false}
        autoComplete="off"
        aria-invalid={wrong || undefined}
        aria-describedby={cx(wrong && error, describedBy) || undefined}
        onChange={(e) => {
          setDraft(e.target.value);
          const got = clean(e.target.value);
          if (got !== null) onChange(got);
        }}
        onBlur={() => setDraft(null)}
        className={cx(field, className)}
      />
      {wrong && (
        <span id={error} role="alert" className="text-xs text-danger">
          {invalid}
        </span>
      )}
    </>
  );
}

function ColourRow({ label, value, warning, onChange }: { label: string; value: string; warning: string | null; onChange: (v: LookValue) => void }) {
  const id = useId();
  const note = `${id}-note`;
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center gap-2">
        <label htmlFor={id} className="flex-1 text-sm">
          {label}
        </label>
        <input type="color" aria-label={`Pick a colour for ${label.toLowerCase()}`} value={cleanColour(value) ?? '#000000'} onChange={(e) => onChange(e.target.value)} className="size-8 cursor-pointer rounded-md border border-edge bg-surface p-0.5" />
        <Typed id={id} value={value} clean={cleanColour} onChange={onChange} describedBy={warning ? note : undefined} invalid="Use six digits or letters a to f, such as #12263a." className="w-24 font-mono" />
      </div>
      {warning && (
        <p id={note} className="text-xs text-warning">
          {warning}
        </p>
      )}
    </div>
  );
}

function NumberRow({ of, value, onChange }: { of: NumberField; value: number; onChange: (v: LookValue) => void }) {
  const id = useId();
  const unit = `${id}-unit`;
  const read = (t: string) => {
    const n = Number(t);
    return t.trim() !== '' && Number.isFinite(n) && n >= of.min && n <= of.max && (of.step < 1 || Number.isInteger(n)) ? n : null;
  };
  const [draft, setDraft] = useDraft(value, read);
  const wrong = draft !== null && read(draft) === null;
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center gap-2">
        <label htmlFor={id} className="flex-1 text-sm">
          {of.label}
        </label>
        <input
          id={id}
          type="number"
          min={of.min}
          max={of.max}
          step={of.step}
          value={draft ?? String(value)}
          aria-invalid={wrong || undefined}
          aria-describedby={cx(of.unit && unit, wrong && `${id}-wrong`) || undefined}
          onChange={(e) => {
            setDraft(e.target.value);
            const n = read(e.target.value);
            if (n !== null) onChange(n);
          }}
          onBlur={() => setDraft(null)}
          className={cx(field, 'w-20 tabular-nums')}
        />
        {of.unit && (
          <span id={unit} className="min-w-6 text-xs text-muted">
            {of.unit}
          </span>
        )}
      </div>
      {wrong && (
        <span id={`${id}-wrong`} role="alert" className="text-xs text-danger">
          Use a {of.step < 1 ? '' : 'whole '}number from {of.min} to {of.max}.
        </span>
      )}
    </div>
  );
}

function FontRow({ label, value, fonts, onChange }: { label: string; value: string; fonts: readonly FontFamily[]; onChange: (v: LookValue) => void }) {
  const id = useId();
  const chosen = fonts.find((f) => f.name.toLowerCase() === value.toLowerCase());
  const groups = [
    ['quoin', 'Come with Quoin'],
    ['document', 'In this document'],
    ['computer', 'On this computer'],
  ] as const;
  const note = fonts.length === 0 ? null : !chosen ? 'Not on this computer, so another font stands in for it.' : chosen.from === 'computer' ? 'Only on this computer. Put its files in the document’s fonts folder to take it along.' : null;
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={id} className="text-sm">
        {label}
      </label>
      <select id={id} value={chosen?.name ?? value} onChange={(e) => onChange(e.target.value)} aria-describedby={note ? `${id}-note` : undefined} className={cx(field, 'w-full')}>
        {!chosen && <option value={value}>{value}</option>}
        {groups.map(([from, name]) => {
          const some = fonts.filter((f) => f.from === from);
          return (
            some.length > 0 && (
              <optgroup key={from} label={name}>
                {some.map((f) => (
                  <option key={f.name} value={f.name}>
                    {f.name}
                  </option>
                ))}
              </optgroup>
            )
          );
        })}
      </select>
      {note && (
        <p id={`${id}-note`} className="text-xs text-muted">
          {note}
        </p>
      )}
    </div>
  );
}

function Tick({ label, on, onChange }: { label: string; on: boolean; onChange: (v: LookValue) => void }) {
  return (
    <label className="flex min-h-target items-center gap-2 text-sm">
      <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} className="size-4 accent-(--color-accent)" />
      {label}
    </label>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <fieldset className="flex flex-col gap-2.5 border-t border-divider pt-3">
      <legend className="float-left w-full text-sm font-semibold">{title}</legend>
      {children}
    </fieldset>
  );
}

const NO_FONTS: FontFamily[] = [];

export function TemplateEditor({ expert, onSaveTemplate }: { expert: boolean; onSaveTemplate?: (() => void) | undefined }) {
  const { backend, doc, diskChanges } = useStore();
  const { look, problem, set, undo, redo, canUndo, canRedo } = useLook();
  const [fonts, setFonts] = useState<FontFamily[]>(NO_FONTS);
  useEffect(() => {
    let live = true;
    backend.fontFamilies?.().then(
      (f) => live && setFonts(f),
      () => live && setFonts(NO_FONTS),
    );
    return () => {
      live = false;
    };
  }, [backend, doc?.root, diskChanges]);

  // The Edit menu's Undo and Redo reach the template while the focus is here.
  const box = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!box.current) return;
    setPanelEditCommands({ box: box.current, run: (c) => (c === 'undo' ? undo() : redo()) });
    return () => setPanelEditCommands(null);
  }, [undo, redo]);

  const has = (table: string, key: string, type: 'string' | 'number' | 'boolean') => typeof look?.[table]?.[key] === type;
  const change = (table: string, key: string) => (value: LookValue) => set(table, key, value);
  const number = (of: NumberField) => has(of.table, of.key, 'number') && <NumberRow key={`${of.table}.${of.key}`} of={of} value={look![of.table]![of.key] as number} onChange={change(of.table, of.key)} />;
  const paper = look?.['page']?.['paper'];

  return (
    <section
      ref={box}
      aria-labelledby="template-heading"
      className="flex min-h-0 flex-1 flex-col"
      onKeyDown={(e) => {
        // Undo here is for the template, not for one box's typing.
        if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
        const k = e.key.toLowerCase();
        const which = k === 'z' && !e.shiftKey ? undo : (k === 'z' && e.shiftKey) || k === 'y' ? redo : null;
        if (!which) return;
        e.preventDefault();
        e.stopPropagation();
        which();
      }}
    >
      <div className="flex items-center justify-between gap-2 px-4 pt-2 pb-1.5">
        <h2 id="template-heading" className="text-xs font-semibold tracking-wide text-muted uppercase">
          Template editor
        </h2>
        <span className="flex gap-1">
          <Button variant="quiet" onClick={undo} aria-disabled={!canUndo || undefined} aria-label="Undo the last change to the template">
            Undo
          </Button>
          <Button variant="quiet" onClick={redo} aria-disabled={!canRedo || undefined} aria-label="Redo the last change to the template">
            Redo
          </Button>
        </span>
      </div>
      {problem ? (
        <p className="px-4 text-sm text-muted">{problem}</p>
      ) : !look ? null : (
        <div className="flex min-h-0 flex-col gap-4 overflow-y-auto px-4 pb-4">
          <p className="text-sm text-muted">Changes show on the pages straight away. They belong to this document, and save with it.</p>
          <Group title="Colours">
            {COLOURS.filter(([k]) => has('colours', k, 'string')).map(([k, label]) => (
              <ColourRow key={k} label={label} value={look['colours']![k] as string} warning={hardToRead(look['colours']!, k)} onChange={change('colours', k)} />
            ))}
          </Group>
          <Group title="Fonts">
            {has('fonts', 'body', 'string') && <FontRow label="Text" value={look['fonts']!['body'] as string} fonts={fonts} onChange={change('fonts', 'body')} />}
            {has('fonts', 'headings', 'string') && <FontRow label="Headings" value={look['fonts']!['headings'] as string} fonts={fonts} onChange={change('fonts', 'headings')} />}
            {number(SIZE)}
            {expert && number(LEADING)}
            {expert && number(SCALE)}
            {has('fonts', 'justify', 'boolean') && <Tick label="Line up both edges of the text" on={look['fonts']!['justify'] as boolean} onChange={change('fonts', 'justify')} />}
          </Group>
          <Group title="Page">
            {typeof paper === 'string' && (
              <label className="flex items-center gap-2 text-sm">
                <span className="flex-1">Paper</span>
                <select value={paper} onChange={(e) => set('page', 'paper', e.target.value)} className={field}>
                  {!PAPERS.some(([v]) => v === paper) && <option value={paper}>{paper}</option>}
                  {PAPERS.map(([v, l]) => (
                    <option key={v} value={v}>
                      {l}
                    </option>
                  ))}
                </select>
              </label>
            )}
            {expert && number(COLUMNS)}
            {has('page', 'numbers', 'boolean') && <Tick label="Page numbers" on={look['page']!['numbers'] as boolean} onChange={change('page', 'numbers')} />}
          </Group>
          <Group title="Margins">{MARGINS.map(number)}</Group>
          {expert && look['grid'] && (
            <Group title="Grid">
              <p className="-mt-1 text-xs text-muted">What the template lines its parts up to, and what frames snap to.</p>
              {GRID.map(number)}
            </Group>
          )}
          {onSaveTemplate && (
            <div className="flex flex-col items-start gap-2 border-t border-divider pt-3">
              <p className="text-sm text-muted">Keep this look for other documents:</p>
              <Button onClick={onSaveTemplate}>Save as template…</Button>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
