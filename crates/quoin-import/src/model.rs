// SPDX-License-Identifier: AGPL-3.0-or-later
//! What every reader produces and the Typst writer takes: a document as
//! blocks and runs, with nothing in it about the format it came from.

/// A document read from another format.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Doc {
    /// The document's title, when it is kept apart from the headings.
    pub title: Option<Vec<Inline>>,
    pub authors: Vec<String>,
    /// As written: it is shown, never read as a date.
    pub date: Option<String>,
    /// A language tag such as `en-GB`.
    pub language: Option<String>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Heading {
        /// 1 to 6.
        level: u8,
        body: Vec<Inline>,
        /// What links in the document call this heading.
        label: Option<String>,
    },
    List {
        /// The first number of a numbered list, or `None` for bullets.
        start: Option<u64>,
        /// Set with space between the items.
        loose: bool,
        items: Vec<Vec<Block>>,
    },
    /// Terms and what each means.
    Terms(Vec<(Vec<Inline>, Vec<Block>)>),
    Quote(Vec<Block>),
    Code {
        language: Option<String>,
        text: String,
    },
    Table(Table),
    /// A picture on its own line, with a caption if it has one.
    Picture {
        picture: Picture,
        caption: Vec<Inline>,
    },
    /// An equation on its own line, already in Typst.
    Math(String),
    Rule,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Table {
    /// One for each column.
    pub align: Vec<Align>,
    pub header: Option<Vec<Vec<Inline>>>,
    pub rows: Vec<Vec<Vec<Inline>>>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    #[default]
    Auto,
    Left,
    Centre,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// Relative to the document folder.
    pub path: String,
    pub alt: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    /// Words in one of the marks.
    Marked(Mark, Vec<Inline>),
    Code(String),
    /// An equation in the line, already in Typst.
    Math(String),
    /// An equation on its own line in the middle of a paragraph.
    DisplayMath(String),
    Link {
        url: String,
        body: Vec<Inline>,
    },
    /// A link to a heading's label.
    Jump {
        label: String,
        body: Vec<Inline>,
    },
    /// A footnote where it is first marked. The name lets later marks
    /// point at the same note.
    Footnote {
        name: String,
        body: Vec<Block>,
    },
    FootnoteAgain(String),
    Picture(Picture),
    LineBreak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Strong,
    Emphasis,
    Underline,
    Strike,
    Highlight,
    Superscript,
    Subscript,
}

/// The words of `inlines` with the marks taken off.
pub fn plain(inlines: &[Inline]) -> String {
    let mut out = String::new();
    push_plain(inlines, &mut out);
    out
}

fn push_plain(inlines: &[Inline], out: &mut String) {
    for i in inlines {
        match i {
            Inline::Text(t) | Inline::Code(t) | Inline::Math(t) | Inline::DisplayMath(t) => {
                out.push_str(t)
            }
            Inline::Marked(_, body) | Inline::Link { body, .. } | Inline::Jump { body, .. } => {
                push_plain(body, out)
            }
            Inline::Picture(p) => out.push_str(&p.alt),
            Inline::LineBreak => out.push(' '),
            Inline::Footnote { .. } | Inline::FootnoteAgain(_) => {}
        }
    }
}
