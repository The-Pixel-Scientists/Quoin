// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads web pages (issue #573): those saved from a browser, and those that
//! other programs save a document as. The same reads the HTML in Markdown.

mod blocks;
mod dom;
mod look;
mod notes;
mod table;
mod tidy;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use blocks::{NOTES_WERE, Page, State};
use dom::{Dom, Id};
use look::Rules;

use crate::markdown::{settle_links, settle_title};
use crate::model::{Block, Doc, on_page, on_page_mut, plain};
use crate::notes::{Kind, Notes};
use crate::pictures::Pictures;
use crate::works::Works;

/// A page in the bytes of a file, in the letters that it says it is in.
pub fn letters(bytes: Vec<u8>) -> String {
    let bytes = match crate::text(bytes.clone()) {
        Ok(text) => return text,
        Err(_) => bytes,
    };
    // What is left is nearly all in the letters of older Windows programs,
    // which differ from Latin-1 only here.
    const WINDOWS: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";
    let windows: Vec<char> = WINDOWS.chars().collect();
    let one = |b: u8| match b {
        0x80..=0x9f => windows[usize::from(b - 0x80)],
        _ => char::from(b),
    };
    bytes.into_iter().map(one).collect()
}

pub fn read(text: &str, folder: &Path, pictures: &mut Pictures, notes: &mut Notes) -> Doc {
    let dom = Dom::read(text);
    let mut page = page(&dom, Some(folder), pictures, notes);
    page.address = address(&dom, text);
    let scripts = dom.all().filter(|n| dom.is(*n, "script"));
    let draws = |n: Id| {
        let own = dom.kids(n).first().and_then(|k| dom.text(*k));
        let said = [dom.attr(n, "src"), own, dom.attr(n, "id")];
        let known = |s: &str| {
            ["mathjax", "MathJax", "katex", "KaTeX"]
                .iter()
                .any(|k| s.contains(k))
        };
        said.into_iter().flatten().any(known)
    };
    page.tex = scripts.into_iter().any(draws);
    page.headings = headings(&dom);
    page.footnotes = notes::footnotes(&dom);
    page.taken = page.footnotes.values().copied().collect();
    let main = main_part(&dom);
    let mut blocks = page.blocks(main, State::default());
    let (centred, titled) = (page.centred, page.titled);
    if main != Dom::PAGE && has_more(&dom, main) {
        notes.add(Kind::AroundPage, "");
    }
    without_empty_notes(&mut blocks);
    title_contents(&mut blocks);
    let find = |name: &str| dom.all().find(|n| dom.is(*n, name));
    let named = find("title").map(|t| {
        dom.words(t)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    });
    let named = named.filter(|t| !t.is_empty());
    let titled = titled || named.as_deref().is_some_and(|n| is_title(&mut blocks, n));
    let title = titled || first_title(&mut blocks);
    let mut doc = Doc {
        // It is on the tab of a browser, and not on the page.
        detail: named.clone().filter(|_| !title),
        name: named,
        language: find("html")
            .and_then(|h| dom.attr(h, "lang"))
            .map(str::to_string),
        centred_title: title && centred,
        blocks,
        ..Doc::default()
    };
    crate::letters::settle(&mut doc);
    if !titled {
        settle_title(&mut doc);
    }
    lift(&mut doc.blocks);
    settle_links(&mut doc, &Works::default(), true, notes);
    doc
}

/// The blocks of some HTML in another document.
pub fn part(
    html: &str,
    folder: Option<&Path>,
    pictures: &mut Pictures,
    notes: &mut Notes,
) -> Vec<Block> {
    let dom = Dom::read(html);
    let mut page = page(&dom, folder, pictures, notes);
    page.part = true;
    page.blocks(Dom::PAGE, State::default())
}

fn page<'a>(
    dom: &'a Dom,
    folder: Option<&'a Path>,
    pictures: &'a mut Pictures,
    notes: &'a mut Notes,
) -> Page<'a> {
    Page {
        dom,
        rules: Rules::read(dom),
        folder,
        address: None,
        pictures,
        notes,
        part: false,
        tex: false,
        footnotes: HashMap::new(),
        taken: HashSet::new(),
        placed: HashMap::new(),
        place: None,
        contents: false,
        length: dom.words(Dom::PAGE).len(),
        titled: false,
        headings: HashSet::new(),
        centred: false,
    }
}

/// Where the page is on the web, which browsers write into those that they
/// save, and many pages say themselves.
fn address(dom: &Dom, text: &str) -> Option<String> {
    let on_web = |a: &str| a.starts_with("http://") || a.starts_with("https://");
    let start = text.get(..2_000).unwrap_or(text);
    let saved = start.split_once("saved from url=(").and_then(|(_, after)| {
        let after = after.split_once(')')?.1;
        after.split([' ', '\n']).next()
    });
    let saved = saved.filter(|a| on_web(a)).map(str::to_string);
    saved.or_else(|| {
        dom.all().find_map(|n| {
            let said = match dom.name(n) {
                "base" => dom.attr(n, "href"),
                "link" if dom.attr(n, "rel") == Some("canonical") => dom.attr(n, "href"),
                "meta" if dom.attr(n, "property") == Some("og:url") => dom.attr(n, "content"),
                _ => None,
            };
            said.filter(|a| on_web(a)).map(str::to_string)
        })
    })
}

/// What a page is about, without its menus: the part that it calls its main
/// one, or its only article, if most of its words are there.
fn main_part(dom: &Dom) -> Id {
    let long = |id: Id| letters_in(&dom.words(id));
    let whole = long(Dom::PAGE);
    let only = |is: &dyn Fn(Id) -> bool| {
        let mut all = dom.all().filter(|n| is(*n));
        let first = all.next()?;
        (all.next().is_none() && long(first) * 5 > whole).then_some(first)
    };
    only(&|n| dom.is(n, "main") || dom.attr(n, "role") == Some("main"))
        .or_else(|| only(&|n| dom.is(n, "article")))
        .unwrap_or(Dom::PAGE)
}

fn letters_in(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

/// Whether there are words on the page that are not in `main`.
fn has_more(dom: &Dom, main: Id) -> bool {
    let count = |id: Id| letters_in(&dom.words(id));
    let title: usize = (dom.all().filter(|n| dom.is(*n, "title"))).map(count).sum();
    count(Dom::PAGE) > count(main) + title
}

/// What links call the headings of a page: by a name of their own, or that of
/// the part that they begin.
fn headings(dom: &Dom) -> HashSet<&str> {
    let level = |n: &Id| matches!(dom.name(*n), "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
    let mut out = HashSet::new();
    for heading in dom.all().filter(level) {
        let within = dom.within(heading).filter_map(|n| dom.attr(n, "id"));
        out.extend(within);
        let part = dom.parent(heading).filter(|p| !dom.is(*p, "body"));
        out.extend(part.and_then(|p| dom.attr(p, "id")));
    }
    out
}

/// Gives the table of contents the heading that stands over it.
fn title_contents(blocks: &mut Vec<Block>) {
    let is = |b: &Block| matches!(b, Block::Outline { .. });
    let Some(at) = blocks.iter().position(is).and_then(|n| n.checked_sub(1)) else {
        return;
    };
    let words = match &blocks[at] {
        Block::Heading { body, .. } => plain(body).trim().to_string(),
        _ => return,
    };
    let says = ["contents", "on this page", "in this", "index"];
    let lower = words.to_lowercase();
    if says.iter().any(|s| lower.contains(s)) && words.len() < 40 {
        blocks[at] = Block::Outline {
            depth: None,
            title: Some(words),
        };
        blocks.remove(at + 1);
    }
}

/// Many pages start with a second level of heading, or a third.
fn lift(blocks: &mut [Block]) {
    let levels = on_page(blocks).filter_map(|b| match b {
        Block::Heading { level, .. } if *level > 0 => Some(*level),
        _ => None,
    });
    let above = levels.min().unwrap_or(1) - 1;
    for block in on_page_mut(blocks) {
        if let Block::Heading { level, .. } = block
            && *level > above
        {
            *level -= above;
        }
    }
}

/// Takes out the heading over notes that are footnotes now.
fn without_empty_notes(blocks: &mut Vec<Block>) {
    let were = |b: &Block| matches!(b, Block::Styled { style, .. } if style == NOTES_WERE);
    while let Some(at) = blocks.iter().position(were) {
        blocks.remove(at);
        let ends = match blocks.get(at) {
            Some(b) => matches!(b, Block::Heading { .. } | Block::Rule),
            None => true,
        };
        let over = |b: &Block| matches!(b, Block::Heading { .. } | Block::Rule);
        if ends && at > 0 && over(&blocks[at - 1]) {
            let gone = blocks.remove(at - 1);
            // The heading of some has a line over it.
            let lined = at > 1 && blocks[at - 2] == Block::Rule;
            if gone != Block::Rule && lined && blocks.len() == at - 1 {
                blocks.pop();
            }
        }
    }
}

/// Whether the first main heading says what the page is called, `name`, which
/// may have the name of the site after it. It is the title then, although
/// there are others, as in Notion.
fn is_title(blocks: &mut [Block], name: &str) -> bool {
    let main = |b: &&mut Block| matches!(b, Block::Heading { level: 1, .. });
    let mut all = blocks.iter_mut().filter(main);
    let first = all.next();
    if all.next().is_none() {
        return false;
    }
    let Some(Block::Heading { level, body, .. }) = first else {
        return false;
    };
    let words = plain(body);
    let after = name.strip_prefix(words.trim());
    let is =
        after.is_some_and(|a| a.is_empty() || a.trim_start().starts_with(['-', '|', '–', '—']));
    let is = is && !words.trim().is_empty();
    if is {
        *level = 0;
    }
    is
}

/// Puts the only main heading first, before the date and the like that some
/// pages have over it. Answers whether there is one.
fn first_title(blocks: &mut Vec<Block>) -> bool {
    let main = |b: &Block| matches!(b, Block::Heading { level: 1, .. });
    if on_page(blocks).filter(|b| main(b)).count() != 1 {
        return false;
    }
    let Some(at) = blocks.iter().position(main) else {
        return false;
    };
    let headings = blocks[..at]
        .iter()
        .any(|b| matches!(b, Block::Heading { .. }));
    if at > 6 || headings {
        return false;
    }
    let title = blocks.remove(at);
    blocks.insert(0, title);
    true
}
