// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Writes code, a few words of it or lines of their own (issue #506).

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { Code, Edit } from './model.ts';

/** Code to change, or where to put some. What was typed at `fence` goes for it. */
export type CodeTarget = Code | { at: number; lines: boolean } | { fence: { from: number; to: number }; language: string };

/** Languages whose words the pages have in colours, by what Typst calls them. */
const LANGUAGES: readonly (readonly [string, string])[] = [
  ['c', 'C'],
  ['cpp', 'C++'],
  ['cs', 'C#'],
  ['css', 'CSS'],
  ['go', 'Go'],
  ['html', 'HTML'],
  ['java', 'Java'],
  ['js', 'JavaScript'],
  ['json', 'JSON'],
  ['julia', 'Julia'],
  ['latex', 'LaTeX'],
  ['md', 'Markdown'],
  ['matlab', 'MATLAB'],
  ['php', 'PHP'],
  ['python', 'Python'],
  ['r', 'R'],
  ['ruby', 'Ruby'],
  ['rust', 'Rust'],
  ['sh', 'Shell'],
  ['sql', 'SQL'],
  ['swift', 'Swift'],
  ['ts', 'TypeScript'],
  ['typ', 'Typst'],
  ['xml', 'XML'],
  ['yaml', 'YAML'],
];

/** Other names for them, as people type them after a fence. */
const ALSO: Readonly<Record<string, string>> = { 'c++': 'cpp', 'c#': 'cs', golang: 'go', javascript: 'js', jl: 'julia', tex: 'latex', markdown: 'md', py: 'python', rb: 'ruby', rs: 'rust', bash: 'sh', shell: 'sh', zsh: 'sh', typescript: 'ts', typst: 'typ', yml: 'yaml' };

const named = (language: string) => ALSO[language.toLowerCase()] ?? language.toLowerCase();

interface Props {
  target: CodeTarget | null;
  /** Sends the edit, in place of what is at `over`; answers why it was refused, or null. */
  apply: (edit: Edit, over?: { from: number; to: number }) => Promise<string | null>;
  onClose: () => void;
}

export function CodeDialog({ target, apply, onClose }: Props) {
  const [text, setText] = useState('');
  const [lines, setLines] = useState(true);
  const [language, setLanguage] = useState('');
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (!target) return;
    setText('text' in target ? target.text : '');
    setLines('fence' in target || target.lines);
    setLanguage('language' in target && target.language ? named(target.language) : '');
    setRefused(null);
  }, [target]);
  const several = text.trim().includes('\n');
  const own = lines || several;
  const changing = target !== null && 'range' in target;

  const save = async () => {
    if (!target || !text.trim()) return;
    const code = { text, lines: own, language: own && language ? language : null };
    const why = await ('range' in target
      ? apply({ op: 'changeCode', from: target.range.start, to: target.range.end, ...code })
      : 'fence' in target
        ? apply({ op: 'insertCode', at: target.fence.from, ...code }, target.fence)
        : apply({ op: 'insertCode', at: target.at, ...code }));
    if (why) setRefused(why);
    else onClose();
  };

  return (
    <Dialog
      open={target !== null}
      onOpenChange={(o) => !o && onClose()}
      title={changing ? 'Change the code' : 'Add code'}
      description="It stays exactly as it is typed, in letters that are all as wide as each other."
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void save()} disabled={!text.trim()}>
            {changing ? 'Save' : 'Add'}
          </Button>
        </>
      }
    >
      <div
        className="flex flex-col gap-3 text-sm"
        onKeyDown={(e) => {
          if (e.key !== 'Enter' || !(e.ctrlKey || e.metaKey)) return;
          e.preventDefault();
          void save();
        }}
      >
        <label className="flex flex-col gap-1.5 font-semibold">
          Code
          <textarea
            data-autofocus
            value={text}
            rows={8}
            wrap="off"
            dir="ltr"
            spellCheck={false}
            autoCapitalize="off"
            autoComplete="off"
            onChange={(e) => setText(e.target.value)}
            className="resize-y rounded-md border border-divider bg-surface px-2.5 py-2 font-mono text-sm font-normal"
          />
        </label>
        <label className="flex min-h-control items-center gap-2">
          <input type="checkbox" checked={own} disabled={several} onChange={(e) => setLines(e.target.checked)} />
          On lines of its own, and not among the words
        </label>
        {own && (
          <label className="flex flex-col items-start gap-1.5 font-semibold">
            Language
            <select value={language} onChange={(e) => setLanguage(e.target.value)} className="rounded-md border border-divider bg-surface px-2.5 py-2 font-normal">
              <option value="">None, so all in one colour</option>
              {language && !LANGUAGES.some(([tag]) => tag === language) && <option value={language}>{language}</option>}
              {LANGUAGES.map(([tag, name]) => (
                <option key={tag} value={tag}>
                  {name}
                </option>
              ))}
            </select>
          </label>
        )}
        <p role="alert" className="text-danger empty:hidden">
          {refused}
        </p>
      </div>
    </Dialog>
  );
}
