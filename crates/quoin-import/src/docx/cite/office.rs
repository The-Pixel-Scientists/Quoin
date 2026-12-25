// SPDX-License-Identifier: AGPL-3.0-or-later
//! Word's own citations: `CITATION Smi10 \p 14`, of a source listed in a
//! part of the file.

use std::collections::BTreeMap;

use quoin_compile::sources::{Kind, Name, Source, doi};
use roxmltree::{Document, Node};

use super::{Work, Works, place};
use crate::model::Cited;
use crate::xml::{attr, child, elements};

/// Reads one of the file's own parts, if it is the list of sources.
pub(super) fn read(text: &str, works: &mut Works) {
    let Ok(tree) = Document::parse(text) else {
        return;
    };
    let root = tree.root_element();
    if root.tag_name().name() != "Sources" {
        return;
    }
    for s in elements(root).filter(|n| n.tag_name().name() == "Source") {
        let source = source(s);
        match said(s, "Tag").filter(|_| !source.title.is_empty()) {
            Some(tag) => _ = works.listed.insert(tag, source),
            None => works.unread = true,
        }
    }
    // Its name, such as "APA", or its file, `\APASixthEditionOfficeOnline.xsl`.
    let named = ["StyleName", "SelectedStyle"].iter();
    let mut named = named
        .filter_map(|a| attr(root, a))
        .filter_map(super::plain_style);
    works.words_style = named.next().or(works.words_style.take());
}

fn said(node: Node, name: &str) -> Option<String> {
    let text = child(node, name)?.text()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn source(s: Node) -> Source {
    let of = |name: &str| said(s, name).unwrap_or_default();
    let first = |names: &[&str]| names.iter().find_map(|n| said(s, n)).unwrap_or_default();
    let kind = match of("SourceType").as_str() {
        "JournalArticle" | "ArticleInAPeriodical" => Kind::Article,
        "Book" => Kind::Book,
        "BookSection" | "ConferenceProceedings" => Kind::Chapter,
        "Report" => Kind::Report,
        "InternetSite" | "DocumentFromInternetSite" => Kind::Web,
        _ => Kind::Other,
    };
    Source {
        kind,
        title: of("Title"),
        authors: people(s, "Author"),
        editors: people(
            s,
            if kind == Kind::Book {
                "Editor"
            } else {
                "BookAuthor"
            },
        ),
        within: match kind {
            Kind::Article => first(&["JournalName", "PeriodicalTitle"]),
            Kind::Chapter => first(&["BookTitle", "ConferenceName"]),
            Kind::Web => first(&["InternetSiteTitle", "ProductionCompany"]),
            _ => String::new(),
        },
        publisher: first(&["Publisher", "Institution", "ThesisType"]),
        date: match kind {
            Kind::Web | Kind::Report | Kind::Other => date(s, ""),
            _ => of("Year"),
        },
        volume: of("Volume"),
        number: first(&["Issue", "StandardNumber"]),
        pages: of("Pages"),
        edition: of("Edition"),
        doi: doi(&of("DOI")).unwrap_or_default(),
        url: of("URL"),
        read: date(s, "Accessed"),
    }
}

/// A date in the parts that end with `of`, such as `YearAccessed`.
fn date(s: Node, of: &str) -> String {
    let parts = ["Day", "Month", "Year"].map(|p| said(s, &format!("{p}{of}")));
    let [_, month, year] = &parts;
    // The month is a word, as the person typed it.
    let word = month
        .as_ref()
        .is_some_and(|m| m.chars().all(char::is_alphabetic));
    match year {
        Some(year) if !word => year.clone(),
        Some(_) => parts.into_iter().flatten().collect::<Vec<_>>().join(" "),
        None => String::new(),
    }
}

fn people(s: Node, role: &str) -> Vec<Name> {
    let Some(of) = child(s, "Author").and_then(|a| child(a, role)) else {
        return Vec::new();
    };
    if let Some(all) = said(of, "Corporate") {
        return vec![Name {
            family: all,
            given: String::new(),
        }];
    }
    let list = child(of, "NameList").into_iter().flat_map(elements);
    list.map(|p| {
        let part = |name: &str| said(p, name).unwrap_or_default();
        Name {
            family: part("Last"),
            given: format!("{} {}", part("First"), part("Middle"))
                .trim()
                .to_string(),
        }
    })
    .filter(|n| !n.family.is_empty() || !n.given.is_empty())
    .collect()
}

/// The works a field names, with what it says of each after its name.
pub(super) fn works(field: &[String], listed: &BTreeMap<String, Source>) -> Option<Vec<Work>> {
    let one = |tag: &String| {
        Some(Work {
            name: tag.clone(),
            source: listed.get(tag)?.clone(),
            ..Work::default()
        })
    };
    let mut rest = field.iter().skip(1);
    let mut out = vec![one(rest.next()?)?];
    while let Some(word) = rest.next() {
        let work = out.last_mut()?;
        match word.to_lowercase().as_str() {
            "\\m" => out.push(one(rest.next()?)?),
            "\\p" => work.at = place("page", rest.next()?),
            "\\v" => work.at = place("volume", rest.next()?),
            "\\f" => work.before = rest.next()?.clone(),
            "\\s" => work.after = rest.next()?.clone(),
            // Without its authors.
            "\\n" => work.how = Cited::Year,
            "\\l" => {
                rest.next();
            }
            _ => {}
        }
    }
    Some(out)
}
