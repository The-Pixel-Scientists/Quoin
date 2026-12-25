// SPDX-License-Identifier: AGPL-3.0-or-later
//! EndNote's citations: `ADDIN EN.CITE <EndNote><Cite>..</Cite></EndNote>`,
//! with the whole of each work in it.

use quoin_compile::sources::{Kind, Name, Source, doi};
use roxmltree::{Document, Node};

use super::{Work, place, plain_style};
use crate::model::Cited;
use crate::xml::{attr, child, elements};

pub(super) fn works(field: &str) -> Option<Vec<Work>> {
    let xml = &field[field.find('<')?..];
    let end = "</EndNote>";
    let xml = &xml[..xml.rfind(end)? + end.len()];
    let tree = Document::parse(xml).ok()?;
    let cites = elements(tree.root_element()).filter(|n| n.tag_name().name() == "Cite");
    let works: Option<Vec<Work>> = cites.map(work).collect();
    works.filter(|w| !w.is_empty())
}

/// The words in `node`, which may be in pieces that each have a look.
fn words(node: Node) -> String {
    crate::xml::words(node).trim().to_string()
}

/// What is at the end of a path of names, or nothing.
fn at(node: Node, path: &[&str]) -> String {
    let end = path.iter().try_fold(node, |n, name| child(n, name));
    end.map(words).unwrap_or_default()
}

fn work(cite: Node) -> Option<Work> {
    let record = child(cite, "record")?;
    let people = |role: &str| -> Vec<Name> {
        let list = child(record, "contributors").and_then(|c| child(c, role));
        let names = list.into_iter().flat_map(elements).map(words);
        let name = |n: String| match n.split_once(',') {
            Some((family, given)) => Name {
                family: family.trim().into(),
                given: given.trim().into(),
            },
            None => Name {
                family: n,
                given: String::new(),
            },
        };
        names.filter(|n| !n.is_empty()).map(name).collect()
    };
    let kind = child(record, "ref-type").and_then(|t| attr(t, "name"));
    let kind = match kind.unwrap_or_default() {
        "Journal Article" | "Magazine Article" | "Newspaper Article" | "Electronic Article" => {
            Kind::Article
        }
        "Book" | "Edited Book" | "Electronic Book" => Kind::Book,
        "Book Section"
        | "Conference Paper"
        | "Conference Proceedings"
        | "Electronic Book Section" => Kind::Chapter,
        "Report" | "Government Document" => Kind::Report,
        "Web Page" | "Blog" => Kind::Web,
        _ => Kind::Other,
    };
    let within = match at(record, &["titles", "secondary-title"]) {
        t if t.is_empty() => at(record, &["periodical", "full-title"]),
        t => t,
    };
    let source = Source {
        kind,
        title: at(record, &["titles", "title"]),
        authors: people("authors"),
        editors: people("secondary-authors"),
        within,
        publisher: at(record, &["publisher"]),
        date: at(record, &["dates", "year"]),
        volume: at(record, &["volume"]),
        number: at(record, &["number"]),
        pages: at(record, &["pages"]),
        edition: at(record, &["edition"]),
        doi: doi(&at(record, &["electronic-resource-num"])).unwrap_or_default(),
        url: match kind {
            Kind::Article | Kind::Book | Kind::Chapter => String::new(),
            _ => at(record, &["urls", "related-urls", "url"]),
        },
        read: String::new(),
    };
    if source.title.is_empty() {
        return None;
    }
    // Its number in the person's library, and which library that is.
    let key = child(record, "foreign-keys").and_then(|k| child(k, "key"));
    let library = key.and_then(|k| attr(k, "db-id")).unwrap_or_default();
    let number = at(record, &["rec-number"]);
    Some(Work {
        key: String::new(),
        name: match number.is_empty() || library.is_empty() {
            true => String::new(),
            false => format!("{library} {number}"),
        },
        source,
        before: at(cite, &["Prefix"]),
        at: place("page", &at(cite, &["Pages"])),
        after: at(cite, &["Suffix"]),
        how: match (attr(cite, "AuthorYear"), attr(cite, "ExcludeAuth")) {
            (Some("1"), _) => Cited::Prose,
            (_, Some("1")) => Cited::Year,
            _ => Cited::Plain,
        },
    })
}

/// The style EndNote says the document is in, among Word's settings.
pub(super) fn style(settings: &str) -> Option<String> {
    let tree = Document::parse(settings).ok()?;
    let said = tree
        .descendants()
        .filter(|n| n.tag_name().name() == "docVar");
    let mut said = said.filter_map(|n| attr(n, "val"));
    let name = said.find_map(|v| v.split_once("<Style>")?.1.split_once("</Style>"));
    name.map(|(name, _)| plain_style(name).unwrap_or_else(|| name.trim().into()))
}
