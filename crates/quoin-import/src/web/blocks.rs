// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words of a web page as blocks and runs.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::dom::{Dom, Id};
use super::look::{Look, Rules, width};
use super::notes;
use super::tidy::{closed, without_label};
use crate::model::{Align, Block, Inline, Mark, Width, plain, tick_box};
use crate::notes::{Kind, Notes};
use crate::numbers::Form;
use crate::pictures::{Pictures, percent_decode};

/// Lists, tables and quotations deeper in each other than this go on in the
/// one that they are in.
pub const MOST_NESTED: usize = 12;
/// What is deeper than this in a page is read as words, so that a page made
/// to nest without end cannot exhaust the stack.
const DEEPEST: usize = 120;
/// Dots in a centimetre, and in the width of a page's text.
const DOTS_IN_CM: f64 = 96.0 / 2.54;
const TEXT_WIDTH: f64 = 600.0;

/// What a page has for those who look at it in a browser alone: signs beside
/// headings, the numbers of lines of code, boxes of links.
const NOT_WORDS: &[&str] = &[
    "anchor-link",
    "headerlink",
    "jp-InputPrompt",
    "jp-OutputPrompt",
    "input_prompt",
    "output_prompt",
    "gutter",
    "lineno",
    "linenos",
    "line-numbers-rows",
    "mw-editsection",
    "mw-jump-link",
    "navbox",
    "noprint",
    "printfooter",
    "page-header-icon",
    "property-icon",
    "visually-hidden",
    "sr-only",
];

/// What goes for the words being read.
#[derive(Debug, Default, Clone, Copy)]
pub struct State {
    bold: bool,
    italic: bool,
    underlined: bool,
    struck: bool,
    highlighted: bool,
    small_capitals: bool,
    raised: Option<bool>,
    code: bool,
    link: bool,
    heading: bool,
    pub align: Align,
    pub nested: usize,
    deep: usize,
}

pub struct Page<'a> {
    pub dom: &'a Dom,
    pub rules: Rules,
    pub folder: Option<&'a Path>,
    /// Where the page is on the web, when it says.
    pub address: Option<String>,
    pub pictures: &'a mut Pictures,
    pub notes: &'a mut Notes,
    /// It is a part of another document and no page.
    pub part: bool,
    /// The equations are LaTeX among the words, which a script draws.
    pub tex: bool,
    /// The notes that links lead to, by the link.
    pub footnotes: HashMap<Id, Id>,
    /// Those, which are not read where they stand.
    pub taken: HashSet<Id>,
    /// What those that have been read are called.
    pub placed: HashMap<Id, String>,
    /// What links call the place that the next heading is at.
    pub place: Option<String>,
    pub contents: bool,
    /// How long all its words are.
    pub length: usize,
    /// A paragraph has said that it is the title.
    pub titled: bool,
    /// What links call the headings.
    pub headings: HashSet<&'a str>,
    pub centred: bool,
}

/// Where notes at the end of a page were, when all of them are footnotes now.
pub const NOTES_WERE: &str = "\0notes";

impl Page<'_> {
    pub fn blocks(&mut self, id: Id, s: State) -> Vec<Block> {
        let mut out = Vec::new();
        self.fill_blocks(id, s, &mut out);
        out
    }

    fn fill_blocks(&mut self, id: Id, s: State, out: &mut Vec<Block>) {
        let dom = self.dom;
        let mut runs = Vec::new();
        for &kid in dom.kids(id) {
            if self.taken.contains(&kid) {
                closed(&mut runs, s.align, out);
                if !dom.is(kid, "figcaption") {
                    notes_were(out);
                }
                continue;
            }
            let apart = dom.is_block(kid) || dom.holds_blocks(kid);
            if !apart || self.is_equation(kid) || dom.is(kid, "svg") {
                self.inline(kid, s, &mut runs);
            } else {
                let look = self.rules.of(dom, kid);
                // Google Docs has a line for each new page, which only shows
                // when it is printed.
                let breaks = [look.page_before, look.page_after].map(|b| b == Some(true));
                if breaks.contains(&true) || !self.is_left_out(kid) {
                    closed(&mut runs, s.align, out);
                }
                let first = out.iter().all(|b| *b == Block::PageBreak);
                if breaks[0] && !first && s.nested == 0 {
                    out.push(Block::PageBreak);
                }
                if !self.is_left_out(kid) && !(dom.is(kid, "hr") && breaks.contains(&true)) {
                    self.block(kid, s, out);
                }
                if breaks[1] && s.nested == 0 {
                    out.push(Block::PageBreak);
                }
            }
        }
        if !runs.is_empty() {
            closed(&mut runs, s.align, out);
        }
    }

    fn block(&mut self, id: Id, s: State, out: &mut Vec<Block>) {
        let dom = self.dom;
        let name = dom.name(id);
        let look = self.rules.of(dom, id);
        let within = s.with(name, &look);
        if within.deep > DEEPEST {
            let mut runs = vec![Inline::Text(dom.words(id))];
            return closed(&mut runs, s.align, out);
        }
        let flat = Align::Auto;
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name[1..].parse().unwrap_or(1);
                let place = dom.attr(id, "id").map(str::to_string);
                let label = place.or_else(|| self.place.take());
                self.place = None;
                self.centred |= level == 1 && within.align == Align::Centre;
                let mut runs = Vec::new();
                self.inside(id, within, &mut runs);
                let mut made = Vec::new();
                closed(&mut runs, flat, &mut made);
                // A picture in one is a picture, with the words under it.
                let words =
                    |b: &Block| matches!(b, Block::Paragraph(r) if !plain(r).trim().is_empty());
                match (made.pop(), made.is_empty()) {
                    (Some(Block::Paragraph(body)), true)
                        if words(&Block::Paragraph(body.clone())) =>
                    {
                        out.push(Block::Heading {
                            level,
                            body,
                            label,
                            unnumbered: false,
                        });
                    }
                    (last, _) => out.extend(made.into_iter().chain(last)),
                }
            }
            "p" if !self.part && dom.has_class(id, &["title"]) && !self.titled => {
                self.titled = true;
                let mut runs = Vec::new();
                self.inside(
                    id,
                    State {
                        heading: true,
                        ..within
                    },
                    &mut runs,
                );
                let mut made = Vec::new();
                closed(&mut runs, flat, &mut made);
                match made.pop() {
                    Some(Block::Paragraph(body)) if made.is_empty() => {
                        self.centred = within.align == Align::Centre;
                        out.push(Block::Heading {
                            level: 0,
                            body,
                            label: None,
                            unnumbered: false,
                        });
                    }
                    last => out.extend(made.into_iter().chain(last)),
                }
            }
            "ul" | "ol" | "menu" if s.nested < MOST_NESTED && !self.lists_headings(id) => {
                self.list(id, within.inner(), out)
            }
            "dl" if s.nested < MOST_NESTED => self.terms(id, within.inner(), out),
            "blockquote" if s.nested < MOST_NESTED => {
                let inside = self.blocks(id, within.inner());
                if !inside.is_empty() {
                    out.push(Block::Quote(inside));
                }
            }
            "pre" => self.code(id, out),
            "table" => self.table(id, within, out),
            "figure" => self.figure(id, within, out),
            "hr" => out.push(Block::Rule),
            "summary" | "legend" => {
                let bold = State {
                    bold: true,
                    ..within
                };
                self.fill_blocks(id, bold, out);
            }
            _ if !self.part && self.is_contents(id) || self.lists_headings(id) => {
                if !std::mem::replace(&mut self.contents, true) {
                    out.push(Block::contents());
                }
            }
            _ => {
                if let Some(place) = dom.attr(id, "id")
                    && matches!(name, "section" | "div" | "article")
                {
                    self.place = Some(place.to_string());
                }
                self.fill_blocks(id, within, out);
            }
        }
    }

    /// Whether it lists what is on the page, which Quoin does itself.
    fn is_contents(&self, id: Id) -> bool {
        let name = |n: &str| {
            let n = n.to_ascii_lowercase();
            matches!(n.as_str(), "toc" | "table-of-contents" | "tableofcontents")
        };
        let dom = self.dom;
        (dom.attr(id, "id").is_some_and(name) || dom.classes(id).any(name)) && {
            let links = dom.within(id).filter(|n| dom.is(*n, "a"));
            let here = links.map(|a| dom.attr(a, "href").is_some_and(|h| h.starts_with('#')));
            let here: Vec<bool> = here.collect();
            here.len() > 1 && here.iter().all(|h| *h)
        }
    }

    /// Whether it is a list of links to the headings of the page.
    fn lists_headings(&self, id: Id) -> bool {
        let dom = self.dom;
        if self.part || !matches!(dom.name(id), "ul" | "ol") {
            return false;
        }
        let links = dom.within(id).filter(|n| dom.is(*n, "a"));
        let leads = |link: Id| {
            let place = dom.attr(link, "href").and_then(|h| h.strip_prefix('#'));
            place.is_some_and(|p| self.headings.contains(p))
        };
        let (mut count, mut linked) = (0, 0);
        for link in links {
            if !leads(link) {
                return false;
            }
            count += 1;
            linked += dom.words(link).trim().len();
        }
        // Numbers may stand beside the links, and nothing else.
        let words = dom.words(id);
        let all: usize = words.split_whitespace().map(str::len).sum();
        count > 2 && all < linked + count * 8
    }

    fn list(&mut self, id: Id, s: State, out: &mut Vec<Block>) {
        let dom = self.dom;
        let numbered = dom.is(id, "ol");
        let mut items: Vec<Vec<Block>> = Vec::new();
        let mut loose = false;
        let mut notes = 0;
        for &kid in dom.kids(id) {
            if self.taken.contains(&kid) {
                notes += 1;
                continue;
            }
            match dom.name(kid) {
                "li" if !self.is_left_out(kid) => {
                    loose |= dom.kids(kid).iter().any(|k| dom.is(*k, "p"));
                    let look = self.rules.of(dom, kid);
                    let within = s.with("li", &look).inner_of(s.nested);
                    items.push(self.blocks(kid, within));
                }
                // One in a list, and not in an item of it, is of the last.
                "ul" | "ol" => {
                    let mut below = Vec::new();
                    self.block(kid, s, &mut below);
                    match items.last_mut() {
                        Some(last) => last.extend(below),
                        None => out.extend(below),
                    }
                }
                _ if dom.has_words(kid) && !self.is_left_out(kid) => {
                    let mut runs = Vec::new();
                    self.inline(kid, s, &mut runs);
                    let mut made = Vec::new();
                    closed(&mut runs, Align::Auto, &mut made);
                    items.push(made);
                }
                _ => {}
            }
        }
        items.retain(|i| !i.is_empty());
        if items.is_empty() {
            if notes > 0 {
                notes_were(out);
            }
            return;
        }
        let number = |key: &str| dom.attr(id, key).and_then(|v| v.trim().parse().ok());
        let form = match dom.attr(id, "type") {
            Some(kind @ ("a" | "A" | "i" | "I")) => {
                Form::new(kind.chars().next().unwrap_or('1'), "", ".")
            }
            _ => Form::default(),
        };
        let start = numbered.then(|| number("start").unwrap_or(1));
        let list = Block::List {
            start,
            form,
            loose,
            items,
        };
        // Notion has each item in a list of its own.
        let before = dom.before(id).filter(|b| dom.name(*b) == dom.name(id));
        let alike = |b: Id| {
            dom.attr(b, "class")
                .is_some_and(|c| dom.attr(id, "class") == Some(c))
        };
        let one = before.is_some_and(|b| alike(b) || start.is_some_and(|n| n > 1));
        let level = match level_in_google(dom, id) {
            Some(level) => level,
            None if one => 0,
            None => return out.push(list),
        };
        let goes_on = |b: Option<&mut Block>| match b {
            Some(Block::List {
                start: Some(n),
                items,
                ..
            }) => start == Some(*n + items.len() as u64),
            Some(Block::List { start: None, .. }) => start.is_none(),
            _ => false,
        };
        let rest = put_deeper(out, level, list);
        if let Some(Block::List { items: more, .. }) = &rest
            && goes_on(out.last_mut())
            && let Some(Block::List { items, .. }) = out.last_mut()
        {
            items.extend(more.iter().cloned());
        } else {
            out.extend(rest);
        }
    }

    fn terms(&mut self, id: Id, s: State, out: &mut Vec<Block>) {
        let dom = self.dom;
        let mut terms: Vec<(Vec<Inline>, Vec<Block>)> = Vec::new();
        // Each may stand in a `div` with what it means, and some pages have
        // that beside it, in nothing at all.
        let mut parts = Vec::new();
        let mut left: Vec<Id> = dom.kids(id).iter().rev().copied().collect();
        while let Some(part) = left.pop() {
            if dom.is(part, "div") {
                left.extend(dom.kids(part).iter().rev());
            } else if dom.has_words(part) || dom.name(part) == "dd" {
                parts.push(part);
            }
        }
        for part in parts {
            if dom.text(part).is_none() && self.is_left_out(part) {
                continue;
            }
            if dom.is(part, "dt") {
                let mut runs = Vec::new();
                let mut made = Vec::new();
                // Terms are bold as it is.
                let plain = State { heading: true, ..s };
                self.inside(part, plain, &mut runs);
                closed(&mut runs, Align::Auto, &mut made);
                if let Some(Block::Paragraph(term)) = made.pop() {
                    terms.push((term, Vec::new()));
                }
            } else {
                let means = if dom.is(part, "dd") {
                    self.blocks(part, s)
                } else {
                    let mut made = Vec::new();
                    if dom.is_block(part) {
                        self.block(part, s, &mut made);
                    } else {
                        let mut runs = Vec::new();
                        self.inline(part, s, &mut runs);
                        closed(&mut runs, Align::Auto, &mut made);
                    }
                    made
                };
                match terms.last_mut() {
                    Some((_, all)) => all.extend(means),
                    // Wikipedia sets its equations in with these.
                    None => out.extend(means.into_iter().map(|b| match b {
                        Block::Paragraph(runs) if matches!(runs[..], [Inline::Math(_)]) => {
                            Block::Math {
                                typst: plain(&runs),
                                label: None,
                            }
                        }
                        b => b,
                    })),
                }
            }
        }
        if !terms.is_empty() {
            out.push(Block::Terms(terms));
        }
    }

    fn code(&mut self, id: Id, out: &mut Vec<Block>) {
        let dom = self.dom;
        let mut text = String::new();
        let mut left = vec![id];
        while let Some(n) = left.pop() {
            if dom.has_class(n, NOT_WORDS) {
                continue;
            }
            match (dom.text(n), dom.name(n)) {
                (Some(t), _) => text.push_str(t),
                (None, "br") => text.push('\n'),
                _ => left.extend(dom.kids(n).iter().rev()),
            }
        }
        let text = text.replace('\u{a0}', " ");
        let text = text.trim_matches(['\n', '\r']).trim_end();
        if text.trim().is_empty() {
            return;
        }
        out.push(Block::Code {
            language: self.language_of(id),
            text: text.into(),
        });
    }

    /// The language of some code, which it or what it is in says in one of
    /// many ways.
    fn language_of(&self, id: Id) -> Option<String> {
        let dom = self.dom;
        let inside = dom.kids(id).iter().copied().filter(|k| dom.is(*k, "code"));
        let near: Vec<Id> = inside
            .chain([id])
            .chain(dom.above(id).take(2))
            .filter(|n| matches!(dom.name(*n), "code" | "pre" | "div" | "figure"))
            .collect();
        let known = |l: &str| {
            let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '-');
            let none = matches!(l, "none" | "text" | "plain" | "plaintext" | "default" | "");
            (l.chars().all(plain) && !none).then(|| l.to_ascii_lowercase())
        };
        near.iter().find_map(|n| {
            let said = ["data-language", "data-lang"];
            let said = said.iter().find_map(|k| known(dom.attr(*n, k)?));
            let named = || {
                dom.classes(*n).find_map(|c| {
                    let starts = ["language-", "lang-", "highlight-source-"];
                    known(starts.iter().find_map(|s| c.strip_prefix(s))?)
                })
            };
            // Pandoc writes `sourceCode python`.
            let pandoc = || {
                let mut all = dom.classes(*n);
                all.any(|c| c == "sourceCode")
                    .then(|| known(all.next()?))
                    .flatten()
            };
            said.or_else(named).or_else(pandoc)
        })
    }

    fn figure(&mut self, id: Id, s: State, out: &mut Vec<Block>) {
        let dom = self.dom;
        let caption = dom.within(id).find(|n| dom.is(*n, "figcaption"));
        let above: Vec<Id> = dom.above(id).collect();
        let inner = above.iter().any(|n| dom.is(*n, "figure"));
        let Some(caption) = caption.filter(|c| !inner && self.taken.insert(*c)) else {
            return self.fill_blocks(id, s, out);
        };
        let mut content = self.blocks(id, s);
        let mut runs = Vec::new();
        self.inside(caption, State::default(), &mut runs);
        let mut made = Vec::new();
        closed(&mut runs, Align::Auto, &mut made);
        let words = match made.pop() {
            Some(Block::Paragraph(words)) if made.is_empty() => words,
            last => {
                out.extend(content);
                out.extend(made.into_iter().chain(last));
                return;
            }
        };
        let (kind, words) = crate::docx::split_caption(&words, None);
        let one = matches!(
            content.as_slice(),
            [Block::Picture(_) | Block::Table(_) | Block::Code { .. }]
        );
        if !one {
            out.extend(content);
            return out.push(Block::Paragraph(words));
        }
        out.extend(content.pop().map(|content| Block::Figure {
            kind: Some(kind).filter(|k| k == "Chart"),
            content: Box::new(content),
            caption: Some(words).filter(|w| !w.is_empty()),
            label: None,
            across: false,
        }));
    }

    /// What is in `id`, as runs.
    pub fn inside(&mut self, id: Id, s: State, out: &mut Vec<Inline>) {
        for &kid in self.dom.kids(id) {
            self.inline(kid, s, out);
        }
    }

    fn inline(&mut self, id: Id, s: State, out: &mut Vec<Inline>) {
        let dom = self.dom;
        if let Some(text) = dom.text(id) {
            return self.words(text, s, out);
        }
        if self.is_equation(id) {
            return self.equation(id, out);
        }
        if self.is_left_out(id) {
            return;
        }
        let name = dom.name(id);
        let look = self.rules.of(dom, id);
        let mut within = s.with(name, &look);
        if within.deep > DEEPEST {
            return self.words(&dom.words(id), s, out);
        }
        // One that sets some of it in italics says how the rest is.
        let sets = |n: Id| matches!(dom.name(n), "i" | "em");
        if name == "cite" && dom.within(id).any(sets) {
            within.italic = s.italic;
        }
        match name {
            "br" => out.push(Inline::LineBreak),
            "img" => self.picture(id, out),
            "svg" => self.drawing(id, out),
            "input" => {
                let ticked = dom.attr(id, "checked").is_some();
                out.push(tick_box(ticked));
            }
            "q" => {
                self.words("“", s, out);
                self.inside(id, within, out);
                self.words("”", s, out);
            }
            "a" => self.link(id, within, out),
            _ if dom.has_class(id, &["ltx_role_footnote"]) => self.note_beside(id, out),
            _ => {
                // Blocks in a heading, one after another.
                let apart = dom.is_block(id);
                if apart {
                    self.words(" ", s, out);
                }
                self.inside(id, within, out);
                if apart {
                    self.words(" ", s, out);
                }
            }
        }
    }

    fn words(&mut self, text: &str, s: State, out: &mut Vec<Inline>) {
        if text.is_empty() {
            return;
        }
        if s.code {
            if let Some(Inline::Code(before)) = out.last_mut() {
                before.push_str(text);
            } else {
                out.push(Inline::Code(text.into()));
            }
            return;
        }
        if !self.tex {
            return out.push(s.marked(text));
        }
        let mut rest = text;
        while let Some((before, tex, block, after)) = next_tex(rest) {
            if !before.is_empty() {
                out.push(s.marked(before));
            }
            match crate::equation(Some(tex), None) {
                Some(made) if block => out.push(Inline::DisplayMath(made)),
                Some(made) => out.push(Inline::Math(made)),
                None => out.push(Inline::Code(tex.into())),
            }
            rest = after;
        }
        if !rest.is_empty() {
            out.push(s.marked(rest));
        }
    }

    fn link(&mut self, id: Id, s: State, out: &mut Vec<Inline>) {
        let dom = self.dom;
        if let Some(note) = self.footnotes.get(&id).copied() {
            return self.note(id, note, out);
        }
        let mut body = Vec::new();
        let url = dom.attr(id, "href").and_then(|h| self.resolved(h));
        let link = url.is_some() || s.link;
        self.inside(id, State { link, ..s }, &mut body);
        let Some(url) = url.filter(|_| !s.link) else {
            return out.append(&mut body);
        };
        let empty = |r: &Inline| matches!(r, Inline::Text(t) if t.trim().is_empty());
        let real: Vec<&Inline> = body.iter().filter(|r| !empty(r)).collect();
        match real[..] {
            [] => out.append(&mut body),
            // Most pictures lead to a larger copy of themselves.
            [Inline::Picture(_)] => out.append(&mut body),
            // One on the web is a link already.
            [Inline::Link { body, .. }] => out.push(Inline::Link {
                url,
                body: body.clone(),
            }),
            _ => out.push(Inline::Link { url, body }),
        }
    }

    /// An address as it is from elsewhere. One that only works on the site
    /// that the page came from is none, where the page does not say which.
    fn resolved(&self, href: &str) -> Option<String> {
        let href = href.trim();
        let scheme = href.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
        let is_scheme = |s: &String| s.len() > 1 && s.bytes().all(|b| b.is_ascii_alphabetic());
        // Google Docs sends each link through itself.
        if let Some(through) = href.strip_prefix("https://www.google.com/url?q=") {
            let real = through.split("&sa=").next().unwrap_or(through);
            return Some(percent_decode(real));
        }
        if let Some(scheme) = scheme.filter(is_scheme) {
            let known = ["http", "https", "mailto", "tel", "doi", "ftp"];
            return known.contains(&scheme.as_str()).then(|| href.to_string());
        }
        if href.starts_with('#') {
            return (href.len() > 1).then(|| href.to_string());
        }
        if self.part {
            return (!href.is_empty()).then(|| href.to_string());
        }
        let base = self.address.as_deref()?;
        if let Some(own) = href.strip_prefix(base.split('#').next().unwrap_or(base))
            && own.starts_with('#')
        {
            return Some(own.to_string());
        }
        let (scheme, after) = base.split_once("://")?;
        if let Some(host) = href.strip_prefix("//") {
            return Some(format!("{scheme}://{host}"));
        }
        let site = after.split(['/', '?', '#']).next()?;
        if href.starts_with('/') {
            return Some(format!("{scheme}://{site}{href}"));
        }
        let path = &after[site.len()..];
        let path = path.split(['?', '#']).next().unwrap_or("");
        if href.starts_with('?') {
            return Some(format!("{scheme}://{site}{path}{href}"));
        }
        let mut folders: Vec<&str> = path.split('/').collect();
        folders.pop();
        let mut href = href;
        loop {
            if let Some(rest) = href.strip_prefix("../") {
                if folders.len() > 1 {
                    folders.pop();
                }
                href = rest;
            } else if let Some(rest) = href.strip_prefix("./") {
                href = rest;
            } else {
                break;
            }
        }
        let folder = folders.join("/");
        (!href.is_empty()).then(|| format!("{scheme}://{site}{folder}/{href}"))
    }

    fn note(&mut self, link: Id, note: Id, out: &mut Vec<Inline>) {
        if let Some(name) = self.placed.get(&note) {
            return out.push(Inline::FootnoteAgain(name.clone()));
        }
        // Its own links to other notes are left out.
        let others = std::mem::take(&mut self.footnotes);
        self.taken.remove(&note);
        let mut body = self.blocks(note, State::default());
        self.taken.insert(note);
        self.footnotes = others;
        without_label(&mut body, self.dom.words(link).trim());
        self.add_note(note, body, out);
    }

    fn add_note(&mut self, note: Id, body: Vec<Block>, out: &mut Vec<Inline>) {
        if body.is_empty() {
            return;
        }
        let name = format!("note-{}", self.placed.len() + 1);
        self.placed.insert(note, name.clone());
        out.push(Inline::Footnote { name, body });
    }

    /// A note in the middle of the text, as arXiv has them.
    fn note_beside(&mut self, id: Id, out: &mut Vec<Inline>) {
        let dom = self.dom;
        let content = |n: &Id| dom.has_class(*n, &["ltx_note_content"]);
        let Some(content) = dom.within(id).find(content) else {
            return;
        };
        let mut body = self.blocks(content, State::default());
        let mark = |n: &Id| dom.has_class(*n, &["ltx_note_mark"]);
        let label = dom.within(id).find(mark).map(|m| dom.words(m));
        without_label(&mut body, label.unwrap_or_default().trim());
        self.add_note(id, body, out);
    }

    fn picture(&mut self, id: Id, out: &mut Vec<Inline>) {
        let dom = self.dom;
        let alt = dom.attr(id, "alt").unwrap_or("").trim();
        if dom.has_class(id, &["latex", "tex"])
            && let Some(made) = crate::equation(Some(alt), None)
        {
            return out.push(Inline::Math(made));
        }
        // Many are only fetched when they come into view, and have a stand-in
        // until then.
        let said = ["data-src", "data-original", "src"];
        let mut said = said.iter().filter_map(|k| dom.attr(id, k));
        let Some(src) = said.find(|s| !s.trim().is_empty()) else {
            return;
        };
        let wide = width(dom, id).or(dom.attr(id, "width"));
        let wide = wide.map(str::trim);
        let dots = wide.and_then(in_dots);
        // A dot that counts visitors, and signs that say nothing.
        if dots.is_some_and(|d| d <= 2.0 || d <= 32.0 && alt.is_empty()) {
            return;
        }
        let share = wide.and_then(|w| w.strip_suffix('%')?.parse::<f64>().ok());
        let src = match self.address.as_deref() {
            Some(_) if src.starts_with('/') => self.resolved(src).unwrap_or(src.into()),
            _ => src.to_string(),
        };
        let mut picture = self
            .pictures
            .at_address(self.notes, self.folder, src.trim(), alt);
        if let Inline::Picture(p) = &mut picture {
            p.width = match (dots, share) {
                (Some(d), _) if d < TEXT_WIDTH => {
                    Some(Width::Cm((d / DOTS_IN_CM * 100.0).round() / 100.0))
                }
                (_, Some(share)) if share > 0.0 && share < 100.0 => Some(Width::Percent(share)),
                _ => None,
            };
        }
        out.push(picture);
    }

    /// A drawing in the page itself, but for signs on buttons and the like.
    fn drawing(&mut self, id: Id, out: &mut Vec<Inline>) {
        let dom = self.dom;
        let side = |key: &str| {
            let said = dom.attr(id, key)?.trim_end_matches("px");
            said.parse::<f64>().ok()
        };
        let by_box = || {
            let sides = dom.attr(id, "viewBox")?.split([' ', ',']);
            sides.filter_map(|s| s.parse::<f64>().ok()).nth(2)
        };
        if side("width").or_else(by_box).is_none_or(|w| w < 64.0) {
            return;
        }
        // Words that a browser sets are not the drawing's own.
        if dom.within(id).any(|n| dom.is(n, "foreignObject")) {
            return self.notes.add(Kind::Drawings, "a drawing");
        }
        let title = dom.within(id).find(|n| dom.is(*n, "title"));
        let alt = dom.attr(id, "aria-label").map(str::to_string);
        let alt = alt.or_else(|| title.map(|t| dom.words(t)));
        let mut file = dom.xml(id);
        if !file[..file.find('>').unwrap_or(0)].contains("xmlns=") {
            file.insert_str(4, " xmlns=\"http://www.w3.org/2000/svg\"");
        }
        out.push(self.pictures.shown(
            self.notes,
            "drawing",
            file.into_bytes(),
            alt.unwrap_or_default().trim(),
        ));
    }

    /// Whether it is an equation, whatever draws it.
    fn is_equation(&self, id: Id) -> bool {
        let dom = self.dom;
        let kind = |k: &str| k.starts_with("math/tex");
        match dom.name(id) {
            "math" | "mjx-container" => true,
            "script" => dom.attr(id, "type").is_some_and(kind),
            "span" | "div" => {
                let math = ["katex", "katex-display", "mwe-math-element"];
                dom.has_class(id, &math)
                    || dom.has_class(id, &["math"]) && dom.words(id).trim().starts_with('\\')
            }
            _ => false,
        }
    }

    fn equation(&mut self, id: Id, out: &mut Vec<Inline>) {
        let dom = self.dom;
        let math = dom.within(id).find(|n| dom.is(*n, "math"));
        let (tex, block) = match math {
            Some(math) => {
                let tex = |n: &Id| {
                    let kind = dom.attr(*n, "encoding");
                    dom.is(*n, "annotation") && kind.is_some_and(|k| k.contains("tex"))
                };
                let beside = dom.within(math).find(tex).map(|n| dom.words(n));
                let tex = beside.or_else(|| dom.attr(math, "alttext").map(str::to_string));
                let block = dom.attr(math, "display") == Some("block")
                    || dom.attr(id, "display") == Some("true")
                    || dom.has_class(id, &["katex-display"]);
                (tex, block)
            }
            None if dom.is(id, "script") => {
                let tex = dom.kids(id).iter().filter_map(|k| dom.text(*k)).collect();
                let kind = dom.attr(id, "type").unwrap_or_default();
                (Some(tex), kind.contains("mode=display"))
            }
            None => (Some(dom.words(id)), dom.has_class(id, &["display"])),
        };
        let xml = math.map(|m| dom.xml(m));
        match crate::equation(tex.as_deref(), xml.as_deref()) {
            Some(made) if block => out.push(Inline::DisplayMath(made)),
            Some(made) => out.push(Inline::Math(made)),
            None => {
                let words = tex.unwrap_or_else(|| dom.words(id));
                if !words.trim().is_empty() {
                    out.push(Inline::Code(words.trim().into()));
                }
            }
        }
    }

    /// Whether a document has no place for it, or a reader of the page does
    /// not see it.
    fn is_left_out(&mut self, id: Id) -> bool {
        let dom = self.dom;
        if self.taken.contains(&id) || notes::leads_back(dom, id) {
            return true;
        }
        let what = match dom.name(id) {
            "script" | "style" | "template" | "noscript" | "head" | "nav" | "link" | "meta"
            | "datalist" | "dialog" | "map" => return true,
            "input" if dom.attr(id, "type") == Some("checkbox") => return false,
            "video" => "a video",
            "audio" => "a sound",
            "iframe" | "object" | "embed" => "a part of another page",
            "canvas" => "a drawing",
            "button" | "select" | "textarea" | "input" => "buttons and boxes to fill in",
            "" => return true,
            _ => {
                let hidden = dom.attr(id, "aria-hidden") == Some("true")
                    || dom.attr(id, "hidden").is_some()
                    || dom.attr(id, "role") == Some("navigation")
                    || dom.has_class(id, NOT_WORDS)
                    // LibreOffice writes what is on every page once.
                    || matches!(dom.attr(id, "title"), Some("header" | "footer"))
                        && dom.is(id, "div");
                // The parts of slides, and of pages with tabs, only show in turn.
                let most = || dom.words(id).len() * 10 > self.length;
                let by_rule = self.rules.of(dom, id).hidden == Some(true);
                let itself = || dom.attr(id, "style").is_some_and(|s| s.contains("display"));
                return hidden || by_rule && (itself() || !most());
            }
        };
        self.notes.add(Kind::OnlyOnPage, what);
        true
    }
}

/// A width such as `300`, `300px` or `3.2in` in the dots of a page.
fn in_dots(width: &str) -> Option<f64> {
    let end = width.find(|c: char| !(c.is_ascii_digit() || c == '.'));
    let (number, unit) = width.split_at(end.unwrap_or(width.len()));
    let one = match unit.trim() {
        "" | "px" => 1.0,
        "in" => 96.0,
        "cm" => DOTS_IN_CM,
        "mm" => DOTS_IN_CM / 10.0,
        "pt" => 96.0 / 72.0,
        _ => return None,
    };
    number.parse::<f64>().ok().map(|n| n * one)
}

fn notes_were(out: &mut Vec<Block>) {
    let were = Block::Styled {
        style: NOTES_WERE.into(),
        body: Vec::new(),
    };
    if out.last() != Some(&were) {
        out.push(were);
    }
}

/// How deep a list of Google Docs is, which has each level in a list of its
/// own after the one that it belongs in.
fn level_in_google(dom: &Dom, id: Id) -> Option<usize> {
    dom.classes(id)
        .find_map(|c| c.strip_prefix("lst-kix_")?.rsplit_once('-')?.1.parse().ok())
}

/// Puts `list`, which is `level` deep, in the last item there is above it.
fn put_deeper(out: &mut [Block], level: usize, list: Block) -> Option<Block> {
    let Some(Block::List { items, .. }) = out.last_mut().filter(|_| level > 0) else {
        return Some(list);
    };
    let Some(last) = items.last_mut() else {
        return Some(list);
    };
    match put_deeper(last, level - 1, list) {
        // The same list goes on after a deeper one.
        Some(Block::List {
            start,
            form,
            loose,
            items,
        }) => match last.last_mut() {
            Some(Block::List {
                start: was,
                items: before,
                ..
            }) if was.is_some() == start.is_some() => before.extend(items),
            _ => last.push(Block::List {
                start,
                form,
                loose,
                items,
            }),
        },
        rest => last.extend(rest),
    }
    None
}

impl State {
    /// What goes in an element.
    pub fn with(self, name: &str, look: &Look) -> Self {
        let mut s = self;
        s.deep += 1;
        match name {
            "b" | "strong" => s.bold = true,
            "i" | "em" | "cite" | "var" | "dfn" => s.italic = true,
            "u" | "ins" => s.underlined = true,
            "s" | "del" | "strike" => s.struck = true,
            "mark" => s.highlighted = true,
            "sup" => s.raised = Some(true),
            "sub" => s.raised = Some(false),
            "code" | "kbd" | "samp" | "tt" => s.code = true,
            "center" => s.align = Align::Centre,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "th" => s.heading = true,
            _ => {}
        }
        s.bold = look.bold.unwrap_or(s.bold);
        s.italic = look.italic.unwrap_or(s.italic);
        s.underlined |= look.underlined == Some(true);
        s.struck |= look.struck == Some(true);
        s.small_capitals = look.small_capitals.unwrap_or(s.small_capitals);
        s.raised = look.raised.or(s.raised);
        s.align = look.align.unwrap_or(s.align);
        s
    }

    /// The same one deeper, where words start at the side again.
    pub fn inner(self) -> Self {
        self.inner_of(self.nested + 1)
    }

    fn inner_of(self, nested: usize) -> Self {
        Self {
            nested,
            align: Align::Auto,
            ..self
        }
    }

    /// Words with the marks that they have.
    fn marked(self, text: &str) -> Inline {
        let has = [
            (self.raised == Some(true), Mark::Superscript),
            (self.raised == Some(false), Mark::Subscript),
            (self.small_capitals, Mark::SmallCaps),
            (self.highlighted, Mark::Highlight),
            (self.struck, Mark::Strike),
            (self.underlined && !self.link, Mark::Underline),
            (self.italic, Mark::Emphasis),
            (self.bold && !self.heading, Mark::Strong),
        ];
        let mut made = Inline::Text(text.into());
        if text.trim().is_empty() {
            return made;
        }
        for (_, mark) in has.into_iter().filter(|(has, _)| *has) {
            made = Inline::Marked(mark, vec![made]);
        }
        made
    }
}

/// The next equation between the signs that stand round one in LaTeX: what is
/// before it, its LaTeX, whether it has a line of its own, and what is after.
fn next_tex(text: &str) -> Option<(&str, &str, bool, &str)> {
    let signs = [
        ("$$", "$$", true),
        ("\\[", "\\]", true),
        ("\\(", "\\)", false),
    ];
    let found = signs.into_iter().filter_map(|(open, close, block)| {
        let (before, rest) = text.split_once(open)?;
        let (tex, after) = rest.split_once(close)?;
        (!tex.trim().is_empty()).then_some((before, tex, block, after))
    });
    found.min_by_key(|(before, ..)| before.len())
}
