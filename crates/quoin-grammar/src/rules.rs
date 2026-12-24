// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is looked for. Each rule is given one word to start from.

use crate::words::Text;
use crate::{English, Finding};

type Rule = fn(&Text, usize, English) -> Option<Finding>;

const RULES: &[(&str, Rule)] = &[
    ("phrase", phrase),
    ("article", article),
    ("agreement", agreement),
    ("participle", participle),
    ("helper", helper),
    ("mix-up", mix_up),
    ("possessive", possessive),
    ("count", count),
    ("comparison", comparison),
    ("verb-pattern", verb_pattern),
    ("licence", licence),
    // Last, so that a slip with a better reason gives that one.
    ("repeated", repeated),
];

pub(crate) fn at(text: &Text, n: usize, english: English, out: &mut Vec<Finding>) {
    for (_, rule) in RULES {
        out.extend(rule(text, n, english));
    }
}

fn is(word: &str, list: &[&str]) -> bool {
    list.contains(&word)
}

/// One thing to put instead.
fn put(words: impl Into<String>) -> [String; 1] {
    [words.into()]
}

/// Words that are said with a pronoun after them, at the start of a clause.
const JOINS: &[&str] = &[
    "because", "but", "when", "while", "whilst", "although", "though", "so", "if", "since",
    "where", "until", "unless", "once", "before", "after", "whether", "which", "what",
];

/// Whether a clause starts with the word at `n`, so that a noun or pronoun
/// there is what the verb after it is about.
fn clause(t: &Text, n: usize) -> bool {
    t.starts(n) || is(t.before(n), JOINS)
}

/// Whole phrases, and what was meant.
const PHRASES: &[(&str, &str)] = &[
    ("a criteria", "a criterion"),
    ("a phenomena", "a phenomenon"),
    ("bare in mind", "bear in mind"),
    ("bare with me", "bear with me"),
    ("bare with us", "bear with us"),
    ("between you and i", "between you and me"),
    ("by in large", "by and large"),
    ("case and point", "case in point"),
    ("deep seeded", "deep-seated"),
    ("despite of", "despite"),
    ("different then", "different from"),
    ("escape goat", "scapegoat"),
    ("every since", "ever since"),
    ("extract revenge", "exact revenge"),
    ("first come first serve", "first come, first served"),
    ("for all intensive purposes", "to all intents and purposes"),
    ("for you and i", "for you and me"),
    ("free reign", "free rein"),
    ("had being", "had been"),
    ("has being", "has been"),
    ("have being", "have been"),
    ("if i was you", "if I were you"),
    ("in principal", "in principle"),
    ("in regards to", "with regard to"),
    ("in the mean time", "in the meantime"),
    ("mute point", "moot point"),
    ("on mass", "en masse"),
    ("one in the same", "one and the same"),
    ("per say", "per se"),
    ("principle aim", "principal aim"),
    ("principle reason", "principal reason"),
    ("should had", "should have"),
    ("since than", "since then"),
    ("slight of hand", "sleight of hand"),
    ("sneak peak", "sneak peek"),
    ("statue of limitations", "statute of limitations"),
    ("these kind of", "this kind of"),
    ("these type of", "this type of"),
    ("this criteria", "this criterion"),
    ("this phenomena", "this phenomenon"),
    ("those kind of", "that kind of"),
    ("tow the line", "toe the line"),
    ("try and error", "trial and error"),
    ("upmost importance", "utmost importance"),
    ("wet your appetite", "whet your appetite"),
    ("with regards to", "with regard to"),
    ("would had", "would have"),
    ("wreck havoc", "wreak havoc"),
];

fn phrase(t: &Text, n: usize, _: English) -> Option<Finding> {
    let first = t.small(n);
    for (wrong, right) in PHRASES {
        if wrong.split(' ').next() != Some(first) {
            continue;
        }
        let words: Vec<&str> = wrong.split(' ').collect();
        if t.are(n, &words) {
            let why = format!("The usual words are “{right}”.");
            return Some(t.say("phrase", n, n + words.len() - 1, why, &put(*right)));
        }
    }
    // A piece of cake.
    let of = [
        "cake",
        "paper",
        "work",
        "advice",
        "wood",
        "land",
        "bread",
        "furniture",
        "equipment",
    ];
    if t.are(n, &["a", "peace", "of"]) && is(t.next(n + 2), &of) {
        let why = "“Peace” is quiet, or the end of a war. A part of something is a “piece”.";
        return Some(t.say("phrase", n + 1, n + 1, why.into(), &put("piece")));
    }
    None
}

/// Whether `word` is said with a vowel first, or nothing when it is not clear.
fn vowel(word: &str) -> Option<bool> {
    if word.starts_with(|c: char| c.is_ascii_digit()) {
        let digits: Vec<char> = word
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == ',')
            .collect();
        let count = digits.iter().filter(|c| **c != ',').count();
        let eleven = matches!(digits[..], ['1', '1' | '8', ..]);
        return match digits[0] {
            '8' => Some(true),
            // Eleven, eleven thousand and eleven million, but not 1,100.
            '1' if eleven && count % 3 == 2 => Some(true),
            '1' if eleven && count == 4 => None,
            _ => Some(false),
        };
    }
    let first = word.chars().next()?;
    // Letters that are said one by one, such as SQL, can go either way.
    if !word.contains(['a', 'e', 'i', 'o', 'u', 'y']) || !first.is_ascii_alphabetic() {
        return None;
    }
    let starts = |list: &[&str]| list.iter().any(|s| word.starts_with(s));
    Some(match first {
        'h' if starts(&["hour", "honest", "honour", "honor", "heir"]) => true,
        // Some say "an historic", and are not wrong.
        'h' if starts(&["hist", "hotel", "habit", "hero", "herb", "hall", "horr"]) => return None,
        'u' => {
            let long = [
                "uni", "use", "usu", "usa", "usi", "uti", "ute", "ubi", "ura", "uri", "uto", "uk",
            ];
            !starts(&long)
                || starts(&["unin", "unim", "unid", "unil", "utmost"])
                    && !starts(&["unilateral", "unidirec"])
        }
        'e' => !starts(&["eu", "ewe"]),
        'o' => !(word == "one" || word == "once" || starts(&["one-", "ouija", "once-", "oneness"])),
        'a' | 'i' => true,
        _ => false,
    })
}

fn article(t: &Text, n: usize, _: English) -> Option<Finding> {
    let here = t.small(n);
    if !is(here, &["a", "an"]) || t.words[n].written != here && !t.starts(n) {
        return None;
    }
    let next = t.next(n);
    let written = t.words.get(n + 1).map_or("", |w| w.written.as_str());
    // A letter with its own meaning: "vitamin a is", "map a of".
    let joined = [
        "is", "are", "and", "or", "in", "on", "as", "at", "if", "it", "of", "up", "us", "i", "am",
        "an", "a", "also", "la", "priori", "into", "appears", "indexed", "uuid", "url", "isn't",
    ];
    let capitals = written.chars().filter(|c| c.is_uppercase()).count();
    let mark = |c: char| c.is_alphanumeric() || c == '\'' || c == '-';
    if next.chars().count() < 2 && !next.starts_with(|c: char| c.is_ascii_digit())
        || is(next, &joined)
        || capitals > 1
        || !next.chars().all(|c| mark(c) || c == ',' || c == '.')
        || t.after(n + 1).starts_with(['(', '[', '_', '/', '='])
        || next.contains('-') && (capitals > 0 || next.find('-') == Some(1))
        || t.gap(n).ends_with(['/', '(', '_'])
    {
        return None;
    }
    let (right, sound) = match vowel(next)? {
        true => ("an", "a vowel"),
        false => ("a", "a consonant"),
    };
    let why = format!("“{written}” starts with the sound of {sound}, so it takes “{right}”.");
    (here != right).then(|| t.say("article", n, n, why, &put(right)))
}

/// Verbs people use most, as they are with I and with he.
const VERBS: &[(&str, &str)] = &[
    ("agree", "agrees"),
    ("ask", "asks"),
    ("believe", "believes"),
    ("bring", "brings"),
    ("come", "comes"),
    ("feel", "feels"),
    ("find", "finds"),
    ("get", "gets"),
    ("give", "gives"),
    ("go", "goes"),
    ("help", "helps"),
    ("keep", "keeps"),
    ("know", "knows"),
    ("like", "likes"),
    ("live", "lives"),
    ("look", "looks"),
    ("make", "makes"),
    ("need", "needs"),
    ("play", "plays"),
    ("run", "runs"),
    ("say", "says"),
    ("see", "sees"),
    ("seem", "seems"),
    ("show", "shows"),
    ("start", "starts"),
    ("take", "takes"),
    ("tell", "tells"),
    ("think", "thinks"),
    ("use", "uses"),
    ("want", "wants"),
    ("work", "works"),
    ("write", "writes"),
];

fn with_he(verb: &str) -> Option<&'static str> {
    let odd = [
        ("are", "is"),
        ("have", "has"),
        ("do", "does"),
        ("don't", "doesn't"),
        ("aren't", "isn't"),
        ("haven't", "hasn't"),
    ];
    let found = odd.iter().chain(VERBS).find(|(i, _)| *i == verb);
    found.map(|(_, he)| *he)
}

fn with_they(verb: &str) -> Option<&'static str> {
    let odd = [
        ("is", "are"),
        ("was", "were"),
        ("has", "have"),
        ("does", "do"),
        ("doesn't", "don't"),
        ("isn't", "aren't"),
        ("wasn't", "weren't"),
        ("hasn't", "haven't"),
    ];
    let one = odd
        .iter()
        .find(|(he, _)| *he == verb)
        .map(|(_, they)| *they);
    one.or_else(|| VERBS.iter().find(|(_, he)| *he == verb).map(|(i, _)| *i))
}

const ONE_PERSON: &[&str] = &[
    "everyone",
    "everybody",
    "someone",
    "somebody",
    "nobody",
    "anyone",
    "anybody",
    "everything",
    "something",
    "nothing",
];

fn agreement(t: &Text, n: usize, _: English) -> Option<Finding> {
    let (who, verb) = (t.small(n), t.next(n));
    if verb.is_empty() {
        return None;
    }
    let say = |right: &str| {
        let why = format!("With “{}” it is “{right}”.", t.words[n].written);
        Some(t.say("agreement", n + 1, n + 1, why, &put(right)))
    };
    match who {
        // "They was" is wrong wherever it is.
        "they" | "we" => with_they(verb).and_then(say),
        // Not "the one who helps you is" or "Henry I has".
        "you" if clause(t, n) => with_they(verb).and_then(say),
        "i" if clause(t, n) => match verb {
            "is" | "are" => say("am"),
            "was" | "wasn't" => None,
            _ => with_they(verb).and_then(say),
        },
        // Not "did he have", "she and he are" or "that he go".
        "he" | "she" | "it" if clause(t, n) && (who != "it" || t.starts(n)) => {
            with_he(verb).and_then(say)
        }
        _ if is(who, ONE_PERSON) && clause(t, n) => with_he(verb).and_then(say),
        "police" if t.before(n) == "the" && t.starts(n - 1) => match verb {
            "is" | "was" | "has" => with_they(verb).and_then(say),
            _ => None,
        },
        "news" if t.before(n) == "the" && t.starts(n - 1) => match verb {
            "were" => say("was"),
            "are" | "have" => with_he(verb).and_then(say),
            _ => None,
        },
        "people" => {
            let many = is(
                t.before(n),
                &["many", "most", "some", "these", "those", "few"],
            ) && t.starts(n - 1);
            let lot = n >= 3 && (t.are(n - 3, &["a", "lot", "of", "people"]) && t.starts(n - 3));
            match many || lot || t.starts(n) {
                true => with_they(verb).and_then(say),
                false => None,
            }
        }
        "there" if is(verb, &["is", "was"]) && t.before(n) != "is" => {
            let many = [
                "many", "several", "two", "three", "four", "five", "six", "seven", "eight", "nine",
                "ten", "eleven", "twelve",
            ];
            let several =
                is(t.next(n + 1), &many) && t.next(n + 2) != "a" && !t.next(n + 2).is_empty();
            let right = with_they(verb)?;
            let why = format!("There is more than one, so it is “{right}”.");
            several.then(|| t.say("agreement", n + 1, n + 1, why, &put(right)))
        }
        // "Each of the ships are", and "one of them have".
        "each" | "one" if verb == "of" && clause(t, n) => {
            let last = match t.next(n + 1) {
                "them" | "us" | "these" | "those" if !t.next(n + 2).ends_with('s') => n + 2,
                "the" | "these" | "those" | "our" | "my" | "their"
                    if t.next(n + 2).ends_with('s') =>
                {
                    n + 3
                }
                _ => return None,
            };
            let right = match t.next(last) {
                "are" => "is",
                "were" => "was",
                "have" => "has",
                _ => return None,
            };
            let why = format!(
                "“{}” is about one at a time, so it is “{right}”.",
                t.words[n].written
            );
            Some(t.say("agreement", last + 1, last + 1, why, &put(right)))
        }
        _ => None,
    }
}

/// A verb, its past, and what goes with "have", for those where the last two differ.
const PASTS: &[(&str, &str, &str)] = &[
    ("become", "became", "become"),
    ("begin", "began", "begun"),
    ("break", "broke", "broken"),
    ("choose", "chose", "chosen"),
    ("come", "came", "come"),
    ("do", "did", "done"),
    ("draw", "drew", "drawn"),
    ("drink", "drank", "drunk"),
    ("drive", "drove", "driven"),
    ("eat", "ate", "eaten"),
    ("fall", "fell", "fallen"),
    ("fly", "flew", "flown"),
    ("forget", "forgot", "forgotten"),
    ("freeze", "froze", "frozen"),
    ("give", "gave", "given"),
    ("go", "went", "gone"),
    ("grow", "grew", "grown"),
    ("hide", "hid", "hidden"),
    ("know", "knew", "known"),
    ("ride", "rode", "ridden"),
    ("ring", "rang", "rung"),
    ("run", "ran", "run"),
    ("see", "saw", "seen"),
    ("shake", "shook", "shaken"),
    ("sing", "sang", "sung"),
    ("speak", "spoke", "spoken"),
    ("steal", "stole", "stolen"),
    ("swim", "swam", "swum"),
    ("take", "took", "taken"),
    ("tear", "tore", "torn"),
    ("throw", "threw", "thrown"),
    ("undertake", "undertook", "undertaken"),
    ("wear", "wore", "worn"),
    ("write", "wrote", "written"),
];

const BETWEEN: &[&str] = &[
    "not", "already", "never", "just", "also", "always", "recently", "now", "often",
];

/// "Have went", "was wrote", "did not went" and "I seen".
fn participle(t: &Text, n: usize, _: English) -> Option<Finding> {
    let here = t.small(n);
    let past = |at: usize| {
        let written = t.words.get(at).map_or("", |w| w.written.as_str());
        let found = PASTS.iter().find(|(_, past, _)| *past == written);
        found.filter(|_| at > n && t.next(at - 1) == written)
    };
    // One small word can stand between.
    let on = if is(t.next(n), BETWEEN) { n + 2 } else { n + 1 };
    let have = [
        "have", "has", "had", "having", "haven't", "hasn't", "hadn't", "i've", "we've", "they've",
        "you've",
    ];
    if is(here, &have)
        && let Some((_, wrong, right)) = past(on)
    {
        let why = format!(
            "After “{}” it is “{right}”, not “{wrong}”.",
            t.words[n].written
        );
        return Some(t.say("participle", on, on, why, &put(*right)));
    }
    let whole = [
        "wrote",
        "took",
        "gave",
        "chose",
        "stole",
        "drove",
        "knew",
        "ate",
        "threw",
        "shook",
        "drew",
        "undertook",
    ];
    if is(here, &["is", "are", "was", "were", "been", "being", "be"])
        && let Some((_, wrong, right)) = past(on).filter(|(_, past, _)| is(past, &whole))
    {
        let why = format!(
            "After “{}” it is “{right}”, not “{wrong}”.",
            t.words[n].written
        );
        return Some(t.say("participle", on, on, why, &put(*right)));
    }
    let who = ["i", "he", "she", "we", "they", "it", "you"];
    let did = match here {
        "didn't" | "doesn't" | "don't" => Some(n + 1),
        "did" | "does" | "do" if t.next(n) == "not" => Some(n + 2),
        "did" | "does" if is(t.next(n), &who) => Some(n + 2),
        "to" if !is(t.next(n), &["saw", "did", "fell"]) => Some(n + 1),
        _ => None,
    };
    if let Some((right, wrong, _)) = did.and_then(past) {
        let at = did.unwrap_or_default();
        let after = match here {
            "to" => "to",
            _ if at > n + 1 && t.small(n + 1) == "not" => "not",
            _ => here,
        };
        let why = format!("After “{after}” it is “{right}”, not “{wrong}”.");
        return Some(t.say("participle", at, at, why, &put(*right)));
    }
    if is(here, &["i", "he", "she", "we", "they"])
        && t.starts(n)
        && is(t.next(n), &["seen", "done"])
    {
        let he = if is(here, &["he", "she"]) {
            "has"
        } else {
            "have"
        };
        let (past, done) = match t.next(n) {
            "seen" => ("saw", "seen"),
            _ => ("did", "done"),
        };
        let why = format!("“{done}” needs “{he}” before it. On its own it is “{past}”.");
        let instead = [past.to_owned(), format!("{he} {done}")];
        return Some(t.say("participle", n + 1, n + 1, why, &instead));
    }
    None
}

/// "Could of", "can plays", "suppose to".
fn helper(t: &Text, n: usize, _: English) -> Option<Finding> {
    let (here, next) = (t.small(n), t.next(n));
    let helpers = [
        "could",
        "should",
        "would",
        "must",
        "might",
        "can",
        "will",
        "couldn't",
        "shouldn't",
        "wouldn't",
        "mustn't",
        "can't",
        "cannot",
        "won't",
    ];
    // The might of an army, a must, a tin can and a last will.
    let thing = [
        "the", "a", "an", "his", "her", "their", "its", "my", "your", "our", "free", "good", "own",
        "this", "that", "full", "of",
    ];
    if is(here, &helpers) && !is(t.before(n), &thing) {
        if next == "of"
            && !is(here, &["can", "will", "can't", "cannot", "won't"])
            && !is(t.next(n + 1), &["course", "necessity", ""])
        {
            let why = format!(
                "It sounds like “of”, but the word after “{}” is “have”.",
                t.words[n].written
            );
            return Some(t.say("helper", n + 1, n + 1, why, &put("have")));
        }
        if let Some((right, wrong)) = VERBS.iter().find(|(_, he)| *he == next)
            && !is(
                wrong,
                &["shows", "works", "uses", "looks", "plays", "runs", "needs"],
            ) | (!t.before(n).is_empty() && clause(t, n - 1))
        {
            let why = format!(
                "After “{}” it is “{right}”, not “{wrong}”.",
                t.words[n].written
            );
            return Some(t.say("helper", n + 1, n + 1, why, &put(*right)));
        }
    }
    let be = [
        "am", "is", "are", "was", "were", "be", "been", "i'm", "we're", "they're", "you're",
        "he's", "she's", "it's", "not",
    ];
    if is(here, &be) && next == "suppose" && t.next(n + 1) == "to" {
        let why = "What is expected is “supposed to” be so.";
        return Some(t.say("helper", n + 1, n + 1, why.into(), &put("supposed")));
    }
    let get = [
        "get", "got", "getting", "gets", "am", "is", "are", "was", "were", "be", "i'm", "we're",
        "they're",
    ];
    let use_to = next == "use" && t.next(n + 1) == "to";
    if use_to && (is(here, &get) || is(here, &["he", "she"]) && clause(t, n)) {
        let why = "It is “used to”, for a habit and for what was once so.";
        return Some(t.say("helper", n + 1, n + 1, why.into(), &put("used")));
    }
    None
}

/// Words that sound like another.
fn mix_up(t: &Text, n: usize, _: English) -> Option<Finding> {
    let (here, next, before) = (t.small(n), t.next(n), t.before(n));
    let say = |why: &str, right: &str| Some(t.say("mix-up", n, n, why.into(), &put(right)));
    let mine = [
        "the", "a", "an", "my", "your", "his", "her", "our", "their", "its",
    ];
    let more = [
        "bigger", "smaller", "larger", "greater", "higher", "lower", "older", "younger", "longer",
        "shorter", "taller", "faster", "slower", "easier", "harder", "stronger", "weaker",
        "cheaper", "wider", "worse", "earlier", "later", "sooner", "more", "less", "better",
        "fewer",
    ];
    match here {
        "then" if before == "rather" => say("A choice between two things takes “than”.", "than"),
        "then" if is(before, &more) => {
            let than = [
                &mine[..],
                &[
                    "any", "ever", "expected", "usual", "others", "most", "last", "me", "him",
                    "them", "us", "those", "one",
                ],
            ]
            .concat();
            // "If it is higher then the pump starts" is right.
            let timed = t.earlier(
                n,
                &[
                    "if", "when", "once", "until", "after", "first", "as", "got", "became", "grew",
                ],
            );
            match is(next, &than) && !timed {
                true => say("A comparison takes “than”. “Then” is about time.", "than"),
                false => None,
            }
        }
        "than" if before == "and" => {
            say("“Then” is about time. “Than” is for a comparison.", "then")
        }
        // It is to late to change it.
        "to" if is(
            before,
            &[
                "is", "was", "are", "were", "be", "far", "way", "it's", "been", "much",
            ],
        ) =>
        {
            let much = [
                "late",
                "big",
                "small",
                "long",
                "short",
                "high",
                "low",
                "hot",
                "cold",
                "old",
                "young",
                "expensive",
                "difficult",
                "hard",
                "easy",
                "early",
                "slow",
                "fast",
                "large",
                "heavy",
                "soon",
                "often",
            ];
            let many = ["much", "many", "few", "little"];
            let done = |at: usize| t.ends(at) || is(t.next(at), &["to", "for", "and"]);
            let wrong =
                is(next, &much) && done(n + 1) || is(next, &many) && is(before, &["far", "way"]);
            match wrong {
                true => say("More than there should be is “too”, with two Os.", "too"),
                false => None,
            }
        }
        "too"
            if is(
                before,
                &[
                    "want", "wants", "need", "needs", "going", "able", "like", "try", "wanted",
                    "have", "has",
                ],
            ) =>
        {
            let verbs = [
                "go", "be", "do", "see", "make", "get", "take", "know", "say", "help", "have",
                "find", "use",
            ];
            match is(next, &verbs) {
                true => say("Before a verb it is “to”, with one O.", "to"),
                false => None,
            }
        }
        "effect" => {
            let verb = [
                "will", "would", "can", "could", "may", "might", "must", "should", "to", "not",
                "won't", "can't", "doesn't", "didn't", "don't",
            ];
            let whom = [
                &mine[..],
                &[
                    "how", "people", "everyone", "all", "many", "us", "them", "you", "me", "it",
                ],
            ]
            .concat();
            // To effect a change is to bring it about.
            let done = [
                "change",
                "changes",
                "transfer",
                "repairs",
                "repair",
                "improvement",
                "improvements",
                "cure",
                "settlement",
                "transition",
            ];
            let about = (n + 1..n + 5).any(|at| is(t.small(at), &done));
            match is(before, &verb) && is(next, &whom) && !about {
                true => say(
                    "To change something is to “affect” it. An “effect” is the result.",
                    "affect",
                ),
                false => None,
            }
        }
        "affect" | "affects"
            if is(
                before,
                &[
                    "the", "an", "any", "no", "side", "little", "big", "great", "this", "these",
                ],
            ) && is(next, &["of", "on", "was", "is", "were", "are"]) =>
        {
            let right = if here == "affect" {
                "effect"
            } else {
                "effects"
            };
            say(
                "The result of something is an “effect”. To “affect” is to change.",
                right,
            )
        }
        "advice" => {
            let who = is(next, &["you", "me", "us", "them", "him", "her"]);
            let verb = before == "please"
                || is(
                    before,
                    &["to", "will", "would", "can", "could", "should", "must"],
                ) && who;
            match verb {
                true => say(
                    "“Advice” is the thing. To give it is to “advise”, with an S.",
                    "advise",
                ),
                false => None,
            }
        }
        "advise"
            if is(
                before,
                &[
                    "the", "some", "good", "legal", "further", "any", "this", "your", "his",
                    "their", "of", "my",
                ],
            ) =>
        {
            say("What somebody gives you is “advice”, with a C.", "advice")
        }
        "loosing" => say(
            "To stop having something is to “lose” it, with one O.",
            "losing",
        ),
        "loose" => {
            let verb = [
                "to", "will", "would", "may", "might", "could", "can", "not", "don't", "didn't",
                "we", "they",
            ];
            let what = [
                &mine[..],
                &[
                    "it", "weight", "money", "time", "control", "interest", "sight", "touch",
                ],
            ]
            .concat();
            match is(before, &verb) && is(next, &what) {
                true => say(
                    "To stop having something is to “lose” it, with one O.",
                    "lose",
                ),
                false => None,
            }
        }
        "insure"
            if next == "that" && is(before, &["to", "will", "must", "should", "would", "can"]) =>
        {
            say(
                "To make sure is to “ensure”. To “insure” is to pay for cover.",
                "ensure",
            )
        }
        "lets" if t.starts(n) => {
            let verbs = [
                "go", "see", "say", "look", "take", "make", "start", "begin", "be", "have", "do",
                "not", "try", "talk", "hope", "keep", "move", "face", "call", "find", "meet",
                "get",
            ];
            match is(next, &verbs) {
                true => say(
                    "“Let us” is short for “let's”, with an apostrophe.",
                    "let's",
                ),
                false => None,
            }
        }
        "were" if t.starts(n) => {
            let feeling = is(
                next,
                &["pleased", "happy", "delighted", "sorry", "going", "looking"],
            );
            match feeling && is(t.next(n + 1), &["to", "forward", "that", "for"]) {
                true => say(
                    "“We are” is short for “we're”, with an apostrophe.",
                    "we're",
                ),
                false => None,
            }
        }
        "i" if t.words[n].written == "i"
            && is(
                next,
                &[
                    "am", "was", "have", "had", "think", "will", "would", "can", "could", "do",
                    "don't", "want", "know", "went", "said", "feel", "hope",
                ],
            ) =>
        {
            say("The word for yourself is always a capital “I”.", "I")
        }
        "i'm" | "i've" | "i'll" | "i'd" if t.words[n].written.starts_with('i') => {
            let right = here.replacen('i', "I", 1);
            say("The word for yourself is always a capital “I”.", &right)
        }
        _ => None,
    }
}

/// It's and its, your and you're, whose and who's, their and there.
fn possessive(t: &Text, n: usize, _: English) -> Option<Finding> {
    let (here, next, before) = (t.small(n), t.next(n), t.before(n));
    let say = |why: &str, right: &str| Some(t.say("possessive", n, n, why.into(), &put(right)));
    let owned = [
        "own",
        "name",
        "names",
        "email",
        "letter",
        "job",
        "jobs",
        "family",
        "families",
        "children",
        "report",
        "application",
        "account",
        "house",
        "homes",
        "car",
        "address",
        "parents",
        "son",
        "daughter",
        "father",
        "mother",
    ];
    let is_so = ["a", "an", "the", "not", "been", "because"];
    match here {
        "its" => {
            let judged = is(
                next,
                &[
                    "clear",
                    "important",
                    "possible",
                    "likely",
                    "hard",
                    "easy",
                    "true",
                    "difficult",
                ],
            ) && is(t.next(n + 1), &["to", "that"]);
            let going = next == "going" && t.next(n + 1) == "to";
            if t.after(n).starts_with(['\'', '’']) && !next.is_empty() {
                return None;
            }
            // "Its not inconsiderable cost."
            match is(next, &is_so) && !t.next(n + 1).starts_with("in") || judged || going {
                true => say(
                    "Short for “it is” or “it has”, it is “it's”, with an apostrophe.",
                    "it's",
                ),
                false => None,
            }
        }
        "it's" => {
            let whose = [
                "of",
                "to",
                "in",
                "with",
                "from",
                "by",
                "on",
                "at",
                "has",
                "have",
                "had",
                "changed",
                "lost",
                "reached",
                "published",
                "improved",
                "increased",
                "reduced",
                "launched",
                "opened",
                "closed",
                "finished",
                "completed",
            ];
            let so = [
                "he",
                "she",
                "we",
                "they",
                "you",
                "i",
                "a",
                "an",
                "the",
                "not",
                "been",
                "all",
                "just",
                "very",
                "too",
                "so",
                "clear",
                "important",
                "possible",
                "likely",
                "hard",
                "easy",
                "true",
                "time",
                "good",
                "best",
                "better",
                "worth",
                "only",
                "still",
                "now",
                "always",
                "never",
                "called",
                "going",
                "no",
                "in",
                "on",
                "at",
                "to",
                "about",
                "like",
                "as",
                "more",
            ];
            let wrong = next == "own"
                || is(before, &whose)
                    && !next.is_empty()
                    && !is(next, &so)
                    && !next.ends_with("ing");
            match wrong {
                true => say("What belongs to it is “its”, with no apostrophe.", "its"),
                false => None,
            }
        }
        "your" => {
            let welcome = next == "welcome" && (t.ends(n + 1) || t.next(n + 1) == "to");
            match welcome
                || (is(next, &["the", "a", "an", "not"]) && !t.next(n + 1).ends_with("ing"))
                || next == "going" && t.next(n + 1) == "to"
            {
                true => say("Short for “you are”, it is “you're”.", "you're"),
                false => None,
            }
        }
        "you're" if is(next, &owned) => say("What belongs to you is “your”.", "your"),
        "their" => {
            if is(next, &["is", "are", "was", "were", "has"])
                || is(
                    next,
                    &[
                        "yesterday",
                        "tomorrow",
                        "again",
                        "when",
                        "until",
                        "by",
                        "with",
                        "from",
                    ],
                )
            {
                return say(
                    "“Their” is what belongs to them. A place, or that something is so, is “there”.",
                    "there",
                );
            }
            match next == "not" || next == "the" || next == "going" && t.next(n + 1) == "to" {
                true => say("Short for “they are”, it is “they're”.", "they're"),
                false => None,
            }
        }
        "they're" if is(next, &owned) => say("What belongs to them is “their”.", "their"),
        "there" if next == "own" => say("What belongs to them is “their”.", "their"),
        "who's"
            if is(next, &owned)
                || is(
                    next,
                    &[
                        "book",
                        "idea",
                        "work",
                        "responsibility",
                        "fault",
                        "turn",
                        "life",
                        "role",
                    ],
                ) =>
        {
            say(
                "What belongs to whom is “whose”. “Who's” is short for “who is”.",
                "whose",
            )
        }
        "whose" if is(next, &["the", "a", "going", "been", "coming", "not"]) => {
            say("Short for “who is” or “who has”, it is “who's”.", "who's")
        }
        _ => None,
    }
}

/// Things that are counted, more than one.
const COUNTED: &[&str] = &[
    "people",
    "children",
    "women",
    "men",
    "workers",
    "students",
    "cars",
    "jobs",
    "things",
    "friends",
    "members",
    "countries",
    "houses",
    "homes",
    "mistakes",
    "visitors",
    "accidents",
    "errors",
    "options",
    "opportunities",
    "reasons",
    "patients",
    "customers",
    "users",
    "ships",
    "places",
    "books",
    "words",
    "respondents",
    "households",
];

/// Less and fewer, one of the, a five-year plan, two weeks' notice.
fn count(t: &Text, n: usize, _: English) -> Option<Finding> {
    let (here, next) = (t.small(n), t.next(n));
    if here == "less" && is(next, COUNTED) {
        let why = "Things that can be counted are “fewer”. “Less” is for an amount.";
        return Some(t.say("count", n, n, why.into(), &put("fewer")));
    }
    if here == "amount" && next == "of" && is(t.next(n + 1), COUNTED) {
        let why =
            "Things that can be counted have a “number”. An “amount” is of something like water.";
        return Some(t.say("count", n, n, why.into(), &put("number")));
    }
    let whole = [
        "informations",
        "homeworks",
        "advices",
        "furnitures",
        "equipments",
        "luggages",
        "softwares",
        "knowledges",
        "feedbacks",
    ];
    if is(here, &whole) {
        let right = here.trim_end_matches('s').to_owned();
        let why = format!("“{right}” is not counted, so it has no S.");
        return Some(t.say("count", n, n, why, &put(right)));
    }
    if t.are(n, &["one", "of"])
        && is(
            t.next(n + 1),
            &[
                "the", "our", "my", "their", "his", "her", "its", "these", "those",
            ],
        )
    {
        let things = [
            "reason",
            "problem",
            "thing",
            "way",
            "issue",
            "benefit",
            "advantage",
            "disadvantage",
            "question",
            "country",
            "company",
            "example",
            "area",
            "member",
            "factor",
            "cause",
            "aim",
            "goal",
            "task",
            "risk",
            "place",
            "city",
            "step",
        ];
        let kind = [
            "main",
            "biggest",
            "best",
            "most",
            "key",
            "major",
            "important",
            "first",
            "few",
            "greatest",
            "largest",
            "common",
            "other",
        ];
        let mut at = n + 3;
        while is(t.small(at), &kind) && t.next(at - 1) == t.small(at) {
            at += 1;
        }
        let on = is(
            t.next(at),
            &["is", "was", "has", "in", "for", "that", "we", "why", "of"],
        ) || t.ends(at);
        if t.next(at - 1) == t.small(at) && is(t.small(at), &things) && on {
            let one = t.small(at);
            let many = match one.strip_suffix('y').filter(|_| !one.ends_with("way")) {
                Some(stem) => format!("{stem}ies"),
                None => format!("{one}s"),
            };
            let why = format!("It is one of several, so it is “{many}”.");
            return Some(t.say("count", at, at, why, &put(many)));
        }
    }
    let written = [
        "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
        "fifteen", "twenty", "thirty", "forty", "fifty", "sixty", "ninety",
    ];
    let digits = here.len() < 4 && here.bytes().all(|b| b.is_ascii_digit()) && here != "1";
    if !is(here, &written) && !digits {
        return None;
    }
    let units = [
        "year", "month", "week", "day", "hour", "minute", "mile", "metre", "storey",
    ];
    let on = t.next(n + 1);
    // "Phase 2 day rates", and "top ten day trips".
    let named = !t.starts(n)
        && is(
            t.before(n),
            &[
                "phase", "top", "part", "stage", "day", "week", "level", "zone", "chapter",
                "table", "figure",
            ],
        );
    if is(next, &units)
        && !named
        && on.chars().count() > 2
        && !is(on, &["and", "the", "for", "per", "was", "are", "has"])
        && !on.starts_with(|c: char| c.is_ascii_digit())
    {
        if on == "old" {
            let right = format!("{}-{next}-old", t.words[n].written.to_lowercase());
            let why = format!(
                "Before a name, or as one, it is “{right}”. Otherwise it is “{here} {next}s old”."
            );
            let instead = [right, format!("{here} {next}s old")];
            return Some(t.say("count", n, n + 2, why, &instead));
        }
        let right = format!("{here}-{next}");
        let why = format!("Before “{on}” the two go together: “{right} {on}”.");
        return Some(t.say("count", n, n + 1, why, &put(right)));
    }
    let many = ["years", "months", "weeks", "days", "hours", "minutes"];
    if is(next, &many)
        && (is(on, &["notice", "experience", "worth"]) || on == "time" && t.before(n) == "in")
    {
        let right = format!("{next}'");
        let why = format!("It is the {on} of those {next}, so they have an apostrophe.");
        return Some(t.say("count", n + 1, n + 1, why, &put(right)));
    }
    None
}

/// "More easier", "most biggest".
fn comparison(t: &Text, n: usize, _: English) -> Option<Finding> {
    let (here, next) = (t.small(n), t.next(n));
    let more = [
        "easier", "better", "faster", "bigger", "smaller", "larger", "higher", "lower", "older",
        "younger", "longer", "shorter", "cheaper", "stronger", "weaker", "harder", "slower",
        "worse", "safer", "simpler", "quicker", "cleaner", "happier", "greater",
    ];
    // "More older people voted" is right.
    let doubled = here == "more"
        && is(next, &more)
        && (t.ends(n + 1) || is(t.next(n + 1), &["than", "now", "to", "for"]));
    let most = here == "most"
        && (is(next, &["best", "worst"])
            || next.ends_with("est")
                && next.len() > 5
                && !is(
                    next,
                    &[
                        "honest", "modest", "forest", "interest", "harvest", "earnest", "request",
                        "protest", "invest", "suggest", "contest",
                    ],
                ));
    if !doubled && !most {
        return None;
    }
    let why = format!("“{next}” already says “{here}”.");
    Some(t.say("comparison", n, n + 1, why, &put(next)))
}

/// Verbs that take other words after them than these.
fn verb_pattern(t: &Text, n: usize, _: English) -> Option<Finding> {
    let (here, next) = (t.small(n), t.next(n));
    let whom = ["me", "him", "us", "them"];
    if is(here, &["discuss", "discussed", "discusses", "discussing"]) && next == "about" {
        let why = format!("You “{here}” a thing, without “about”.");
        return Some(t.say("verb-pattern", n, n + 1, why, &put(here)));
    }
    if is(here, &["depend", "depends", "depended", "depending"]) && next == "of" {
        let why = "Things depend “on” something.";
        return Some(t.say("verb-pattern", n + 1, n + 1, why.into(), &put("on")));
    }
    if is(here, &["explain", "explained", "explains"])
        && is(next, &whom)
        && is(t.next(n + 1), &["the", "how", "what", "why", "that", "a"])
    {
        let right = format!("to {next}");
        let why = format!("You explain something “{right}”.");
        return Some(t.say("verb-pattern", n + 1, n + 1, why, &put(right)));
    }
    if is(here, &["suggested", "suggest", "suggests"]) && is(next, &whom) && t.next(n + 1) == "to" {
        let who = match next {
            "me" => "I",
            "him" => "he",
            "us" => "we",
            _ => "they",
        };
        let right = format!("that {who}");
        let why = format!("You suggest “{right}” do something.");
        return Some(t.say("verb-pattern", n + 1, n + 2, why, &put(right)));
    }
    if is(here, &["am", "are"]) && next == "agree" {
        let why = "“Agree” is a verb already, so it needs no “am” or “are”.";
        return Some(t.say("verb-pattern", n, n + 1, why.into(), &put("agree")));
    }
    if is(here, &["look", "looking", "looks", "looked"])
        && t.are(n + 1, &["forward", "to"])
        && next == "forward"
    {
        let verbs = [
            ("hear", "hearing"),
            ("see", "seeing"),
            ("meet", "meeting"),
            ("speak", "speaking"),
            ("receive", "receiving"),
            ("join", "joining"),
            ("learn", "learning"),
            ("discuss", "discussing"),
            ("read", "reading"),
            ("get", "getting"),
        ];
        let (wrong, right) = verbs.iter().find(|(verb, _)| *verb == t.next(n + 2))?;
        let why = format!("After “look forward to” it is “{right}”, not “{wrong}”.");
        return Some(t.say("verb-pattern", n + 3, n + 3, why, &put(*right)));
    }
    if here == "if"
        && t.next(n + 1) == "would"
        && t.next(n + 2) == "have"
        && is(next, &["i", "he", "she", "we", "they", "you", "it"])
    {
        let done = t.next(n + 3);
        if done.ends_with("ed")
            || is(
                done,
                &[
                    "known", "been", "gone", "had", "seen", "come", "done", "taken", "given",
                    "told", "thought",
                ],
            )
        {
            let why = "After “if” it is “had”. “Would have” goes in the other half.";
            return Some(t.say("verb-pattern", n + 2, n + 3, why.into(), &put("had")));
        }
    }
    if is(
        here,
        &[
            "didn't", "don't", "doesn't", "haven't", "hasn't", "can't", "couldn't", "won't",
        ],
    ) {
        if is(here, &["can't", "couldn't"]) && is(next, &["hardly", "barely", "scarcely"]) {
            let right = if here == "can't" { "can" } else { "could" };
            let why = format!("“{next}” already says that it is not so.");
            return Some(t.say("verb-pattern", n, n, why, &put(right)));
        }
        let any = match t.next(n + 1) {
            "nothing" => "anything",
            "nobody" => "anybody",
            "nowhere" => "anywhere",
            _ => return None,
        };
        let why = format!("“{here}” already says no, so it is “{any}”.");
        return Some(t.say("verb-pattern", n + 2, n + 2, why, &put(any)));
    }
    let person = [
        "man", "woman", "person", "people", "child", "children", "someone", "anyone", "everyone",
        "men", "women", "worker", "workers",
    ];
    if is(here, &person) && next == "which" && !is(t.before(n), &["for", "of", "to", "with"]) {
        let why = "People are “who”. “Which” is for things.";
        return Some(t.say("verb-pattern", n + 1, n + 1, why.into(), &put("who")));
    }
    None
}

/// Licence and practice are things, and license and practise what is done, in British English.
fn licence(t: &Text, n: usize, english: English) -> Option<Finding> {
    if english != English::British || t.words[n].written.starts_with(char::is_uppercase) {
        return None;
    }
    let of = [
        "a", "the", "this", "driving", "your", "my", "his", "her", "their", "its", "our", "no",
        "any", "each", "every", "new", "valid",
    ];
    let noun = is(t.before(n), &of);
    let verb = is(t.before(n), &["to", "will", "can", "must", "may", "should"])
        && is(
            t.next(n),
            &[
                "the", "a", "an", "it", "them", "this", "their", "your", "his", "her", "my",
            ],
        );
    let (right, why) = match t.small(n) {
        "license" if noun => (
            "licence",
            "In British English the thing is a “licence”, with a C. To “license” is to give one.",
        ),
        "licence" if verb => (
            "license",
            "In British English to give a licence is to “license”, with an S.",
        ),
        "practise" if noun => (
            "practice",
            "In British English the thing is “practice”, with a C. To “practise” is to do it.",
        ),
        "practice" if verb => (
            "practise",
            "In British English to do it is to “practise”, with an S.",
        ),
        _ => return None,
    };
    Some(t.say("licence", n, n, why.into(), &put(right)))
}

fn repeated(t: &Text, n: usize, _: English) -> Option<Finding> {
    let here = t.small(n);
    // "Those who had had one", "the ship that that firm built", "log in in the morning".
    let fine = [
        "had", "that", "is", "her", "very", "no", "ha", "bye", "so", "in", "on", "do", "you",
        "there", "now", "up", "tut", "blah",
    ];
    let next = t.words.get(n + 1)?;
    let twice = t.next(n) == here
        && next.written.starts_with(char::is_lowercase)
        && here.chars().all(|c| c.is_alphabetic() || c == '\'')
        && here.chars().count() > 1
        && !is(here, &fine)
        && !t.after(n + 1).starts_with(['_', '(', '[', '-', '/', '='])
        || here == "a" && t.next(n) == "a" && next.written == "a" && !t.next(n + 1).is_empty();
    let why = format!("“{}” is here twice.", t.words[n].written);
    twice.then(|| t.say("repeated", n, n + 1, why, &put(here)))
}
