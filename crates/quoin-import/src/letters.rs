// SPDX-License-Identifier: AGPL-3.0-or-later
//! The language of a document, by what its file says and the letters it is
//! written in. Files often say English, or nothing, whatever they are in.

use crate::model::{Align, Block, Doc, each_runs, plain};

/// Letters other than ours, and the languages written in them. The first is
/// what a document in them is taken for when its file names none of them.
struct Script {
    languages: &'static [&'static str],
    letters: fn(u32) -> bool,
}

const HEBREW: usize = 0;
const ARABIC: usize = 1;
const CYRILLIC: usize = 2;
const KANA: usize = 4;
const HAN: usize = 6;

const SCRIPTS: [Script; 14] = [
    Script {
        languages: &["he", "yi"],
        letters: |c| matches!(c, 0x590..=0x5FF | 0xFB1D..=0xFB4F),
    },
    Script {
        languages: &["ar", "fa", "ur", "ps", "sd", "ug", "ckb", "ku"],
        letters: |c| matches!(c, 0x600..=0x6FF | 0x750..=0x77F | 0x8A0..=0x8FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE),
    },
    Script {
        languages: &[
            "ru", "uk", "bg", "sr", "mk", "be", "kk", "ky", "mn", "tg", "bs",
        ],
        letters: |c| matches!(c, 0x400..=0x52F),
    },
    Script {
        languages: &["el", "grc"],
        letters: |c| matches!(c, 0x370..=0x3FF | 0x1F00..=0x1FFF),
    },
    Script {
        languages: &["ja"],
        letters: |c| matches!(c, 0x3040..=0x30FF),
    },
    Script {
        languages: &["ko"],
        letters: |c| matches!(c, 0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF),
    },
    Script {
        languages: &["zh", "ja"],
        letters: |c| matches!(c, 0x3400..=0x9FFF | 0xF900..=0xFAFF),
    },
    Script {
        languages: &["hi", "mr", "ne", "sa"],
        letters: |c| matches!(c, 0x900..=0x97F),
    },
    Script {
        languages: &["bn", "as"],
        letters: |c| matches!(c, 0x980..=0x9FF),
    },
    Script {
        languages: &["ta"],
        letters: |c| matches!(c, 0xB80..=0xBFF),
    },
    Script {
        languages: &["th"],
        letters: |c| matches!(c, 0xE00..=0xE7F),
    },
    Script {
        languages: &["ka"],
        letters: |c| matches!(c, 0x10A0..=0x10FF),
    },
    Script {
        languages: &["hy"],
        letters: |c| matches!(c, 0x530..=0x58F),
    },
    Script {
        languages: &["am", "ti"],
        letters: |c| matches!(c, 0x1200..=0x137F),
    },
];

/// The language of `words`: the first tag of `said` that is written in the
/// letters most of them are in, or else the one most often written in those.
/// Words in Latin letters are in the first of `said`.
pub fn language(words: &str, said: &[Option<&str>]) -> Option<String> {
    let mut found = [0; SCRIPTS.len()];
    let mut all = 0;
    for c in words.chars().filter(|c| c.is_alphabetic()) {
        let script = SCRIPTS.iter().position(|s| (s.letters)(u32::from(c)));
        if let Some(i) = script {
            found[i] += 1;
        }
        // One of these says about as much as three letters of ours.
        all += if script == Some(HAN) { 3 } else { 1 };
    }
    let mut most = (0..SCRIPTS.len()).max_by_key(|i| found[*i]).unwrap_or(0);
    let mut count = found[most] * if most == HAN { 3 } else { 1 };
    // Japanese is written in both.
    if [KANA, HAN].contains(&most) && found[KANA] * 20 > found[HAN] {
        most = KANA;
        count = found[KANA] + found[HAN] * 3;
    }
    let first = said.iter().flatten().next().map(|s| (*s).to_string());
    if count * 2 <= all {
        return first;
    }
    let known = SCRIPTS[most].languages;
    let short = |tag: &str| tag.split(['-', '_']).next().map(str::to_ascii_lowercase);
    let fits = said.iter().flatten().find(|tag| {
        let short = short(tag);
        short.is_some_and(|s| known.contains(&s.as_str()))
    });
    let has = |letters: &[char]| words.contains(letters);
    let taken_for = match most {
        ARABIC if has(&['ٹ', 'ڈ', 'ڑ', 'ے']) => "ur",
        ARABIC if has(&['پ', 'چ', 'گ', 'ژ']) => "fa",
        CYRILLIC if has(&['ї', 'є', 'Ї', 'Є']) => "uk",
        _ => known[0],
    };
    Some(fits.map_or(taken_for.to_string(), |tag| (*tag).to_string()))
}

/// Gives a document whose file may not say its language the one that its
/// letters are of.
pub fn settle(doc: &mut Doc) {
    let mut words = doc.title.as_deref().map(plain).unwrap_or_default();
    each_runs(&mut doc.blocks, &mut |runs| words.push_str(&plain(runs)));
    doc.language = language(&words, &[doc.language.as_deref()]);
}

/// Sets what is to stand where lines end on the left, for a format that
/// calls that the right whichever way they run.
pub fn turn_sides(blocks: &mut [Block]) {
    let turn = |side: &mut Align| {
        *side = match *side {
            Align::Right => Align::Left,
            Align::Centre => Align::Centre,
            Align::Auto | Align::Left => Align::Auto,
        }
    };
    for b in blocks {
        match b {
            Block::Aligned(side, inner) => {
                turn(side);
                turn_sides(inner);
            }
            Block::Table(t) => {
                t.align.iter_mut().for_each(turn);
                for cell in t.header.iter_mut().chain(&mut t.rows).flatten() {
                    turn(&mut cell.align);
                    turn_sides(&mut cell.blocks);
                }
            }
            Block::List { items, .. } => items.iter_mut().for_each(|i| turn_sides(i)),
            Block::Terms(items) => items.iter_mut().for_each(|(_, m)| turn_sides(m)),
            Block::Quote(inner) | Block::Boxed(_, inner) => turn_sides(inner),
            Block::Figure { content, .. } => turn_sides(std::slice::from_mut(content)),
            _ => {}
        }
    }
}

/// Whether text in the language `tag` runs from the right.
pub fn from_right(tag: Option<&str>) -> bool {
    let short = tag.and_then(|t| t.split(['-', '_']).next());
    short.is_some_and(|s| {
        let s = s.to_ascii_lowercase();
        [HEBREW, ARABIC]
            .iter()
            .any(|i| SCRIPTS[*i].languages.contains(&s.as_str()))
    })
}

/// Whether the first letter in `words` is one that is read from the right.
pub fn starts_from_right(words: &str) -> Option<bool> {
    let first = words.chars().find(|c| c.is_alphabetic())?;
    Some(
        [HEBREW, ARABIC]
            .iter()
            .any(|i| (SCRIPTS[*i].letters)(u32::from(first))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_in_the_language_of_its_letters() {
        let of = |words: &str, said: &[Option<&str>]| language(words, said).unwrap_or_default();
        // Word says these three of every document it makes in Britain.
        let word = [Some("en-GB"), Some("ar-SA"), Some("en-US")];
        assert_eq!(of("The ferry is late", &word), "en-GB");
        assert_eq!(of("تتأخر العبارات (PDF)", &word), "ar-SA");
        assert_eq!(of("המעבורת מאחרת", &word), "he");
        assert_eq!(of("המעבורת", &[Some("en-US"), Some("he-IL")]), "he-IL");
        assert_eq!(of("کشتی‌ها دیر می‌رسند و پر", &[None]), "fa");
        assert_eq!(of("夜の渡し船は遅れる", &word), "ja");
        assert_eq!(of("夜间渡轮经常晚点", &word), "zh");
        assert_eq!(of("夜間渡輪", &[Some("en"), Some("zh-TW")]), "zh-TW");
        assert_eq!(of("야간 여객선", &word), "ko");
        assert_eq!(of("Паром опаздывает", &[Some("en-US")]), "ru");
        assert_eq!(of("Паром", &[Some("bg-BG")]), "bg-BG");
        assert_eq!(of("Пором у її гавані", &[]), "uk");
        // A few words of another do not make it one.
        assert_eq!(of("The word שלום means peace", &word), "en-GB");
        assert_eq!(language("", &[]), None);
    }

    #[test]
    fn hebrew_and_arabic_run_from_the_right() {
        for (tag, right) in [("he-IL", true), ("FA", true), ("en", false), ("ru", false)] {
            assert_eq!(from_right(Some(tag)), right, "{tag}");
        }
        assert!(!from_right(None));
        assert_eq!(starts_from_right("12 דקות"), Some(true));
        assert_eq!(starts_from_right("PDF שלום"), Some(false));
        assert_eq!(starts_from_right("12"), None);
    }
}
