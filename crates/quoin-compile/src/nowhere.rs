// SPDX-License-Identifier: AGPL-3.0-or-later
//! What points at something that is not in the document (issue #400): a
//! cross-reference to a table since deleted, or to a heading that is now a
//! paragraph (issue #402), or a citation when the list of sources is gone.
//! Typst makes no pages at all then. Here they are made with `??` in its
//! place, as LaTeX does, and it is said.
//!
//! Typst reads other sources than those written. What stands in for each
//! such place is as long as it, so every other place in the file stays.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::Path;
use std::sync::{Arc, Mutex};

use typst::WorldExt;
use typst::comemo::Track;
use typst::diag::SourceDiagnostic;
use typst::foundations::{Label, NativeElement, Selector};
use typst::introspection::Introspector;
use typst::model::{BibliographyElem, Refable};
use typst::syntax::{FileId, LinkedNode, Source, SyntaxKind, VirtualRoot, ast};
use typst::utils::PicoStr;
use typst_layout::PagedDocument;

use crate::{Diagnostic, Fix, Level, QuoinWorld, file_name};

/// What the pages say in its place.
const UNKNOWN: &str = "??";

/// As many places as are told of.
const MOST: usize = 20;

/// The largest list of sources that is looked in for one, in bytes.
const LARGEST: u64 = 8 * 1024 * 1024;

/// Why a name is pointed at in vain.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Why {
    /// Nothing has it.
    Gone,
    /// What has it has no number to say. A link can still lead there.
    NoNumber,
    /// The page it is on has none.
    NoPageNumber,
    /// More than one thing has it.
    Several,
}

type Names = BTreeMap<String, Why>;

/// What is pointed at and cannot be.
#[derive(Clone, Default)]
pub(crate) struct Nowhere {
    names: Names,
    /// What has those of the names that something has. Typst is asked again once
    /// that is another thing.
    had: BTreeMap<String, String>,
    read: Arc<Mutex<HashMap<FileId, StandIn>>>,
}

/// A file as Typst reads it.
struct StandIn {
    names: Names,
    written: Source,
    read: Source,
}

/// A place that points at `name`.
struct Place {
    name: String,
    range: Range<usize>,
    /// Whether it needs a number to say, and not only a place to lead to.
    says: bool,
    /// What is written for each part of it that goes.
    instead: Vec<(Range<usize>, String)>,
}

impl Nowhere {
    pub(crate) fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The file `written` as Typst is to read it.
    pub(crate) fn read(&self, written: Source) -> Source {
        let id = written.id();
        if self.names.is_empty() || *id.root() != VirtualRoot::Project {
            return written;
        }
        let mut known = self.read.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(was) = known.get(&id)
            && was.names == self.names
            && was.written.text() == written.text()
        {
            return was.read.clone();
        }
        let mut text = written.text().to_owned();
        for place in self.places(&written) {
            for (range, instead) in place.instead {
                text.replace_range(range, &instead);
            }
        }
        // Read on from what it was, so that Typst finds again what it knew.
        let mut read = match known.remove(&id) {
            Some(was) => was.read,
            None => written.clone(),
        };
        read.replace(&text);
        let made = read.clone();
        let names = self.names.clone();
        known.insert(
            id,
            StandIn {
                names,
                written,
                read,
            },
        );
        made
    }

    /// The places in `source` that point at one of the names.
    fn places(&self, source: &Source) -> Vec<Place> {
        let mut places = Vec::new();
        each(&LinkedNode::new(source.root()), &mut |node| {
            if let Some(place) = points_at(node)
                && let Some(why) = self.names.get(&place.name)
                && (place.says || *why != Why::NoNumber)
            {
                places.push(place);
            }
        });
        places
    }

    /// These, with those that `errors` say are missing. Nothing when there
    /// are none, and it is no use to try again.
    pub(crate) fn with(&self, errors: &[SourceDiagnostic], world: &QuoinWorld) -> Option<Self> {
        let mut names = self.names.clone();
        for error in errors {
            let Some(why) = in_vain(&error.message) else {
                continue;
            };
            let Some(id) = error
                .span
                .id()
                .filter(|id| *id.root() == VirtualRoot::Project)
            else {
                continue;
            };
            let (Some(at), Ok(source)) = (world.range(error.span), world.written(id)) else {
                continue;
            };
            each(&LinkedNode::new(source.root()), &mut |node| {
                if let Some(place) = points_at(node)
                    && place.range.start <= at.start
                    && at.end <= place.range.end
                {
                    names.insert(place.name, why);
                }
            });
        }
        self.of(names)
    }

    /// These without those that `document`, which starts with `main`, has
    /// after all, once one is put back. Nothing when it has none of them.
    pub(crate) fn without(&mut self, document: &PagedDocument, main: &str) -> Option<Self> {
        if self.names.is_empty() {
            return None;
        }
        let introspector: &dyn Introspector = &**document.introspector();
        let cited: HashSet<_> = BibliographyElem::keys(introspector.track())
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        // A rule for references may let them point at anything.
        let rules = main.matches("#show ref").count();
        let mut names = self.names.clone();
        names.retain(|name, why| {
            let Some(label) = Label::new(PicoStr::intern(name)) else {
                return true;
            };
            let there = introspector.query(&Selector::Label(label));
            if cited.contains(&label) || *why == Why::Gone {
                return !cited.contains(&label) && there.is_empty();
            }
            let has: Vec<String> = there
                .iter()
                .map(|it| {
                    let numbering = it.with::<dyn Refable>().map(|it| it.numbering().is_some());
                    let at = it.location();
                    let page = at.is_some_and(|at| introspector.page_numbering(at).is_some());
                    format!("{} {numbering:?} {rules} {page}", it.func().name())
                })
                .collect();
            let has = has.join("\n");
            *self.had.entry(name.clone()).or_insert_with(|| has.clone()) == has
        });
        self.had.retain(|name, _| names.contains_key(name));
        self.of(names)
    }

    fn of(&self, names: Names) -> Option<Self> {
        (names != self.names).then(|| Self {
            names,
            had: self.had.clone(),
            read: Arc::clone(&self.read),
        })
    }

    /// What is said of them, a place at a time. Citations with no list at
    /// all to be in are one thing to put right.
    pub(crate) fn said(&self, document: &PagedDocument, world: &QuoinWorld) -> Vec<Diagnostic> {
        if self.names.is_empty() {
            return Vec::new();
        }
        let lists = document
            .introspector()
            .query(&BibliographyElem::ELEM.select());
        let sources = match lists.is_empty() {
            true => sources_in(world.files.loader().root.path()),
            false => Vec::new(),
        };
        let known = self.read.lock().unwrap_or_else(|p| p.into_inner());
        let mut files: Vec<_> = known.values().filter(|f| f.names == self.names).collect();
        files.sort_by_key(|f| (f.written.id() != world.main, file_name(f.written.id())));
        let mut out = Vec::new();
        let mut listed = BTreeSet::new();
        for file in files {
            for place in self.places(&file.written) {
                let list = (sources.iter())
                    .find(|(_, text)| has_entry(text, &place.name))
                    .map(|(file, _)| file);
                if list.is_some_and(|list| !listed.insert(list)) {
                    continue;
                }
                let (message, hints) = match list {
                    Some(_) => (
                        format!(
                            "The document no longer has its list of sources, so the pages say {UNKNOWN} for each citation."
                        ),
                        Vec::new(),
                    ),
                    None if self.names[&place.name] == Why::NoPageNumber => (
                        format!(
                            "A reference says the page of “{}”, and the pages have no numbers, so they say {UNKNOWN} there.",
                            place.name
                        ),
                        vec!["Put page numbers on under Settings.".into()],
                    ),
                    None => (
                        format!(
                            "A reference points at “{}”, which {}, so the pages say {UNKNOWN} there.",
                            place.name,
                            match self.names[&place.name] {
                                Why::Gone => "is not in the document",
                                Why::Several => "is the name of more than one thing",
                                Why::NoNumber | Why::NoPageNumber => "has no number",
                            }
                        ),
                        vec![
                            "In the writing, click it to point it at something else, or delete it."
                                .into(),
                        ],
                    ),
                };
                out.push(Diagnostic {
                    severity: Level::Warning,
                    message,
                    file: Some(file_name(file.written.id())),
                    range: Some((place.range.start, place.range.end)),
                    hints,
                    package: None,
                    fix: Some(list.map_or(Fix::Pointer, |file| Fix::Sources(file.clone()))),
                });
            }
        }
        out.truncate(MOST);
        out
    }
}

/// Why a name is pointed at in vain, where `message` is what Typst says of
/// that.
fn in_vain(message: &str) -> Option<Why> {
    let label = message.starts_with("label `<");
    if label && message.ends_with("` does not exist in the document")
        || message == "the document does not contain a bibliography"
    {
        return Some(Why::Gone);
    }
    if label && message.ends_with("` occurs multiple times in the document") {
        return Some(Why::Several);
    }
    if message == "cannot reference without page numbering" {
        return Some(Why::NoPageNumber);
    }
    let bare = message.starts_with("cannot reference ");
    bare.then_some(Why::NoNumber)
}

fn each(node: &LinkedNode, see: &mut impl FnMut(&LinkedNode)) {
    see(node);
    for child in node.children() {
        each(&child, see);
    }
}

/// What `node` points at, when it is a reference, a citation or a link to a
/// name.
fn points_at(node: &LinkedNode) -> Option<Place> {
    if let Some(made) = node.cast::<ast::Ref>() {
        return Some(Place {
            name: made.target().to_owned(),
            range: node.range(),
            says: true,
            instead: vec![(node.range(), unknown(node.range().len()))],
        });
    }
    let call = node.cast::<ast::FuncCall>()?;
    let ast::Expr::Ident(called) = call.callee() else {
        return None;
    };
    let first = call.args().items().next()?;
    let ast::Arg::Pos(ast::Expr::Label(label)) = first else {
        return None;
    };
    let whole = node.range();
    let instead = match called.as_str() {
        "ref" | "cite" | "footnote" => {
            vec![(whole.clone(), format!("[{}]", unknown(whole.len() - 2)))]
        }
        // The words of a link are still words.
        "link" => {
            let name = node.children().next()?.range();
            let args = node.children().find(|c| c.kind() == SyntaxKind::Args)?;
            let mut target = args
                .children()
                .find(|c| c.kind() == SyntaxKind::Label)?
                .range();
            if let Some(comma) = args.children().find(|c| c.kind() == SyntaxKind::Comma) {
                target.end = comma.range().end;
            }
            let gap = " ".repeat(target.len());
            vec![(name, "text".into()), (target, gap)]
        }
        _ => return None,
    };
    Some(Place {
        name: label.get().to_owned(),
        range: whole,
        says: called.as_str() != "link",
        instead,
    })
}

/// [`UNKNOWN`] in `length` bytes of markup.
fn unknown(length: usize) -> String {
    match length {
        // A hyphen that is only there where a line breaks.
        4 => format!("{UNKNOWN}\u{ad}"),
        5 => format!("{UNKNOWN}#[]"),
        ..6 => "?".repeat(length),
        _ => format!("{UNKNOWN}/*{}*/", " ".repeat(length - UNKNOWN.len() - 4)),
    }
}

/// The lists of sources in the folder `root`, by name, with their text.
fn sources_in(root: &Path) -> Vec<(String, String)> {
    let Ok(all) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = all
        .flatten()
        .filter(|f| {
            f.metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= LARGEST)
        })
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|name| name.to_lowercase().ends_with(".bib"))
        .collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|name| Some((name.clone(), std::fs::read_to_string(root.join(name)).ok()?)))
        .collect()
}

/// Whether the BibLaTeX in `text` has an entry called `name`.
fn has_entry(text: &str, name: &str) -> bool {
    text.lines().any(|line| {
        line.trim_start()
            .strip_prefix('@')
            .and_then(|entry| entry.split_once('{'))
            .is_some_and(|(_, rest)| {
                rest.trim_start().split(',').next().map(str::trim) == Some(name)
            })
    })
}
