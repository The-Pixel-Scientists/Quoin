// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A document's settings as an ordinary form (#124): title and author, paper
// and margins, language and text size. Each change rewrites one argument of
// the document's own #set rules, so the Typst stays the person's to read.

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../../ui/DialogBody.tsx';
import type { DocSettings, Edit } from './model.ts';

const PAPERS = [
  ['a4', 'A4'],
  ['a5', 'A5'],
  ['a3', 'A3'],
  ['us-letter', 'US Letter'],
  ['us-legal', 'US Legal'],
] as const;

const MARGINS = [
  ['1.5cm', 'Narrow (1.5 cm)'],
  ['2.5cm', 'Normal (2.5 cm)'],
  ['3.5cm', 'Wide (3.5 cm)'],
] as const;

/** Language and region pairs, as Typst writes them. */
const LANGUAGES = [
  ['en-gb', 'English (UK)'],
  ['en-us', 'English (US)'],
  ['cy', 'Welsh'],
  ['ga', 'Irish'],
  ['gd', 'Scottish Gaelic'],
  ['fr', 'French'],
  ['de', 'German'],
  ['es', 'Spanish'],
  ['it', 'Italian'],
  ['nl', 'Dutch'],
  ['pt', 'Portuguese'],
] as const;

const SIZES = ['9pt', '10pt', '11pt', '12pt', '13pt', '14pt'] as const;

/** `text` as a Typst string. */
export function typstString(text: string): string {
  return `"${text.replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/\n/g, '\\n')}"`;
}

interface Form {
  title: string;
  author: string;
  paper: string;
  margin: string;
  language: string;
  size: string;
}

function formOf(s: DocSettings): Form {
  const language = s.lang ? (s.region ? `${s.lang}-${s.region}` : s.lang).toLowerCase() : '';
  return { title: s.title ?? '', author: s.author ?? '', paper: s.paper ?? '', margin: s.margin ?? '', language, size: s.size ?? '' };
}

/** The edits that turn `was` into `now`, one argument each. */
export function settingEdits(was: Form, now: Form): Edit[] {
  const out: Edit[] = [];
  const set = (rule: 'document' | 'page' | 'text', name: string, value: string | null) => out.push({ op: 'setDocSetting', rule, name, value });
  const str = (v: string) => (v.trim() ? typstString(v.trim()) : null);
  if (was.title !== now.title) set('document', 'title', str(now.title));
  if (was.author !== now.author) set('document', 'author', str(now.author));
  if (was.paper !== now.paper) set('page', 'paper', str(now.paper));
  if (was.margin !== now.margin) set('page', 'margin', now.margin || null);
  if (was.size !== now.size) set('text', 'size', now.size || null);
  if (was.language !== now.language) {
    const [lang, region] = now.language.split('-');
    const [oldLang, oldRegion] = was.language.split('-');
    if (lang !== oldLang) set('text', 'lang', lang ? typstString(lang) : null);
    if (region !== oldRegion) set('text', 'region', region ? typstString(region) : null);
  }
  return out;
}

const field = 'min-h-control w-full rounded-md border border-divider bg-surface px-2 text-sm text-ink';

function Choice({ label, value, onChange, options, none }: { label: string; value: string; onChange: (v: string) => void; options: readonly (readonly [string, string])[]; none: string }) {
  const known = value === '' || options.some(([v]) => v === value);
  return (
    <label className="flex flex-col gap-1 text-sm font-semibold">
      {label}
      <select value={value} onChange={(e) => onChange(e.target.value)} className={field}>
        <option value="">{none}</option>
        {!known && <option value={value}>As it is now ({value})</option>}
        {options.map(([v, l]) => (
          <option key={v} value={v}>
            {l}
          </option>
        ))}
      </select>
    </label>
  );
}

export function SettingsDialog({ open, settings, expert = true, templated = false, onClose, apply }: { open: boolean; settings: DocSettings; /** Expert sees the Typst, so it names it. */ expert?: boolean; /** The document's template sets its title, paper, margins and text size. */ templated?: boolean; onClose: () => void; apply: (edit: Edit) => Promise<string | null> }) {
  const [form, setForm] = useState<Form>(() => formOf(settings));
  const [saving, setSaving] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (open) {
      setForm(formOf(settings));
      setRefused(null);
    }
    // Only on opening: the form keeps what the person typed meanwhile.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  /** What a setting left alone comes to. */
  const usual = (what: string) => (expert ? `Typst’s default (${what})` : `${what} (the usual)`);
  const put = (k: keyof Form) => (v: string) => setForm((f) => ({ ...f, [k]: v }));

  const save = async () => {
    if (saving) return;
    setSaving(true);
    for (const edit of settingEdits(formOf(settings), form)) {
      const why = await apply(edit);
      if (why) {
        setRefused(why);
        setSaving(false);
        return;
      }
    }
    setSaving(false);
    onClose();
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Document settings"
      description={`These change the whole document.${expert ? ' Each one is a line of Typst at the top.' : ''}`}
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void save()} aria-disabled={saving || undefined}>
            {saving ? 'Saving…' : 'Save'}
          </Button>
        </>
      }
    >
      <DialogBody>
        <div className="grid gap-4 sm:grid-cols-2">
          {!templated && (
            <label className="flex flex-col gap-1 text-sm font-semibold">
              Title
              <input value={form.title} onChange={(e) => put('title')(e.target.value)} className={field} data-autofocus />
            </label>
          )}
          <label className="flex flex-col gap-1 text-sm font-semibold">
            Author
            <input value={form.author} onChange={(e) => put('author')(e.target.value)} className={field} {...(templated ? { 'data-autofocus': true } : {})} />
          </label>
          {!templated && <Choice label="Paper" value={form.paper} onChange={put('paper')} options={PAPERS} none={usual('A4')} />}
          {!templated && <Choice label="Margins" value={form.margin} onChange={put('margin')} options={MARGINS} none={expert ? 'Typst’s default (by paper size)' : 'The usual for the paper'} />}
          <Choice label="Language" value={form.language} onChange={put('language')} options={LANGUAGES} none={usual('English')} />
          {!templated && <Choice label="Text size" value={form.size} onChange={put('size')} options={SIZES.map((s) => [s, s.replace('pt', ' pt')] as const)} none={usual('11 pt')} />}
        </div>
        <p className="mt-3 text-sm text-muted">{templated ? 'The title comes from the words in the template’s title slot. For paper, margins and text size, choose Template.' : <>The title is what PDF readers and screen readers announce, and {expert ? 'PDF/UA-1 export' : 'an accessible PDF'} needs one.</>}</p>
      </DialogBody>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
