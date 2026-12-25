// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines over and under maths, such as the bar of a mean, and fractions with
//! a slanted line. Typst leaves these out of MathML, with half the fraction,
//! and the exports to Word, LaTeX, EPUB and the web start from that. Here
//! they are said in ways that MathML has.

use std::sync::LazyLock;

use typst::Library;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Recipe,
    Scope, Selector, SequenceElem, TargetElem, Transformation,
};
use typst::math::{Accent, AccentElem, FracElem, FracStyle, OverlineElem, UnderlineElem};
use typst::syntax::Span;

/// The lines, as marks that go over or under a letter.
const OVER: char = '\u{305}';
const UNDER: char = '\u{332}';

/// Adds the rule that keeps them to `library`.
pub(crate) fn keep(library: &mut Library) {
    for elem in [OverlineElem::ELEM, UnderlineElem::ELEM, FracElem::ELEM] {
        library.styles.push(Recipe::new(
            Some(Selector::Elem(elem, None)),
            Transformation::Func(Func::from(&KEEP)),
            Span::detached(),
        ));
    }
}

static KEEP: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let Ok(styles) = context.styles() else {
            return Ok(it.into_value());
        };
        // A drawing that goes in as a picture has them as they are.
        if !styles.get(TargetElem::target).is_html() {
            return Ok(it.into_value());
        }
        let line = |body: &Content, mark| AccentElem::new(body.clone(), Accent(mark)).pack();
        let said = if let Some(over) = it.to_packed::<OverlineElem>() {
            line(&over.body, OVER)
        } else if let Some(under) = it.to_packed::<UnderlineElem>() {
            line(&under.body, UNDER)
        } else if let Some(frac) = it.to_packed::<FracElem>()
            && frac.style.get(styles) == FracStyle::Skewed
        {
            // On one line it needs the brackets that a slant does without.
            let many = |c: &Content| c.is::<SequenceElem>();
            FracElem::new(frac.num.clone(), frac.denom.clone())
                .with_style(FracStyle::Horizontal)
                .with_num_deparenthesized(many(&frac.num))
                .with_denom_deparenthesized(many(&frac.denom))
                .pack()
        } else {
            return Ok(it.into_value());
        };
        Ok(said.spanned(it.span()).into_value())
    }),
    name: "maths-lines",
    title: "Lines in maths",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};
