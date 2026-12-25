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

    /// The list of works, with `title` over it or, if `titled`, Typst's own.
    pub(super) fn print_works(&mut self, title: Option<String>, titled: bool) {
        if self.body && !std::mem::replace(&mut self.works.printed, true) {
            let title = title
                .map(|t| self.runs(&t))
                .filter(|t| titled && !t.is_empty());
            let own = title.is_some();
            if let Some(body) = title {
                self.block(Block::Heading {
                    level: 1 + u8::from(!self.chapters),
                    body,
                    label: None,
                    unnumbered: true,
                });
            }
            self.block(Block::Bibliography {
                path: FILE.into(),
                style: String::new(),
                titled: titled && !own,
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
        if self.body {
            self.cited(name, before, detail, &keys);
        }
    }

    /// `\cites[p. 3]{one}[p. 5]{another}`, which has brackets around all.
    pub(super) fn cite_several(&mut self, name: &str) {
        self.input.take('*');
        // What goes before and after them all.
        let mut round = || (self.input.take('(')).then(|| self.input.up_to(")"));
        let (first, second) = (round(), round());
        let (before, mut after) = match second {
            Some(second) => (first, Some(second)),
            None => (None, first),
        };
        if let Some(before) = before.filter(|b| self.body && !b.trim().is_empty()) {
            let runs = self.runs(&before);
            runs.into_iter().for_each(|r| self.push(r));
            self.text(" ");
        }
        while matches!(self.input.peek(), Some('[' | '{')) {
            let first = self.input.option();
            let second = self.input.option();
            let (before, detail) = match second {
                Some(second) => (first, Some(second)),
                None => (None, first),
            };
            let keys = self.input.group();
            let last = !matches!(self.input.peek(), Some('[' | '{'));
            // What goes after them all is the last one's, or stands behind it.
            let own = detail.is_some();
            let detail = detail.or_else(|| after.take_if(|_| last));
            if self.body {
                self.cited(name, before, detail, &keys);
            }
            if let Some(after) = after.take_if(|a| last && own && !a.trim().is_empty())
                && self.body
            {
                self.text(" ");
                let runs = self.runs(&after);
                runs.into_iter().for_each(|r| self.push(r));
            }
        }
    }

    fn cited(&mut self, name: &str, before: Option<String>, detail: Option<String>, keys: &str) {
        let name = name.to_ascii_lowercase();
        let how = match name.as_str() {
            "citet" | "textcite" | "citealt" => Cited::Prose,
            "citeauthor" => Cited::OnlyAuthors,
            "citeyear" => Cited::OnlyYear,
            "citeyearpar" => Cited::Year,
            "fullcite" => Cited::Full,
            _ => Cited::Plain,
        };
        self.works.prose |= !matches!(how, Cited::Plain | Cited::Full)
            || matches!(name.as_str(), "citep" | "parencite");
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
                how,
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
