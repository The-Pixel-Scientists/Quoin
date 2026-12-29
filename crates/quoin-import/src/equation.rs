// SPDX-License-Identifier: AGPL-3.0-or-later
//! One equation that was copied from a web page or from Word (issue #568).

use roxmltree::{Document, ParsingOptions};

use crate::{odt, omml, tex_math};

/// More than this is no equation that anybody wrote.
const MOST: usize = 200_000;

/// An equation as Typst has it, from the LaTeX of it that a page has, or its
/// MathML or Word's own `xml` where there is no LaTeX or a command in it is
/// not known. `None` when none of it can be read.
pub fn equation(tex: Option<&str>, xml: Option<&str>) -> Option<String> {
    let short = |s: &&str| s.len() <= MOST;
    let from_tex = tex.filter(short).map(|t| tex_math::convert(bare(t)));
    let whole = from_tex.as_ref().filter(|t| t.unknown.is_empty());
    let made = match whole {
        Some(whole) => Some(whole.typst.clone()),
        None => xml
            .filter(short)
            .and_then(from_xml)
            .or(from_tex.map(|t| t.typst)),
    };
    let made = made?;
    // Quoin keeps one equation on one line.
    let made = made.split_whitespace().collect::<Vec<_>>().join(" ");
    (!made.is_empty()).then_some(made)
}

/// Wikipedia has each of its equations in braces with its size, and some
/// pages have the signs that stand round one in LaTeX.
fn bare(tex: &str) -> &str {
    let mut tex = tex.trim();
    for (open, close) in [("$$", "$$"), ("$", "$"), ("\\[", "\\]"), ("\\(", "\\)")] {
        let inside = tex.strip_prefix(open).and_then(|t| t.strip_suffix(close));
        if let Some(inside) = inside {
            tex = inside.trim();
        }
    }
    let sized = tex.strip_prefix('{').and_then(|t| t.strip_suffix('}'));
    let size = ["\\displaystyle", "\\textstyle"];
    let inside = sized.and_then(|t| size.iter().find_map(|s| t.trim_start().strip_prefix(s)));
    inside.map_or(tex, str::trim)
}

fn from_xml(xml: &str) -> Option<String> {
    let tree = read(xml)?;
    match odt::formula(tree.root_element()) {
        // Word's reader does the rest, as it does for LibreOffice's files.
        Some(formula) => office(&read(&format!(
            "<m:oMathPara xmlns:m=\"m\">{formula}</m:oMathPara>"
        ))?),
        None => office(&tree),
    }
}

fn read(xml: &str) -> Option<Document<'_>> {
    let options = ParsingOptions {
        nodes_limit: 50_000,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(xml, options).ok()
}

/// The equations in what Word wrote, one after another.
fn office(tree: &Document) -> Option<String> {
    let all = tree
        .descendants()
        .filter(|n| n.tag_name().name() == "oMath");
    let made: Vec<String> = all.filter_map(omml::convert).collect();
    (!made.is_empty()).then(|| made.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATHML: &str = r#"<math xmlns="http://www.w3.org/1998/Math/MathML" display="block"><semantics><mrow><mi>E</mi><mo>=</mo><mi>m</mi><msup><mi>c</mi><mn>2</mn></msup></mrow><annotation encoding="application/x-tex">E=mc^2</annotation></semantics></math>"#;

    #[test]
    fn latex_first_and_then_mathml() {
        let is = |tex, xml, made: &str| assert_eq!(equation(tex, xml).as_deref(), Some(made));
        is(Some("E=mc^2"), None, "E = m c^2");
        is(None, Some(MATHML), "E = m c^2");
        is(Some("{\\displaystyle E=mc^{2}}"), None, "E = m c^2");
        is(Some("\\[ E=mc^2 \\]"), None, "E = m c^2");
        // A command of the page's own is not known here, but MathML has none.
        is(Some("\\energy=mc^2"), Some(MATHML), "E = m c^2");
        assert_eq!(equation(None, Some("<p>E</p>")), None);
        assert_eq!(equation(None, Some("<math>")), None);
        assert_eq!(equation(None, None), None);
    }

    #[test]
    fn words_own() {
        let xml = r#"<m:oMathPara xmlns:m="x"><m:oMath><m:sSup><m:e><m:r><m:t>c</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:oMath></m:oMathPara>"#;
        assert_eq!(equation(None, Some(xml)).as_deref(), Some("c^2"));
    }
}
