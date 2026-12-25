// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The characters that the Special character dialog offers: those people
// look for because no key has them. Each has the name it is found by, and
// more words that someone may search for.

export interface Sign {
  char: string;
  name: string;
  /** Other words it is found by. */
  words?: string;
  /** What stands for it on its button, when it does not show. */
  shown?: string;
}

const row = (text: string): Sign[] =>
  text
    .trim()
    .split('\n')
    .map((line) => {
      const [char, name, words] = line.trim().split(' | ');
      return { char: char!, name: name!, ...(words ? { words } : {}) };
    });

export const SYMBOLS: readonly { title: string; symbols: readonly Sign[] }[] = [
  {
    title: 'Punctuation',
    symbols: [
      ...row(`
        – | En dash | range minus hyphen
        — | Em dash | long hyphen
        … | Ellipsis | dots
        • | Bullet | dot point
        · | Middle dot | interpunct
        § | Section sign | law clause
        ¶ | Paragraph sign | pilcrow
        † | Dagger | footnote cross
        ‡ | Double dagger | footnote
        ‘ | Opening single quotation mark | quote
        ’ | Closing single quotation mark | apostrophe quote
        “ | Opening double quotation mark | quote
        ” | Closing double quotation mark | quote
        « | Opening angle quotation mark | guillemet french quote
        » | Closing angle quotation mark | guillemet french quote
        ¿ | Upside-down question mark | spanish inverted
        ¡ | Upside-down exclamation mark | spanish inverted
      `),
      { char: '\u00a0', name: 'Space that keeps words on one line', words: 'non-breaking nonbreaking nbsp hard', shown: '␣' },
      { char: '\u2011', name: 'Hyphen that keeps a word on one line', words: 'non-breaking nonbreaking hard', shown: '-' },
      { char: '\u00ad', name: 'Place where a word may be split', words: 'soft hyphen optional discretionary', shown: '¬' },
    ],
  },
  {
    title: 'Money, marks and units',
    symbols: row(`
      £ | Pound sign | money currency sterling gbp
      € | Euro sign | money currency eur
      ¥ | Yen or yuan sign | money currency jpy cny
      ¢ | Cent sign | money currency
      ₹ | Rupee sign | money currency inr
      © | Copyright sign | c
      ® | Registered trade mark sign | r
      ™ | Trade mark sign | tm
      № | Number sign | numero no
      ° | Degree sign | temperature angle celsius
      ′ | Prime | feet minutes
      ″ | Double prime | inches seconds
      µ | Micro sign | mu micrometre
      ‰ | Per mille sign | per thousand
      ½ | One half | fraction 1/2
      ⅓ | One third | fraction 1/3
      ⅔ | Two thirds | fraction 2/3
      ¼ | One quarter | fraction 1/4
      ¾ | Three quarters | fraction 3/4
    `),
  },
  {
    title: 'Maths',
    symbols: row(`
      × | Multiplication sign | times by
      ÷ | Division sign | divide
      ± | Plus or minus | tolerance
      − | Minus sign | negative subtract
      ≈ | Roughly equal to | almost approximately
      ≠ | Not equal to | unequal different
      ≤ | Less than or equal to | at most
      ≥ | Greater than or equal to | at least more
      ∞ | Infinity | endless
      √ | Square root | radical
      ∑ | Sum | sigma total
      ∫ | Integral | calculus
      ∂ | Partial derivative | calculus
      ∆ | Increment | delta change
      ∈ | Element of | set member in
      ∩ | Intersection | set and
      ∪ | Union | set or
      ∴ | Therefore | so
      ∝ | In proportion to | proportional
    `),
  },
  {
    title: 'Arrows and signs',
    symbols: row(`
      → | Arrow to the right | leads to
      ← | Arrow to the left | from
      ↑ | Arrow up | rise increase
      ↓ | Arrow down | fall decrease
      ↔ | Arrow left and right | both ways
      ⇒ | Double arrow to the right | implies so
      ⇔ | Double arrow left and right | if and only if
      ✓ | Tick | check mark yes done
      ✗ | Cross | no wrong ballot
      ☐ | Empty box | checkbox tick form
      ☑ | Box with a tick | checkbox done form
      ★ | Star | rating favourite
      ☆ | Empty star | rating
      ■ | Square | block
      ▲ | Triangle | up
      ● | Circle | dot
      ♀ | Female sign | woman venus
      ♂ | Male sign | man mars
    `),
  },
  {
    title: 'Letters with accents',
    symbols: row(`
      á | a with an acute accent
      à | a with a grave accent
      â | a with a circumflex
      ä | a with two dots | umlaut diaeresis
      ã | a with a tilde
      å | a with a ring
      æ | ae | ash ligature
      ç | c with a cedilla
      č | c with a caron | hacek
      é | e with an acute accent | cafe
      è | e with a grave accent
      ê | e with a circumflex
      ë | e with two dots | umlaut diaeresis
      ğ | g with a breve
      í | i with an acute accent
      ì | i with a grave accent
      î | i with a circumflex
      ï | i with two dots | umlaut diaeresis naive
      ı | i with no dot | turkish
      ł | l with a stroke | polish
      ñ | n with a tilde | spanish
      ó | o with an acute accent
      ò | o with a grave accent
      ô | o with a circumflex
      ö | o with two dots | umlaut diaeresis
      õ | o with a tilde
      ő | o with two acute accents | hungarian
      ø | o with a stroke | danish norwegian
      œ | oe | ligature french
      š | s with a caron | hacek
      ş | s with a cedilla
      ß | Sharp s | eszett german ss
      ú | u with an acute accent
      ù | u with a grave accent
      û | u with a circumflex
      ü | u with two dots | umlaut diaeresis
      ŵ | w with a circumflex | welsh
      ŷ | y with a circumflex | welsh
      ý | y with an acute accent
      ÿ | y with two dots | umlaut diaeresis
      ž | z with a caron | hacek
      ð | Eth | icelandic
      þ | Thorn | icelandic
    `).flatMap((s) => {
      const upper = s.char.toUpperCase();
      // ß and ı have capitals that a keyboard has.
      if (upper.length > 1 || upper === 'I') return [s];
      return [s, { ...s, char: upper, name: `Capital ${s.name[1] === ' ' ? s.name[0]!.toUpperCase() + s.name.slice(1) : s.name}` }];
    }),
  },
  {
    title: 'Greek letters',
    symbols: row(`
      α | Alpha
      β | Beta
      γ | Gamma
      δ | Delta
      ε | Epsilon
      ζ | Zeta
      η | Eta
      θ | Theta
      ι | Iota
      κ | Kappa
      λ | Lambda
      μ | Mu
      ν | Nu
      ξ | Xi
      ο | Omicron
      π | Pi
      ρ | Rho
      σ | Sigma
      ς | Sigma at the end of a word | final
      τ | Tau
      υ | Upsilon
      φ | Phi
      χ | Chi
      ψ | Psi
      ω | Omega
      Γ | Capital gamma
      Δ | Capital delta
      Θ | Capital theta
      Λ | Capital lambda
      Ξ | Capital xi
      Π | Capital pi
      Σ | Capital sigma
      Φ | Capital phi
      Ψ | Capital psi
      Ω | Capital omega | ohm resistance
    `).map((s) => ({ ...s, words: `${s.words ?? ''} greek` })),
  },
];

/** The groups with what matches `find` in them: the character itself, or every word of it at the start of one of its own. */
export function matching(find: string): { title: string; symbols: readonly Sign[] }[] {
  const typed = find.trim();
  if (!typed) return [...SYMBOLS];
  const words = typed.toLowerCase().split(/\s+/);
  const fits = (s: Sign) => {
    if (s.char === typed) return true;
    const own = `${s.name} ${s.words ?? ''}`.toLowerCase().split(/[\s-]+/);
    return words.every((w) => own.some((o) => o.startsWith(w)));
  };
  return SYMBOLS.map((g) => ({ title: g.title, symbols: g.symbols.filter(fits) })).filter((g) => g.symbols.length > 0);
}

const KEY = 'quoin.symbols';
const KEPT = 12;

/** Those used last, the last one first. */
export function recentSymbols(): Sign[] {
  let kept: unknown = null;
  try {
    kept = JSON.parse(localStorage.getItem(KEY) ?? '[]');
  } catch {
    // What is there is not ours, or nothing can be kept.
  }
  if (!Array.isArray(kept)) return [];
  const all = SYMBOLS.flatMap((g) => g.symbols);
  return kept.flatMap((char) => all.find((s) => s.char === char) ?? []).slice(0, KEPT);
}

export function usedSymbol(char: string): void {
  const kept = [char, ...recentSymbols().map((s) => s.char).filter((c) => c !== char)];
  try {
    localStorage.setItem(KEY, JSON.stringify(kept.slice(0, KEPT)));
  } catch {
    // They are only a help.
  }
}
