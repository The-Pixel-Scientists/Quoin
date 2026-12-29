// SPDX-License-Identifier: AGPL-3.0-or-later
//! A web page as a tree, as a browser would have it.

use std::borrow::Cow;
use std::cell::{Ref, RefCell};
use std::fmt::Write;

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::{Attribute, ParseOpts, QualName, parse_document};

/// Its place among the nodes of a page.
pub type Id = usize;

/// Elements that start on a line of their own.
const BLOCKS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "center",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figure",
    "figcaption",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "legend",
    "li",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "picture",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

enum Data {
    Page,
    Text(String),
    Element {
        name: QualName,
        attributes: Vec<(String, String)>,
    },
    /// Comments and what else has no words.
    Other,
}

struct Node {
    parent: Option<Id>,
    kids: Vec<Id>,
    data: Data,
    /// There is an element in it that starts on a line of its own.
    holds_blocks: bool,
}

pub struct Dom {
    nodes: Vec<Node>,
}

impl Dom {
    pub const PAGE: Id = 0;

    pub fn read(html: &str) -> Self {
        let mut dom = parse_document(Sink::default(), ParseOpts::default()).one(html);
        // Whatever a page does, its children are made after it or moved, so
        // each is followed up to the first that knows already.
        for id in 0..dom.nodes.len() {
            if !dom.is_block(id) {
                continue;
            }
            let mut above = dom.nodes[id].parent;
            while let Some(up) = above.filter(|u| !dom.nodes[*u].holds_blocks) {
                dom.nodes[up].holds_blocks = true;
                above = dom.nodes[up].parent;
            }
        }
        dom
    }

    pub fn all(&self) -> std::ops::Range<Id> {
        0..self.nodes.len()
    }

    pub fn kids(&self, id: Id) -> &[Id] {
        &self.nodes[id].kids
    }

    pub fn parent(&self, id: Id) -> Option<Id> {
        self.nodes[id].parent
    }

    /// What `id` is in, from the nearest out.
    pub fn above(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        std::iter::successors(self.parent(id), |up| self.parent(*up))
    }

    /// The element right before `id`, with no words between them.
    pub fn before(&self, id: Id) -> Option<Id> {
        let all = self.kids(self.parent(id)?);
        let at = all.iter().position(|k| *k == id)?;
        let blank = |k: &&Id| self.name(**k).is_empty() && !self.has_words(**k);
        let before = all[..at].iter().rev().find(|k| !blank(k))?;
        (!self.name(*before).is_empty()).then_some(*before)
    }

    /// `id` and all that is in it, in the order of the page.
    pub fn within(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        let mut left = vec![id];
        std::iter::from_fn(move || {
            let next = left.pop()?;
            left.extend(self.kids(next).iter().rev());
            Some(next)
        })
    }

    /// The name of an element, or nothing for the rest.
    pub fn name(&self, id: Id) -> &str {
        match &self.nodes[id].data {
            Data::Element { name, .. } => &name.local,
            _ => "",
        }
    }

    pub fn is(&self, id: Id, name: &str) -> bool {
        self.name(id) == name
    }

    pub fn text(&self, id: Id) -> Option<&str> {
        match &self.nodes[id].data {
            Data::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn attr(&self, id: Id, key: &str) -> Option<&str> {
        let Data::Element { attributes, .. } = &self.nodes[id].data else {
            return None;
        };
        let found = attributes.iter().find(|(k, _)| k == key);
        found.map(|(_, v)| v.as_str())
    }

    pub fn classes(&self, id: Id) -> impl Iterator<Item = &str> {
        self.attr(id, "class").unwrap_or("").split_whitespace()
    }

    pub fn has_class(&self, id: Id, names: &[&str]) -> bool {
        self.classes(id).any(|c| names.contains(&c))
    }

    /// Whether it starts on a line of its own.
    pub fn is_block(&self, id: Id) -> bool {
        BLOCKS.contains(&self.name(id))
    }

    pub fn holds_blocks(&self, id: Id) -> bool {
        self.nodes[id].holds_blocks
    }

    /// All the words in it, as they are written.
    pub fn words(&self, id: Id) -> String {
        let quiet = |id: Id| matches!(self.name(id), "script" | "style" | "template" | "noscript");
        let of_page = |t: &Id| !self.parent(*t).is_some_and(quiet);
        let all = self.within(id).filter(|n| self.text(*n).is_some());
        all.filter(of_page).filter_map(|n| self.text(n)).collect()
    }

    pub fn has_words(&self, id: Id) -> bool {
        let words = |n: Id| self.text(n).is_some_and(|t| !t.trim().is_empty());
        self.within(id).any(words)
    }

    /// An equation or a drawing, as a file of its own would have it.
    pub fn xml(&self, id: Id) -> String {
        let mut out = String::new();
        // Its end comes round after all that is in it.
        let mut left = vec![(id, false)];
        while let Some((id, ends)) = left.pop() {
            match &self.nodes[id].data {
                Data::Text(t) => out.push_str(&escaped(t)),
                Data::Element { name, .. } if ends => {
                    let _ = write!(out, "</{}>", name.local);
                }
                Data::Element { name, attributes } => {
                    let _ = write!(out, "<{}", name.local);
                    for (n, (key, value)) in attributes.iter().enumerate() {
                        if attributes[..n].iter().any(|(k, _)| k == key) {
                            continue;
                        }
                        // Only what XML can have, with no space of names.
                        if key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                            let _ = write!(out, " {key}=\"{}\"", escaped(value));
                        }
                    }
                    out.push('>');
                    left.push((id, true));
                    left.extend(self.kids(id).iter().rev().map(|k| (*k, false)));
                }
                _ => {}
            }
        }
        out
    }
}

pub fn escaped(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    text.replace('>', "&gt;").replace('"', "&quot;")
}

/// What the parser puts its tree in.
struct Sink(RefCell<Vec<Node>>);

impl Default for Sink {
    fn default() -> Self {
        let sink = Self(RefCell::new(Vec::new()));
        sink.add(Data::Page);
        sink
    }
}

impl Sink {
    fn add(&self, data: Data) -> Id {
        let mut nodes = self.0.borrow_mut();
        nodes.push(Node {
            parent: None,
            kids: Vec::new(),
            data,
            holds_blocks: false,
        });
        nodes.len() - 1
    }

    /// Puts `child` at `at` among what is in `parent`. Words join those that
    /// they come after.
    fn put(&self, parent: Id, at: usize, child: NodeOrText<Id>) {
        let at = at.min(self.0.borrow()[parent].kids.len());
        let child = match child {
            NodeOrText::AppendNode(id) => id,
            NodeOrText::AppendText(text) => {
                let mut nodes = self.0.borrow_mut();
                let before = at.checked_sub(1).map(|n| nodes[parent].kids[n]);
                if let Some(Data::Text(words)) = before.map(|b| &mut nodes[b].data) {
                    words.push_str(&text);
                    return;
                }
                drop(nodes);
                self.add(Data::Text(text.to_string()))
            }
        };
        self.remove_from_parent(&child);
        let mut nodes = self.0.borrow_mut();
        nodes[child].parent = Some(parent);
        let at = at.min(nodes[parent].kids.len());
        nodes[parent].kids.insert(at, child);
    }

    fn place(&self, id: Id) -> Option<(Id, usize)> {
        let nodes = self.0.borrow();
        let parent = nodes[id].parent?;
        // The parser asks about what it has just made.
        let at = nodes[parent].kids.iter().rposition(|k| *k == id)?;
        Some((parent, at))
    }
}

impl TreeSink for Sink {
    type Handle = Id;
    type Output = Dom;
    type ElemName<'a> = Ref<'a, QualName>;

    fn finish(self) -> Dom {
        Dom {
            nodes: self.0.into_inner(),
        }
    }

    fn parse_error(&self, _: Cow<'static, str>) {}

    fn get_document(&self) -> Id {
        Dom::PAGE
    }

    fn elem_name<'a>(&'a self, target: &'a Id) -> Ref<'a, QualName> {
        Ref::map(self.0.borrow(), |nodes| match &nodes[*target].data {
            Data::Element { name, .. } => name,
            _ => unreachable!("the parser asks only for the names of elements"),
        })
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, _: ElementFlags) -> Id {
        let of = |a: Attribute| (a.name.local.to_string(), a.value.to_string());
        self.add(Data::Element {
            name,
            attributes: attrs.into_iter().map(of).collect(),
        })
    }

    fn create_comment(&self, _: StrTendril) -> Id {
        self.add(Data::Other)
    }

    fn create_pi(&self, _: StrTendril, _: StrTendril) -> Id {
        self.add(Data::Other)
    }

    fn append(&self, parent: &Id, child: NodeOrText<Id>) {
        self.put(*parent, usize::MAX, child);
    }

    fn append_based_on_parent_node(&self, element: &Id, previous: &Id, child: NodeOrText<Id>) {
        if self.place(*element).is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(previous, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn get_template_contents(&self, target: &Id) -> Id {
        *target
    }

    fn same_node(&self, x: &Id, y: &Id) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, _: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Id, child: NodeOrText<Id>) {
        // It has to be out of the way before its place is looked for.
        if let NodeOrText::AppendNode(id) = &child {
            self.remove_from_parent(id);
        }
        if let Some((parent, at)) = self.place(*sibling) {
            self.put(parent, at, child);
        }
    }

    fn add_attrs_if_missing(&self, target: &Id, attrs: Vec<Attribute>) {
        let mut nodes = self.0.borrow_mut();
        let Data::Element { attributes, .. } = &mut nodes[*target].data else {
            return;
        };
        for a in attrs {
            if !attributes.iter().any(|(k, _)| **k == *a.name.local) {
                attributes.push((a.name.local.to_string(), a.value.to_string()));
            }
        }
    }

    fn remove_from_parent(&self, target: &Id) {
        if let Some((parent, at)) = self.place(*target) {
            let mut nodes = self.0.borrow_mut();
            nodes[parent].kids.remove(at);
            nodes[*target].parent = None;
        }
    }

    fn reparent_children(&self, node: &Id, new_parent: &Id) {
        let mut nodes = self.0.borrow_mut();
        let kids = std::mem::take(&mut nodes[*node].kids);
        for k in &kids {
            nodes[*k].parent = Some(*new_parent);
        }
        nodes[*new_parent].kids.extend(kids);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_what_a_browser_makes_of_it() {
        let dom = Dom::read("<p>One<p class='a b'>Two <b>and<table><tr>x<td>y</table>");
        let paragraphs: Vec<Id> = dom.all().filter(|n| dom.is(*n, "p")).collect();
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(dom.words(paragraphs[0]), "One");
        assert!(dom.has_class(paragraphs[1], &["b"]));
        // Words in a table and in none of its cells go before it.
        let table = dom.all().find(|n| dom.is(*n, "table")).unwrap();
        assert_eq!(dom.words(table), "y");
        assert_eq!(dom.words(Dom::PAGE), "OneTwo andxy");
        assert!(dom.holds_blocks(table) && !dom.holds_blocks(paragraphs[0]));
    }

    #[test]
    fn an_equation_as_a_file_of_its_own() {
        let dom = Dom::read("<math display=block><mi>a</mi><mo>&lt;</mo></math>");
        let math = dom.all().find(|n| dom.is(*n, "math")).unwrap();
        let xml = "<math display=\"block\"><mi>a</mi><mo>&lt;</mo></math>";
        assert_eq!(dom.xml(math), xml);
    }
}
