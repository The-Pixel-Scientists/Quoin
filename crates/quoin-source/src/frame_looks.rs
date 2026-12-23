// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a frame is drawn (#189): its colour, the line round it, its corners
//! and shape, and the picture it holds.
//!
//! A frame's look is written in its own call, `#frame(..., fill:
//! rgb("#dde8f5"), radius: 3mm)[...]`, and a picture is an `image` that is
//! as wide and high as the frame, so it fits when the frame is resized.

use std::ops::Range;

use typst_syntax::{SyntaxKind, SyntaxNode, ast};

use crate::frames::{millimetres, named, trimmed};
use crate::{
    COLOURS, Document, EditError, HOUSE_VALUES, Patch, callee_name, find_node_at, string_literal,
};

/// A colour as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colour(String);

impl Colour {
    /// Six digits or letters a to f after a `#`, and nothing else.
    pub fn new(hex: &str) -> Option<Self> {
        let digits = hex.strip_prefix('#')?;
        (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| Self(hex.to_ascii_lowercase()))
    }

    fn typst(&self) -> String {
        format!("rgb(\"{}\")", self.0)
    }
}

/// A line round a frame. What is left out stays as it is written, or is 1 pt
/// and black where there was no line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Border {
    pub colour: Option<Colour>,
    /// How thick it is, in points.
    pub width: Option<f64>,
}

/// How a frame is drawn. What is left out stays as it is, and `Some(None)`
/// takes a colour or a line away.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub fill: Option<Option<Colour>>,
    pub border: Option<Option<Border>>,
    /// How far its corners are rounded, in points.
    pub radius: Option<f64>,
    /// The space between its edge and what it holds, in points.
    pub inset: Option<f64>,
    pub ellipse: Option<bool>,
}

/// A picture that fits its frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramePicture {
    /// The file, from the top of the document's folder.
    pub path: String,
    /// Words for people who cannot see it.
    pub alt: String,
    /// It covers the whole frame, and loses what falls outside.
    pub crop: bool,
}

/// What a frame holds, as its source says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holds {
    Nothing,
    Picture(FramePicture),
    /// Words, or anything else.
    Words,
}

/// What the frame `call` holds.
pub(crate) fn holds(call: &SyntaxNode) -> Holds {
    let Some(body) = body(call) else {
        return Holds::Words;
    };
    // What is between the brackets, but for spaces.
    let inside: Vec<&SyntaxNode> = body
        .children()
        .filter(|c| c.kind() == SyntaxKind::Markup)
        .flat_map(|c| c.children())
        .filter(|c| !matches!(c.kind(), SyntaxKind::Space | SyntaxKind::Parbreak))
        .collect();
    match inside[..] {
        [] => Holds::Nothing,
        [hash, image] if hash.kind() == SyntaxKind::Hash => {
            picture(image).map_or(Holds::Words, Holds::Picture)
        }
        _ => Holds::Words,
    }
}

/// The width and the colour of the line `stroke`, as they are written.
/// Nothing when it says more, such as dashes, which Quoin would not write
/// back.
fn line(stroke: Option<&SyntaxNode>) -> Option<(Option<String>, Option<String>)> {
    let is_colour = |node: &SyntaxNode| match node.kind() {
        SyntaxKind::Ident => HOUSE_VALUES.contains(&node.leaf_text().as_str()),
        SyntaxKind::FuncCall => {
            let name = node.children().next().and_then(callee_name);
            name.is_some_and(|n| COLOURS.contains(&n.as_str()))
        }
        _ => false,
    };
    let Some(stroke) = stroke else {
        return Some((None, None));
    };
    let mut parts = match stroke.kind() {
        SyntaxKind::None => return Some((None, None)),
        SyntaxKind::Binary => {
            if !stroke.children().any(|c| c.kind() == SyntaxKind::Plus) {
                return None;
            }
            stroke
                .children()
                .filter(|c| !c.kind().is_trivia() && c.kind() != SyntaxKind::Plus)
                .collect()
        }
        _ => vec![stroke],
    };
    let mut take = |wanted: &dyn Fn(&SyntaxNode) -> bool| {
        let at = parts.iter().position(|p| wanted(p))?;
        Some(parts.remove(at).full_text().to_string())
    };
    let width = take(&|p| p.kind() == SyntaxKind::Numeric);
    let colour = take(&is_colour);
    parts.is_empty().then_some((width, colour))
}

/// Whether the line round the frame `call` can be changed without losing
/// some of it.
pub(crate) fn plain_line(call: &SyntaxNode) -> bool {
    line(named(call, "stroke")).is_some()
}

/// The same for its corners, which may each have a size.
pub(crate) fn plain_corners(call: &SyntaxNode) -> bool {
    named(call, "radius").is_none_or(|r| r.kind() != SyntaxKind::Dict)
}

/// The content block a call ends with.
fn body(call: &SyntaxNode) -> Option<&SyntaxNode> {
    call.children()
        .find(|c| c.kind() == SyntaxKind::Args)?
        .children()
        .last()
        .filter(|c| c.kind() == SyntaxKind::ContentBlock)
}

/// What a string says, with its escapes undone.
fn text(node: &SyntaxNode) -> Option<String> {
    Some(node.cast::<ast::Str>()?.get().to_string())
}

/// The picture an `image` call shows. Nothing when it says more about it
/// than Quoin would write back.
fn picture(call: &SyntaxNode) -> Option<FramePicture> {
    if call.kind() != SyntaxKind::FuncCall
        || call.children().next().and_then(callee_name).as_deref() != Some("image")
    {
        return None;
    }
    let args = call.children().find(|c| c.kind() == SyntaxKind::Args)?;
    let mut path = None;
    for arg in args.children() {
        match arg.kind() {
            SyntaxKind::Str if path.is_none() => path = text(arg),
            SyntaxKind::Named => {
                let name = arg.children().next()?.leaf_text();
                if !matches!(name.as_str(), "width" | "height" | "fit" | "alt") {
                    return None;
                }
            }
            SyntaxKind::LeftParen
            | SyntaxKind::RightParen
            | SyntaxKind::Comma
            | SyntaxKind::Space => {}
            _ => return None,
        }
    }
    // One with a size of its own does not follow the frame's.
    let whole = |side| named(call, side).is_some_and(|v| v.leaf_text() == "100%");
    if !whole("width") || !whole("height") {
        return None;
    }
    let words = |name| match named(call, name) {
        Some(value) => text(value).map(Some),
        None => Some(None),
    };
    Some(FramePicture {
        path: path?,
        alt: words("alt")?.unwrap_or_default(),
        crop: words("fit")?.is_none_or(|fit| fit == "cover"),
    })
}

impl Document {
    /// Patch to change how the frame at `call` is drawn.
    pub fn set_look(&self, call: Range<usize>, look: &Look) -> Result<Patch, EditError> {
        let node = find_node_at(self.src.root(), 0, call.start + 1, SyntaxKind::FuncCall)
            .ok_or(EditError::WrongKind)?;
        if look.radius.is_some() && !plain_corners(node) {
            return Err(EditError::Locked);
        }
        let mut args: Vec<(&str, String)> = Vec::new();
        if let Some(fill) = &look.fill {
            let fill = fill.as_ref().map(Colour::typst);
            args.push(("fill", fill.unwrap_or("none".into())));
        }
        if let Some(border) = &look.border {
            let (width, colour) = line(named(node, "stroke")).ok_or(EditError::Locked)?;
            let line = match border {
                Some(b) if !b.width.is_none_or(in_reach) => return Err(EditError::OutOfBounds),
                Some(b) => {
                    let width = b.width.map(|w| format!("{}pt", trimmed(w))).or(width);
                    let colour = b.colour.as_ref().map(Colour::typst).or(colour);
                    format!(
                        "{} + {}",
                        width.as_deref().unwrap_or("1pt"),
                        colour.as_deref().unwrap_or("black")
                    )
                }
                None => "none".into(),
            };
            args.push(("stroke", line));
        }
        for (name, value) in [("radius", look.radius), ("inset", look.inset)] {
            match value {
                Some(pt) if !in_reach(pt) => return Err(EditError::OutOfBounds),
                Some(pt) => args.push((name, millimetres(pt))),
                None => {}
            }
        }
        if let Some(ellipse) = look.ellipse {
            let shape = if ellipse { "ellipse" } else { "rectangle" };
            args.push(("shape", format!("\"{shape}\"")));
        }
        self.set_frame_args(call, |name, written| {
            let (_, value) = args.iter().find(|(n, _)| *n == name)?;
            // A frame that never had one needs no word about it. An inset
            // of nothing is a choice, since a frame with a colour has some.
            let usual = matches!(
                (name, value.as_str()),
                ("fill" | "stroke", "none") | ("radius", "0mm") | ("shape", "\"rectangle\"")
            );
            (written.is_some() || !usual).then(|| value.clone())
        })
    }

    /// Patch to put `picture` in the frame at `call`, which holds nothing
    /// or another picture.
    pub fn fill_frame(
        &self,
        call: Range<usize>,
        picture: &FramePicture,
    ) -> Result<Patch, EditError> {
        self.movable_frame(&call)?;
        let frames = self.frames();
        let frame = frames
            .iter()
            .find(|f| f.range == call)
            .filter(|f| f.holds != Holds::Words && f.link.is_none())
            .ok_or(EditError::WrongKind)?;
        let node = find_node_at(
            self.src.root(),
            0,
            frame.range.start + 1,
            SyntaxKind::FuncCall,
        )
        .ok_or(EditError::WrongKind)?;
        let body = body(node).ok_or(EditError::WrongKind)?;
        let path = format!("/{}", picture.path.trim_start_matches('/'));
        let alt = match picture.alt.trim() {
            "" => String::new(),
            words => format!(", alt: {}", string_literal(words)),
        };
        Ok(Patch {
            range: call.end - body.len() + 1..call.end - 1,
            text: format!(
                "#image({}, width: 100%, height: 100%, fit: \"{}\"{alt})",
                string_literal(&path),
                if picture.crop { "cover" } else { "contain" },
            ),
        })
    }
}

/// Whether a line, a corner or a space may be `pt` points: none at all, up
/// to more than any page has.
fn in_reach(pt: f64) -> bool {
    (0.0..=5000.0).contains(&pt)
}
