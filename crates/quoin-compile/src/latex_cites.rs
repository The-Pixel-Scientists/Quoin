// SPDX-License-Identifier: AGPL-3.0-or-later
//! Citations in a LaTeX file, which are LaTeX's own: `\cite` and its like,
//! with the works in `references.bib`. BibLaTeX writes the list. Its commands
//! are those that natbib has too, as many journals ask for one or the other.

use std::collections::HashSet;

use hayagriva::citationberg::{CitationFormat, StyleCategory};
use serde_json::Value;
use typst::World;
use typst::foundations::{NativeElement, StyleChain};
use typst::introspection::Introspector;
use typst::model::{CiteElem, CslSource};
use typst_html::{HtmlDocument, HtmlElement};

use crate::bibliography::{style_like, written_entries};
use crate::docx_cites::{csl, files, is_biblatex, only_list, read, said};
use crate::dom::{attr, contains};
use crate::latex::escape;
use crate::sources::{from_csl, write_source};

/// The file in the .zip that holds the works.
pub(crate) const FILE: &str = "references.bib";

/// What a reader of the file has no use for, or was never meant to see.
const LEFT_OUT: [&str; 5] = ["abstract", "annotation", "annote", "file", "keywords"];

/// The works a document cites, when LaTeX can make its list of them.
pub(crate) struct Works {
    /// What goes in [`FILE`].
    pub(crate) entries: String,
    /// The lines that load the style nearest to the document's.
    pub(crate) style: String,
    /// The list has works that are not cited too.
    all: bool,
    /// It cites by names, and not by numbers.
    by_name: bool,
}

impl Works {
    pub(crate) fn of(document: &HtmlDocument, world: &dyn World) -> Option<Self> {
        let plain = StyleChain::default();
        let list = only_list(document)?;
        let all = list.full.get(plain);
        let cites = document.introspector().query(&CiteElem::ELEM.select());
        let mut wanted: HashSet<String> = (cites.iter())
            .filter_map(|c| c.to_packed::<CiteElem>())
            .map(|c| c.key.resolve().as_str().to_owned())
            .collect();
        let mut entries: Vec<(String, String)> = Vec::new();
        for file in files(&list, world) {
            if is_biblatex(&file) {
                let text = std::str::from_utf8(&file.data).ok()?;
                let written = written_entries(text, &LEFT_OUT).ok()?;
                entries.extend(written.into_iter().map(|e| (e.key, e.text)));
            } else {
                for work in read(&file)?.iter() {
                    let source = from_csl(&csl(work))?;
                    let text = write_source("", work.key(), &source).ok()?;
                    entries.push((work.key().to_owned(), text));
                }
            }
        }
        if all {
            wanted.extend(entries.iter().map(|(key, _)| key.clone()));
        }
        // A key goes between brackets, with commas between two.
        let odd = |key: &String| key.contains(|c: char| " \"#%',=\\{}~()".contains(c));
        let there: HashSet<&String> = entries.iter().map(|(key, _)| key).collect();
        if wanted.is_empty() || wanted.iter().any(|key| odd(key) || !there.contains(key)) {
            return None;
        }
        let entries: Vec<&str> = (entries.iter())
            .filter(|(key, _)| wanted.contains(key))
            .map(|(_, text)| text.trim())
            .collect();
        // Older programs read two hyphens between pages.
        let pages = |line: &str| match line.starts_with("pages = ") {
            true => line.replace('\u{2013}', "--"),
            false => line.to_owned(),
        };
        let entries: Vec<String> = entries.join("\n\n").lines().map(pages).collect();
        let entries = format!("{}\n", entries.join("\n"));

        let style = list.style.get_ref(plain).derived.get();
        let name = match &list.style.get_ref(plain).source {
            CslSource::Named(style, _) => style.names().iter().min_by_key(|n| n.len()).copied(),
            CslSource::Normal(_) => None,
        };
        let name = name.map(str::to_owned);
        let name = name.or_else(|| style_like(&style.info.id).map(|(name, _)| name));
        let name = name.unwrap_or_default();
        let by_name = style.info.category.iter().any(|c| {
            use CitationFormat::{Author, AuthorDate};
            matches!(c, StyleCategory::CitationFormat { format } if matches!(format, Author | AuthorDate))
        });
        let ordered = (style.bibliography.as_ref()).is_some_and(|b| b.sort.is_none());
        Some(Self {
            entries,
            style: package(&name, by_name, ordered),
            all,
            by_name,
        })
    }

    /// The citation in `el`, when it is one.
    pub(crate) fn cite(&self, el: &HtmlElement) -> Option<String> {
        let of = said(el)?;
        let part = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().trim().to_owned();
        let keys: Vec<String> = of.iter().map(|c| part(c, "key")).collect();
        let forms: HashSet<String> = of.iter().map(|c| part(c, "form")).collect();
        let raised = contains(el, "sup") && of.iter().all(|c| part(c, "at").is_empty());
        let command = |form: &str| match form {
            "prose" => "citet",
            "author" => "citeauthor",
            "year" => "citeyear",
            "full" => "fullcite",
            _ if self.by_name => "citep",
            // Raised numbers have no room for a page.
            _ if raised => "supercite",
            _ => "cite",
        };
        let same = forms.iter().next().filter(|_| forms.len() == 1);
        // Two authors, or two whole works, have words between them.
        let listed = same.filter(|form| matches!(form.as_str(), "" | "prose"));
        if of.iter().all(|c| part(c, "at").is_empty())
            && let Some(form) = listed
        {
            return Some(format!("\\{}{{{}}}", command(form), keys.join(",")));
        }
        if of.len() > 1 && listed.is_some_and(|form| form.is_empty()) {
            // BibLaTeX keeps these in one pair of brackets.
            let command = if self.by_name { "parencites" } else { "cites" };
            let each = of.iter().zip(&keys);
            let each = each.map(|(c, key)| format!("{}{{{key}}}", detail(&part(c, "at"))));
            // They go on for as long as brackets follow, even the text's.
            return Some(format!(
                "\\{command}{}\\relax{{}}",
                each.collect::<String>()
            ));
        }
        let each = of.iter().zip(&keys).map(|(c, key)| {
            let command = command(&part(c, "form"));
            format!("\\{command}{}{{{key}}}", detail(&part(c, "at")))
        });
        Some(each.collect::<Vec<_>>().join(", "))
    }

    /// The list itself.
    pub(crate) fn list(&self) -> &'static str {
        match self.all {
            true => "\\nocite{*}\n\\printbibliography[heading=none]",
            false => "\\printbibliography[heading=none]",
        }
    }
}

/// Whether `el` is the list of works.
pub(crate) fn is_list(el: &HtmlElement) -> bool {
    attr(el, "role") == Some("doc-bibliography")
}

/// Where in a work, as a citation has it.
fn detail(at: &str) -> String {
    let at = escape(at);
    match at.as_str() {
        "" => at,
        at if at.contains(['[', ']']) => format!("[{{{at}}}]"),
        at => format!("[{at}]"),
    }
}

/// How the file asks for the style that is nearest to the one that Typst calls
/// `name`.
fn package(name: &str, by_name: bool, ordered: bool) -> String {
    let style = match name {
        "apa" => "apa",
        "ieee" => "ieee",
        "mla" => "mla",
        "nature" => "nature",
        "american-chemical-society" => "chem-acs",
        "angewandte-chemie" => "chem-angew",
        "royal-society-of-chemistry" => "chem-rsc",
        "american-physics-society" | "american-institute-of-physics" => "phys",
        "iso-690-author-date" => "iso-authoryear",
        "iso-690-numeric" => "iso-numeric",
        "chicago-author-date"
        | "turabian-author-date"
        | "taylor-and-francis-chicago-author-date" => {
            return "\\usepackage[authordate,backend=biber,natbib,noibid]{biblatex-chicago}\n"
                .into();
        }
        name if name.contains("vancouver") => "vancouver",
        _ if by_name => "authoryear",
        _ if ordered => "numeric-comp,sorting=none",
        _ => "numeric-comp",
    };
    format!("\\usepackage[backend=biber,style={style},natbib=true]{{biblatex}}\n")
}
