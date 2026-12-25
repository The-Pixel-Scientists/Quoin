// SPDX-License-Identifier: AGPL-3.0-or-later

/** How long pages may take before it is said, and before newer ones go first. */
export const SLOW_MS = 4_000;
export const LONG_MS = 8_000;

/**
 * What `work` answers, or null once it has taken long and is out of date.
 *
 * Typst cannot be stopped, and a loop in a document may never end. Someone who
 * takes the loop out again must not wait for the pages it was in.
 */
export async function unlessOvertaken<T>(work: Promise<T>, outOfDate: () => boolean, slow: (on: boolean) => void): Promise<T | null> {
  let look: ReturnType<typeof setInterval> | undefined;
  const say = setTimeout(() => slow(true), SLOW_MS);
  const started = performance.now();
  const overtaken = new Promise<null>((done) => {
    look = setInterval(() => performance.now() - started >= LONG_MS && outOfDate() && done(null), 500);
  });
  try {
    return await Promise.race([work, overtaken]);
  } finally {
    clearTimeout(say);
    clearInterval(look);
    slow(false);
  }
}
