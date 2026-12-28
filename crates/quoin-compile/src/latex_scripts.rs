// SPDX-License-Identifier: AGPL-3.0-or-later
//! Languages in LaTeX: its own words, where lines break, and writing in other
//! letters than ours (issue #379).
//!
//! Babel does all of it. Any LaTeX can set a language in Latin letters. For
//! the others it takes LuaLaTeX, where Babel goes from one language to
//! another by the letters, and sets those that run from the right.

use std::fmt::Write as _;

/// Letters that LaTeX's usual fonts have not got.
struct Script {
    /// The language they are taken for, by its code and Babel's name for it.
    language: (&'static str, &'static str),
    /// Others written in them.
    others: &'static [(&'static str, &'static str)],
    /// Fonts that have them, of which the first that is there is used. All of
    /// them are free, and in a full TeX Live or on most computers.
    fonts: &'static [&'static str],
    /// The document's own font may well have them.
    common: bool,
    rtl: bool,
    letters: fn(u32) -> bool,
}

const fn script(
    language: (&'static str, &'static str),
    fonts: &'static [&'static str],
    letters: fn(u32) -> bool,
) -> Script {
    Script {
        language,
        others: &[],
        fonts,
        common: false,
        rtl: false,
        letters,
    }
}

const KANA: usize = 5;
const HAN: usize = 7;

static SCRIPTS: [Script; 13] = [
    Script {
        common: true,
        ..script(
            ("el", "greek"),
            &["CMU Serif", "FreeSerif"],
            |c| matches!(c, 0x370..=0x3FF | 0x1F00..=0x1FFF),
        )
    },
    Script {
        common: true,
        others: &[("bg", "bulgarian"), ("sr", "serbian"), ("uk", "ukrainian")],
        ..script(("ru", "russian"), &["CMU Serif", "FreeSerif"], |c| {
            matches!(c, 0x400..=0x52F)
        })
    },
    Script {
        rtl: true,
        ..script(
            ("he", "hebrew"),
            &["David CLM", "FreeSerif"],
            |c| matches!(c, 0x590..=0x5FF | 0xFB1D..=0xFB4F),
        )
    },
    Script {
        rtl: true,
        others: &[("fa", "persian"), ("ur", "urdu")],
        ..script(
            ("ar", "arabic"),
            &["Amiri", "FreeSerif"],
            |c| matches!(c, 0x600..=0x6FF | 0x750..=0x77F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE),
        )
    },
    script(
        ("hi", "hindi"),
        &["Noto Serif Devanagari", "FreeSerif"],
        |c| matches!(c, 0x900..=0x97F),
    ),
    script(
        ("ja", "japanese"),
        &[
            "Noto Serif CJK JP",
            "Harano Aji Mincho",
            "IPAMincho",
            "IPAGothic",
        ],
        |c| matches!(c, 0x3040..=0x30FF),
    ),
    script(
        ("ko", "korean"),
        &[
            "Noto Serif CJK KR",
            "UnBatang",
            "Malgun Gothic",
            "WenQuanYi Zen Hei",
        ],
        |c| matches!(c, 0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF),
    ),
    script(
        ("zh", "chinese"),
        &[
            "Noto Serif CJK SC",
            "FandolSong",
            "SimSun",
            "WenQuanYi Zen Hei",
        ],
        |c| matches!(c, 0x3000..=0x303F | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFF60),
    ),
    script(("th", "thai"), &["Noto Serif Thai", "FreeSerif"], |c| {
        matches!(c, 0xE00..=0xE7F)
    }),
    script(("hy", "armenian"), &["FreeSerif"], |c| {
        matches!(c, 0x530..=0x58F)
    }),
    script(("ka", "georgian"), &["FreeSerif"], |c| {
        matches!(c, 0x10A0..=0x10FF)
    }),
    script(
        ("bn", "bengali"),
        &["Noto Serif Bengali", "FreeSerif"],
        |c| matches!(c, 0x980..=0x9FF),
    ),
    script(("ta", "tamil"), &["Noto Serif Tamil", "FreeSerif"], |c| {
        matches!(c, 0xB80..=0xBFF)
    }),
];

/// Babel's names for languages in Latin letters. Any LaTeX has them.
const LATIN: [(&str, &str); 31] = [
    ("ca", "catalan"),
    ("cs", "czech"),
    ("cy", "welsh"),
    ("da", "danish"),
    ("de", "ngerman"),
    ("es", "spanish"),
    ("et", "estonian"),
    ("eu", "basque"),
    ("fi", "finnish"),
    ("fr", "french"),
    ("ga", "irish"),
    ("gd", "scottish"),
    ("gl", "galician"),
    ("hr", "croatian"),
    ("hu", "magyar"),
    ("id", "indonesian"),
    ("is", "icelandic"),
    ("it", "italian"),
    ("la", "latin"),
    ("lt", "lithuanian"),
    ("lv", "latvian"),
    ("nb", "norsk"),
    ("nl", "dutch"),
    ("nn", "nynorsk"),
    ("no", "norsk"),
    ("pl", "polish"),
    ("pt", "portuguese"),
    ("ro", "romanian"),
    ("sk", "slovak"),
    ("sl", "slovene"),
    ("sv", "swedish"),
];

/// Those whose signs for short ways to write accents would change what `=`,
/// `"` and the like mean in the rest of the file.
const PLAIN_SIGNS: [(&str, &str); 2] = [("sq", "albanian"), ("tr", "turkish")];

/// Babel's name for the language `code`, if it is one of those here.
pub(crate) fn named(code: &str) -> Option<&'static str> {
    let ours = SCRIPTS
        .iter()
        .flat_map(|s| std::iter::once(&s.language).chain(s.others));
    let all = [("en", "english")];
    let mut all = all.iter().chain(&LATIN).chain(&PLAIN_SIGNS).chain(ours);
    all.find(|(c, _)| *c == code).map(|(_, name)| *name)
}

/// What Babel needs for a document.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Languages {
    /// Its lines of the preamble.
    pub preamble: String,
    /// Only LuaLaTeX can build it.
    pub lua: bool,
}

/// For a document in `lang` with these `words`, whose text is in `font`, and
/// some of which are said to be in the languages `spoken`. Nothing where LaTeX does well by itself.
pub(crate) fn languages<'a>(
    lang: Option<&str>,
    spoken: &[&'static str],
    words: impl Iterator<Item = &'a str>,
    font: Option<&str>,
) -> Option<Languages> {
    let code = lang.and_then(|l| l.split('-').next()).unwrap_or("en");
    let of_its_own = |s: &Script| {
        std::iter::once(&s.language)
            .chain(s.others)
            .find(|(c, _)| *c == code)
            .copied()
    };
    let main = SCRIPTS.iter().position(|s| of_its_own(s).is_some());
    let has = |s: &Script, name: &str| {
        let mut all = std::iter::once(&s.language).chain(s.others);
        all.any(|(_, n)| *n == name)
    };
    let mut met: [bool; SCRIPTS.len()] =
        std::array::from_fn(|n| spoken.iter().any(|name| has(&SCRIPTS[n], name)));
    if let Some(main) = main {
        met[main] = true;
    }
    for c in words
        .flat_map(str::chars)
        .map(u32::from)
        .filter(|c| *c >= 0x370)
    {
        if let Some(at) = SCRIPTS.iter().position(|s| (s.letters)(c)) {
            met[at] = true;
        }
    }
    // Chinese characters among kana are Japanese.
    if met[KANA] {
        met[HAN] = main == Some(HAN);
    }
    if !met.contains(&true) {
        return latin(code, spoken);
    }
    Some(Languages {
        preamble: many(code, main, &met, spoken, font, of_its_own),
        lua: true,
    })
}

fn latin(code: &str, spoken: &[&'static str]) -> Option<Languages> {
    let of = |list: &[(&str, &'static str)]| {
        let found = list.iter().find(|(c, _)| *c == code);
        found.map(|(_, name)| *name)
    };
    let mut preamble = match (of(&LATIN), of(&PLAIN_SIGNS)) {
        (Some(name), _) => format!("\\usepackage[{name}]{{babel}}\n"),
        (_, Some(name)) => format!("\\usepackage[shorthands=off,{name}]{{babel}}\n"),
        _ if !spoken.is_empty() => "\\usepackage[english]{babel}\n".to_owned(),
        _ => return None,
    };
    preamble.push_str(&others(code, spoken));
    Some(Languages {
        preamble,
        lua: false,
    })
}

/// The languages in Latin letters that some words are `spoken` in, beside the
/// document's own `code`. Babel has what it needs for these with it, also where
/// LaTeX was not installed whole.
fn others(code: &str, spoken: &[&str]) -> String {
    let all = LATIN.iter().chain(&PLAIN_SIGNS).chain(&[("en", "english")]);
    let ours = all.filter(|(c, name)| *c != code && spoken.contains(name));
    ours.map(|(c, name)| format!("\\babelprovide[import={c}]{{{name}}}\n"))
        .collect()
}

/// The document's own language and every other there are letters of.
fn many(
    code: &str,
    main: Option<usize>,
    met: &[bool],
    spoken: &[&str],
    font: Option<&str>,
    of_its_own: impl Fn(&Script) -> Option<(&'static str, &'static str)>,
) -> String {
    let mut options = Vec::new();
    let all = || SCRIPTS.iter().zip(met).filter(|(_, met)| **met);
    if all().any(|(s, _)| s.rtl) {
        options.push("bidi=basic");
    }
    if main.is_some_and(|at| SCRIPTS[at].rtl) {
        options
            .push("layout=sectioning.counters.lists.contents.captions.footnotes.tabular.columns");
    }
    let mut out = String::from("\\RequireLuaTeX\n\\usepackage");
    if !options.is_empty() {
        let _ = write!(out, "[{}]", options.join(","));
    }
    out.push_str("{babel}\n");
    if main.is_none() {
        let known = LATIN.iter().chain(&PLAIN_SIGNS).find(|(c, _)| *c == code);
        let (code, name) = known.copied().unwrap_or(("en", "english"));
        let _ = writeln!(out, "\\babelprovide[import={code},main]{{{name}}}");
    }
    out.push_str(&others(code, spoken));
    for (n, (script, _)) in SCRIPTS
        .iter()
        .zip(met)
        .enumerate()
        .filter(|(_, (_, m))| **m)
    {
        let others = script.others.iter().filter(|(_, n)| spoken.contains(n));
        let said = std::iter::once(&script.language).chain(others).next_back();
        let (code, name) = of_its_own(script)
            .or(said.copied())
            .unwrap_or(script.language);
        let own = if main == Some(n) { ",main" } else { "" };
        let _ = writeln!(
            out,
            "\\babelprovide[import={code}{own},onchar=ids fonts]{{{name}}}"
        );
        let fonts = font.filter(|_| script.common).into_iter();
        let fonts: Vec<&str> = fonts.chain(script.fonts.iter().copied()).collect();
        let mut close = 0;
        for font in fonts {
            let _ = write!(
                out,
                "\\IfFontExistsTF{{{font}}}{{\\babelfont[{name}]{{rm}}{{{font}}}}}{{"
            );
            close += 1;
        }
        let _ = writeln!(out, "{}", "}".repeat(close));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(lang: &str, words: &str) -> Option<Languages> {
        languages(Some(lang), &[], [words].into_iter(), Some("Georgia"))
    }

    #[test]
    fn latin_letters_need_no_more_than_a_name() {
        assert_eq!(of("en-GB", "Plain – “words”"), None);
        assert_eq!(of("xx", "Words"), None);
        let made = of("de-AT", "Über").unwrap();
        assert_eq!(made.preamble, "\\usepackage[ngerman]{babel}\n");
        assert!(!made.lua);
        let made = of("tr", "Şişe").unwrap();
        assert_eq!(
            made.preamble,
            "\\usepackage[shorthands=off,turkish]{babel}\n"
        );
    }

    #[test]
    fn other_letters_bring_their_language_and_a_font() {
        let made = of("en", "The λόγος of שלום").unwrap();
        assert!(made.lua);
        assert_eq!(
            made.preamble,
            "\\RequireLuaTeX\n\\usepackage[bidi=basic]{babel}\n\
             \\babelprovide[import=en,main]{english}\n\
             \\babelprovide[import=el,onchar=ids fonts]{greek}\n\
             \\IfFontExistsTF{Georgia}{\\babelfont[greek]{rm}{Georgia}}{\\IfFontExistsTF{CMU Serif}{\\babelfont[greek]{rm}{CMU Serif}}{\\IfFontExistsTF{FreeSerif}{\\babelfont[greek]{rm}{FreeSerif}}{}}}\n\
             \\babelprovide[import=he,onchar=ids fonts]{hebrew}\n\
             \\IfFontExistsTF{David CLM}{\\babelfont[hebrew]{rm}{David CLM}}{\\IfFontExistsTF{FreeSerif}{\\babelfont[hebrew]{rm}{FreeSerif}}{}}\n"
        );
    }

    #[test]
    fn the_documents_own_language_is_the_one_its_letters_are_taken_for() {
        let made = of("uk", "Київ").unwrap().preamble;
        assert!(made.contains("[import=uk,main,onchar=ids fonts]{ukrainian}"));
        assert!(!made.contains("russian"));
        let made = of("fa", "سلام").unwrap().preamble;
        assert!(made.contains("{persian}") && made.contains("layout=sectioning"));
        // Its characters are Japanese ones, and so is its punctuation.
        let made = of("en", "日本語の文章。").unwrap().preamble;
        assert!(made.contains("{japanese}") && !made.contains("{chinese}"));
        let made = of("zh", "中文").unwrap().preamble;
        assert!(made.contains("[import=zh,main,onchar=ids fonts]{chinese}"));
    }
}
