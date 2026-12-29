//! A copy of the document for each row of a data file: one letter for each
//! person, one certificate for each name.
//!
//! The document asks for its row with `data-each`, which reads
//! `sys.inputs.row`. So a copy is the document compiled with another input,
//! here or by any other Typst.

use std::path::{Component, Path};
use std::sync::Arc;

use serde_json::Value;
use typst::diag::EcoVec;
use typst::layout::{Frame, FrameItem};
use typst::model::Destination;
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, comemo};
use typst_kit::datetime::Time;
use typst_layout::PagedDocument;

use crate::data::{as_table, csv_rows, is_json};
use crate::smaller::Smaller;
use crate::{
    Compiler, Diagnostic, ExportWorld, Libraries, QuoinWorld, files_of, inputs, pdf_options,
};

/// The names and rows of the table at `at` in the data file `file` of the
/// folder `root`, all of them and as written.
pub fn rows(
    root: &Path,
    file: &str,
    at: &[String],
) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    // The document says which file, and it may be someone else's. A path from
    // the top on Windows would even take the place of the folder.
    let path = Path::new(file);
    if !(path.components()).all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(format!("{file} is not in the document’s folder."));
    }
    let text = crate::read_text(root, file).map_err(|_| format!("{file} could not be read."))?;
    if !is_json(file) {
        return csv_rows(file, &text);
    }
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{file} has a mistake on line {}.", e.line()))?;
    let place = at.iter().try_fold(&value, |v, step| match v {
        Value::Object(o) => o.get(step),
        // Items count from 1, as rows do.
        Value::Array(items) => items.get(step.parse::<usize>().ok()?.checked_sub(1)?),
        _ => None,
    });
    place
        .and_then(as_table)
        .ok_or_else(|| format!("{file} has no table there now."))
}

impl Compiler {
    /// Has the pages, and what is exported on its own, be the copy for row
    /// `row`, from 1.
    pub fn show_row(&mut self, row: usize) {
        self.world.libraries = Arc::new(Libraries::new(Some(row)));
        self.row = row;
        self.changes += 1;
    }

    /// The row whose copy the pages show, from 1.
    pub fn shown_row(&self) -> usize {
        self.row
    }

    /// The document in the folder `root` as it is now, for a long export to
    /// work on while this one is written in.
    pub fn as_it_is(&self, root: &Path) -> Self {
        Self {
            world: QuoinWorld {
                main: self.world.main,
                libraries: Arc::new(Libraries::new(None)),
                fonts: self.world.fonts.clone(),
                own_fonts: self.world.own_fonts,
                files: files_of(root),
                overlay: self.world.overlay.clone(),
                kept: std::collections::HashMap::new(),
                nowhere: self.world.nowhere.clone(),
                smaller: Smaller::default(),
                lighter: self.world.lighter.clone(),
                as_named: self.world.as_named.clone(),
                time: Arc::new(Time::system()),
            },
            last: None,
            row: 1,
            changes: 0,
            set: None,
        }
    }

    /// The copy for row `row`, from 1.
    fn copy(&self, row: usize) -> Result<PagedDocument, Vec<Diagnostic>> {
        let library = Library::builder()
            .with_inputs(inputs(None, Some(row)))
            .build();
        let library = LazyHash::new(library);
        let world = ExportWorld {
            document: &self.world,
            library: &library,
            marked: None,
            styles: None,
            read: None,
        };
        let made = typst::compile::<PagedDocument>(&world).output;
        // What was kept to make one copy sooner is of little use to the next.
        comemo::evict(3);
        made.map_err(|e| e.iter().map(|d| self.world.diagnostic(d)).collect())
    }

    /// The copy for row `row`, from 1, as a tagged PDF.
    pub fn copy_pdf(&self, row: usize) -> Result<Vec<u8>, Vec<Diagnostic>> {
        let document = self.copy(row)?;
        typst_pdf::pdf(&document, &pdf_options())
            .map_err(|e| e.iter().map(|d| self.world.diagnostic(d)).collect())
    }

    /// The copies for rows 1 to `count`, one after another in one PDF, to
    /// print. It has no tags: those of two copies would be taken for one
    /// another's. An error comes with the row it is in. With `labels` they go
    /// several on a sheet, from that label of the first one, counted from 1.
    pub fn copies_pdf(
        &self,
        count: usize,
        labels: Option<usize>,
    ) -> Result<Vec<u8>, (usize, Vec<Diagnostic>)> {
        let mut pages = EcoVec::new();
        let mut info = None;
        for row in 1..=count {
            let mut document = self.copy(row).map_err(|e| (row, e))?;
            let before = pages.len();
            for page in document.pages() {
                let mut page = page.clone();
                stand_alone(&mut page.frame, &document, before);
                pages.push(page);
            }
            info.get_or_insert_with(|| document.info_mut().clone());
        }
        let info = info.unwrap_or_default();
        if let Some(first) = labels {
            return (self.labels(&pages, info, first, false)).map_err(|e| (1, e));
        }
        let document = PagedDocument::new(pages, info);
        let options = typst_pdf::PdfOptions {
            tagged: false,
            ..pdf_options()
        };
        typst_pdf::pdf(&document, &options)
            .map_err(|e| (1, e.iter().map(|d| self.world.diagnostic(d)).collect()))
    }
}

/// Makes `frame`, from a page of `document`, need nothing but itself once
/// that has `before` pages of others in front: its links go to a place on a
/// page, and nothing can be looked up by where it was.
fn stand_alone(frame: &mut Frame, document: &PagedDocument, before: usize) {
    frame.retain(|item| {
        match item {
            FrameItem::Group(group) => {
                group.parent = None;
                stand_alone(&mut group.frame, document, before);
            }
            FrameItem::Link(to, _) => {
                let place = match to {
                    Destination::Url(_) => return true,
                    Destination::Position(place) => Some(*place),
                    Destination::Location(place) => document.introspector().position(*place),
                };
                let Some(mut place) = place else { return false };
                place.page = place.page.saturating_add(before);
                *to = Destination::Position(place);
            }
            FrameItem::Tag(_) => return false,
            _ => {}
        }
        true
    });
}
