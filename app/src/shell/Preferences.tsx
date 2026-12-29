// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How the person likes to work. The first time Quoin opens it asks one
// question, Basic or Expert, and keeps the answer; after that the choice
// lives here, in Preferences, with the appearance, the page colour and the
// reading font and the shortcut tips. Every change applies at once.

import { useEffect, useId, useRef, useState } from 'react';
import type { KeyboardEvent } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../ui/DialogBody.tsx';
import { ColourSchemeSwitch } from '../fairfold/scheme/ColourSchemeSwitch.tsx';
import { AssistantSettings } from '../assistant/AssistantSettings.tsx';
import { setHintsOn, useHintsOn } from '../app/hints.ts';
import { useStore } from '../app/store.tsx';
import { LANGUAGETOOL, READING_SIZES, SWAPS, cleanSwaps } from '../app/prefs.ts';
import type { Grammar, Mode, PageColour, ReadingFont, Spelling } from '../app/prefs.ts';
import type { Workspace } from '../layout/useWorkspace.ts';
import type { Starter } from '../app/backend.ts';
import { fileNameFor } from '../layout/presetFile.ts';
import { exportPresetFile, importPresetFile, inDesktop } from './desktop.ts';
import { EXPORT_CHOICES, PPI } from './ExportDialog.tsx';
import { PINNABLE } from './pinnable.ts';
import { INSERT_BUTTONS, SNIPPET_LIMIT } from './toolbar.ts';
import type { Snippet } from './toolbar.ts';
import { CUSTOMISABLE, SHORTCUTS, checkShortcut, chordKeys, chordOf } from './shortcuts.ts';
import type { ShortcutCommand } from './shortcuts.ts';
import { ModeChoice } from './ModeChoice.tsx';
import { UpdateSettings } from './updates.tsx';

/** Asked once, on first open, before anything else. */
export function FirstOpen() {
  const { prefs, setPrefs } = useStore();
  const [picked, setPicked] = useState<Mode | null>(null);
  return (
    <Dialog
      open={prefs.mode === null}
      // The question needs an answer: Escape and a click outside leave it open.
      onOpenChange={() => {}}
      title="Welcome to Quoin"
      description="How much would you like in view while you write? You can change this at any time in Preferences."
      actions={
        <Button variant="primary" aria-disabled={picked === null || undefined} onClick={() => picked && setPrefs({ mode: picked })}>
          {picked === null ? 'Choose one to start' : `Start in ${picked === 'basic' ? 'Basic' : 'Expert'}`}
        </Button>
      }
      wide
    >
      <ModeChoice value={picked} onChange={setPicked} label="How much to show" />
    </Dialog>
  );
}

/** A row of choices that behaves as one radio group. */
function Choices<T extends string | number>({ label, value, options, onChange, first = false }: { /** The window opens on it. */ first?: boolean; label: string; value: T; options: { id: T; label: string }[]; onChange: (v: T) => void }) {
  const name = useId();
  const group = useRef<HTMLFieldSetElement>(null);
  // Focus alone leaves the choice at the very foot of the window.
  useEffect(() => {
    if (first) group.current?.scrollIntoView?.({ block: 'center' });
  }, [first]);
  return (
    <fieldset ref={group} className="flex flex-col gap-2">
      <legend className="mb-2 text-sm font-medium">{label}</legend>
      <div className="flex flex-wrap gap-2">
        {options.map((o) => (
          <label
            key={o.id}
            className={cx(
              'inline-flex min-h-control cursor-pointer items-center gap-2 rounded-md border px-3 text-sm has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-focus',
              o.id === value ? 'border-accent bg-accent-soft font-semibold' : 'border-divider hover:border-edge',
            )}
          >
            <input type="radio" name={name} className="sr-only" checked={o.id === value} data-autofocus={(first && o.id === value) || undefined} onChange={() => onChange(o.id)} />
            {o.label}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

/** Who looks for slips of grammar, and where LanguageTool is (issue #288). */
function GrammarSettings({ first }: { first: boolean }) {
  const { prefs, setPrefs, backend } = useStore();
  const [there, setThere] = useState<string | null>(null);
  const [looking, setLooking] = useState(false);
  const find = async () => {
    setLooking(true);
    setThere('Looking for LanguageTool. The first time can take a minute.');
    const answer = await backend.grammar!.find(prefs.languagetool).then(
      () => 'LanguageTool is there and answers.',
      (e: unknown) => (e instanceof Error ? e.message : String(e)),
    );
    setThere(answer);
    setLooking(false);
  };
  return (
    <section aria-labelledby="pref-grammar" className="flex flex-col gap-4">
      <h3 id="pref-grammar" className="font-semibold">
        Grammar
      </h3>
      <p className="-mt-2 text-sm text-muted">Puts two lines under what may be a slip, such as “could of” or “the the”. Press F7 on one, or right-click it, to see why. Your words stay on this computer.</p>
      <Choices<Grammar>
        first={first}
        label="Checked by"
        value={prefs.grammar}
        options={[
          { id: 'off', label: 'Off' },
          { id: 'own', label: 'Quoin' },
          { id: 'languagetool', label: 'LanguageTool' },
        ]}
        onChange={(grammar) => {
          setPrefs({ grammar });
          setThere(null);
        }}
      />
      {prefs.grammar === 'own' && <p className="text-sm text-muted">A short list of common slips in English. LanguageTool finds more, once it is on this computer.</p>}
      {prefs.grammar === 'languagetool' && (
        <div className="flex flex-col gap-2">
          <label className="flex flex-col gap-1 text-sm font-semibold">
            Address of LanguageTool on this computer
            <input
              type="text"
              inputMode="url"
              spellCheck={false}
              value={prefs.languagetool}
              maxLength={200}
              onChange={(e) => {
                setPrefs({ languagetool: e.target.value });
                setThere(null);
              }}
              placeholder={LANGUAGETOOL}
              className="min-h-control rounded-md border border-divider bg-surface px-2.5 text-sm font-normal"
            />
          </label>
          <p className="text-xs text-muted">LanguageTool is a free program that you install and start yourself. “Getting started” in the guides says how.</p>
          <div className="flex flex-wrap items-center gap-3">
            <Button aria-disabled={looking || undefined} onClick={() => !looking && void find()}>
              See if it answers
            </Button>
            <p role="status" className="text-sm">
              {there}
            </p>
          </div>
        </div>
      )}
    </section>
  );
}

/** What a few letters become as they are typed (issue #510). */
function SwapSettings({ first: starts }: { first: boolean }) {
  const { prefs, setPrefs } = useStore();
  const { swaps } = prefs;
  const [typed, setTyped] = useState('');
  const [becomes, setBecomes] = useState('');
  const first = useRef<HTMLInputElement>(null);
  const field = 'min-h-control w-full rounded-md border border-divider bg-surface px-2.5 text-sm font-normal';
  const [one] = cleanSwaps([{ typed, becomes }]);
  const there = swaps.some((s) => s.typed === one?.typed);
  const add = () => {
    if (!one) return;
    setPrefs({ swaps: [...swaps.filter((s) => s.typed !== one.typed), one] });
    setTyped('');
    setBecomes('');
    first.current?.focus();
  };
  const enter = (e: KeyboardEvent) => {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    add();
  };
  return (
    <section aria-labelledby="pref-swaps" className="flex flex-col gap-3">
      <h3 id="pref-swaps" className="font-semibold">
        Replace as you type
      </h3>
      <p className="-mt-1 text-sm text-muted">For words you often mistype, and long ones you would rather not type at all. A space, a full stop or Enter replaces them, and Undo gives back what you typed.</p>
      {swaps.length > 0 && (
        <ul aria-label="Replaced as you type" className="flex max-h-60 flex-col gap-1 overflow-y-auto text-sm">
          {swaps.map((s) => (
            <li key={s.typed} className="flex items-center gap-3 border-b border-divider py-1">
              <span className="w-32 shrink-0 truncate font-semibold">{s.typed}</span>
              <span className="min-w-0 flex-1 break-words">{s.becomes}</span>
              <Button aria-label={`Remove ${s.typed}`} onClick={() => setPrefs({ swaps: swaps.filter((o) => o !== s) })}>
                Remove
              </Button>
            </li>
          ))}
        </ul>
      )}
      <div className="flex flex-wrap items-end gap-2">
        <label className="flex w-32 flex-col gap-1 text-sm font-semibold">
          When I type
          <input ref={first} data-autofocus={starts || undefined} value={typed} maxLength={SWAPS.typed} spellCheck={false} placeholder="teh" onChange={(e) => setTyped(e.target.value)} onKeyDown={enter} className={field} />
        </label>
        <label className="flex min-w-40 flex-1 flex-col gap-1 text-sm font-semibold">
          Put this in its place
          <input value={becomes} maxLength={SWAPS.becomes} placeholder="the" onChange={(e) => setBecomes(e.target.value)} onKeyDown={enter} className={field} />
        </label>
        <Button aria-disabled={!one || undefined} onClick={add}>
          {there ? 'Change' : 'Add'}
        </Button>
      </div>
      {typed.trim().includes(' ') && <p className="text-sm text-muted">What you type has to be one word, with no spaces in it.</p>}
    </section>
  );
}

/** What Find anything can open Preferences at. */
export type PreferencesPart = 'swaps' | 'spelling' | 'grammar';

export function PreferencesDialog({ open, onOpenChange, workspace, starters = [], at }: { /** Where it opens, if not at the top. */ at?: PreferencesPart | undefined; open: boolean; onOpenChange: (open: boolean) => void; workspace?: Workspace; starters?: Starter[] }) {
  const { prefs, setPrefs, say, backend } = useStore();
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="Preferences"
      actions={
        <Button variant="primary" data-autofocus={at === undefined || undefined} onClick={() => onOpenChange(false)}>
          Done
        </Button>
      }
      wide
    >
      <DialogBody>
        <div className="flex flex-col gap-6">
          <section aria-labelledby="pref-mode" className="flex flex-col gap-3">
            <h3 id="pref-mode" className="font-semibold">
              How much to show
            </h3>
            <ModeChoice
              value={prefs.mode}
              onChange={(next) => {
                if (next === prefs.mode) return;
                setPrefs({ mode: next });
                say(next === 'basic' ? 'Basic: the writing tools most documents need.' : 'Expert: every file, the Typst behind each change and drawing times.', 'success');
              }}
              label="How much to show"
            />
          </section>
          <section aria-labelledby="pref-look" className="flex flex-col gap-4">
            <h3 id="pref-look" className="font-semibold">
              Appearance
            </h3>
            <ColourSchemeSwitch className="[&_legend]:sr-only" />
            <Choices<PageColour>
              label="Pages, and the text you write in"
              value={prefs.page}
              options={[
                { id: 'light', label: 'Dark text on a light page' },
                { id: 'dark', label: 'Light text on a dark page' },
              ]}
              onChange={(page) => setPrefs({ page })}
            />
          </section>
          <section aria-labelledby="pref-reading" className="flex flex-col gap-4">
            <h3 id="pref-reading" className="font-semibold">
              Reading font for editing
            </h3>
            <p className="-mt-2 text-sm text-muted">Only changes how text looks while you edit. The pages keep the document’s own fonts.</p>
            <Choices<ReadingFont>
              label="Font"
              value={prefs.reading}
              options={[
                { id: 'sans', label: 'Sans serif' },
                { id: 'serif', label: 'Serif' },
                { id: 'mono', label: 'Monospace' },
              ]}
              onChange={(reading) => setPrefs({ reading })}
            />
            <Choices<number>
              label="Size"
              value={prefs.readingSize}
              options={READING_SIZES.map((s) => ({ id: s, label: `${s} px` }))}
              onChange={(readingSize) => setPrefs({ readingSize })}
            />
          </section>
          <section aria-labelledby="pref-saving" className="flex flex-col gap-3">
            <h3 id="pref-saving" className="font-semibold">
              Saving
            </h3>
            <label className="flex cursor-pointer items-start gap-2">
              <input type="checkbox" className="mt-0.5 size-4 accent-(--color-accent)" checked={prefs.bySelf} onChange={(e) => setPrefs({ bySelf: e.target.checked })} />
              <span className="flex flex-col">
                <span className="text-sm font-medium">Save by itself</span>
                <span className="text-xs text-muted">A few seconds after you stop typing, and when you leave or close the window. If the file has changed elsewhere or cannot be written, it stops and tells you.</span>
              </span>
            </label>
          </section>
          {starters.length > 0 && (
            <section aria-labelledby="pref-new" className="flex flex-col gap-3">
              <h3 id="pref-new" className="font-semibold">
                New documents
              </h3>
              <label className="flex items-center justify-between gap-4 text-sm font-semibold">
                Start from
                <select value={starters.some((s) => s.id === prefs.template) ? prefs.template : 'plain'} onChange={(e) => setPrefs({ template: e.target.value })} className="rounded-md border border-divider bg-surface px-2 py-1 text-sm font-normal">
                  {starters.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.own ? `${s.name} (yours)` : s.name}
                    </option>
                  ))}
                </select>
              </label>
            </section>
          )}
          <section aria-labelledby="pref-comments" className="flex flex-col gap-3">
            <h3 id="pref-comments" className="font-semibold">
              Comments
            </h3>
            <label className="flex flex-col gap-1.5 text-sm font-semibold">
              Your name on comments and versions
              <input
                value={prefs.author}
                maxLength={80}
                onChange={(e) => setPrefs({ author: e.target.value })}
                placeholder="Shown beside what you write"
                className="min-h-control rounded-md border border-divider bg-surface px-2.5 text-sm font-normal"
              />
            </label>
          </section>
          <section aria-labelledby="pref-spelling" className="flex flex-col gap-4">
            <h3 id="pref-spelling" className="font-semibold">
              Spelling
            </h3>
            <p className="-mt-2 text-sm text-muted">Underlines words the dictionary does not know in the visual editor. Press F7 on one, or right-click it, for suggestions. Words you add are kept with the document. It leaves a document that is not in English alone.</p>
            <Choices<Spelling>
              first={at === 'spelling'}
              label="Dictionary"
              value={prefs.spelling}
              options={[
                { id: 'en-GB', label: 'British English' },
                { id: 'en-US', label: 'American English' },
                { id: 'off', label: 'Off' },
              ]}
              onChange={(spelling) => setPrefs({ spelling })}
            />
          </section>
          <SwapSettings first={at === 'swaps'} />
          {backend.grammar && <GrammarSettings first={at === 'grammar'} />}
          {prefs.mode === 'expert' && workspace && <WorkspaceSettings workspace={workspace} starters={starters} />}
          <ShortcutSettings workspace={prefs.mode === 'expert' ? workspace : undefined} />
          <AssistantSettings />
          <UpdateSettings />
        </div>
      </DialogBody>
    </Dialog>
  );
}

/**
 * Tips that name a shortcut after a click (docs/INTERFACE-PRINCIPLES.md,
 * principle 3), and in Expert the preset's own keys (issue #42).
 */
function ShortcutSettings({ workspace }: { workspace?: Workspace }) {
  const on = useHintsOn();
  return (
    <section aria-labelledby="pref-keys" className="flex flex-col gap-3">
      <h3 id="pref-keys" className="font-semibold">
        Shortcuts
      </h3>
      <label className="flex cursor-pointer items-start gap-2">
        <input type="checkbox" className="mt-0.5 size-4 accent-(--color-accent)" checked={on} onChange={(e) => setHintsOn(e.target.checked)} />
        <span className="flex flex-col">
          <span className="text-sm font-medium">Show shortcut tips</span>
          <span className="text-xs text-muted">After you click something that has a shortcut, a quiet tip names it. Each tip stops once you use its shortcut.</span>
        </span>
      </label>
      {workspace && <KeySettings workspace={workspace} />}
    </section>
  );
}

/**
 * The keys of the commands the page owns, kept in the workspace preset.
 * "Change" listens for the next key press; moving away keeps the old keys.
 */
function KeySettings({ workspace }: { workspace: Workspace }) {
  const { current, shortcuts, overrides, setShortcut } = workspace;
  const [listening, setListening] = useState<ShortcutCommand | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const readOnly = current.shipped || current.document;

  const heard = (command: ShortcutCommand, e: KeyboardEvent<HTMLButtonElement>) => {
    if (e.key === 'Tab') return;
    e.preventDefault();
    e.stopPropagation();
    const chord = chordOf(e.nativeEvent);
    if (!chord) {
      if (!['Control', 'Meta', 'Alt', 'Shift', 'AltGraph'].includes(e.key)) setProblem('Use Ctrl (or ⌘) with a letter, digit or symbol, or a function key such as F7.');
      return;
    }
    const ok = checkShortcut(command, chord, shortcuts);
    if (!ok.ok) {
      setProblem(ok.why);
      return;
    }
    setShortcut(command, ok.chord === SHORTCUTS[command].chord ? null : ok.chord);
    setProblem(null);
    setListening(null);
  };

  return (
    <div className="flex flex-col gap-2">
      <h4 className="text-sm font-semibold">Keys in {current.name}</h4>
      {readOnly && <p className="-mt-1 text-xs text-muted">Changes here last this session. Duplicate the preset to keep them.</p>}
      <table className="text-sm">
        <thead className="sr-only">
          <tr>
            <th scope="col">Command</th>
            <th scope="col">Keys</th>
            <th scope="col">Change</th>
          </tr>
        </thead>
        <tbody>
          {CUSTOMISABLE.map((c) => (
            <tr key={c} className="border-t border-divider">
              <th scope="row" className="py-1.5 pr-2 text-left font-normal">
                {SHORTCUTS[c].does}
              </th>
              <td className="py-1.5 pr-2 whitespace-nowrap">
                <span className={cx(overrides[c] && 'font-semibold')}>{chordKeys(shortcuts[c]).join('+')}</span>
              </td>
              <td className="flex justify-end gap-1.5 py-1">
                <Button
                  aria-label={listening === c ? `Press the new keys for: ${SHORTCUTS[c].does}` : `Change the keys for: ${SHORTCUTS[c].does}`}
                  onClick={() => {
                    setProblem(null);
                    setListening(listening === c ? null : c);
                  }}
                  data-hears-keys={listening === c || undefined}
                  onKeyDown={listening === c ? (e) => heard(c, e) : undefined}
                  onBlur={() => listening === c && setListening(null)}
                >
                  {listening === c ? 'Press keys…' : 'Change'}
                </Button>
                {overrides[c] && (
                  <Button aria-label={`Use Quoin’s keys for: ${SHORTCUTS[c].does}`} onClick={() => setShortcut(c, null)}>
                    Reset
                  </Button>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {problem && (
        <p role="alert" className="text-sm text-danger">
          {problem}
        </p>
      )}
    </div>
  );
}

/** Saves a file from a browser tab, where there is no save dialog. */
function download(name: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type: 'application/toml' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 0);
}

/**
 * Workspace presets (issue #42): choose one; duplicate, export or import
 * one; rename or delete your own. Every step is a button or a field, so
 * the keyboard reaches all of it.
 */
function WorkspaceSettings({ workspace, starters }: { workspace: Workspace; starters: Starter[] }) {
  const { presets, current, changed, choose, rename, remove, duplicate, reset, toFile, addFromFile } = workspace;
  const { say } = useStore();
  const picker = useRef<HTMLInputElement>(null);
  const own = presets.filter((p) => !p.shipped && !p.document);
  const failed = (e: unknown) => say(e instanceof Error ? e.message : String(e), 'danger');

  const exportCurrent = () => {
    const { name, text } = toFile(current.id);
    if (!inDesktop()) {
      download(fileNameFor(name), text);
      return;
    }
    exportPresetFile(fileNameFor(name), text).then((path) => path && say(`Exported ${name} to ${path}.`, 'success'), failed);
  };

  const take = (text: string) => {
    const got = addFromFile(text);
    if (!got.ok) say(`The preset could not be imported. ${got.error}`, 'danger');
    else say([`Imported ${got.preset.name} and switched to it.`, ...got.warnings].join(' '), got.warnings.length ? 'neutral' : 'success');
  };

  const importOne = () => {
    if (!inDesktop()) picker.current?.click();
    else importPresetFile().then((text) => text !== null && take(text), failed);
  };

  return (
    <section aria-labelledby="pref-workspace" className="flex flex-col gap-4">
      <h3 id="pref-workspace" className="font-semibold">
        Workspace
      </h3>
      <Choices<string> label="Preset" value={current.id} options={presets.map((p) => ({ id: p.id, label: p.name }))} onChange={choose} />
      <div role="group" aria-label={`${current.name} preset`} className="-mt-1 flex flex-wrap gap-2">
        <Button onClick={() => say(`Made ${duplicate(current.id).name}. Rename it below.`, 'success')}>Duplicate</Button>
        <Button onClick={exportCurrent}>Export…</Button>
        <Button onClick={importOne}>Import…</Button>
        {current.shipped && changed && <Button onClick={reset}>Reset to shipped</Button>}
        {current.document && changed && <Button onClick={reset}>Reset to the document’s</Button>}
        <input
          ref={picker}
          type="file"
          accept=".toml,application/toml"
          hidden
          aria-hidden
          tabIndex={-1}
          data-testid="preset-picker"
          onChange={(e) => {
            const file = e.target.files?.[0];
            e.target.value = '';
            if (file) file.text().then(take, failed);
          }}
        />
      </div>
      <PinnedSettings workspace={workspace} />
      <ExportSettings workspace={workspace} />
      {starters.length > 0 && <TemplateSettings workspace={workspace} starters={starters} />}
      <InsertBarSettings workspace={workspace} />
      <SnippetSettings workspace={workspace} />
      {own.length === 0 ? (
        <p className="-mt-1 text-sm text-muted">The shipped presets are read only. Duplicate one, or arrange the panels and use “Save this layout as a workspace preset” in Find anything, to keep your own.</p>
      ) : (
        <ul aria-label="Your presets" className="flex flex-col gap-2">
          {own.map((p) => (
            <li key={p.id} className="flex items-center gap-2">
              <input
                aria-label={`Name of ${p.name}`}
                defaultValue={p.name}
                onBlur={(e) => rename(p.id, e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && rename(p.id, e.currentTarget.value)}
                className="min-h-control flex-1 rounded-md border border-divider bg-surface px-2.5 text-sm"
              />
              <Button onClick={() => remove(p.id)}>Delete {p.name}</Button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

/** Commands pinned to the top of Find anything, in the order they were pinned. */
function PinnedSettings({ workspace }: { workspace: Workspace }) {
  const { current, pinned, setPinned } = workspace;
  const desktop = inDesktop();
  return (
    <fieldset className="flex flex-col gap-1.5">
      <legend className="mb-1 text-sm font-semibold">Pinned in Find anything</legend>
      <p className="-mt-0.5 mb-1 text-xs text-muted">
        These come first when Find anything opens, before you type.
        {(current.shipped || current.document) && ' Changes last this session. Duplicate the preset to keep them.'}
      </p>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-x-4 gap-y-1">
        {PINNABLE.filter((c) => desktop || !c.desktopOnly).map((c) => (
          <label key={c.id} className="flex cursor-pointer items-center gap-2 text-sm">
            <input type="checkbox" className="size-4 accent-(--color-accent)" checked={pinned.includes(c.id)} onChange={(e) => setPinned(c.id, e.target.checked)} />
            {c.title}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

/** What the Export dialog starts on with this preset: its own choice, or the last one used. */
function ExportSettings({ workspace }: { workspace: Workspace }) {
  const { exporting, setExporting } = workspace;
  const select = 'rounded-md border border-divider bg-surface px-2 py-1 text-sm font-normal';
  return (
    <div className="flex flex-col gap-2">
      <label className="flex items-center justify-between gap-4 text-sm font-semibold">
        Export starts on
        <select value={exporting?.format ?? ''} onChange={(e) => setExporting(e.target.value ? { format: e.target.value, ...(e.target.value === 'png' ? { ppi: exporting?.ppi ?? 150 } : {}) } : undefined)} className={select}>
          <option value="">The last one used</option>
          {EXPORT_CHOICES.map((c) => (
            <option key={c.id} value={c.id}>
              {c.label}
            </option>
          ))}
        </select>
      </label>
      {exporting?.format === 'png' && (
        <label className="flex items-center justify-between gap-4 text-sm font-semibold">
          At
          <select value={exporting.ppi ?? 150} onChange={(e) => setExporting({ format: 'png', ppi: Number(e.target.value) })} className={select}>
            {PPI.map((p) => (
              <option key={p} value={p}>
                {p} pixels per inch
              </option>
            ))}
          </select>
        </label>
      )}
    </div>
  );
}

/** What New document starts from with this preset: its own choice, or the person's usual one. */
function TemplateSettings({ workspace, starters }: { workspace: Workspace; starters: Starter[] }) {
  const { template, setTemplate } = workspace;
  const missing = template && !starters.some((s) => s.id === template);
  return (
    <label className="flex items-center justify-between gap-4 text-sm font-semibold">
      New documents start from
      <select value={template ?? ''} onChange={(e) => setTemplate(e.target.value || undefined)} className="rounded-md border border-divider bg-surface px-2 py-1 text-sm font-normal">
        <option value="">Your usual choice</option>
        {starters.map((s) => (
          <option key={s.id} value={s.id}>
            {s.own ? `${s.name} (yours)` : s.name}
          </option>
        ))}
        {missing && <option value={template}>{template} (not on this computer)</option>}
      </select>
    </label>
  );
}

/** Which buttons the Insert bar shows with this preset. */
function InsertBarSettings({ workspace }: { workspace: Workspace }) {
  const { toolbar, setToolbarButton } = workspace;
  return (
    <fieldset className="flex flex-col gap-1.5">
      <legend className="mb-1 text-sm font-semibold">Insert bar</legend>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-x-4 gap-y-1">
        {INSERT_BUTTONS.map((b) => (
          <label key={b.id} className="flex cursor-pointer items-center gap-2 text-sm">
            <input type="checkbox" className="size-4 accent-(--color-accent)" checked={!toolbar || toolbar.includes(b.id)} onChange={(e) => setToolbarButton(b.id, e.target.checked)} />
            {b.title}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

/** Plain text kept with the preset, pasted from the Insert bar's Snippet button. */
function SnippetSettings({ workspace }: { workspace: Workspace }) {
  const { snippets, setSnippets } = workspace;
  const put = (i: number, change: Partial<Snippet>) => setSnippets(snippets.map((sn, j) => (j === i ? { ...sn, ...change } : sn)));
  const field = 'rounded-md border border-divider bg-surface px-2.5 py-1.5 text-sm font-normal';
  return (
    <div className="flex flex-col gap-2">
      <h4 className="text-sm font-semibold">Snippets</h4>
      {snippets.length === 0 && <p className="-mt-1 text-xs text-muted">Words you paste often, such as a funding statement. They are pasted as plain text from the Insert bar.</p>}
      <ul aria-label="Snippets" className="flex flex-col gap-3">
        {snippets.map((sn, i) => (
          <li key={`${i}-${snippets.length}`} className="flex flex-col gap-1.5">
            <div className="flex items-center gap-2">
              <input aria-label={`Name of snippet ${i + 1}`} defaultValue={sn.name} maxLength={60} onBlur={(e) => e.target.value.trim() && e.target.value.trim() !== sn.name && put(i, { name: e.target.value.trim() })} className={cx(field, 'flex-1')} />
              <Button onClick={() => setSnippets(snippets.filter((_, j) => j !== i))}>Delete {sn.name}</Button>
            </div>
            <textarea aria-label={`Text of ${sn.name}`} defaultValue={sn.text} rows={3} maxLength={SNIPPET_LIMIT} onBlur={(e) => e.target.value !== sn.text && put(i, { text: e.target.value })} className={field} />
          </li>
        ))}
      </ul>
      <Button className="self-start" onClick={() => setSnippets([...snippets, { name: `Snippet ${snippets.length + 1}`, text: '' }])}>
        Add a snippet
      </Button>
    </div>
  );
}
