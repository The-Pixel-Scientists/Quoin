// SPDX-License-Identifier: AGPL-3.0-or-later
//! A picture's alt text, its width, and the side it stands on (issue #276),
//! as arguments of its `image` and an `align` around it.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind, ast};

use crate::wide::UNCOUNTED;
use crate::{Document, EditError, Patch, callee_name, string_literal};

/// What to change about a picture. What is `None` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureLook {
    /// Another file for it, as the document names it.
    pub path: Option<String>,
    pub alt: Option<String>,
    /// Such as `50%` of the width of the text, or `6cm`. Empty for the
    /// picture's own size.
    pub width: Option<String>,
    pub stands: Option<Stands>,
    /// Whether it runs across all the columns of the page.
    pub across: Option<bool>,
}

/// Where a picture narrower than the text goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    Left,
    Middle,
    Right,
}

impl Stands {
    fn word(self) -> &'static str {
        match self {
            Stands::Left => "left",
            Stands::Middle => "center",
            Stands::Right => "right",
        }
    }
}

/// Whether `width` is a share of the text or a length that a page can have.
fn width_ok(width: &str) -> bool {
    let within = |unit: &str, most: f64| {
        width
            .strip_suffix(unit)
            .filter(|n| n.chars().all(|c| c.is_ascii_digit() || c == '.'))
            .and_then(|n| n.parse::<f64>().ok())
            .is_some_and(|n| n > 0.0 && n <= most)
    };
    within("%", 100.0)
        || within("cm", 100.0)
        || within("mm", 1000.0)
        || within("in", 40.0)
        || within("pt", 2900.0)
}

/// The call the arguments `args` belong to, when it is `name`.
pub(crate) fn call_of<'a>(inside: &LinkedNode<'a>, name: &str) -> Option<LinkedNode<'a>> {
    let args = inside.parent().filter(|p| p.kind() == SyntaxKind::Args)?;
    let call = args.parent()?;
    let callee = call.children().next().and_then(|c| callee_name(c.get()))?;
    (call.kind() == SyntaxKind::FuncCall && callee == name).then(|| call.clone())
}

/// The arguments of a call, each with its name.
pub(crate) fn arguments<'a>(call: &LinkedNode<'a>) -> Vec<(Option<String>, LinkedNode<'a>)> {
    let args = call.children().find(|n| n.kind() == SyntaxKind::Args);
    let Some(args) = args else {
        return Vec::new();
    };
    let kept = |n: &LinkedNode| {
        !n.kind().is_trivia()
            && !matches!(
                n.kind(),
                SyntaxKind::LeftParen | SyntaxKind::RightParen | SyntaxKind::Comma
            )
    };
    args.children()
        .filter(kept)
        .map(|n| {
            let name = (n.kind() == SyntaxKind::Named)
                .then(|| n.children().next().map(|k| k.leaf_text().to_string()))
                .flatten();
            (name, n)
        })
        .collect()
}

/// Whether a figure says more than what is in it, such as a caption.
fn says_more(figure: &LinkedNode, source: &str) -> bool {
    let args = arguments(figure);
    let said = args.iter().filter(|(_, a)| &source[a.range()] != UNCOUNTED);
    said.count() != 1
}

/// Whether a label follows `call`, which gives it a name.
pub(crate) fn labelled(call: &LinkedNode) -> bool {
    let mut next = call.next_sibling();
    // Only a space may stand between, which `next_sibling` steps over.
    while let Some(node) = next {
        if node.kind() != SyntaxKind::Semicolon {
            return node.kind() == SyntaxKind::Label;
        }
        next = node.next_sibling();
    }
    false
}

/// A picture in the document whose file is written out in full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureUse {
    /// The `image(...)`, without a `#` before it.
    pub range: Range<usize>,
    /// The file, as written.
    pub path: String,
}

impl Document {
    /// Every picture whose file the source names, in source order.
    pub fn picture_uses(&self) -> Vec<PictureUse> {
        fn walk(node: &LinkedNode, out: &mut Vec<PictureUse>) {
            if node.kind() == SyntaxKind::FuncCall
                && node
                    .children()
                    .next()
                    .is_some_and(|c| c.leaf_text() == "image")
                && let Some((None, file)) = arguments(node).first()
                && let Some(file) = file.cast::<ast::Str>()
            {
                out.push(PictureUse {
                    range: node.range(),
                    path: file.get().to_string(),
                });
            }
            for kid in node.children() {
                walk(&kid, out);
            }
        }
        let mut out = Vec::new();
        walk(&LinkedNode::new(self.syntax()), &mut out);
        out
    }

    /// Patch to change how the picture whose `image(...)` is at `call` looks.
    pub fn set_picture(&self, call: Range<usize>, look: &PictureLook) -> Result<Patch, EditError> {
        let Some(on) = look.across else {
            let patch = self.set_picture_look(call, look)?;
            return Ok(match look.path {
                Some(_) => self.kept_level(patch),
                None => patch,
            });
        };
        // One after the other, as a single patch. A figure that runs across
        // has no side, so it is one before the side is changed, or after.
        let mut doc = Document::open(self.source(), self.config.clone());
        let mut at = call;
        for across in [!on, on] {
            let patch = if across {
                doc.set_across(at.clone(), on)?
            } else {
                doc.set_picture_look(at.clone(), look)?
            };
            // The call goes along with what changes before it or in it.
            let mut text = doc.source().to_string();
            text.replace_range(patch.range.clone(), &patch.text);
            let nth = doc
                .picture_uses()
                .iter()
                .position(|p| p.range.end == at.end);
            doc = Document::open(text, self.config.clone());
            let uses = doc.picture_uses();
            at = nth
                .and_then(|n| uses.get(n))
                .ok_or(EditError::WrongKind)?
                .range
                .clone();
        }
        Ok(Patch::between(self.source(), doc.source()))
    }

    fn set_picture_look(&self, call: Range<usize>, look: &PictureLook) -> Result<Patch, EditError> {
        self.owned_block_for(&call)?;
        if look
            .width
            .as_ref()
            .is_some_and(|w| !w.is_empty() && !width_ok(w))
        {
            return Err(EditError::OutOfBounds);
        }
        let root = LinkedNode::new(self.syntax());
        let image = find(&root, &call, &["image"]).ok_or(EditError::WrongKind)?;
        let s = self.source();

        let mut given: Vec<(Option<String>, String)> = Vec::new();
        for (name, node) in arguments(&image) {
            let set = match name.as_deref() {
                None => {
                    let path = look.path.as_deref().map(string_literal);
                    given.push((None, path.unwrap_or_else(|| s[node.range()].to_string())));
                    continue;
                }
                // What kind of file the other one was.
                Some("format") => look.path.is_some(),
                // A height set for another width would cut the picture.
                Some("width" | "height") => look.width.is_some(),
                Some("alt") => look.alt.is_some(),
                _ => false,
            };
            if !set {
                given.push((name, s[node.range()].to_string()));
            }
        }
        let mut add = |name: &str, value: String| {
            // The file comes first, then these in the order they are set.
            given.push((Some(name.into()), format!("{name}: {value}")));
        };
        if let Some(width) = look.width.as_ref().filter(|w| !w.is_empty()) {
            add("width", width.clone());
        }
        if let Some(alt) = &look.alt {
            add("alt", string_literal(alt));
        }
        let given: Vec<String> = given.into_iter().map(|(_, text)| text).collect();
        let changed = look.width.is_some() || look.alt.is_some() || look.path.is_some();
        let mut text = if changed {
            format!("image({})", given.join(", "))
        } else {
            s[image.range()].to_string()
        };

        let mut range = image.range();
        if let Some(stands) = look.stands {
            // An `align` with a side and the picture, and nothing more.
            let aligned = call_of(&image, "align").filter(|align| {
                let args = arguments(align);
                args.len() == 2
                    && args[1].1.range() == image.range()
                    && ["left", "center", "right", "start", "end"]
                        .contains(&s[args[0].1.range()].trim())
            });
            let held = aligned.unwrap_or_else(|| image.clone());
            let figure = call_of(&held, "figure");
            // A figure is only as wide as what is in it and always in the
            // middle, so a picture that goes to a side comes out of it. One
            // with a caption or a name needs its figure.
            if stands != Stands::Middle
                && let Some(figure) = &figure
                && (says_more(figure, s) || labelled(figure))
            {
                return Err(EditError::WrongKind);
            }
            range = figure.as_ref().unwrap_or(&held).range();
            text = match (stands, &figure) {
                (Stands::Middle, Some(_)) => {
                    range = held.range();
                    text
                }
                // Where one on its own is without being told.
                (Stands::Left, _) => text,
                _ => format!("align({}, {text})", stands.word()),
            };
        }
        Ok(Patch { range, text })
    }
}

/// The call at `call`, with or without its `#`, where it is one of `names`.
pub(crate) fn find<'a>(
    node: &LinkedNode<'a>,
    call: &Range<usize>,
    names: &[&str],
) -> Option<LinkedNode<'a>> {
    let at = node.range();
    if at.end < call.end || at.start > call.start + 1 {
        return None;
    }
    if node.kind() == SyntaxKind::FuncCall
        && at.end == call.end
        && names.contains(&node.children().next()?.leaf_text().as_str())
    {
        return Some(node.clone());
    }
    node.children().find_map(|c| find(&c, call, names))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    #[test]
    fn pictures_are_found_wherever_they_are() {
        let doc = Document::open(
            "#image(\"a.png\")\n\n#figure(\n  align(left, image(\"/b.svg\", alt: \"B\")),\n  caption: [One #box(image(\"c.png\"))],\n)\n\n#image(file)\n",
            Config::default(),
        );
        let uses = doc.picture_uses();
        let paths: Vec<_> = uses.iter().map(|u| u.path.as_str()).collect();
        assert_eq!(paths, ["a.png", "/b.svg", "c.png"]);
        assert_eq!(
            &doc.source()[uses[1].range.clone()],
            "image(\"/b.svg\", alt: \"B\")"
        );
    }
}
