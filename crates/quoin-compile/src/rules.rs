// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines across the page. Typst draws them on pages and leaves them out of
//! HTML, which the exports to Word, LaTeX, EPUB and the web start from.

use std::sync::LazyLock;

use typst::Library;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Recipe,
    Scope, Selector, StyleChain, TargetElem, Transformation,
};
use typst::layout::Angle;
use typst::syntax::Span;
use typst::visualize::LineElem;
use typst_html::HtmlElem;

/// Adds the rule that writes a level line as HTML's own to `library`.
pub(crate) fn keep(library: &mut Library) {
    library.styles.push(Recipe::new(
        Some(Selector::Elem(LineElem::ELEM, None)),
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
        // One inside a drawing goes in with the drawing.
        let html = styles.get(TargetElem::target).is_html();
        let level = it.to_packed::<LineElem>().is_some_and(|line| {
            let plain = StyleChain::default();
            line.end.get(plain).is_none() && line.angle.get(plain) == Angle::zero()
        });
        Ok(match html && level {
            true => HtmlElem::new(typst_html::tag::hr).pack(),
            false => it,
        }
        .into_value())
    }),
    name: "line",
    title: "Line",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};
