// SPDX-License-Identifier: AGPL-3.0-or-later
//! What points at something that is not in the document (issue #400): a
//! cross-reference to a table since deleted, or a citation when the list of
//! sources is gone. Typst makes no pages at all then. Here they are made
//! with `??` in its place, as LaTeX does, and it is said.
//!
//! Typst reads other sources than those written. What stands in for each
//! such place is as long as it, so every other place in the file stays.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::Path;
use std::sync::{Arc, Mutex};

use typst::WorldExt;
use typst::comemo::Track;
use typst::diag::SourceDiagnostic;
use typst::foundations::{Label, NativeElement, Selector};
use typst::introspection::Introspector;
use typst::model::BibliographyElem;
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

/// The names that are pointed at and that nothing in the document has.
#[derive(Clone, Default)]
pub(crate) struct Nowhere {
    names: BTreeSet<String>,
    read: Arc<Mutex<HashMap<FileId, StandIn>>>,
}

/// A file as Typst reads it.
struct StandIn {
    names: BTreeSet<String>,
    written: Source,
    read: Source,
}

/// A place that points at `name`.
struct Place {
    name: String,
    range: Range<usize>,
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
                && self.names.contains(&place.name)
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
        for error in errors.iter().filter(|e| is_missing(&e.message)) {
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
                    names.insert(place.name);
                }
            });
        }
        self.of(names)
    }

    /// These without those that `document` has after all, once one is put
    /// back. Nothing when it has none of them.
    pub(crate) fn without(&self, document: &PagedDocument) -> Option<Self> {
        if self.names.is_empty() {
            return None;
        }
        let introspector: &dyn Introspector = &**document.introspector();
        let cited: HashSet<_> = BibliographyElem::keys(introspector.track())
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        let mut names = self.names.clone();
        names.retain(|name| {
            let Some(label) = Label::new(PicoStr::intern(name)) else {
                return true;
            };
            !cited.contains(&label) && introspector.query(&Selector::Label(label)).is_empty()
        });
        self.of(names)
    }

    fn of(&self, names: BTreeSet<String>) -> Option<Self> {
        (names != self.names).then(|| Self {
            names,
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
                    None => (
                        format!(
                            "A reference points at “{}”, which is not in the document, so the pages say {UNKNOWN} there.",
                            place.name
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

/// Whether `message` is what Typst says of a name nothing has.
fn is_missing(message: &str) -> bool {
    (message.starts_with("label `<") && message.ends_with("` does not exist in the document"))
        || message == "the document does not contain a bibliography"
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
