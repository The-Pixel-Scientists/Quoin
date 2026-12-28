// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What comes next after the words in some cells of a table (issue #489):
// the next day, date, month, time or number, or the next of those that take
// turns. Everything else in the words stays as it is.

import { signsOf } from './sums.ts';

/** Words in which something can move on. */
interface Read {
  /** All that does not move, which two in a row must share. */
  rest: string;
  /** How far on it is, in steps of its own. */
  at: number[];
  /** How far the next is when only one is known, or null where nobody can tell. */
  usual: number[] | null;
  /** The words with another `at`, or null where there is none. */
  write: (at: number[]) => string | null;
  /** Steps by whole months, for two days of the same number. */
  months?: (from: Read) => ((n: number) => string) | null;
  /** The year and month, and the day, of a date. */
  day?: [month: number, day: number];
}

/** How one kind of thing is read, from the words of all the cells it is in, or null. */
type Kind = (all: string[], language: string) => Read[] | null;

const DAY = 86_400_000;
const pad = (n: number, wide: number) => String(n).padStart(wide, '0');
const over = (n: number, by: number) => ((n % by) + by) % by;

/** `words` with each of `parts` in place of what stands there. */
function put(words: string, parts: [at: number, length: number, text: string][]): string {
  let made = '';
  let end = 0;
  for (const [at, length, text] of [...parts].sort(([a], [b]) => a - b)) {
    made += words.slice(end, at) + text;
    end = at + length;
  }
  return made + words.slice(end);
}

interface Names {
  list: string[];
  /** Where the name is, and which. */
  found: { at: number; length: number; n: number }[];
}

/** The first of `lists` that has a name in each of `all`. */
function names(all: string[], lists: string[][]): Names | null {
  for (const list of lists) {
    const low = list.map((n) => n.toLowerCase());
    const found = all.map((words) => [...words.matchAll(/\p{L}[\p{L}\p{M}]*/gu)].map((m) => ({ at: m.index, length: m[0].length, n: low.indexOf(m[0].toLowerCase()) })).filter((m) => m.n >= 0));
    if (found.every((f) => f.length === 1)) return { list, found: found.map((f) => f[0]!) };
  }
  return null;
}

/** The names that Intl has for each of `dates`, long and then short, in `language` and in English. */
function namesFor(language: string, dates: Date[], part: 'weekday' | 'month', beside: Intl.DateTimeFormatOptions[]): string[][] {
  return [language, 'en-GB', 'en-US'].flatMap((l) =>
    (['long', 'short'] as const).flatMap((length) =>
      beside.map((b) => {
        try {
          const format = new Intl.DateTimeFormat(l, { ...b, [part]: length, timeZone: 'UTC' });
          return dates.map((d) => (format.formatToParts(d).find((p) => p.type === part)?.value ?? '').replace(/\.$/, ''));
        } catch {
          return [];
        }
      }),
    ),
  );
}

// 5 January 1970 was a Monday.
const weekdays = (language: string) =>
  namesFor(
    language,
    Array.from({ length: 7 }, (_, n) => new Date((n + 4) * DAY)),
    'weekday',
    [{}],
  );
const months = (language: string) =>
  namesFor(
    language,
    Array.from({ length: 12 }, (_, n) => new Date(Date.UTC(2027, n, 1))),
    'month',
    // Some languages have another form of it beside a day.
    [{}, { day: 'numeric' }],
  );

/** `name` in capitals or small letters where `like` is. */
function inCase(name: string, like: string): string {
  if (like.length > 1 && like === like.toUpperCase()) return name.toUpperCase();
  return like === like.toLowerCase() ? name.toLowerCase() : name;
}

const ORDINAL = /^(?:st|nd|rd|th)(?![\p{L}])/iu;
function ordinal(n: number): string {
  if (Math.floor(n / 10) % 10 === 1) return 'th';
  return ['th', 'st', 'nd', 'rd'][n % 10] ?? 'th';
}

/** The number at `at` in `words` as `n`, with the letters of `1st` where it has them. */
function numbered(words: string, at: number, length: number, n: string): [number, number, string] {
  const after = ORDINAL.exec(words.slice(at + length))?.[0];
  if (!after) return [at, length, n];
  return [at, length + after.length, n + inCase(ordinal(Number(n)), after)];
}

/** Dates as days since 1970. The `write` of each gives its words for a day. */
function byDay(words: string, day: number, parts: (date: Date) => [number, number, string][]): Read {
  const date = new Date(day * DAY);
  const write = (d: number) => put(words, parts(new Date(d * DAY)));
  const [year, month, of] = [date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()];
  return {
    rest: put(
      words,
      parts(date).map(([at, length]) => [at, length, '\0']),
    ),
    at: [day],
    usual: [1],
    write: ([d = day]) => write(d),
    day: [year * 12 + month, of],
    months: (from) => {
      const step = year * 12 + month - from.day![0];
      if (step === 0 || from.day![1] !== of) return null;
      return (n) => {
        const on = year * 12 + month + step * n;
        // The 31st is the last day where a month has fewer.
        const last = new Date(Date.UTC(Math.floor(on / 12), over(on, 12) + 1, 0)).getUTCDate();
        return write(Date.UTC(Math.floor(on / 12), over(on, 12), Math.min(of, last)) / DAY);
      };
    },
  };
}

/** The day there is on that date, or null. */
function dayOf(year: number, month: number, day: number): number | null {
  const at = new Date(Date.UTC(year, month, day));
  return at.getUTCMonth() === month && at.getUTCDate() === day ? at.getTime() / DAY : null;
}

/** `4 January`, `Monday 4th January 2027` or `January 4, 2027`. */
const dates: Kind = (all, language) => {
  const month = names(all, months(language));
  if (!month) return null;
  const week = names(all, weekdays(language));
  const made = all.map((words, i) => {
    const m = month.found[i]!;
    const w = week?.found[i];
    const before = /(?<!\d)(\d{1,2})(?:(?:st|nd|rd|th)\b)?[^\p{L}\d]*(?:(?:of|de|d’|d')\s*)?$/iu.exec(words.slice(0, m.at));
    const after = /^\P{L}*?(?<!\d)(\d{1,2})(?!\d)/u.exec(words.slice(m.at + m.length));
    const d = before ? { at: before.index, said: before[1]! } : after ? { at: m.at + m.length + after[0].length - after[1]!.length, said: after[1]! } : null;
    if (!d) return null;
    const y = /(?<!\d)[12]\d{3}(?!\d)/.exec(words);
    let year = y ? Number(y[0]) : new Date().getFullYear();
    if (!y && w) {
      // The next year that has that day of the week on that date.
      const on = Array.from({ length: 12 }, (_, n) => year + n).find((n) => over((dayOf(n, m.n, Number(d.said)) ?? 0) + 3, 7) === w.n);
      year = on ?? year;
    }
    const day = dayOf(year, m.n, Number(d.said));
    if (day === null) return null;
    return byDay(words, day, (date) => [
      numbered(words, d.at, d.said.length, d.said.startsWith('0') ? pad(date.getUTCDate(), 2) : String(date.getUTCDate())),
      [m.at, m.length, inCase(month.list[date.getUTCMonth()]!, words.substr(m.at, m.length))],
      ...(y ? ([[y.index, 4, String(date.getUTCFullYear())]] as [number, number, string][]) : []),
      ...(w ? ([[w.at, w.length, inCase(week!.list[over(date.getTime() / DAY + 3, 7)]!, words.substr(w.at, w.length))]] as [number, number, string][]) : []),
    ]);
  });
  return whole(made);
};

/** `04/01/2027`, `4.1.27` or `2027-01-04`. */
const datesInNumbers: Kind = (all, language) => {
  const found = all.map((words) => /(?<![\d./-])(\d{1,4})([./-])(\d{1,2})\2(\d{4}|\d{2})(?![\d/-])/.exec(words));
  if (!found.every((f) => f !== null)) return null;
  const parts = found.map((f) => [f[1]!, f[3]!, f[4]!] as const);
  const first = parts.every(([a]) => a.length === 4);
  if (!first && parts.some(([a]) => a.length > 2)) return null;
  const monthFirst = !first && !parts.some(([a]) => Number(a) > 12) && (parts.some(([, b]) => Number(b) > 12) || monthBeforeDay(language));
  const short = parts.flatMap(([a, b, c]) => (first ? [b, c] : [a, b]));
  const wide = short.some((n) => n.length === 1) ? 1 : 2;
  const week = names(all, weekdays(language));
  return whole(
    all.map((words, i) => {
      const [a, b, c] = parts[i]!;
      const f = found[i]!;
      const w = week?.found[i];
      const [y, m, d] = first ? [a, b, c] : monthFirst ? [c, a, b] : [c, b, a];
      const day = dayOf(Number(y) + (y.length === 2 ? 2000 : 0), Number(m) - 1, Number(d));
      if (day === null) return null;
      return byDay(words, day, (date) => {
        const year = pad(date.getUTCFullYear() % 10 ** y.length, y.length);
        const [month, of] = [pad(date.getUTCMonth() + 1, wide), pad(date.getUTCDate(), wide)];
        const text = (first ? [year, month, of] : monthFirst ? [month, of, year] : [of, month, year]).join(f[2]);
        return [[f.index, f[0].length, text], ...(w ? ([[w.at, w.length, inCase(week!.list[over(date.getTime() / DAY + 3, 7)]!, words.substr(w.at, w.length))]] as [number, number, string][]) : [])];
      });
    }),
  );
};

function monthBeforeDay(language: string): boolean {
  try {
    const parts = new Intl.DateTimeFormat(language, { day: 'numeric', month: 'numeric', year: 'numeric' }).formatToParts(0).map((p) => p.type);
    return parts.indexOf('month') < parts.indexOf('day') && parts.indexOf('day') < parts.indexOf('year');
  } catch {
    return false;
  }
}

/** `09:00`, `9:30 am`, `9am`, or from one to another. They go round the clock. */
const times: Kind = (all) => {
  const found = all.map((words) => [...words.matchAll(/(?<![\d:.,])(\d{1,2})(?:([:.])([0-5]\d))?(?:(\s?)([ap])(\.?)m\b\6)?(?![\d:])/giu)].filter((m) => (m[2] === ':' || m[5]) && Number(m[1]) < (m[5] ? 13 : 25)));
  if (found.some((f) => f.length === 0)) return null;
  const twelve = found.flat().some((m) => m[5]);
  const wide = twelve || found.flat().some((m) => m[1]!.length === 1) ? 1 : 2;
  const wideTwelve = found.flat().some((m) => m[1]!.startsWith('0')) ? 2 : wide;
  return whole(
    all.map((words, i) => {
      const each = found[i]!;
      const left = put(
        words,
        each.map((m) => [m.index, m[0].length, '\0']),
      );
      // `9–10am` says one of them only by half.
      if (/\d/.test(left)) return null;
      const at = each.map((m) => (m[5] ? (Number(m[1]) % 12) + (m[5].toLowerCase() === 'p' ? 12 : 0) : Number(m[1])) * 60 + Number(m[3] ?? 0));
      const long = at.length === 2 ? over(at[1]! - at[0]!, 1440) : 60;
      return {
        rest: left,
        at,
        usual: long === 0 || at.length > 2 ? null : at.map(() => long),
        write: (to) =>
          put(
            words,
            each.map((m, n) => {
              const minutes = over(to[n]!, 1440);
              const [hour, minute] = [Math.floor(minutes / 60), minutes % 60];
              const withMinutes = m[3] !== undefined || minute > 0 ? `${m[2] ?? ':'}${pad(minute, 2)}` : '';
              if (!m[5]) return [m.index, m[0].length, pad(hour, wideTwelve) + withMinutes];
              const half = inCase(hour < 12 ? 'A' : 'P', m[5]);
              const letters = `${m[4]!}${half}${m[6]!}${inCase('M', m[5])}${m[6]!}`;
              return [m.index, m[0].length, pad(hour % 12 || 12, wideTwelve) + withMinutes + letters];
            }),
          ),
      };
    }),
  );
};

/** `January`, or `January 2027`. */
const monthsAlone: Kind = (all, language) => {
  const month = names(all, months(language));
  if (!month) return null;
  return all.map((words, i) => {
    const m = month.found[i]!;
    const y = /(?<!\d)[12]\d{3}(?!\d)/.exec(words);
    const parts = (n: number): [number, number, string][] => [[m.at, m.length, inCase(month.list[over(n, 12)]!, words.substr(m.at, m.length))], ...(y ? ([[y.index, 4, String(Math.floor(n / 12))]] as [number, number, string][]) : [])];
    const at = m.n + (y ? Number(y[0]) * 12 : 0);
    return { rest: put(words, parts(at).map(([a, l]) => [a, l, '\0'])), at: [at], usual: [1], write: ([n = at]) => put(words, parts(n)) };
  });
};

const daysAlone: Kind = (all, language) => {
  const week = names(all, weekdays(language));
  if (!week) return null;
  return all.map((words, i) => {
    const { at, length, n } = week.found[i]!;
    return { rest: put(words, [[at, length, '\0']]), at: [n], usual: [1], write: ([to = n]) => put(words, [[at, length, inCase(week.list[over(to, 7)]!, words.substr(at, length))]]) };
  });
};

/** Numbers with their thousands apart or not, by the sign before their decimals. */
const POINT = /\d{1,3}(?:[,'’]\d{3})+(?:\.\d+)?(?!\d)|\d+(?:\.\d+)?/g;
const COMMA = /\d{1,3}(?:[.'’\s]\d{3})+(?:,\d+)?(?!\d)|\d+(?:,\d+)?/g;

/** `1`, `Week 01`, `£2.50`, `1st`, or `2026/27`. */
const numbers: Kind = (all, language) => {
  const [decimal] = signsOf(language);
  const found = all.map((words) =>
    [...words.matchAll(decimal === ',' ? COMMA : POINT)].map(({ 0: text, index }) => {
      const [whole = '', part = ''] = text.split(decimal);
      return { index, length: text.length, whole, part, group: /\D/.exec(whole)?.[0] ?? '' };
    }),
  );
  if (found.some((f) => f.length === 0 || f.some((n) => n.length > 15))) return null;
  const decimals = Math.max(...found.flat().map((n) => n.part.length));
  const unit = 10 ** decimals;
  return all.map((words, i) => {
    const each = found[i]!;
    const at = each.map((n) => Number(n.whole.replace(/\D/g, '')) * unit + Number(n.part.padEnd(decimals, '0')));
    const [one, two] = each;
    // A year that starts in one and ends in the next.
    const year = one && two && each.length === 2 && /^[12]\d{3}$/.test(one.whole) && /^\s?[/–-]\s?$/.test(words.slice(one.index + 4, two.index)) && Number(two.whole) === (Number(one.whole) + 1) % 10 ** two.length;
    if (year) at[1] = at[0]! + unit;
    const write = (to: number[]) => {
      if (to.some((n) => n < 0)) return null;
      const parts = each.map((now, n) => {
        let said = String(Math.floor(to[n]! / unit));
        if (year && now === two) said = said.slice(-now.length);
        else if (now.group) said = said.replace(/\B(?=(\d{3})+$)/g, now.group);
        else if (/^0\d/.test(now.whole)) said = said.padStart(now.whole.length, '0');
        const part = to[n]! % unit;
        if (now.part || part > 0) return [now.index, now.length, `${said}${decimal}${pad(part, decimals)}`] as [number, number, string];
        return numbered(words, now.index, now.length, said);
      });
      return put(words, parts);
    };
    const rest = put(
      words,
      each.map((n) => {
        const [index, length] = numbered(words, n.index, n.length, '0');
        return [index, length, '\0'];
      }),
    );
    return { rest, at, usual: each.length === 1 || year ? at.map(() => unit) : null, write };
  });
};

const whole = (all: (Read | null)[]): Read[] | null => (all.every((r) => r !== null) ? all : null);

const KINDS: Kind[] = [dates, datesInNumbers, times, monthsAlone, daysAlone, numbers];

/** What `n` steps after the last of `cells` says, by the last two or by the last alone. */
function nextBy(cells: string[], language: string): ((n: number) => string | null) | null {
  for (const kind of KINDS) {
    const all = kind(cells, language);
    const last = all?.at(-1);
    if (!last) continue;
    const from = all!.length > 1 ? all![0]! : null;
    if (from && (from.rest !== last.rest || from.at.length !== last.at.length)) continue;
    const byMonth = from && last.months?.(from);
    if (byMonth) return byMonth;
    const step = from ? last.at.map((a, n) => a - from.at[n]!) : last.usual;
    if (step) return (n) => last.write(last.at.map((a, i) => a + step[i]! * n));
  }
  return null;
}

/**
 * What the next `many` cells say after `cells`, fewer where there is an end
 * to it, or null where nobody can tell. Those that come round again, such as
 * the names in a rota, go on taking turns.
 */
export function carryOn(cells: string[], many: number, language: string): string[] | null {
  const said = cells.map((c) => c.trim());
  for (let turn = 1; turn < said.length; turn += 1) {
    if (said.every((s, i) => i < turn || s === said[i - turn])) return Array.from({ length: many }, (_, n) => said[said.length - turn + (n % turn)]!);
  }
  const next = (said.length > 1 ? nextBy(said.slice(-2), language) : null) ?? nextBy(said.slice(-1), language);
  if (!next) return null;
  const made: string[] = [];
  for (let n = 1; n <= many; n += 1) {
    const words = next(n);
    if (words === null) break;
    made.push(words);
  }
  return made;
}
