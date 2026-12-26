// SPDX-License-Identifier: AGPL-3.0-or-later
//! References that say which page a thing is on, "page 5", in files that Typst
//! writes no pages for (issue #448). Typst stops at one there. So a link
//! stands in its place, and gets the words that the pages have.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use typst::Library;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Recipe,
    Scope, Selector, TargetElem, Transformation,
};
use typst::model::{LinkElem, LinkTarget, RefElem, RefForm};
use typst::syntax::Span;
use typst::text::TextElem;
use typst_html::{HtmlAttr, HtmlElement, HtmlNode};

use crate::dom::{attr, tag, text_of};

/// Before the name of the thing, until [`settle`] has read it.
const MARK: char = '\u{e002}';
/// On a link that says the page of what it leads to.
const PAGE: &str = "data-page";

/// Adds the rule to `library`.
pub(crate) fn keep(library: &mut Library) {
    library.styles.push(Recipe::new(
        Some(Selector::Elem(RefElem::ELEM, None)),
        Transformation::Func(Func::from(&LINK)),
        Span::detached(),
    ));
}

static LINK: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let Ok(styles) = context.styles() else {
            return Ok(it.into_value());
        };
        let paged = !styles.get(TargetElem::target).is_html();
        let target = match it.to_packed::<RefElem>() {
            Some(it) if !paged && it.form.get(styles) == RefForm::Page => it.target,
            _ => return Ok(it.into_value()),
        };
        let words = TextElem::packed(format!("{MARK}{}", target.resolve()));
        let link = LinkElem::new(LinkTarget::Label(target), words);
        Ok(link.pack().spanned(it.span()).into_value())
    }),
    name: "page-of",
    title: "Page of",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

/// Whether there is a reference to a page in `el`.
pub(crate) fn any(el: &HtmlElement) -> bool {
    el.children.iter().any(|c| match c {
        HtmlNode::Element(e) => tag(e) == "a" && text_of(e).starts_with(MARK) || any(e),
        _ => false,
    })
}

/// Gives each its words from `said`, which has them by how they are written.
pub(crate) fn settle(el: &mut HtmlElement, said: &BTreeMap<String, String>) {
    for child in el.children.make_mut() {
        let HtmlNode::Element(child) = child else {
            continue;
        };
        let words = text_of(child);
        let Some(name) = words.strip_prefix(MARK).filter(|_| tag(child) == "a") else {
            settle(child, said);
            continue;
        };
        let words = said.get(&format!("{name}(page)"));
        let words = words.map_or("page", String::as_str);
        child.children = std::iter::once(HtmlNode::text(words, child.span)).collect();
        child.attrs.push(HtmlAttr::constant(PAGE), "");
    }
}

/// What a link that says a page has before the number, and the number.
pub(crate) fn halves(el: &HtmlElement) -> Option<(String, String)> {
    attr(el, PAGE)?;
    let words = text_of(el);
    let at = words.rfind(char::is_whitespace)?;
    let gap = words[at..].chars().next()?.len_utf8();
    let (before, number) = words.split_at(at + gap);
    Some((before.to_owned(), number.to_owned()))
}
