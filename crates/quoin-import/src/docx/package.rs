// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts of a Word file, and what each refers to.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use roxmltree::Document;
use zip::ZipArchive;

use crate::xml::{attr, elements};

/// The most one XML part may unpack to, so a small file cannot fill the
/// memory.
pub(super) const MAX_PART_BYTES: u64 = 150 * 1024 * 1024;

pub(super) struct Package {
    pub(super) zip: ZipArchive<Cursor<Vec<u8>>>,
}

#[derive(Debug, Clone)]
pub(super) struct Relation {
    /// The last part of its type, such as `image`.
    pub(super) kind: String,
    /// A part of the package, or an address when `external`.
    pub(super) target: String,
    pub(super) external: bool,
}

impl Package {
    pub(super) fn bytes(&mut self, name: &str, most: u64) -> Option<Vec<u8>> {
        // Names in the package differ in case from their mentions now and then.
        let name = match self.zip.index_for_name(name) {
            Some(_) => name.to_string(),
            None => self
                .zip
                .file_names()
                .filter_map(Result::ok)
                .find(|n| n.eq_ignore_ascii_case(name))?
                .into_owned(),
        };
        let file = self.zip.by_name(&name).ok()?;
        let mut out = Vec::new();
        file.take(most + 1).read_to_end(&mut out).ok()?;
        (out.len() as u64 <= most).then_some(out)
    }

    pub(super) fn part(&mut self, name: &str) -> Option<String> {
        crate::text(self.bytes(name, MAX_PART_BYTES)?).ok()
    }

    /// What a part refers to, by id. The package's own are those of "".
    pub(super) fn relations(&mut self, part: &str) -> HashMap<String, Relation> {
        let (folder, file) = part.rsplit_once('/').unwrap_or(("", part));
        let slash = if folder.is_empty() { "" } else { "/" };
        let Some(text) = self.part(&format!("{folder}{slash}_rels/{file}.rels")) else {
            return HashMap::new();
        };
        let Ok(tree) = Document::parse(&text) else {
            return HashMap::new();
        };
        elements(tree.root_element())
            .filter_map(|r| {
                let external = attr(r, "TargetMode") == Some("External");
                let target = attr(r, "Target")?;
                let target = if external {
                    target.to_string()
                } else {
                    resolve(folder, target)
                };
                let kind = attr(r, "Type")?.rsplit('/').next()?.to_string();
                Some((
                    attr(r, "Id")?.to_string(),
                    Relation {
                        kind,
                        target,
                        external,
                    },
                ))
            })
            .collect()
    }
}

/// A part's name from how another part in `folder` mentions it.
pub(super) fn resolve(folder: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        folder.split('/').filter(|p| !p.is_empty()).collect()
    };
    for p in target.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}
