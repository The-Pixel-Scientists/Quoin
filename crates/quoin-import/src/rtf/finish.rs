// SPDX-License-Identifier: AGPL-3.0-or-later
//! What happens at the end of a group, and of the file.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::look::{Known, Para, Run, Style};
use super::story::{Bit, Piece, written};
use super::{Began, Comment, Reader, Said, State, To};
use crate::odt::write::{escaped, field, whole};

/// Comments that the file has no number for count from here.
const UNNUMBERED: usize = 1_000_000;

impl Reader {
    /// Ends the group that began `began`, and whose state was `state`.
    pub(super) fn finish(&mut self, began: Began, state: State) {
        match began {
            Began::Style if state.to == To::Styles => {
                let (n, mut style) = std::mem::take(&mut self.style);
                style.name = style.name.trim_end_matches([';', ' ']).trim().to_owned();
                style.run = state.run;
                style.para = Para {
                    in_table: false,
                    depth: 0,
                    ..state.para
                };
                if !style.name.is_empty() {
                    self.known.styles.insert(n, style);
                }
            }
            Began::Instruction => {
                let instruction = self.fields.last().cloned().unwrap_or_default();
                self.beside(format!(
                    "<w:r><w:instrText xml:space=\"preserve\">{}</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>",
                    escaped(&instruction)
                ));
            }
            Began::Field => {
                self.fields.pop();
                self.beside("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>".into());
            }
            Began::Say(said) => {
                let words = std::mem::take(&mut self.said);
                self.end_words(said, &words);
            }
            Began::Note => {
                let pieces = self.end_story(&state.para);
                let end = self.at_end.pop().unwrap_or(false);
                let notes = &mut self.notes[usize::from(end)];
                notes.push(pieces);
                let (n, kind) = (notes.len(), if end { "endnote" } else { "footnote" });
                self.inside(format!("<w:{kind}Reference w:id=\"{n}\"/>"));
            }
            Began::Edge(kind, which) => {
                let pieces = self.end_story(&state.para);
                let name = format!("edge{}.xml", self.edges.len() + 1);
                let id = self.parts.refer(kind, name.clone(), false);
                let _ = write!(
                    self.pages.edges_here,
                    "<w:{kind}Reference w:type=\"{which}\" r:id=\"{id}\"/>"
                );
                let root = if kind == "header" { "hdr" } else { "ftr" };
                self.edges.push((root, name, pieces));
            }
            Began::Comment => {
                self.comment.pieces = self.end_story(&state.para);
                let mut comment = std::mem::take(&mut self.comment);
                if comment.id < 0 {
                    let next = UNNUMBERED + self.comments.len();
                    comment.id = i32::try_from(next).unwrap_or(i32::MAX);
                }
                self.inside(format!("<w:commentReference w:id=\"{}\"/>", comment.id));
                self.comments.push(comment);
            }
            Began::Picture => {
                let in_shape = self.to() == To::Say(Said::Value);
                self.end_picture(in_shape);
            }
            Began::Shape => self.end_shape(),
            Began::ShapeText => {
                let text = self.end_story(&state.para);
                if let Some(shape) = self.shapes.last_mut() {
                    shape.text = Some(text);
                }
            }
            Began::Numbered => self.state().numbered = state.numbered,
            Began::Level => self.level(|level| {
                (level.left, level.first) = (state.para.left, state.para.first);
                level.font = Some(state.run.font);
            }),
            Began::List => {
                let (id, levels) = std::mem::take(&mut self.list);
                self.lists.by_id.insert(id, levels);
            }
            Began::ListName => {
                let named = std::mem::take(&mut self.named);
                self.lists
                    .named
                    .insert(named.name, (named.list, named.starts));
            }
            Began::Element => self.end_element(),
            Began::Maths => self.end_equation(),
            Began::Styles | Began::Style | Began::Other => {}
        }
    }

    fn end_words(&mut self, said: Said, words: &str) {
        let mark = |name: &str, kind: &str| {
            let name = escaped(name.trim());
            format!("<w:bookmark{kind} w:id=\"{name}\" w:name=\"{name}\"/>")
        };
        let number = words.trim().parse::<i32>().ok();
        match said {
            Said::Title => self.title = words.trim().to_owned(),
            Said::Author => self.author = words.trim().to_owned(),
            Said::BookmarkStart => self.beside(mark(words, "Start")),
            Said::BookmarkEnd => self.beside(mark(words, "End")),
            Said::IndexEntry => {
                let words = words.trim().replace('"', "");
                if !words.is_empty() {
                    self.beside(field(&format!("XE \"{words}\""), ""));
                }
            }
            Said::LevelShape => self.level(|level| {
                // How long it is comes first, and then its letters, where the
                // lowest stand for the numbers of levels.
                let shape = words.strip_suffix(';').unwrap_or(words);
                for c in shape.chars().skip(1) {
                    match u32::from(c) {
                        n @ 0..=8 => {
                            let _ = write!(level.shape, "%{}", n + 1);
                        }
                        _ => level.shape.push(c),
                    }
                }
            }),
            Said::Before | Said::After => {
                if let Some(numbered) = &mut self.state().numbered {
                    match said {
                        Said::Before => numbered.before = words.to_owned(),
                        _ => numbered.after = words.to_owned(),
                    }
                }
            }
            Said::Shown => self.shown = Some(words.to_owned()),
            Said::Name => {
                if let Some(shape) = self.shapes.last_mut() {
                    words.trim().clone_into(&mut shape.name);
                }
                if let Some(picture) = &mut self.picture {
                    words.trim().clone_into(&mut picture.name);
                }
            }
            Said::Value => {
                let words = words.trim().to_owned();
                // Those of a picture stand in it.
                if let Some(picture) = &mut self.picture {
                    let name = std::mem::take(&mut picture.name);
                    picture.values.insert(name, words);
                } else if let Some(shape) = self.shapes.last_mut() {
                    let name = std::mem::take(&mut shape.name);
                    shape.values.insert(name, words);
                }
            }
            Said::Reviewer => words.trim().clone_into(&mut self.comment.author),
            Said::CommentRef => self.comment.id = number.unwrap_or(-1),
            Said::CommentDate => self.comment.date = number.map(date).unwrap_or_default(),
            Said::CommentStart | Said::CommentEnd => {
                let end = match said {
                    Said::CommentStart => "Start",
                    _ => "End",
                };
                if let Some(n) = number {
                    self.beside(format!("<w:commentRange{end} w:id=\"{n}\"/>"));
                }
            }
        }
    }

    pub(super) fn end_section(&mut self) {
        if self.to() != To::Text || self.stories.len() > 1 {
            return;
        }
        let para = self.paragraph();
        let written = self.pages.written();
        self.pages.edges_here.clear();
        self.story().end_section(&para, written);
    }

    /// The whole file, as a Word file.
    pub(super) fn done(mut self) -> Result<Vec<u8>, String> {
        self.flush();
        // What a file that stops short had open.
        while self.stories.len() > 1 {
            self.stories.pop();
        }
        let body = self.end_story(&Para::default());
        self.known.set_in = self.lists.set_in();
        if !self.known.styles.contains_key(&0) {
            let usual = usual(&body, &self.known.plain);
            self.known.styles.insert(0, usual);
        }
        let known = &self.known;
        let text = |pieces: &[Piece]| {
            let mut out = String::new();
            written(pieces, known, &mut out);
            out
        };
        let mut inside = String::from("<w:body>");
        if self.tracked {
            // The reader says that it left what was taken out.
            inside += "<w:del/>";
        }
        inside += &text(&body);
        inside += &self.pages.written();
        inside += "</w:body>";

        let mut parts = self.parts;
        for (root, name, pieces) in &self.edges {
            let kind = if *root == "hdr" { "header" } else { "footer" };
            parts.part(kind, name, root, &text(pieces));
        }
        for (kind, notes) in ["footnote", "endnote"].into_iter().zip(&self.notes) {
            let mut all = String::new();
            for (n, note) in (1..).zip(notes) {
                let _ = write!(all, "<w:{kind} w:id=\"{n}\">{}</w:{kind}>", text(note));
            }
            if !notes.is_empty() {
                let (kind, name) = match kind {
                    "footnote" => ("footnotes", "footnotes.xml"),
                    _ => ("endnotes", "endnotes.xml"),
                };
                parts.part(kind, name, kind, &all);
            }
        }
        let mut comments = String::new();
        for Comment {
            id,
            author,
            date,
            pieces,
        } in &self.comments
        {
            let author = escaped(author);
            let date = match date.as_str() {
                "" => String::new(),
                date => format!(" w:date=\"{date}\""),
            };
            let _ = write!(
                comments,
                "<w:comment w:id=\"{id}\" w:author=\"{author}\"{date}>{}</w:comment>",
                text(pieces)
            );
        }
        if !comments.is_empty() {
            parts.part("comments", "comments.xml", "comments", &comments);
        }
        parts.part("styles", "styles.xml", "styles", &styles(known));
        let lists = self.lists.written(known);
        parts.part("numbering", "numbering.xml", "numbering", &lists);
        let mut settings = String::new();
        if self.faces {
            settings += "<w:evenAndOddHeaders/>";
        }
        if self.hyphens && !self.whole_words {
            settings += "<w:autoHyphenation/>";
        }
        parts.part("settings", "settings.xml", "settings", &settings);
        let core = format!(
            "<w:title>{}</w:title><w:creator>{}</w:creator>",
            escaped(&self.title),
            escaped(&self.author)
        );
        parts
            .packed(&whole("document", &inside), &whole("core", &core))
            .map_err(|e| e.to_string())
    }
}

/// A date as Word packs it, as others write it.
fn date(packed: i32) -> String {
    let part = |from: u32, long: u32| packed.cast_unsigned() >> from & ((1 << long) - 1);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:00Z",
        1900 + part(20, 9),
        part(16, 4),
        part(11, 5),
        part(6, 5),
        part(0, 6)
    )
}

fn styles(known: &Known) -> String {
    // Those that nothing is said of have none of the looks there are.
    let none = Run {
        font: -1,
        language: -1,
        ..Run::default()
    };
    let mut out = format!(
        "<w:docDefaults><w:rPrDefault><w:rPr>{}</w:rPr></w:rPrDefault></w:docDefaults>",
        known.plain.written(&none, known)
    );
    let mut all: Vec<_> = known.styles.iter().collect();
    all.sort_unstable_by_key(|(n, _)| **n);
    for (n, style) in all {
        let (kind, id) = if style.of_words {
            ("character", 'c')
        } else {
            ("paragraph", 's')
        };
        let usual = if *n == 0 { " w:default=\"1\"" } else { "" };
        let name = escaped(&style.name);
        let _ = write!(
            out,
            "<w:style w:type=\"{kind}\" w:styleId=\"{id}{n}\"{usual}><w:name w:val=\"{name}\"/>"
        );
        let same = |s: &&Style| s.of_words == style.of_words;
        let under = |of: Option<i32>| {
            let of = of.filter(|o| o != n)?;
            known.styles.get(&of).filter(same).map(|s| (of, s))
        };
        let base = under(style.based_on);
        if let Some((of, _)) = base {
            let _ = write!(out, "<w:basedOn w:val=\"{id}{of}\"/>");
        }
        if let Some((of, _)) = under(style.next) {
            let _ = write!(out, "<w:next w:val=\"{id}{of}\"/>");
        }
        let (run, para) = match base {
            Some((_, s)) => (s.run.clone(), s.para.clone()),
            None => (known.plain.clone(), Para::default()),
        };
        let own = Run {
            style: None,
            ..style.run.clone()
        };
        let _ = write!(
            out,
            "<w:pPr>{}</w:pPr><w:rPr>{}</w:rPr></w:style>",
            style.para.written(&para, known),
            own.written(&run, known)
        );
    }
    out
}

/// The style for the text of a file that has none: how most of it looks.
fn usual(body: &[Piece], plain: &Run) -> Style {
    let mut runs: HashMap<(i32, i32), usize> = HashMap::new();
    let mut paras: HashMap<(i32, i32, i32, bool), usize> = HashMap::new();
    for piece in body {
        let Piece::Paragraph { look, bits, .. } = piece else {
            continue;
        };
        let mut long = 0;
        for bit in bits {
            if let Bit::Words(run, words) = bit {
                *runs.entry((run.font, run.size)).or_default() += words.len();
                long += words.len();
            }
        }
        let apart = (look.before, look.after, look.line, look.in_lines);
        *paras.entry(apart).or_default() += long;
    }
    let mut style = Style {
        name: "Normal".into(),
        run: plain.clone(),
        ..Style::default()
    };
    // The lower one of two that are as common, so that it is always the same.
    if let Some((most, _)) = runs
        .into_iter()
        .max_by_key(|(k, n)| (*n, std::cmp::Reverse(*k)))
    {
        (style.run.font, style.run.size) = most;
    }
    if let Some((most, _)) = paras
        .into_iter()
        .max_by_key(|(k, n)| (*n, std::cmp::Reverse(*k)))
    {
        let para = &mut style.para;
        (para.before, para.after, para.line, para.in_lines) = most;
    }
    style
}
