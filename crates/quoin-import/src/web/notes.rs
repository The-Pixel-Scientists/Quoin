// SPDX-License-Identifier: AGPL-3.0-or-later
//! Footnotes of a web page: a link in the words that leads to a note further
//! down, which leads back.

use std::collections::{HashMap, HashSet};

use super::dom::{Dom, Id};

/// The most letters that a note has.
const LONGEST: usize = 6_000;

/// The notes that links lead to, by the link.
pub fn footnotes(dom: &Dom) -> HashMap<Id, Id> {
    let mut places: HashMap<&str, Id> = HashMap::new();
    for n in dom.all() {
        let named = dom.attr(n, "name").filter(|_| dom.is(n, "a"));
        if let Some(place) = dom.attr(n, "id").or(named) {
            places.entry(place).or_insert(n);
        }
    }
    let mut out = HashMap::new();
    let mut known: HashMap<Id, bool> = HashMap::new();
    for link in dom.all().filter(|n| dom.is(*n, "a")) {
        let Some(place) = target(dom, link).and_then(|t| places.get(t)) else {
            continue;
        };
        if !marks_a_note(dom, link) {
            continue;
        }
        let whole = |n: &Id| matches!(dom.name(*n), "li" | "p" | "div" | "dd" | "aside" | "td");
        let mut around = std::iter::once(*place).chain(dom.above(*place));
        let Some(note) = around.find(whole) else {
            continue;
        };
        // The note comes after its link, and is no more than a note.
        let is_note = *known.entry(note).or_insert_with(|| {
            let heading = |n: Id| matches!(dom.name(n), "h1" | "h2" | "h3" | "h4" | "main");
            dom.words(note).chars().count() < LONGEST && !dom.within(note).any(heading)
        });
        if is_note && note > link && !dom.above(link).any(|n| n == note) {
            out.insert(link, note);
        }
    }
    // One note in another, or a paragraph that has a link and is a place too.
    let notes: HashSet<Id> = out.values().copied().collect();
    out.retain(|_, note| !dom.above(*note).any(|n| notes.contains(&n)));
    out
}

fn target(dom: &Dom, link: Id) -> Option<&str> {
    let (_, place) = dom.attr(link, "href")?.rsplit_once('#')?;
    (!place.is_empty()).then_some(place)
}

fn marks_a_note(dom: &Dom, link: Id) -> bool {
    let said = |n: Id| {
        let says = |v: &str| {
            let v = v.to_ascii_lowercase();
            ["footnote", "noteref", "fnref", "endnote"]
                .iter()
                .any(|w| v.contains(w))
                && !v.contains("back")
        };
        ["class", "role", "epub:type", "data-footnote-ref"]
            .iter()
            .any(|k| {
                dom.attr(n, k)
                    .is_some_and(|v| says(v) || *k == "data-footnote-ref")
            })
    };
    let words = dom.words(link);
    let words = words.trim();
    let mut near = dom.above(link).take(2);
    !words.is_empty()
        && words.chars().count() <= 8
        && !leads_back(dom, link)
        && (said(link)
            || near.any(|n| dom.is(n, "sup"))
            || dom.kids(link).iter().any(|k| dom.is(*k, "sup")))
}

/// Whether it only leads from a note back to its place in the words.
pub fn leads_back(dom: &Dom, id: Id) -> bool {
    let back = |n: Id| dom.has_class(n, &["mw-cite-backlink"]);
    if back(id) || dom.above(id).take(3).any(back) {
        return true;
    }
    if !dom.is(id, "a") || target(dom, id).is_none() {
        return false;
    }
    let says = |v: &str| {
        let v = v.to_ascii_lowercase();
        ["footnote-back", "backref", "reversefootnote", "backlink"]
            .iter()
            .any(|w| v.contains(w))
    };
    let said = |k: &&str| dom.attr(id, k).is_some_and(says);
    let words = dom.words(id);
    let arrow = |c: char| "↩↑⤴^⏎\u{fe0e}\u{fe0f}".contains(c);
    ["class", "role", "data-footnote-backref"].iter().any(said)
        || dom.attr(id, "data-footnote-backref").is_some()
        || !words.trim().is_empty() && words.trim().chars().all(arrow)
}
