// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads LibreOffice's own documents, `.odt` (issue #565).
//!
//! The two kinds of file say much the same things in different words. So one
//! of these is made into the parts of a Word file, in memory, and
//! [`crate::docx`] reads that: whatever it finds in a Word file, it finds in
//! these too.

mod body;
mod chart;
mod inline;
mod lists;
mod look;
mod maths;

pub(crate) use maths::formula;
mod pages;
mod table;
pub(crate) mod write;

use std::collections::HashMap;
use std::io::{Cursor, Read};

use roxmltree::{Document, ParsingOptions};
use zip::ZipArchive;

use crate::xml::{attr, child, elements, words};
use body::{Body, Shared, written_styles};
use look::{StyleNode, Styles, first_font, styles_in};
use pages::{Section, masters, paper};
use write::{escaped, whole};

/// The most that one part may unpack to, and that all of them may, so a small
/// file cannot fill the memory.
const MOST_IN_PART: u64 = 150 * 1024 * 1024;
const MOST_IN_ALL: usize = 600 * 1024 * 1024;

const NOT_ONE: &str = "That file is not a LibreOffice document (.odt), or it is damaged. Open it in LibreOffice, save it again, and import that.";
const LOCKED: &str = "That document has a password. Open it in LibreOffice, save it without the password, and import it again.";

/// The OpenDocument file in `bytes`, as a Word file.
pub(crate) fn as_word(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| NOT_ONE)?;
    let mut part = |name: &str| {
        let bytes = unpacked(&mut zip, name)?;
        crate::text(bytes).ok()
    };
    if part("META-INF/manifest.xml").is_some_and(|m| m.contains("encryption-data")) {
        return Err(LOCKED.into());
    }
    let content = part("content.xml").ok_or(NOT_ONE)?;
    let style_part = part("styles.xml").unwrap_or_else(|| "<none/>".into());
    let meta = part("meta.xml").unwrap_or_else(|| "<none/>".into());
    let own = part("settings.xml").unwrap_or_default();
    let read = |text| {
        let options = ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        Document::parse_with_options(text, options).map_err(|_| NOT_ONE)
    };
    let (content, style_part) = (read(&content)?, read(&style_part)?);
    let core = read(&meta).map(|m| core(&m)).unwrap_or_default();
    let mut shared = Shared {
        files: pictures_in(&mut zip),
        ..Shared::default()
    };

    let (root, style_root) = (content.root_element(), style_part.root_element());
    let text = child(root, "body")
        .and_then(|b| child(b, "text"))
        .ok_or(NOT_ONE)?;
    let office = child(style_root, "styles");
    let styles = Styles {
        named: styles_in(office),
        made: styles_in(child(root, "automatic-styles")),
        fonts: fonts(&[root, style_root]),
        tabs_from_words: !settings_say(&own, "TabsRelativeToIndent", "false"),
    };
    let edges_made = styles_in(child(style_root, "automatic-styles"));
    let pages = child(style_root, "master-styles");
    let (masters, both_sides) = masters(pages, &styles, &edges_made, &mut shared);
    let written = office
        .map(|o| written_styles(&styles, o))
        .unwrap_or_default();
    // The first of them is what the pages are where nothing says so.
    let kinds: Vec<StyleNode> = pages.into_iter().flat_map(elements).collect();
    let kind = |name: Option<&str>| {
        let is = |p: &&StyleNode| name.is_none() || attr(**p, "name") == name;
        kinds.iter().find(is).copied()
    };
    let usual = kind(Some("Standard")).or_else(|| kind(None));
    let layout = usual.and_then(|p| edges_made.get(&("page", attr(p, "page-layout-name")?)));
    let paper = layout.and_then(|l| paper(*l));

    let outline = office.and_then(|o| child(o, "outline-style"));
    let counts = |n: StyleNode| attr(n, "num-format").is_some_and(|f| !f.is_empty());
    let mut body = Body {
        styles,
        shared: &mut shared,
        outline: outline.filter(|o| elements(*o).any(counts)),
        section: Some(Section::of(usual.and_then(|p| attr(p, "name")))),
        masters,
        breaks: None,
        depth: 0,
    };
    let mut inside = String::new();
    body.blocks(text, &mut inside);
    let ends = body
        .section
        .take()
        .unwrap_or_default()
        .written(&body.masters);

    let Shared {
        mut parts,
        lists,
        footnotes,
        endnotes,
        comments,
        threads,
        ..
    } = shared;
    let mut settings = String::new();
    if let Some(colour) = paper {
        settings += "<w:displayBackgroundShape/>";
        inside = format!("<w:background w:color=\"{colour}\"/><w:body>{inside}");
    } else {
        inside.insert_str(0, "<w:body>");
    }
    // The reader says that it left what was taken out.
    let tracked = child(text, "tracked-changes").is_some_and(|t| elements(t).next().is_some());
    if tracked {
        inside = inside.replacen("<w:body>", "<w:body><w:del/>", 1);
    }
    inside += &ends;
    inside += "</w:body>";
    let hyphens = |d: &Document| {
        let mut all = d.descendants();
        all.any(|n| attr(n, "hyphenate") == Some("true"))
    };
    if hyphens(&content) || hyphens(&style_part) {
        settings += "<w:autoHyphenation/>";
    }
    if both_sides {
        settings += "<w:evenAndOddHeaders/>";
    }
    let mut put = |kind, name: &str, root: &str, inside: &str| {
        if !inside.is_empty() {
            parts.part(kind, name, root, inside);
        }
    };
    put("settings", "settings.xml", "settings", &settings);
    put("styles", "styles.xml", "styles", &written);
    put("numbering", "numbering.xml", "numbering", &lists.written());
    put(
        "footnotes",
        "footnotes.xml",
        "footnotes",
        &footnotes.concat(),
    );
    put("endnotes", "endnotes.xml", "endnotes", &endnotes.concat());
    put("comments", "comments.xml", "comments", &comments);
    let extended = "commentsExtended";
    put(extended, "commentsExtended.xml", extended, &threads);
    parts
        .packed(&whole("document", &inside), &core)
        .map_err(|e| e.to_string())
}

/// Whether the setting `name` of a file is `value`.
fn settings_say(settings: &str, name: &str, value: &str) -> bool {
    let after = settings
        .split_once(&format!("\"{name}\""))
        .map(|(_, after)| after);
    let said = after.and_then(|a| a.split_once('>')?.1.split_once('<'));
    said.is_some_and(|(said, _)| said.trim() == value)
}

fn unpacked(zip: &mut ZipArchive<Cursor<Vec<u8>>>, name: &str) -> Option<Vec<u8>> {
    let file = zip.by_name(name).ok()?;
    let mut out = Vec::new();
    file.take(MOST_IN_PART + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= MOST_IN_PART).then_some(out)
}

/// The pictures of a file, and what is in its formulas and charts, by path.
fn pictures_in(zip: &mut ZipArchive<Cursor<Vec<u8>>>) -> HashMap<String, Vec<u8>> {
    let names: Vec<String> = zip
        .file_names()
        .filter_map(Result::ok)
        .map(|n| n.into_owned())
        .collect();
    let wanted = |n: &String| {
        let kept = ["Pictures/", "ObjectReplacements/", "media/"];
        let object = n.contains('/') && n.ends_with("/content.xml");
        !n.ends_with('/') && (object || kept.iter().any(|k| n.starts_with(k)))
    };
    let mut out = HashMap::new();
    let mut size = 0;
    for name in names.into_iter().filter(wanted) {
        let Some(bytes) = unpacked(zip, &name) else {
            continue;
        };
        size += bytes.len();
        if size > MOST_IN_ALL {
            break;
        }
        out.insert(name, bytes);
    }
    out
}

/// The fonts of a file by the names that its styles have for them.
fn fonts<'a>(roots: &[StyleNode<'a>]) -> HashMap<&'a str, String> {
    let all = roots.iter().filter_map(|r| child(*r, "font-face-decls"));
    let named = |f: StyleNode<'a>| Some((attr(f, "name")?, first_font(attr(f, "font-family")?)));
    all.flat_map(elements).filter_map(named).collect()
}

/// What a file says of itself, as a Word file has it.
fn core(meta: &Document) -> String {
    let said = |name: &str| {
        let is = |n: &roxmltree::Node| n.tag_name().name() == name;
        meta.descendants()
            .find(is)
            .map(words)
            .filter(|w| !w.trim().is_empty())
    };
    let author = said("initial-creator").or_else(|| said("creator"));
    let title = said("title").unwrap_or_default();
    let (title, author) = (escaped(&title), escaped(&author.unwrap_or_default()));
    whole(
        "core",
        &format!("<w:title>{title}</w:title><w:creator>{author}</w:creator>"),
    )
}
