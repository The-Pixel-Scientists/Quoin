// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a document's numbered lists count: 1, 2, 3, or letters, or Roman
//! numerals (issue #257). Typst's HTML writer leaves `enum`'s `numbering`
//! out, so it is written down here for the exports that start from HTML. So
//! are the numbers that clauses take from their heading, and those that a
//! reference to an item says (issue #414).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::LazyLock;

use quoin_source::{CLAUSES, ITEMS};
use typst::Library;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Recipe,
    Scope, Selector, StyleChain, TargetElem, Transformation,
};
use typst::introspection::Introspector;
use typst::model::{EnumElem, HeadingElem, Numbering};
use typst::syntax::{Source, Span};
use typst_html::{HtmlAttr, HtmlDocument, HtmlElem, HtmlElement, HtmlNode, HtmlTag};

use crate::docx_contents::level as heading_level;
use crate::dom::{attr, tag, text_of};

/// Holds the pattern on a block round the list, until [`settle`] has read it.
const PATTERN: &str = "data-list";
/// What stands before and after a number, where that is not just a full stop.
const BEFORE: &str = "data-before";
const AFTER: &str = "data-after";
/// The level of the heading that clauses count under.
const OVER: &str = "data-over";
/// On a link that says the number of the item it leads to.
const ITEM: &str = "data-item";
/// Before the numbers of clauses and the name of an item, where Typst's HTML
/// writer has no numbers to say.
const MARK: char = '\u{e001}';

/// How the numbers of one list show, such as `(a)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Form {
    /// Typst's sign for it: `1`, `a`, `A`, `i` or `I`.
    pub(crate) kind: char,
    pub(crate) before: String,
    pub(crate) after: String,
    /// The level of the heading whose number `before` is, for clauses.
    pub(crate) over: Option<usize>,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            kind: '1',
            before: String::new(),
            after: ".".into(),
            over: None,
        }
    }
}

impl Form {
    /// The form of a list [`settle`] has seen to.
    pub(crate) fn of(list: &HtmlElement) -> Self {
        let kind = attr(list, "type").and_then(|t| t.chars().next());
        let around = |name| attr(list, name).map(str::to_owned);
        Self {
            kind: kind.unwrap_or('1'),
            before: around(BEFORE).unwrap_or_default(),
            after: around(AFTER).unwrap_or_else(|| ".".into()),
            over: attr(list, OVER).and_then(|level| level.parse().ok()),
        }
    }

    /// A number in letters: a to z, then aa, ab and so on.
    pub(crate) fn letters(&self, mut n: i64) -> String {
        let mut out = String::new();
        while n > 0 {
            n -= 1;
            out.insert(0, char::from(b'a' + (n % 26) as u8));
            n /= 26;
        }
        if self.kind == 'A' {
            out.make_ascii_uppercase();
        }
        format!("{}{out}{}", self.before, self.after)
    }

    fn plain_around(&self) -> bool {
        self.before.is_empty() && self.after == "."
    }

    /// The name CSS has for the kind.
    fn css(&self) -> &'static str {
        match self.kind {
            'a' => "lower-alpha",
            'A' => "upper-alpha",
            'i' => "lower-roman",
            'I' => "upper-roman",
            _ => "decimal",
        }
    }
}

/// `source` as Typst's HTML writer is to read it: the rules that count items
/// go by places on the pages there are none of. Each stands in for one as
/// long as itself, so that all other places stay.
pub(crate) fn in_html(source: Source) -> Source {
    let text = source.text();
    let (items, clauses) = (ITEMS.trim_end(), text.contains(CLAUSES));
    if !clauses && !text.contains(items) {
        return source;
    }
    let as_long = |other: String, as_this: &str| {
        let more = as_this.len().saturating_sub(other.len());
        other + &" ".repeat(more)
    };
    let refers = items.find("#show ref").map_or("", |at| &items[at..]);
    let says = refers
        .find("link(it.target, ")
        .map_or("", |at| &refers[..at]);
    let named = format!("{says}link(it.target, \"{MARK}\" + str(it.target)) }} }}");
    let inner = format!("\"{MARK}1\"");
    let text = text
        .replace(items, &as_long(named, items))
        .replace(CLAUSES, &as_long(inner, CLAUSES));
    Source::new(source.id(), text)
}

/// The item that the link `el` says the number of, by its id.
pub(crate) fn item_of(el: &HtmlElement) -> Option<&str> {
    attr(el, ITEM)?;
    attr(el, "href")?.strip_prefix('#')
}

/// The items that links in `el` say the numbers of, with those.
pub(crate) fn items_in(el: &HtmlElement, out: &mut Vec<(String, String)>) {
    if let Some(id) = item_of(el) {
        out.push((id.to_owned(), text_of(el)));
    }
    for child in &el.children {
        if let HtmlNode::Element(child) = child {
            items_in(child, out);
        }
    }
}

/// Adds the rule that keeps the patterns to `library`.
pub(crate) fn keep_patterns(library: &mut Library) {
    library.styles.push(Recipe::new(
        Some(Selector::Elem(EnumElem::ELEM, None)),
        Transformation::Func(Func::from(&KEEP)),
        Span::detached(),
    ));
}

static KEEP: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let Ok(styles) = context.styles() else {
            return Ok(it.into_value());
        };
        // A drawing that goes in as a picture is laid out as on the page.
        if !styles.get(TargetElem::target).is_html() {
            return Ok(it.into_value());
        }
        let list = it.to_packed::<EnumElem>();
        let Some(Numbering::Pattern(pattern)) = list.map(|l| l.numbering.get_ref(styles)) else {
            return Ok(it.into_value());
        };
        let before = pattern.pieces.first().map_or("", |p| p.0.as_str());
        let kinds: String = pattern
            .pieces
            .iter()
            .map(|(_, system)| {
                let sign = system.shorthand();
                sign.filter(|s| matches!(*s, "a" | "A" | "i" | "I"))
                    .unwrap_or("1")
            })
            .collect();
        let written = format!("{kinds}\n{before}\n{}", pattern.suffix);
        if written == "1\n\n." {
            return Ok(it.into_value());
        }
        let held = HtmlElem::new(typst_html::tag::div)
            .with_attr(HtmlAttr::constant(PATTERN), written)
            .with_body(Some(it));
        Ok(held.pack().into_value())
    }),
    name: "numbers",
    title: "Numbers",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

/// Writes on each list how it counts, as HTML says it, and takes away what
/// the rule put round it. References to items get the words they have on the
/// pages, which are in `said` by their names.
pub(crate) fn settle(document: &mut HtmlDocument, said: impl FnOnce() -> BTreeMap<String, String>) {
    let mut forms = Vec::new();
    let headings = numbered(document);
    let mut over = Over {
        headings: headings.into_iter(),
        last: None,
    };
    inside(document.root_mut(), 0, &mut forms, &mut over);
    let mut said = Said::Not(said);
    refer(document.root_mut(), &mut said);
    if forms.is_empty() {
        return;
    }
    let mut css = String::new();
    for (n, form) in forms.iter().enumerate() {
        let _ = write!(
            css,
            "@counter-style {}{{system:extends {};prefix:\"{}\";suffix:\"{}\"}}",
            style(n),
            form.css(),
            quoted(&form.before),
            quoted(&format!("{} ", form.after)),
        );
    }
    let root = document.root_mut();
    let head = root.children.make_mut().iter_mut().find_map(|c| match c {
        HtmlNode::Element(e) if tag(e) == "head" => Some(e),
        _ => None,
    });
    if let Some(head) = head {
        let mut el = HtmlElement::new(HtmlTag::constant("style"));
        el.children.push(HtmlNode::text(css, el.span));
        head.children.push(HtmlNode::Element(el));
    }
}

/// The name of the `n`th way of counting in the page's own CSS.
fn style(n: usize) -> String {
    format!("quoin-list-{}", n + 1)
}

/// Whether this is the CSS that [`settle`] adds.
pub(crate) fn is_ours(css: &str) -> bool {
    css.starts_with("@counter-style ")
}

/// Text for a CSS string, in codes, so nothing in it can end the string.
fn quoted(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        let _ = write!(out, "\\{:x} ", c as u32);
        out
    })
}

/// `level` counts the numbered lists around `el`.
fn inside(el: &mut HtmlElement, level: usize, forms: &mut Vec<Form>, over: &mut Over) {
    if let Some(at) = heading_level(el)
        && over.headings.next() == Some(true)
        && let Some(number) = text_of(el).split_whitespace().next()
    {
        over.last = Some((at, format!("{}.", number.trim_end_matches('.'))));
    }
    if !el
        .children
        .iter()
        .any(|c| matches!(c, HtmlNode::Element(_)))
    {
        return;
    }
    let mut out = Vec::with_capacity(el.children.len());
    for node in std::mem::take(&mut el.children) {
        let HtmlNode::Element(mut child) = node else {
            out.push(node);
            continue;
        };
        let Some(form) = attr(&child, PATTERN).map(|p| at_level(p, level, over)) else {
            let below = level + usize::from(tag(&child) == "ol");
            inside(&mut child, below, forms, over);
            out.push(HtmlNode::Element(child));
            continue;
        };
        for mut held in std::mem::take(&mut child.children) {
            if let HtmlNode::Element(list) = &mut held {
                write_on(list, &form, forms);
                inside(list, level + 1, forms, over);
            }
            out.push(held);
        }
    }
    el.children = out.into_iter().collect();
}

/// What a pattern says of the lists `level` deep. The last kind goes for
/// every level below it too.
fn at_level(pattern: &str, level: usize, over: &Over) -> Form {
    if pattern == format!("1\n{MARK}\n") {
        return clause(level, over);
    }
    let mut parts = pattern.splitn(3, '\n');
    let kinds: Vec<char> = parts.next().unwrap_or_default().chars().collect();
    Form {
        kind: kinds.get(level).or(kinds.last()).copied().unwrap_or('1'),
        before: parts.next().unwrap_or_default().into(),
        after: parts.next().unwrap_or_default().into(),
        over: None,
    }
}

/// How clauses count `level` lists deep, as [`CLAUSES`] has it.
fn clause(level: usize, over: &Over) -> Form {
    let kind = ['1', 'a', 'i', 'A'].get(level).copied().unwrap_or('1');
    if level > 0 {
        return Form {
            kind,
            before: "(".into(),
            after: ")".into(),
            over: None,
        };
    }
    let (at, before) = over.last.clone().unzip();
    Form {
        kind,
        before: before.unwrap_or_default(),
        after: String::new(),
        over: at,
    }
}

/// The headings that lists stand under.
struct Over {
    /// Whether each has a number, in their order.
    headings: std::vec::IntoIter<bool>,
    /// The level and number of the last that has one.
    last: Option<(usize, String)>,
}

/// Whether each heading in `document` has a number. Nothing when it cannot be
/// told which of its headings are which.
fn numbered(document: &HtmlDocument) -> Vec<bool> {
    fn count(el: &HtmlElement) -> usize {
        let inside = el.children.iter().map(|c| match c {
            HtmlNode::Element(child) => count(child),
            _ => 0,
        });
        usize::from(heading_level(el).is_some()) + inside.sum::<usize>()
    }
    let all = document.introspector().query(&HeadingElem::ELEM.select());
    if count(document.root()) != all.len() {
        return Vec::new();
    }
    let has = |heading: &Content| {
        let heading = heading.to_packed::<HeadingElem>();
        heading.is_some_and(|h| h.numbering.get_ref(StyleChain::default()).is_some())
    };
    all.iter().map(has).collect()
}

/// What references say on the pages, read when it is first asked for.
enum Said<F> {
    Not(F),
    Is(BTreeMap<String, String>),
    Gone,
}

impl<F: FnOnce() -> BTreeMap<String, String>> Said<F> {
    fn get(&mut self, name: &str) -> Option<&str> {
        *self = match std::mem::replace(self, Self::Gone) {
            Self::Not(read) => Self::Is(read()),
            read => read,
        };
        match self {
            // One may have words before the number, `@name[clause]`.
            Self::Is(all) => (all.range(name.to_owned()..))
                .map_while(|(written, words)| Some((written.strip_prefix(name)?, words)))
                .find(|(own, _)| own.is_empty() || own.starts_with('['))
                .and_then(|(_, words)| words.split_whitespace().next_back()),
            _ => None,
        }
    }
}

/// Has each link to an item say its number, as the pages do.
fn refer<F: FnOnce() -> BTreeMap<String, String>>(el: &mut HtmlElement, said: &mut Said<F>) {
    if tag(el) == "a"
        && let words = text_of(el)
        && let Some(name) = words.strip_prefix(MARK)
    {
        let number = said.get(name).unwrap_or(name);
        el.children = std::iter::once(HtmlNode::text(number, el.span)).collect();
        el.attrs.push(HtmlAttr::constant(ITEM), "");
        return;
    }
    if !(el.children.iter()).any(|c| matches!(c, HtmlNode::Element(_))) {
        return;
    }
    for child in el.children.make_mut() {
        if let HtmlNode::Element(child) = child {
            refer(child, said);
        }
    }
}

fn write_on(list: &mut HtmlElement, form: &Form, forms: &mut Vec<Form>) {
    if form.kind != '1' {
        list.attrs
            .push(HtmlAttr::constant("type"), form.kind.to_string());
    }
    if form.plain_around() {
        return;
    }
    let n = forms.iter().position(|f| f == form).unwrap_or_else(|| {
        forms.push(form.clone());
        forms.len() - 1
    });
    let attrs = [
        (BEFORE, form.before.clone()),
        (AFTER, form.after.clone()),
        ("style", format!("list-style-type: {}", style(n))),
    ];
    for (name, value) in attrs {
        list.attrs.push(HtmlAttr::constant(name), value);
    }
    if let Some(level) = form.over {
        list.attrs.push(HtmlAttr::constant(OVER), level.to_string());
    }
}
