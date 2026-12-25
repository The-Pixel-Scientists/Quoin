//! Bibliography files and citation styles for the citation picker (#21).
//! Typst reads the same files with the same library (hayagriva), so what
//! the picker lists is what a citation can find.

use serde::Serialize;

/// One entry a citation can point at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BibEntry {
    /// The key a citation uses: `@key`.
    pub key: String,
    /// The title, or empty when the entry has none.
    pub title: String,
    /// Authors' family names, short: "Ada", "Ada and Byron", "Ada et al.".
    pub authors: String,
    pub year: Option<i32>,
    /// The file it came from, relative to the document folder.
    pub file: String,
}

/// A citation style Typst knows by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CitationStyle {
    /// The name a `style:` argument takes, such as `"apa"`.
    pub name: String,
    /// The style's full name.
    pub label: String,
}

/// Whether a file is one Typst reads as a bibliography.
pub fn is_bibliography(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    lower.ends_with(".bib") || lower.ends_with(".yml") || lower.ends_with(".yaml")
}

fn short_authors(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [first, ..] => format!("{first} et al."),
    }
}

/// Reads the entries of a BibLaTeX (`.bib`) or Hayagriva (`.yml`) file.
pub fn read_entries(file: &str, text: &str) -> Result<Vec<BibEntry>, String> {
    let library = if file.to_ascii_lowercase().ends_with(".bib") {
        hayagriva::io::from_biblatex_str(text).map_err(|errors| {
            let first = errors.first().map(|e| e.to_string()).unwrap_or_default();
            format!("{file} is not BibLaTeX Quoin can read: {first}")
        })?
    } else {
        hayagriva::io::from_yaml_str(text)
            .map_err(|e| format!("{file} is not a Hayagriva file Quoin can read: {e}"))?
    };
    Ok(library
        .iter()
        .map(|entry| {
            let names: Vec<String> = entry
                .authors()
                .unwrap_or_default()
                .iter()
                .map(|p| p.name.clone())
                .collect();
            BibEntry {
                key: entry.key().to_string(),
                title: entry.title().map(|t| t.to_string()).unwrap_or_default(),
                authors: short_authors(&names),
                year: entry.date_any().map(|d| d.year),
                file: file.to_string(),
            }
        })
        .collect())
}

/// One BibLaTeX entry, as Quoin keeps it in a file it writes itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenEntry {
    pub key: String,
    /// The whole entry, `@article{key, ...}`.
    pub text: String,
}

/// The entries of BibLaTeX `text`, each written the same way whatever it
/// was written like before, and without the fields in `leave_out`.
pub fn written_entries(text: &str, leave_out: &[&str]) -> Result<Vec<WrittenEntry>, String> {
    let library = biblatex::Bibliography::parse(text).map_err(|e| e.to_string())?;
    Ok(library
        .into_vec()
        .into_iter()
        .map(|mut entry| {
            for field in leave_out {
                entry.remove(field);
            }
            WrittenEntry {
                text: entry.to_biblatex_string(),
                key: entry.key,
            }
        })
        .collect())
}

/// `entry` under another key.
pub fn with_key(entry: &WrittenEntry, key: &str) -> Result<WrittenEntry, String> {
    let library = biblatex::Bibliography::parse(&entry.text).map_err(|e| e.to_string())?;
    let mut inner = library
        .into_vec()
        .into_iter()
        .next()
        .ok_or("There is no entry.")?;
    inner.key = key.to_string();
    Ok(WrittenEntry {
        text: inner.to_biblatex_string(),
        key: key.to_string(),
    })
}

/// Every citation style Typst has built in, by its shortest name (`apa`
/// rather than `american-psychological-association`), sorted by full name.
pub fn citation_styles() -> Vec<CitationStyle> {
    let mut out: Vec<CitationStyle> = hayagriva::archive::ArchivedStyle::all()
        .iter()
        .filter_map(|s| {
            Some(CitationStyle {
                name: (*s.names().iter().min_by_key(|n| n.len())?).to_string(),
                label: s.display_name().to_string(),
            })
        })
        .collect();
    out.sort_by_key(|s| s.label.to_lowercase());
    out
}

/// How a style cites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cites {
    /// (Doe, 1999)
    ByYear,
    InNotes,
    /// By a number, a name alone, or a label.
    Other,
}

/// Typst's name for the style nearest to one that another program calls
/// `id`, such as `http://www.zotero.org/styles/apa-6th-edition`, and how it
/// cites.
pub fn style_like(id: &str) -> Option<(String, Cites)> {
    use hayagriva::citationberg::{CitationFormat, Style, StyleCategory};
    let id = id.trim().trim_end_matches('/').rsplit('/').next()?;
    let id = id.to_lowercase().replace(' ', "-");
    // A kind of a style is nearest to that style: ieee-with-url.
    let mut name = id.as_str();
    let style = loop {
        let known = match name {
            // CSL gave these other names than Typst has.
            "chicago-fullnote-bibliography" | "chicago-notes-bibliography" => "chicago-notes",
            "chicago-note-bibliography" => "chicago-shortened-notes",
            name if name.starts_with("harvard") => "harvard-cite-them-right",
            name => name,
        };
        match hayagriva::archive::ArchivedStyle::by_name(known) {
            Some(style) => break style,
            None => name = name.rsplit_once('-')?.0,
        }
    };
    let Style::Independent(all) = style.get() else {
        return None;
    };
    let format = all.info.category.iter().find_map(|c| match c {
        StyleCategory::CitationFormat { format } => Some(*format),
        StyleCategory::Field { .. } => None,
    });
    let cites = match format {
        Some(CitationFormat::AuthorDate) => Cites::ByYear,
        Some(CitationFormat::Note) => Cites::InNotes,
        _ => Cites::Other,
    };
    let shortest = style.names().iter().min_by_key(|n| n.len())?;
    Some(((*shortest).to_string(), cites))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_by_the_names_other_programs_have() {
        let like = |id: &str| style_like(id).map(|(name, cites)| format!("{name} {cites:?}"));
        for (id, is) in [
            ("http://www.zotero.org/styles/apa", "apa ByYear"),
            ("http://www.zotero.org/styles/apa-6th-edition", "apa ByYear"),
            ("ieee-with-url", "ieee Other"),
            ("harvard1", "harvard-cite-them-right ByYear"),
            (
                "chicago-author-date-17th-edition",
                "chicago-author-date ByYear",
            ),
            ("chicago-fullnote-bibliography", "chicago-notes InNotes"),
            (
                "chicago-fullnote-bibliography-16th-edition",
                "chicago-notes InNotes",
            ),
            ("Nature", "nature Other"),
            (
                "american-medical-association",
                "american-medical-association Other",
            ),
        ] {
            assert_eq!(like(id).as_deref(), Some(is), "{id}");
        }
        assert_eq!(like("our-own-house"), None);
        assert_eq!(like(""), None);
    }

    #[test]
    fn reads_biblatex_and_hayagriva() {
        let bib = "@article{ada1843,\n  author = {Lovelace, Ada and Babbage, Charles and Menabrea, Luigi},\n  title = {Sketch of the Analytical Engine},\n  year = {1843},\n}\n@book{solo, author = {Turing, Alan}, title = {On Computable Numbers}, date = {1936}}\n";
        let got = read_entries("refs.bib", bib).unwrap();
        assert_eq!(
            got[0],
            BibEntry {
                key: "ada1843".into(),
                title: "Sketch of the Analytical Engine".into(),
                authors: "Lovelace et al.".into(),
                year: Some(1843),
                file: "refs.bib".into(),
            }
        );
        assert_eq!(got[1].authors, "Turing");

        let yml = "knuth:\n  type: book\n  title: The Art of Computer Programming\n  author: Knuth, Donald\n  date: 1968\n";
        let got = read_entries("works.yml", yml).unwrap();
        assert_eq!(got[0].key, "knuth");
        assert_eq!(got[0].authors, "Knuth");
        assert_eq!(got[0].year, Some(1968));
    }

    #[test]
    fn says_which_file_it_could_not_read() {
        let e = read_entries("refs.bib", "@article{oops, title = {unclosed").unwrap_err();
        assert!(e.starts_with("refs.bib is not BibLaTeX"), "{e}");
        let e = read_entries("refs.yml", "- [").unwrap_err();
        assert!(e.starts_with("refs.yml is not a Hayagriva file"), "{e}");
    }

    #[test]
    fn lists_typst_styles() {
        let styles = citation_styles();
        assert!(styles.iter().any(|s| s.name == "apa"));
        assert!(styles.iter().any(|s| s.name == "ieee"));
        assert!(styles.len() > 50, "{}", styles.len());
        assert!(
            is_bibliography("Refs.BIB")
                && is_bibliography("a.yaml")
                && !is_bibliography("main.typ")
        );
    }
}
