// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pieces of a Word file, and the file that they make.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use zip::write::SimpleFileOptions;

use super::look::Look;

/// `text` as it stands in XML, without what can't.
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\t' | '\n' | '\r' => out.push(c),
            '\u{fffe}' | '\u{ffff}' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn twips(points: f64) -> i64 {
    (points * 20.0).round() as i64
}

/// `points` as drawings are measured.
pub(crate) fn emu(points: f64) -> i64 {
    (points * 12_700.0).round() as i64
}

/// Word's `<w:t>` with `words` in it.
pub(crate) fn text(words: &str) -> String {
    format!("<w:t xml:space=\"preserve\">{}</w:t>", escaped(words))
}

/// `inside` as a run that looks like `look`, in the style `style`.
pub(crate) fn run(look: &Look, style: Option<&str>, inside: &str) -> String {
    let style = style.map(|s| format!("<w:rStyle w:val=\"{}\"/>", escaped(s)));
    let look: String = look.values().map(String::as_str).collect();
    let style = style.unwrap_or_default();
    format!("<w:r><w:rPr>{style}{look}</w:rPr>{inside}</w:r>")
}

/// A field that `instruction` works out, with the `runs` that it shows now.
pub(crate) fn field(instruction: &str, runs: &str) -> String {
    let part = |kind: &str| format!("<w:r><w:fldChar w:fldCharType=\"{kind}\"/></w:r>");
    format!(
        "{}<w:r><w:instrText xml:space=\"preserve\"> {} </w:instrText></w:r>{}{runs}{}",
        part("begin"),
        escaped(instruction),
        part("separate"),
        part("end")
    )
}

/// A paragraph with the settings `look`, in the style `style`.
pub(crate) fn paragraph(style: &str, look: &Look, runs: &str) -> String {
    let look: String = look.values().map(String::as_str).collect();
    let style = escaped(style);
    format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/>{look}</w:pPr>{runs}</w:p>")
}

/// What a part of the file refers to.
struct Relation {
    kind: &'static str,
    target: String,
    external: bool,
}

/// The parts of a Word file, as they are made.
#[derive(Default)]
pub(crate) struct Parts {
    /// The same for each part, so that any may use any.
    relations: Vec<Relation>,
    files: Vec<(String, Vec<u8>)>,
}

impl Parts {
    /// The id for what is at `target`.
    pub(crate) fn refer(&mut self, kind: &'static str, target: String, external: bool) -> String {
        let same = |r: &Relation| r.kind == kind && r.target == target;
        let at = self.relations.iter().position(same).unwrap_or_else(|| {
            self.relations.push(Relation {
                kind,
                target,
                external,
            });
            self.relations.len() - 1
        });
        format!("rId{}", at + 1)
    }

    /// Adds a file, and gives the id for it.
    pub(crate) fn add(&mut self, kind: &'static str, name: &str, bytes: Vec<u8>) -> String {
        if !self.files.iter().any(|(n, _)| n == name) {
            self.files.push((name.to_owned(), bytes));
        }
        self.refer(kind, name.to_owned(), false)
    }

    /// How many files there are.
    pub(crate) fn count(&self) -> usize {
        self.files.len()
    }

    /// Adds the XML `inside` as the part `name`, whose root is `root`.
    pub(crate) fn part(
        &mut self,
        kind: &'static str,
        name: &str,
        root: &str,
        inside: &str,
    ) -> String {
        self.add(kind, name, whole(root, inside).into_bytes())
    }

    /// The Word file, with `document` as its main part and `core` as what is
    /// known about it.
    pub(crate) fn packed(self, document: &str, core: &str) -> std::io::Result<Vec<u8>> {
        let mut relations = String::from("<Relationships>");
        for (n, r) in self.relations.iter().enumerate() {
            let mode = if r.external {
                " TargetMode=\"External\""
            } else {
                ""
            };
            let _ = write!(
                relations,
                "<Relationship Id=\"rId{}\" Type=\"w/{}\" Target=\"{}\"{mode}/>",
                n + 1,
                r.kind,
                escaped(&r.target)
            );
        }
        relations += "</Relationships>";
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let mut put = |name: &str, bytes: &[u8]| -> std::io::Result<()> {
            zip.start_file(name, SimpleFileOptions::default())?;
            zip.write_all(bytes)
        };
        let main = "<Relationships><Relationship Id=\"rId1\" Type=\"w/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
        put("_rels/.rels", main.as_bytes())?;
        put("word/document.xml", document.as_bytes())?;
        put("word/_rels/document.xml.rels", relations.as_bytes())?;
        put("docProps/core.xml", core.as_bytes())?;
        for (name, bytes) in &self.files {
            put(&format!("word/{name}"), bytes)?;
            if name.ends_with(".xml") {
                put(&format!("word/_rels/{name}.rels"), relations.as_bytes())?;
            }
        }
        Ok(zip.finish()?.into_inner())
    }
}

/// `inside` as a whole part. The reader goes by names without their prefixes,
/// so one address does for them all.
pub(crate) fn whole(root: &str, inside: &str) -> String {
    let names = ["w", "wp", "a", "pic", "m", "v", "r"].map(|p| format!(" xmlns:{p}=\"w\""));
    format!("<w:{root}{}>{inside}</w:{root}>", names.concat())
}
