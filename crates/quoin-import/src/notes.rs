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
    AroundPage,
    OnlyOnPage,
    LinkBroken,
    TrackedChanges,
    Comments,
    HeadersFooters,
    OneLine,
    EveryPage,
    Endnotes,
    HiddenText,
    Drawings,
    Charts,
    SmartArt,
    Watermark,
    PageLine,
    TextBoxes,
    Boxes,
    Symbols,
    Fields,
    Sections,
    LongAcross,
    CommandsUnknown,
    FileMissing,
    ReferenceMissing,
    CitationMissing,
    BibliographyEntries,
    CitationStyle,
    WorksKept,
    WorkDetails,
    CodeRuns,
    TheoremNumbers,
    EquationNumbers,
    ListNumbers,
    ClauseNumbers,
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
                let names = match kind {
                    Kind::ReferenceMissing | Kind::CitationMissing => {
                        let quoted: Vec<String> = what.iter().map(|w| format!("“{w}”")).collect();
                        names(&quoted)
                    }
                    _ => names(what),
                };
                let one = what.len() == 1;
                match kind {
                    Kind::PictureMissing if one => format!("The picture {names} was not found. Its description or name is in its place."),
                    Kind::PictureMissing => format!("These pictures were not found: {names}. Their descriptions or names are in their places."),
                    Kind::PictureOnline => format!("Pictures on the web are not downloaded. There is a link instead for {names}."),
                    Kind::PictureUnreadable => format!("Quoin can show PNG, JPEG, GIF, SVG, WebP and PDF pictures, so {names} {} left out.", if one { "was" } else { "were" }),
                    Kind::MathsUnknown => format!("Some equations use commands Quoin does not know, which show as their names: {names}."),
                    Kind::HtmlAsText => "Some HTML was read as plain text, so its layout is gone.".into(),
                    Kind::AroundPage => "Only the page’s own words came across, not its menus or what else stands around them.".into(),
                    Kind::OnlyOnPage => format!("What only a web page can have was left out: {names}."),
                    Kind::LinkBroken => format!("Links to {names} go to places in the text that Quoin cannot link to, so only their words are kept."),
                    Kind::TrackedChanges => "The document has tracked changes. They are taken as accepted.".into(),
                    Kind::Comments => if one { "The words one comment was on are not in the document. It is with the others in Comments.".into() } else { format!("The words {} comments were on are not in the document. They are with the others in Comments.", what.len()) },
                    Kind::HeadersFooters => format!("The header and footer in Quoin are words, the same on every page. Left out: {names}."),
                    Kind::OneLine => format!("The words of the header or footer are now one after another: {names}. You can change them in Settings."),
                    Kind::EveryPage => "The header and footer are now on the first page too.".into(),
                    Kind::ListNumbers => "Some lists inside other lists counted in different ways at the same level, such as a, b and i, ii. They now all count like the first.".into(),
                    Kind::ClauseNumbers => "The lists in some clauses counted in another way, such as 1.1.1. They now count (a), then (i), so check any words that name one by its number.".into(),
                    Kind::Endnotes => "Endnotes became footnotes.".into(),
                    Kind::HiddenText => "Hidden text was left out.".into(),
                    Kind::Drawings => format!("Quoin cannot read drawings made in another program, so {names} {} left out. Save each as a picture and add it.", if one { "was" } else { "were" }),
                    Kind::Charts => "Charts are now Quoin's own, in Quoin's colours, with their numbers in the data folder. Pies and rings are bars.".into(),
                    Kind::SmartArt => "SmartArt is now a list of its words.".into(),
                    Kind::Watermark => format!("The watermark {names} was left out."),
                    Kind::PageLine => "A line round the page is round every page in Quoin, so one that was round only some of them was left out.".into(),
                    Kind::TextBoxes => "Text boxes now follow the paragraph they were beside.".into(),
                    Kind::Boxes => "Words that stood in a box of their own are now with the rest, without the box. Find anything can put a paragraph in one.".into(),
                    Kind::Symbols => "Some characters from symbol fonts have no match and show as □.".into(),
                    Kind::Fields => format!("Text that worked itself out ({names}) is kept as it last read, and no longer updates."),
                    Kind::Sections => "Sections with their own paper, margins or columns now share those of one section.".into(),
                    Kind::LongAcross => "What runs across all the columns has to fit on one page, so any table longer than that is now in one column.".into(),
                    Kind::CommandsUnknown => format!("Quoin does not know {names}, so only the words in {} came across.", if one { "it" } else { "them" }),
                    Kind::FileMissing if one => format!("The file {names} was not found beside the document."),
                    Kind::FileMissing => format!("These files were not found beside the document: {names}."),
                    Kind::ReferenceMissing => format!("Nothing in the document is labelled {names}, so references there show as ??."),
                    Kind::CodeRuns => "The code in the document is there as words. Quoin does not run it, so what it prints or draws is not there: to have that, render it to Word first and import that file.".into(),
                    Kind::CitationMissing => format!("No bibliography has {names}, so {} in square brackets.", if one { "its key is" } else { "their keys are" }),
                    Kind::BibliographyEntries => format!("Some bibliography entries could not be read: {names}."),
                    Kind::CitationStyle => format!("Quoin does not have the citation style {names}, so citations read as in the nearest it has. You can choose another under Citation."),
                    Kind::WorksKept => "Some works in the list of references say too little of themselves to be read. So the old list is still there as words, and Quoin's own is at the end. Take out what is there twice.".into(),
                    Kind::WorkDetails => format!("Some of what was said of the works cited could not be read and is left out: {names}."),
                    Kind::TheoremNumbers => "Theorems and the like are numbered as written, so their numbers do not change when you add one.".into(),
                    Kind::EquationNumbers => "Equations with a number on each line now have one number.".into(),
                }
            })
            .collect()
    }
}

fn names(what: &[String]) -> String {
    let short = |s: &String| -> String {
        if s.chars().count() > 60 {
            let end = if s.ends_with('”') { "…”" } else { "…" };
            format!("{}{end}", s.chars().take(59).collect::<String>().trim_end())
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
