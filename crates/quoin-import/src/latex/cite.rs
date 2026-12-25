// SPDX-License-Identifier: AGPL-3.0-or-later
//! Citations, and the BibTeX files behind them.

use super::source::Input;
use super::{Block, Cited, Form, Inline, Kind, Reader};
use crate::works::FILE;

impl Reader<'_> {
    pub(super) fn add_works(&mut self, file: &str) {
        let file = file.trim();
        match self.files.read(file, "bib") {
            Some(text) => self.works.add(&text, self.notes),
            None => self.notes.add(Kind::FileMissing, file),
        }
    }

    pub(super) fn print_works(&mut self) {
        if self.body && !std::mem::replace(&mut self.works.printed, true) {
            self.block(Block::Bibliography {
                path: FILE.into(),
                style: String::new(),
                titled: true,
                full: false,
            });
        }
    }

    pub(super) fn cite(&mut self, name: &str) {
        self.input.take('*');
        let first = self.input.option();
        let second = self.input.option();
        // `[see][p. 3]{key}`, or `[p. 3]{key}` alone.
        let (before, detail) = match second {
            Some(second) => (first, Some(second)),
            None => (None, first),
        };
        let keys = self.input.group();
        if !self.body {
            return;
        }
        let name = name.to_ascii_lowercase();
        let prose = matches!(
            name.as_str(),
            "citet" | "textcite" | "citeauthor" | "citealt"
        );
        self.works.prose |= prose || matches!(name.as_str(), "citep" | "parencite");
        if let Some(before) = before.filter(|b| !b.trim().is_empty()) {
            let runs = self.runs(&before);
            runs.into_iter().for_each(|r| self.push(r));
            self.text(" ");
        }
        let detail = detail.map(|d| self.runs(&d)).unwrap_or_default();
        let keys: Vec<&str> = keys
            .split(',')
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .collect();
        for (i, key) in keys.iter().enumerate() {
            let last = i + 1 == keys.len();
            self.push(Inline::Cite {
                key: (*key).into(),
                how: if prose { Cited::Prose } else { Cited::Plain },
                detail: if last { detail.clone() } else { Vec::new() },
            });
        }
    }

    /// A bibliography written out by hand: a numbered list.
    pub(super) fn written_works(&mut self, text: &str) {
        let mut items = Vec::new();
        for part in text.split("\\bibitem").skip(1) {
            let mut input = Input::new(part);
            input.option();
            let key = input.group();
            let rest = &part[part.len() - input.left()..];
            self.works
                .written
                .insert(key.trim().into(), items.len() + 1);
            let blocks = self.blocks(&rest.replace("\\newblock", " "));
            items.push(blocks);
        }
        if items.is_empty() {
            return;
        }
        self.input.push("\\par ");
        self.block(Block::Paragraph(vec![Inline::Marked(
            super::Mark::Strong,
            vec![Inline::Text("References".into())],
        )]));
        self.block(Block::List {
            start: Some(1),
            form: Form::default(),
            loose: false,
            items,
        });
    }
}
