// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a document's numbered lists count: 1, 2, 3, or letters, or Roman
//! numerals (issue #257). Typst's HTML writer leaves `enum`'s `numbering`
//! out, so it is written down here for the exports that start from HTML.

use std::fmt::Write as _;
use std::sync::LazyLock;

use typst::Library;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Recipe,
    Scope, Selector, TargetElem, Transformation,
};
use typst::model::{EnumElem, Numbering};
use typst::syntax::Span;
use typst_html::{HtmlAttr, HtmlDocument, HtmlElem, HtmlElement, HtmlNode, HtmlTag};

use crate::dom::{attr, tag};

/// Holds the pattern on a block round the list, until [`settle`] has read it.
const PATTERN: &str = "data-list";
/// What stands before and after a number, where that is not just a full stop.
const BEFORE: &str = "data-before";
const AFTER: &str = "data-after";

/// How the numbers of one list show, such as `(a)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Form {
    /// Typst's sign for it: `1`, `a`, `A`, `i` or `I`.
    pub(crate) kind: char,
    pub(crate) before: String,
    pub(crate) after: String,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            kind: '1',
            before: String::new(),
            after: ".".into(),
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
/// the rule put round it.
pub(crate) fn settle(document: &mut HtmlDocument) {
    let mut forms = Vec::new();
    inside(document.root_mut(), 0, &mut forms);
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
fn inside(el: &mut HtmlElement, level: usize, forms: &mut Vec<Form>) {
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
        let Some(form) = attr(&child, PATTERN).map(|p| at_level(p, level)) else {
            let below = level + usize::from(tag(&child) == "ol");
            inside(&mut child, below, forms);
            out.push(HtmlNode::Element(child));
            continue;
        };
        for mut held in std::mem::take(&mut child.children) {
            if let HtmlNode::Element(list) = &mut held {
                write_on(list, &form, forms);
                inside(list, level + 1, forms);
            }
            out.push(held);
        }
    }
    el.children = out.into_iter().collect();
}

/// What a pattern says of the lists `level` deep. The last kind goes for
/// every level below it too.
fn at_level(pattern: &str, level: usize) -> Form {
    let mut parts = pattern.splitn(3, '\n');
    let kinds: Vec<char> = parts.next().unwrap_or_default().chars().collect();
    Form {
        kind: kinds.get(level).or(kinds.last()).copied().unwrap_or('1'),
        before: parts.next().unwrap_or_default().into(),
        after: parts.next().unwrap_or_default().into(),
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
}
