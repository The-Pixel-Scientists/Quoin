//! Sources written in Quoin (issue #280): what the form in the Citation
//! dialog holds, as an entry in a BibLaTeX file and back again, and what a
//! publisher says of a DOI.
//!
//! An entry is put in or changed where it is, so that the rest of the file
//! stays as it was, and a field the form does not show is kept.

use biblatex::{Chunk, Entry, EntryType, Person, RawBibliography, Spanned};
use serde::{Deserialize, Serialize};

/// What is being cited. Each asks for its own few things.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Article,
    #[default]
    Book,
    Chapter,
    Report,
    Web,
    Other,
}

/// A person, or an organisation, which has no given names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Name {
    pub family: String,
    pub given: String,
}

impl Source {
    /// Whether the box for `part` holds the same in both.
    fn same(&self, other: &Self, part: Part) -> bool {
        let text = |a: &str, b: &str| tidy(a) == tidy(b);
        match part {
            Part::Title => text(&self.title, &other.title),
            Part::Authors => people(&self.authors) == people(&other.authors),
            Part::Editors => people(&self.editors) == people(&other.editors),
            Part::Within => text(&self.within, &other.within),
            Part::Publisher => text(&self.publisher, &other.publisher),
            Part::Date => text(&self.date, &other.date),
            Part::Volume => text(&self.volume, &other.volume),
            Part::Number => text(&self.number, &other.number),
            Part::Pages => text(&self.pages, &other.pages),
            Part::Edition => text(&self.edition, &other.edition),
            Part::Doi => text(&self.doi, &other.doi),
            Part::Url => text(&self.url, &other.url),
            Part::Read => text(&self.read, &other.read),
        }
    }
}

/// A source as the form shows it. What it does not know is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub kind: Kind,
    pub title: String,
    pub authors: Vec<Name>,
    /// The editors of a book, or of the one a chapter is in.
    pub editors: Vec<Name>,
    /// The journal, book or website it is in.
    pub within: String,
    /// The publisher, or whoever made a report.
    pub publisher: String,
    /// A year, or a date such as 3 May 2021.
    pub date: String,
    pub volume: String,
    /// The issue of a journal, or the number of a report.
    pub number: String,
    pub pages: String,
    pub edition: String,
    pub doi: String,
    pub url: String,
    /// When a web page was read.
    pub read: String,
}

/// A box of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Title,
    Authors,
    Editors,
    Within,
    Publisher,
    Date,
    Volume,
    Number,
    Pages,
    Edition,
    Doi,
    Url,
    Read,
}

/// Every box, with the fields that hold what it does. `year` and the others
/// that say the same as one of them in older files would argue with it.
const PARTS: &[(Part, &[&str])] = &[
    (Part::Title, &["title"]),
    (Part::Authors, &["author"]),
    (Part::Editors, &["editor"]),
    (Part::Within, &["journaltitle", "journal", "booktitle"]),
    (
        Part::Publisher,
        &["publisher", "institution", "organization", "school"],
    ),
    (Part::Date, &["date", "year", "month", "day"]),
    (Part::Volume, &["volume"]),
    (Part::Number, &["number"]),
    (Part::Pages, &["pages"]),
    (Part::Edition, &["edition"]),
    (Part::Doi, &["doi"]),
    (Part::Url, &["url"]),
    (Part::Read, &["urldate"]),
];

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

impl Kind {
    fn of(entry: &EntryType) -> Self {
        match entry {
            EntryType::Article => Self::Article,
            EntryType::Book | EntryType::MvBook => Self::Book,
            EntryType::InBook | EntryType::InCollection | EntryType::InProceedings => Self::Chapter,
            EntryType::Report | EntryType::TechReport => Self::Report,
            EntryType::Online => Self::Web,
            _ => Self::Other,
        }
    }

    fn entry(self) -> EntryType {
        match self {
            Self::Article => EntryType::Article,
            Self::Book => EntryType::Book,
            Self::Chapter => EntryType::InBook,
            Self::Report => EntryType::Report,
            Self::Web => EntryType::Online,
            Self::Other => EntryType::Misc,
        }
    }

    /// The field for what it is in, and for who published it. `institution`
    /// and `organization` would be right for a report and a website, but
    /// Typst's styles print neither.
    fn fields(self) -> (Option<&'static str>, Option<&'static str>) {
        match self {
            Self::Article => (Some("journaltitle"), None),
            Self::Book | Self::Other => (None, Some("publisher")),
            Self::Chapter => (Some("booktitle"), Some("publisher")),
            Self::Report => (None, Some("publisher")),
            Self::Web => (Some("publisher"), None),
        }
    }

    /// Whether the form asks for `part` of this kind.
    fn asks(self, part: Part) -> bool {
        match part {
            Part::Title | Part::Authors | Part::Date | Part::Doi => true,
            Part::Editors => matches!(self, Self::Book | Self::Chapter),
            Part::Within => self.fields().0.is_some(),
            Part::Publisher => self.fields().1.is_some(),
            Part::Volume => self == Self::Article,
            Part::Number => matches!(self, Self::Article | Self::Report),
            Part::Pages => matches!(self, Self::Article | Self::Chapter),
            Part::Edition => self == Self::Book,
            Part::Url | Part::Read => matches!(self, Self::Report | Self::Web | Self::Other),
        }
    }
}

/// `text` on one line, with no spaces to spare.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn plain(text: &str) -> Vec<Spanned<Chunk>> {
    vec![Spanned::detached(Chunk::Normal(text.into()))]
}

/// `text` to be printed as it is, with its capitals.
fn kept(text: &str) -> Vec<Spanned<Chunk>> {
    vec![Spanned::detached(Chunk::Verbatim(text.into()))]
}

/// A title, in which a style may change the capitals. In one written like a
/// sentence a capital marks a name, and it stays.
fn title(text: &str) -> Vec<Spanned<Chunk>> {
    let start = |w: &str| {
        w.trim_start_matches(|c: char| !c.is_alphanumeric())
            .to_owned()
    };
    let capital = |w: &str| start(w).starts_with(char::is_uppercase);
    // BBC and iPhone are so in every title.
    let inside = |w: &str| start(w).chars().skip(1).any(char::is_uppercase);
    let words = text.split(' ').skip(1).filter(|w| !inside(w));
    let long: Vec<&str> = words
        .filter(|w| w.chars().count() > 2 && !["and", "the", "for"].contains(w))
        .collect();
    // A short one says too little to tell, and is printed as it is written.
    let headline = long.len() > 2 && long.iter().filter(|w| capital(w)).count() * 2 > long.len();
    let mut out: Vec<Spanned<Chunk>> = Vec::new();
    let mut add = |word: &str, keep: bool| {
        match out.last_mut().map(|c| &mut c.v) {
            Some(Chunk::Verbatim(s)) if keep => s.push_str(word),
            Some(Chunk::Normal(s)) if !keep => s.push_str(word),
            _ if keep => out.push(Spanned::detached(Chunk::Verbatim(word.into()))),
            _ => out.push(Spanned::detached(Chunk::Normal(word.into()))),
        };
    };
    for (n, word) in text.split(' ').enumerate() {
        if n > 0 {
            add(" ", false);
        }
        add(word, inside(word) || (n > 0 && !headline && capital(word)));
    }
    out
}

/// People as BibLaTeX has them: `Family, Given and {An Organisation}`.
fn people(names: &[Name]) -> Vec<Spanned<Chunk>> {
    let mut out = Vec::new();
    for name in names {
        // An equals sign means something else in a name.
        let part = |t: &str| tidy(&t.replace('=', " "));
        let (family, given) = (part(&name.family), part(&name.given));
        let whole = |t: &str| t.contains([',', '{', '}']) || t.split(' ').any(|w| w == "and");
        let (family, given) = match family.is_empty() {
            true => (given, String::new()),
            false => (family, given),
        };
        if family.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.extend(plain(" and "));
        }
        // As one name, so that a van or de stays where the person put it.
        out.extend(kept(&family));
        if !given.is_empty() {
            out.extend(plain(", "));
            out.extend(if whole(&given) {
                kept(&given)
            } else {
                plain(&given)
            });
        }
    }
    out
}

fn named(people: Vec<Person>) -> Vec<Name> {
    let name = |p: Person| Name {
        family: tidy(&format!("{} {} {}", p.prefix, p.name, p.suffix)),
        given: p.given_name,
    };
    people.into_iter().map(name).collect()
}

/// A date as it is written, `2021`, `May 2021`, `3 May 2021` or
/// `2021-05-03`, as a file has it.
fn date(text: &str) -> Option<String> {
    let text = text.replace(',', " ");
    let number = |t: &str, most: u32| {
        let ok = |n: &u32| (1..=most).contains(n) && t.bytes().all(|b| b.is_ascii_digit());
        t.parse::<u32>().ok().filter(ok)
    };
    let days = |t: &str| {
        let t = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|end| t.strip_suffix(end))
            .unwrap_or(t);
        number(t, 31)
    };
    let year = |t: &str| number(t, 9999).filter(|_| t.len() == 4);
    let month = |t: &str| {
        let t = t.trim_end_matches('.').to_lowercase();
        let starts = |m: &&str| t.len() > 2 && m.to_lowercase().starts_with(&t);
        MONTHS.iter().position(starts).map(|n| n as u32 + 1)
    };
    let whole = |y: u32, m: u32, d: u32| {
        let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
        let most = match m {
            2 => 28 + u32::from(leap),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        (d <= most).then(|| format!("{y:04}-{m:02}-{d:02}"))
    };
    let dashed: Vec<&str> = text.trim().split('-').collect();
    if let [y, m, rest @ ..] = &dashed[..] {
        let (y, m) = (year(y)?, number(m, 12)?);
        return match rest {
            [] => Some(format!("{y:04}-{m:02}")),
            [d] => whole(y, m, number(d, 31)?),
            _ => None,
        };
    }
    match text.split_whitespace().collect::<Vec<_>>()[..] {
        [y] => year(y).map(|y| format!("{y:04}")),
        [m, y] => Some(format!("{:04}-{:02}", year(y)?, month(m)?)),
        // 3 May 2021, or May 3, 2021.
        [a, b, y] => match month(b) {
            Some(m) => whole(year(y)?, m, days(a)?),
            None => whole(year(y)?, month(a)?, days(b)?),
        },
        _ => None,
    }
}

/// A date from a file, as people write one.
fn said(date: &str) -> String {
    let parts: Vec<&str> = date.split('-').collect();
    let month = |m: &str| MONTHS.get(m.parse::<usize>().ok()?.checked_sub(1)?);
    match parts[..] {
        [y, m] => month(m).map(|m| format!("{m} {y}")),
        [y, m, d] => month(m).map(|m| format!("{} {m} {y}", d.trim_start_matches('0'))),
        _ => None,
    }
    .unwrap_or_else(|| date.to_string())
}

/// The DOI in `text`, which may be an address: `10.1000/182`.
pub fn doi(text: &str) -> Option<String> {
    let text = text.trim();
    let at = text.find("10.")?;
    let before = text[..at].to_ascii_lowercase();
    let known = before.is_empty()
        || before.trim_end() == "doi:"
        || before.ends_with("doi.org/") && !before.contains(char::is_whitespace);
    let doi = &text[at..];
    let (registrant, rest) = doi[3..].split_once('/')?;
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let sound = registrant.split('.').all(digits)
        && !rest.is_empty()
        && !doi.contains(|c: char| c.is_whitespace() || c.is_control());
    (known && sound).then(|| doi.to_string())
}

/// `source` in `entry`, or why it cannot be. `before` is what the form showed
/// of an entry that is there and stays the kind it was: a box that still says
/// the same leaves its fields as they are written, and what has no box is kept.
fn fill(entry: &mut Entry, source: &Source, before: Option<&Source>) -> Result<(), String> {
    let kind = source.kind;
    let name = tidy(&source.title);
    if name.is_empty() {
        return Err("Give the title.".into());
    }
    let writes = |part: Part| match before {
        Some(before) => kind.asks(part) && !source.same(before, part),
        // An address is worth having of any kind.
        None => kind.asks(part) || matches!(part, Part::Url | Part::Read),
    };
    for (part, fields) in PARTS {
        if before.is_none() || writes(*part) {
            fields.iter().for_each(|field| drop(entry.remove(field)));
        }
    }
    if writes(Part::Title) {
        entry.set("title", title(&name));
    }
    for (part, field, names) in [
        (Part::Authors, "author", &source.authors),
        (Part::Editors, "editor", &source.editors),
    ] {
        let names = people(names);
        if writes(part) && !names.is_empty() {
            entry.set(field, names);
        }
    }
    let (within, publisher) = kind.fields();
    let mut put = |field: &str, text: String| {
        if !text.is_empty() {
            entry.set(field, plain(&text));
        }
    };
    let only = |part: Part, text: &str| match writes(part) {
        true => tidy(text),
        false => String::new(),
    };
    put("volume", only(Part::Volume, &source.volume));
    put("number", only(Part::Number, &source.number));
    let pages = only(Part::Pages, &source.pages);
    let pages: Vec<&str> = pages
        .split(['-', '\u{2013}', '\u{2014}'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    put("pages", pages.join("--"));
    let edition = only(Part::Edition, &source.edition);
    // 2nd edition is 2: the style writes the rest.
    let edition = edition
        .trim_end_matches(" edition")
        .trim_end_matches(" ed.");
    let number = edition.trim_end_matches(char::is_alphabetic);
    let ordinal = ["st", "nd", "rd", "th"].contains(&&edition[number.len()..]);
    let number = number.bytes().all(|b| b.is_ascii_digit()) && ordinal;
    let edition = match number {
        true => edition[..edition.len() - 2].to_string(),
        false => edition.to_string(),
    };
    put("edition", edition);
    // Names of journals, publishers and the like are printed as they are.
    for (part, field, text) in [
        (Part::Within, within, &source.within),
        (Part::Publisher, publisher, &source.publisher),
    ] {
        let text = tidy(text);
        if !writes(part) {
            continue;
        }
        if let Some(field) = field.filter(|_| !text.is_empty()) {
            entry.set(field, kept(&text));
        }
    }
    for (part, field, text) in [
        (Part::Date, "date", &source.date),
        (Part::Read, "urldate", &source.read),
    ] {
        let of_nothing = part == Part::Read && source.url.trim().is_empty();
        if !writes(part) || text.trim().is_empty() || of_nothing {
            continue;
        }
        let date = date(text).ok_or_else(|| {
            format!(
                "Quoin cannot read the date “{}”. Write the year, such as 2021, or a date such as 3 May 2021.",
                text.trim()
            )
        })?;
        entry.set(field, plain(&date));
    }
    if writes(Part::Doi) && !source.doi.trim().is_empty() {
        let doi = doi(&source.doi).ok_or(NOT_A_DOI)?;
        entry.set("doi", plain(&doi));
    }
    let url = source.url.trim();
    if writes(Part::Url) && !url.is_empty() {
        let url = match url.contains("://") {
            true => url.to_string(),
            false => format!("https://{url}"),
        };
        let host = url.split("://").nth(1).unwrap_or_default();
        if host.is_empty() || !host.contains('.') || url.contains(char::is_whitespace) {
            return Err(format!("“{}” is not a web address.", source.url.trim()));
        }
        entry.set("url", plain(&url));
    }
    Ok(())
}

/// Said of something that is not a DOI.
pub const NOT_A_DOI: &str =
    "That is not a DOI. One starts with 10 and has a slash in it, such as 10.1038/nature12373.";

/// A key for `source` to be cited by, for a file. Nobody has to see it.
pub fn key(source: &Source) -> String {
    let word = |text: &str| -> String {
        let text = text.to_lowercase();
        // Such as ² is a number to some, but not in a label.
        let fits = |c: &char| c.is_alphanumeric() && typst::syntax::is_id_continue(*c);
        text.chars().filter(fits).collect()
    };
    let who = source.authors.iter().map(|n| match n.family.trim() {
        "" => word(&n.given),
        family => word(family),
    });
    let title = source.title.split_whitespace().map(word);
    let name = who
        .chain(title.filter(|w| w.chars().count() > 3))
        .find(|w| !w.is_empty())
        .unwrap_or_else(|| "source".into());
    let year = date(&source.date).map(|d| d[..4].to_string());
    let name: String = name.chars().take(30).collect();
    name + &year.unwrap_or_default()
}

/// Where the entry `key` is in `text`, from its `@` to its last bracket.
fn place(text: &str, key: &str) -> Option<std::ops::Range<usize>> {
    let raw = RawBibliography::parse(text).ok()?;
    let entry = raw.entries.iter().find(|e| e.v.key.v == key)?;
    // The parser stops short of the bracket that closes it.
    let end = entry.span.end + text[entry.span.end..].find('}')? + 1;
    Some(entry.span.start..end)
}

/// The text of a bibliography file with `source` in it as `key`: where that
/// was, or else at the end.
pub fn write_source(text: &str, key: &str, source: &Source) -> Result<String, String> {
    let there = place(text, key);
    let mut entry = match &there {
        Some(_) => parsed(text, key)?,
        None => Entry::new(key.into(), source.kind.entry()),
    };
    // One of a kind the form has no name for, such as a thesis, stays that.
    let same = there.is_some() && Kind::of(&entry.entry_type) == source.kind;
    if !same {
        entry.entry_type = source.kind.entry();
    }
    let before = same.then(|| read_source(text, key)).transpose()?;
    fill(&mut entry, source, before.as_ref())?;
    let written = entry.to_biblatex_string();
    Ok(match there {
        Some(at) => format!("{}{written}{}", &text[..at.start], &text[at.end..]),
        None if text.trim().is_empty() => format!("{written}\n"),
        None => format!("{}\n\n{written}\n", text.trim_end()),
    })
}

/// The entry `key`, with abbreviations the file sets written out.
fn parsed(text: &str, key: &str) -> Result<Entry, String> {
    let library = biblatex::Bibliography::parse(text).map_err(|e| e.to_string())?;
    let entry = library.get(key).cloned();
    entry.ok_or_else(|| "That source is not in the document any more.".into())
}

/// The source `key` in a bibliography file, for the form.
pub fn read_source(text: &str, key: &str) -> Result<Source, String> {
    use biblatex::ChunksExt;
    let entry = parsed(text, key)?;
    let of = |field: &str| {
        let text = entry.get(field).map(|c| c.format_verbatim());
        tidy(&text.unwrap_or_default())
    };
    let kind = Kind::of(&entry.entry_type);
    let (within, publisher) = kind.fields();
    let first = |fields: &[&str]| {
        let all = fields.iter().map(|f| of(f));
        all.into_iter().find(|t| !t.is_empty()).unwrap_or_default()
    };
    Ok(Source {
        kind,
        title: of("title"),
        authors: named(entry.author().unwrap_or_default()),
        editors: named(entry.get_as("editor").unwrap_or_default()),
        within: match within {
            Some("journaltitle") => first(&["journaltitle", "journal"]),
            Some("publisher") => first(&["publisher", "organization"]),
            other => other.map(of).unwrap_or_default(),
        },
        publisher: match publisher {
            Some(_) => first(&["publisher", "institution", "organization"]),
            None => String::new(),
        },
        date: said(&first(&["date", "year"])),
        volume: of("volume"),
        number: of("number"),
        pages: of("pages").replace("--", "\u{2013}"),
        edition: of("edition"),
        doi: of("doi"),
        url: of("url"),
        read: said(&of("urldate")),
    })
}

/// What a publisher says of a work, as CSL JSON, which is how the DOI
/// system answers whoever registered it.
pub fn from_csl(said_of: &serde_json::Value) -> Option<Source> {
    let words = |key: &str| {
        let value = &said_of[key];
        // Some give a list with one thing in it.
        let value = value.get(0).unwrap_or(value);
        match value {
            serde_json::Value::String(s) => without_tags(s),
            serde_json::Value::Number(n) => n.to_string(),
            _ => String::new(),
        }
    };
    let title = words("title");
    if title.is_empty() {
        return None;
    }
    let names = |key: &str| {
        let people = said_of[key].as_array().into_iter().flatten();
        let name = |p: &serde_json::Value| {
            let part = |k: &str| without_tags(p[k].as_str().unwrap_or_default());
            let whole = [part("literal"), part("name")].concat();
            let family = tidy(&format!(
                "{} {}",
                part("non-dropping-particle"),
                part("family")
            ));
            Name {
                given: if family.is_empty() {
                    String::new()
                } else {
                    part("given")
                },
                family: if family.is_empty() { whole } else { family },
            }
        };
        let names = people.map(name).filter(|n| !n.family.is_empty());
        names.collect::<Vec<_>>()
    };
    let kind = match said_of["type"].as_str().unwrap_or_default() {
        "article-journal" | "journal-article" | "article-magazine" | "article-newspaper" => {
            Kind::Article
        }
        "book" | "monograph" | "edited-book" | "reference-book" => Kind::Book,
        "chapter"
        | "book-chapter"
        | "book-section"
        | "paper-conference"
        | "proceedings-article"
        | "entry-encyclopedia"
        | "entry-dictionary"
        | "reference-entry" => Kind::Chapter,
        "report" | "report-component" | "working_paper" => Kind::Report,
        "webpage" | "post-weblog" => Kind::Web,
        _ => Kind::Other,
    };
    // The first date there is, and all of it only where styles print it.
    let dates = [
        "issued",
        "published-print",
        "published-online",
        "published",
        "created",
    ];
    let date = dates.iter().find_map(|key| {
        let parts = said_of[*key]["date-parts"][0].as_array()?;
        let numbers: Vec<u64> = parts
            .iter()
            .map_while(|p| p.as_u64().or_else(|| p.as_str()?.parse().ok()))
            .collect();
        let whole = matches!(kind, Kind::Web | Kind::Report | Kind::Other);
        let date: Vec<String> = match numbers[..] {
            [] => return None,
            [y, ..] if !whole => vec![format!("{y:04}")],
            [y, ref rest @ ..] => std::iter::once(format!("{y:04}"))
                .chain(rest.iter().map(|n| format!("{n:02}")))
                .collect(),
        };
        Some(said(&date.join("-")))
    });
    let (within, _) = kind.fields();
    Some(Source {
        kind,
        title,
        authors: names("author"),
        editors: names("editor"),
        within: within.map(|_| words("container-title")).unwrap_or_default(),
        publisher: words("publisher"),
        date: date.unwrap_or_default(),
        volume: words("volume"),
        number: match words("issue") {
            issue if issue.is_empty() => words("number"),
            issue => issue,
        },
        pages: words("page").replace("--", "-"),
        edition: words("edition"),
        doi: doi(&words("DOI")).unwrap_or_default(),
        // The address of a DOI is the DOI again.
        url: String::new(),
        read: String::new(),
    })
}

/// `text` without the few tags and codes publishers leave in titles.
fn without_tags(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let tag = after
            .find('>')
            .filter(|_| after.starts_with(|c: char| c == '/' || c.is_ascii_alphabetic()));
        match tag {
            Some(end) => rest = &after[end + 1..],
            None => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    for (code, is) in [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
    ] {
        out = out.replace(code, is);
    }
    tidy(&out.replace("&nbsp;", " ").replace("&amp;", "&"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bibliography::read_entries;

    fn name(family: &str, given: &str) -> Name {
        Name {
            family: family.into(),
            given: given.into(),
        }
    }

    fn all() -> Vec<Source> {
        let base = |kind, title: &str| Source {
            kind,
            title: title.into(),
            authors: vec![name("van Gogh", "Vincent"), name("Smith & Sons, Ltd", "")],
            date: "2021".into(),
            ..Source::default()
        };
        vec![
            Source {
                within: "Journal of Tides".into(),
                volume: "12".into(),
                number: "3".into(),
                pages: "14\u{2013}28".into(),
                doi: "10.1000/ab_c(1)<2>".into(),
                ..base(Kind::Article, "How the BBC saw 50% of London & its #tides")
            },
            Source {
                publisher: "Penguin".into(),
                edition: "2".into(),
                ..base(Kind::Book, "The Art of Computer Programming")
            },
            Source {
                editors: vec![name("Jones", "Ann")],
                within: "Harbours and the sea".into(),
                publisher: "OUP".into(),
                pages: "9".into(),
                ..base(Kind::Chapter, "Cranes {and} quays")
            },
            Source {
                publisher: "World Health Organization".into(),
                number: "TR-7".into(),
                url: "https://who.int/a_b%20c".into(),
                read: "24 December 2026".into(),
                ..base(Kind::Report, "Clean water")
            },
            Source {
                within: "Port of Dover".into(),
                date: "3 May 2021".into(),
                url: "https://dover.uk/?a=1&b=~2".into(),
                read: "4 May 2021".into(),
                ..base(Kind::Web, "Tide times")
            },
            Source {
                publisher: "University of Kent".into(),
                date: "May 2021".into(),
                ..base(Kind::Other, "A talk")
            },
        ]
    }

    #[test]
    fn every_kind_comes_back_as_it_went() {
        let mut text = String::from("% Mine\n");
        for (n, source) in all().iter().enumerate() {
            text = write_source(&text, &format!("k{n}"), source).unwrap();
        }
        for (n, source) in all().iter().enumerate() {
            let back = read_source(&text, &format!("k{n}")).unwrap();
            // Brackets in a title are BibLaTeX's own, and say nothing.
            assert_eq!(&back, source, "{text}");
        }
        assert_eq!(read_entries("sources.bib", &text).unwrap().len(), 6);
        assert!(text.starts_with("% Mine\n\n@article{k0,"), "{text}");
    }

    #[test]
    fn a_change_leaves_the_rest_of_the_file_alone() {
        let text = "% By hand\n@phdthesis{a, title = {One}, year = 1999, note = {Read this}}\n\n@book{b,\n  title={Two} , author = \"Ada Lovelace\"}\n% The end\n";
        let mut b = read_source(text, "b").unwrap();
        assert_eq!(b.authors, [name("Lovelace", "Ada")]);
        b.publisher = "Taylor".into();
        let after = write_source(text, "b", &b).unwrap();
        let (before, _) = text.split_once("@book").unwrap();
        assert!(
            after.starts_with(before) && after.ends_with("}\n% The end\n"),
            "{after}"
        );
        let mut a = read_source(&after, "a").unwrap();
        assert_eq!((a.kind, a.date.as_str()), (Kind::Other, "1999"));
        a.date = "June 2000".into();
        let after = write_source(&after, "a", &a).unwrap();
        assert!(
            after.contains("@phdthesis{a,") || after.contains("@thesis{a,"),
            "{after}"
        );
        assert!(
            after.contains("note = {Read this}") && after.contains("date = {2000-06}"),
            "{after}"
        );
        assert!(!after.contains("year"), "{after}");
    }

    #[test]
    fn a_change_keeps_what_the_form_does_not_ask_for() {
        let text = "@book{a, title = {One}, editor = {Jones, Ann}, volume = 2, number = 7, pages = {3--9}, publisher = {OUP}, year = 1999, month = may, url = {no address}}\n@phdthesis{b, title = {Two}, school = {Kent}, institution = {Dover}, year = 2001}\n";
        let mut a = read_source(text, "a").unwrap();
        assert_eq!(a.editors, [name("Jones", "Ann")]);
        a.publisher = "Taylor".into();
        let after = write_source(text, "a", &a).unwrap();
        for kept in ["Jones", "volume", "number", "pages", "month", "no address"] {
            assert!(after.contains(kept), "{kept} in {after}");
        }
        assert!(
            after.contains("Taylor") && !after.contains("OUP"),
            "{after}"
        );
        let mut b = read_source(text, "b").unwrap();
        b.title = "Three".into();
        let after = write_source(text, "b", &b).unwrap();
        assert!(after.contains("Kent") && after.contains("Dover"), "{after}");
        // A book is no longer one: what was of the book goes, but not its address.
        a.kind = Kind::Web;
        a.url = "https://example.org/a".into();
        let after = write_source(text, "a", &a).unwrap();
        assert!(
            !after.contains("volume") && after.contains("example.org"),
            "{after}"
        );
    }

    #[test]
    fn dates_are_read_as_people_write_them() {
        for (written, is) in [
            ("2021", "2021"),
            ("2021-05-03", "2021-05-03"),
            ("May 2021", "2021-05"),
            ("3 May 2021", "2021-05-03"),
            ("3rd Sept. 2021", "2021-09-03"),
            ("May 3, 2021", "2021-05-03"),
            ("29 February 2024", "2024-02-29"),
        ] {
            assert_eq!(date(written).as_deref(), Some(is));
        }
        for wrong in [
            "3/5/2021",
            "31 June 2021",
            "29 Feb 2023",
            "21",
            "soon",
            "2021-13",
        ] {
            assert_eq!(date(wrong), None, "{wrong}");
            let source = Source {
                title: "T".into(),
                date: wrong.into(),
                ..Source::default()
            };
            let why = write_source("", "k", &source).unwrap_err();
            assert!(why.contains(wrong), "{why}");
        }
        assert!(write_source("", "k", &Source::default()).is_err());
    }

    #[test]
    fn a_doi_is_found_in_what_people_paste() {
        for text in [
            "10.1000/182",
            " https://doi.org/10.1000/182 ",
            "http://dx.doi.org/10.1000/182",
            "doi: 10.1000/182",
            "DOI:10.1000/182",
        ] {
            assert_eq!(doi(text).as_deref(), Some("10.1000/182"), "{text}");
        }
        for text in [
            "",
            "10.1000",
            "10.x/1",
            "see 10.1000/182",
            "10.1000/1 82",
            "182",
        ] {
            assert_eq!(doi(text), None, "{text}");
        }
    }

    #[test]
    fn keys_are_sensible() {
        let mut source = all().remove(0);
        assert_eq!(key(&source), "vangogh2021");
        source.authors.clear();
        assert_eq!(key(&source), "london2021");
        source.title = "A b".into();
        source.date.clear();
        assert_eq!(key(&source), "source");
    }

    #[test]
    fn capitals_in_a_title_stay_where_they_are_names() {
        let of = |t: &str| {
            use biblatex::ChunksExt;
            title(t).to_biblatex_string(false)
        };
        assert_eq!(of("How the BBC saw London"), "{How the {BBC} saw {London}}");
        assert_eq!(
            of("The Art of Computer Programming"),
            "{The Art of Computer Programming}"
        );
        assert_eq!(
            of("Using the iPhone in Schools and Colleges Today"),
            "{Using the {iPhone} in Schools and Colleges Today}"
        );
    }

    #[test]
    fn a_publishers_answer_fills_the_form_in() {
        // As Crossref answers.
        let csl = serde_json::json!({
            "type": "journal-article",
            "title": "Tides of the <i>Thames</i> &amp;\n  the Medway",
            "author": [
                { "given": "Ada", "family": "Lovelace", "sequence": "first" },
                { "name": "The Tide Group" }
            ],
            "container-title": "Journal of Tides",
            "issued": { "date-parts": [[2021, 5, 3]] },
            "volume": "12", "issue": "3", "page": "14-28",
            "publisher": "Elsevier BV",
            "DOI": "10.1000/182",
            "URL": "https://doi.org/10.1000/182"
        });
        let source = from_csl(&csl).unwrap();
        assert_eq!(
            source,
            Source {
                kind: Kind::Article,
                title: "Tides of the Thames & the Medway".into(),
                authors: vec![name("Lovelace", "Ada"), name("The Tide Group", "")],
                within: "Journal of Tides".into(),
                publisher: "Elsevier BV".into(),
                date: "2021".into(),
                volume: "12".into(),
                number: "3".into(),
                pages: "14-28".into(),
                doi: "10.1000/182".into(),
                ..Source::default()
            }
        );
        // As DataCite does.
        let csl = serde_json::json!({
            "type": "dataset",
            "title": ["Tide tables"],
            "author": [{ "literal": "Port of Dover" }],
            "issued": { "date-parts": [["2020", "2"]] },
            "publisher": "Zenodo"
        });
        let source = from_csl(&csl).unwrap();
        assert_eq!(
            (source.kind, source.date.as_str()),
            (Kind::Other, "February 2020")
        );
        assert_eq!(from_csl(&serde_json::json!({ "type": "book" })), None);
        assert_eq!(from_csl(&serde_json::json!([1])), None);
    }
}
