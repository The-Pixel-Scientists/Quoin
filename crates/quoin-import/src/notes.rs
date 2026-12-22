// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an import could not bring across, said once for each kind of
//! thing however often it came up.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    PictureMissing,
    PictureOnline,
    PictureUnreadable,
    MathsUnknown,
    HtmlAsText,
    LinkBroken,
}

#[derive(Debug, Default)]
pub struct Notes {
    found: BTreeMap<Kind, Vec<String>>,
}

/// How many names a sentence lists before it only counts the rest.
const NAMED: usize = 3;

impl Notes {
    pub fn add(&mut self, kind: Kind, what: impl Into<String>) {
        let what = what.into();
        let list = self.found.entry(kind).or_default();
        if !list.contains(&what) {
            list.push(what);
        }
    }

    /// One sentence or two for each kind, in the words the person reads.
    pub fn sentences(&self) -> Vec<String> {
        self.found
            .iter()
            .map(|(kind, what)| {
                let names = names(what);
                let one = what.len() == 1;
                match kind {
                    Kind::PictureMissing if one => format!("The picture {names} was not found. Its description is in its place."),
                    Kind::PictureMissing => format!("These pictures were not found: {names}. Their descriptions are in their places."),
                    Kind::PictureOnline => format!("Pictures on the web are not downloaded. There is a link instead for {names}."),
                    Kind::PictureUnreadable => format!("Quoin can show PNG, JPEG, GIF, SVG, WebP and PDF pictures, so {names} {} left out.", if one { "was" } else { "were" }),
                    Kind::MathsUnknown => format!("Some equations use commands Quoin does not know, which show as their names: {names}."),
                    Kind::HtmlAsText => "Some HTML was read as plain text, so its layout is gone.".into(),
                    Kind::LinkBroken => format!("Links to {names} lead nowhere in the document, so only their words are kept."),
                }
            })
            .collect()
    }
}

fn names(what: &[String]) -> String {
    let short = |s: &String| -> String {
        if s.chars().count() > 60 {
            format!("{}…", s.chars().take(59).collect::<String>())
        } else {
            s.clone()
        }
    };
    let shown: Vec<String> = what.iter().take(NAMED).map(short).collect();
    let more = what.len().saturating_sub(NAMED);
    match (shown.as_slice(), more) {
        ([one], 0) => one.clone(),
        (many, 0) => {
            let (last, first) = many.split_last().expect("at least two");
            format!("{} and {last}", first.join(", "))
        }
        (many, n) => format!("{} and {n} more", many.join(", ")),
    }
}
