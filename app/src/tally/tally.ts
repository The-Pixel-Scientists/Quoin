// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Figures from Tally (issue #286): what the shell says of the projects a
// document takes them from, and the edits that put one in the writing.

import type { DataItem, Edit } from '../editor/visual/model.ts';

/** When an analysis was run, and its weight, filter, split and base in words: "weighted by wt". */
export interface Made {
  at: string;
  how: string;
}

export interface TallyListed {
  id: string;
  title: string;
  /** Its first table, which tells it from others of the same title. */
  about: string;
  made: Made;
  /** Why Tally says it is out of date. */
  outOfDate: string | null;
  /** The document has it already. */
  taken: boolean;
  /** Tally has it from a later run than the document does. */
  newer: boolean;
}

export interface TallyProject {
  /** The document's own file of its figures, such as `tally/survey.json`. */
  file: string;
  name: string;
  /** The project's file is where it was. */
  found: boolean;
  problem: string | null;
  results: TallyListed[];
}

export interface TallyTable {
  /** Its name in the figures. */
  name: string;
  title: string;
  headings: string[];
  /** The name of each column's figures, for one that has them. */
  columns: (string | null)[];
  rows: { name: string | null; cells: { text: string; /** The page can ask for it. */ named: boolean }[] }[];
  notes: string[];
}

export interface TallyChart {
  name: string;
  title: string;
  headline: string;
  description: string;
  svg: string | null;
}

/** One analysis with all that can be taken from it. */
export interface TallyResult extends TallyListed {
  sentences: { name: string; text: string }[];
  tables: TallyTable[];
  charts: TallyChart[];
}

/** Where a figure is in the writing, in source bytes. */
export interface TallyPlace {
  file: string;
  from: number;
  to: number;
}

/** A figure on the page by what it shows, to find it again after more writing. */
export interface TallyFigure {
  from: string;
  id: string;
  at: string[];
  nth: number;
}

/** A figure on the page that reads differently in Tally now. */
export interface TallyChange {
  kind: 'number' | 'table' | 'chart';
  name: string;
  before: string;
  /** Null when Tally does not have it any more. */
  after: string | null;
  /** How many cells of a table differ, when it is still the same shape. */
  cells: number | null;
  /** The words on each side of a number in the text. */
  around: [string, string];
  place: TallyPlace;
  figure: TallyFigure;
  /** The document's copy had lost it, and Tally has it again. */
  back: boolean;
}

export interface TallyNewer {
  id: string;
  title: string;
  before: Made;
  /** Null when it is not in the project's Report any more. */
  after: Made | null;
  /** The project's data is not what the document's figures are from. */
  data: boolean;
  /** Other variables or options were chosen for it. */
  choices: boolean;
  outOfDate: string | null;
  /** What changes on the page. */
  changes: TallyChange[];
}

/** What Tally has for the document from one project. */
export interface TallyNews {
  file: string;
  name: string;
  found: boolean;
  problem: string | null;
  stamp: string;
  results: TallyNewer[];
}

export interface TallyBackend {
  /** The projects this document has figures from, and any chosen since. */
  projects(): Promise<TallyProject[]>;
  /** Asks for a project; null if cancelled. `file` is for one that has moved. */
  choose(file?: string): Promise<TallyProject | null>;
  result(file: string, id: string): Promise<TallyResult>;
  /** Copies an analysis into the document, and answers its charts' pictures by name. */
  take(file: string, id: string): Promise<Record<string, string>>;
  news(): Promise<TallyNews[]>;
  /** Where a figure is in the writing now; null once it is taken out. */
  where(figure: TallyFigure): Promise<TallyPlace | null>;
  /** Takes newer figures, all of these or none, as they were shown in the news with each `stamp`. */
  accept(chosen: { file: string; ids: string[]; stamp: string }[]): Promise<void>;
  /** Goes back to the figures from before the last ones taken. */
  putBack(): Promise<void>;
}

/** What is chosen in an analysis: a figure, a sentence, a table or a chart. */
export type Pick =
  | { kind: 'number'; table: string; row: string; column: string }
  | { kind: 'sentence'; name: string }
  | { kind: 'table'; table: TallyTable }
  | { kind: 'chart'; chart: TallyChart };

const results = (id: string, ...at: string[]) => ['results', id, ...at];

/** The live data a pick is on the page. A chart is a picture instead. */
export function itemFor(file: string, id: string, pick: Exclude<Pick, { kind: 'chart' }>): DataItem {
  if (pick.kind === 'table') return { type: 'table', file, at: results(id, 'tables', pick.table.name, 'print') };
  return { type: 'value', file, at: pick.kind === 'number' ? results(id, 'tables', pick.table, 'cells', pick.row, pick.column) : results(id, 'sentences', pick.name) };
}

/** The edit that puts a pick in the writing at byte `at`. `pictures` is what taking the analysis answered. */
export function insertFor(at: number, file: string, id: string, pick: Pick, pictures: Record<string, string>): Edit | null {
  if (pick.kind !== 'chart') return { op: 'insertData', at, item: itemFor(file, id, pick), ...(pick.kind === 'table' ? { caption: pick.table.title } : {}) };
  const { name, title, description } = pick.chart;
  const path = pictures[name];
  if (!path) return null;
  // Its words are read from the figures too, so they change with the picture.
  return { op: 'insertPicture', at, path, alt: '', ...(description.trim() ? { altFrom: { type: 'value', file, at: results(id, 'charts', name, 'description') } } : {}), caption: title };
}

/** The analysis a use of live data is from, when Tally's figures are in it. */
export function tallyUse(item: DataItem | undefined): { file: string; id: string; at: string[] } | null {
  const [top, id, ...at] = item?.at ?? [];
  return item && item.file.startsWith('tally/') && top === 'results' && id ? { file: item.file, id, at } : null;
}

/** A time as a person says it: "24 December 2026 at 10:02". */
export function when(iso: string): string {
  const d = new Date(iso);
  if (iso === '' || Number.isNaN(d.getTime())) return '';
  return `${d.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' })} at ${d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })}`;
}

/** Tally's words for how an analysis was made, as a sentence. */
export const sentence = (how: string) => (how ? `${how[0]!.toUpperCase()}${how.slice(1)}${/[.!?]$/.test(how) ? '' : '.'}` : '');

/** Whether something on the page would change with what Tally has. */
export const hasNewer = (news: readonly TallyNews[]) => news.some((n) => n.results.some((r) => r.after !== null && r.changes.length > 0));

/** Why an analysis reads differently, in sentences. */
export function reasons({ before, after, data, choices }: TallyNewer): string[] {
  if (!after) return [];
  const out: string[] = [];
  if (data) out.push('The data has changed.');
  if (choices) out.push('Its variables or options have changed.');
  const how = (made: Made) => (made.how ? `“${made.how}”` : 'no weight or filter');
  if (before.how !== after.how) out.push(`Before, it had ${how(before)}. Now it has ${how(after)}.`);
  return out;
}
