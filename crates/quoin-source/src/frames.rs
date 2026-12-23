//! Frames on the page (#34): boxes people drag, size, turn and layer.
//!
//! Each frame is one call in the source, `#frame(x: 20mm, y: 30mm, width:
//! 60mm, height: 40mm)[...]`, to a function in [`FRAMES_FILE`], a small
//! Typst file Quoin copies into the document's folder. Moving a frame
//! changes only the values that moved, and a frame drawn over another comes
//! after it in the source.

use std::ops::Range;

use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::frame_looks::{Holds, holds, plain_corners, plain_line};
use crate::stories::plain_string;
use crate::{Document, EditError, Patch, callee_name, find_node_at};

/// The file that defines `frame`, at the top of the document's folder.
pub const FRAMES_FILE: &str = "quoin-frames.typ";

/// What [`FRAMES_FILE`] holds.
pub const FRAMES_TYPST: &str = include_str!("../typst/quoin-frames.typ");

/// The function's name in [`FRAMES_FILE`].
const FRAME: &str = "frame";

/// What a document that already has a `frame` of its own calls Quoin's.
const OTHER_NAME: &str = "quoin-frame";

/// What Quoin writes in a frame's call, in the order it writes them.
const ARGUMENTS: [&str; 10] = [
    "x", "y", "width", "height", "rotate", "fill", "stroke", "radius", "inset", "shape",
];

/// Points in a millimetre.
const PT_PER_MM: f64 = 72.0 / 25.4;

/// Where a frame goes: points from the page's top left corner, and degrees
/// clockwise. Values left out stay as they are.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Geometry {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub rotate: Option<f64>,
}

impl Geometry {
    /// Each value with its argument's name.
    fn values(&self) -> [(&'static str, Option<f64>); 5] {
        [
            ("x", self.x),
            ("y", self.y),
            ("width", self.width),
            ("height", self.height),
            ("rotate", self.rotate),
        ]
    }
}

/// Which way a frame moves in the stack of frames on its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Forward,
    Backward,
    Front,
    Back,
}

/// A frame's call in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameCall {
    /// The whole call, from its `#`.
    pub range: Range<usize>,
    /// Whether [`Document::set_frame`] can move it: the editor owns the
    /// call, and its place is written as plain lengths, not worked out by
    /// code or drawn by a loop.
    pub movable: bool,
    /// The name of the story it shares with the frames its text runs on
    /// to, when it is linked (see `stories.rs`).
    pub link: Option<String>,
    /// What it holds, which decides whether a picture can go in (#189).
    pub holds: Holds,
    /// False when its line, or its corners, are written in a way that
    /// changing them would lose some of, such as dashes.
    pub plain_line: bool,
    pub plain_corners: bool,
}

/// A length in points as Typst source, in millimetres to a hundredth.
pub(crate) fn millimetres(pt: f64) -> String {
    format!("{}mm", trimmed(pt / PT_PER_MM))
}

/// A number to two decimal places, without zeros it does not need.
pub(crate) fn trimmed(n: f64) -> String {
    let n = (n * 100.0).round() / 100.0;
    // Never "-0".
    format!("{}", if n == 0.0 { 0.0 } else { n })
}

/// `pt` points in the unit `written` uses, so that a frame placed in
/// centimetres by hand stays in centimetres.
fn length_like(pt: f64, written: &str) -> String {
    for (unit, size) in [("cm", PT_PER_MM * 10.0), ("in", 72.0), ("pt", 1.0)] {
        if written.ends_with(unit) {
            return format!("{}{unit}", trimmed(pt / size));
        }
    }
    millimetres(pt)
}

/// Whether `node` is a plain number with a unit, such as `-5mm`.
fn is_plain(node: &SyntaxNode) -> bool {
    match node.kind() {
        SyntaxKind::Numeric => !node.leaf_text().ends_with(['%', 'r']),
        SyntaxKind::Unary => node
            .children()
            .all(|c| matches!(c.kind(), SyntaxKind::Minus | SyntaxKind::Plus) || is_plain(c)),
        _ => false,
    }
}

/// A node's source, as written.
fn written_as(node: &SyntaxNode) -> String {
    if node.children().len() == 0 {
        return node.leaf_text().to_string();
    }
    node.children().map(written_as).collect()
}

/// The value node of the named argument `name` in a call.
pub(crate) fn named<'a>(call: &'a SyntaxNode, name: &str) -> Option<&'a SyntaxNode> {
    call.children()
        .filter(|c| c.kind() == SyntaxKind::Args)
        .flat_map(|args| args.children())
        .filter(|a| a.kind() == SyntaxKind::Named)
        .find(|a| a.children().next().is_some_and(|k| k.leaf_text() == name))
        .and_then(|a| a.children().last())
}

impl Document {
    /// What this document calls Quoin's `frame`, when it imports it.
    pub fn frame_name(&self) -> Option<String> {
        self.src
            .root()
            .children()
            .filter(|n| n.kind() == SyntaxKind::ModuleImport)
            .filter(|n| {
                n.children().any(|c| {
                    c.kind() == SyntaxKind::Str
                        && c.leaf_text()
                            .trim_matches('"')
                            .trim_start_matches(['/', '.'])
                            == FRAMES_FILE
                })
            })
            .filter_map(|n| n.children().find(|c| c.kind() == SyntaxKind::ImportItems))
            .flat_map(|items| items.children())
            .find_map(|item| {
                let names: Vec<String> = idents(item);
                (names.first().map(String::as_str) == Some(FRAME))
                    .then(|| names.last().cloned())
                    .flatten()
            })
    }

    /// Every frame's call, in the order they are drawn. A frame written
    /// inside another frame is not listed on its own.
    pub fn frames(&self) -> Vec<FrameCall> {
        fn walk(node: &SyntaxNode, offset: usize, name: &str, out: &mut Vec<Range<usize>>) {
            let mut o = offset;
            for c in node.children() {
                if c.kind() == SyntaxKind::FuncCall
                    && c.children().next().and_then(callee_name).as_deref() == Some(name)
                {
                    out.push(o..o + c.len());
                } else {
                    walk(c, o, name, out);
                }
                o += c.len();
            }
        }
        let Some(name) = self.frame_name() else {
            return Vec::new();
        };
        let mut calls = Vec::new();
        walk(self.src.root(), 0, &name, &mut calls);
        calls
            .into_iter()
            .map(|r| {
                let hash = self.source()[..r.start].ends_with('#');
                let range = r.start - usize::from(hash)..r.end;
                let call = find_node_at(self.src.root(), 0, r.start, SyntaxKind::FuncCall);
                let plain = call.is_some_and(|call| {
                    Geometry::default()
                        .values()
                        .iter()
                        .all(|(name, _)| named(call, name).is_none_or(is_plain))
                });
                FrameCall {
                    movable: hash && plain && self.owned_block_for(&range).is_ok(),
                    link: call.and_then(|c| named(c, "link")).and_then(plain_string),
                    holds: call.map_or(Holds::Words, holds),
                    plain_line: call.is_some_and(plain_line),
                    plain_corners: call.is_some_and(plain_corners),
                    range,
                }
            })
            .collect()
    }

    /// The frame at exactly `call`, if it can be moved.
    pub(crate) fn movable_frame(&self, call: &Range<usize>) -> Result<(), EditError> {
        match self.frames().iter().find(|f| f.range == *call) {
            Some(f) if f.movable => Ok(()),
            Some(_) => Err(EditError::Locked),
            None => Err(EditError::WrongKind),
        }
    }

    /// Patch to move, size or turn the frame at `call`. Only values that
    /// change are written, each in the unit it already had.
    pub fn set_frame(&self, call: Range<usize>, to: Geometry) -> Result<Patch, EditError> {
        let bad = |name, value: f64| {
            !value.is_finite() || (matches!(name, "width" | "height") && value <= 0.0)
        };
        if to
            .values()
            .iter()
            .any(|&(n, v)| v.is_some_and(|v| bad(n, v)))
        {
            return Err(EditError::OutOfBounds);
        }
        self.set_frame_args(call, |name, written| {
            let (_, value) = to.values().into_iter().find(|(n, _)| *n == name)?;
            let value = value?;
            Some(match (name, written) {
                // A frame that was never turned needs no `rotate: 0deg`.
                ("rotate", None) if trimmed(value) == "0" => return None,
                ("rotate", _) => format!("{}deg", trimmed(value)),
                (_, Some(written)) => length_like(value, written),
                (_, None) => millimetres(value),
            })
        })
    }

    /// Patch to change arguments of the frame at `call`. `value` is given
    /// each one's name and how it is written now, and answers what it is to
    /// be, or nothing to leave it.
    pub(crate) fn set_frame_args(
        &self,
        call: Range<usize>,
        value: impl Fn(&str, Option<&str>) -> Option<String>,
    ) -> Result<Patch, EditError> {
        self.movable_frame(&call)?;
        let mut next = self.clone();
        let mut end = call.end;
        for name in ARGUMENTS {
            let node = find_node_at(next.src.root(), 0, call.start + 1, SyntaxKind::FuncCall)
                .ok_or(EditError::WrongKind)?;
            let written = named(node, name).map(written_as);
            let Some(text) = value(name, written.as_deref()) else {
                continue;
            };
            if written.as_deref() == Some(text.as_str()) {
                continue;
            }
            let patch = next.set_named_arg(call.start..end, name, &text)?;
            end = end - patch.range.len() + patch.text.len();
            next.apply(&patch)?;
        }
        Ok(difference(
            &self.source()[call.clone()],
            &next.source()[call.start..end],
            call.start,
        ))
    }

    /// Patch to add an empty frame after block `after` (or at the top, when
    /// missing), drawn over every frame before it. Imports Quoin's `frame`
    /// first when the document does not yet; `path` is where the document
    /// finds [`FRAMES_FILE`]. Answers the patch and the new call's range in
    /// the patched source.
    pub fn insert_frame(
        &self,
        after: Option<usize>,
        at: Geometry,
        path: &str,
    ) -> Result<(Patch, Range<usize>), EditError> {
        let mut args = Vec::new();
        for (key, value) in at.values() {
            match value {
                Some(v) if !v.is_finite() => return Err(EditError::OutOfBounds),
                Some(v) if key == "rotate" && trimmed(v) != "0" => {
                    args.push(format!("rotate: {}deg", trimmed(v)));
                }
                Some(v) if key != "rotate" => args.push(format!("{key}: {}", millimetres(v))),
                _ => {}
            }
        }
        let (name, import) = match self.frame_name() {
            Some(name) => (name, String::new()),
            None if self.has_name(FRAME) => (
                OTHER_NAME.to_string(),
                format!("#import \"{path}\": {FRAME} as {OTHER_NAME}\n"),
            ),
            None => (FRAME.to_string(), format!("#import \"{path}\": {FRAME}\n")),
        };
        self.put_call(after, &format!("#{name}({})[]", args.join(", ")), &import)
    }

    /// Patch to write a frame that [`Document::cut_frame`] took from this
    /// document back in, after block `after`: `call` is its source. Answers
    /// the patch and where the call is afterwards.
    pub fn put_frame(
        &self,
        after: Option<usize>,
        call: &str,
    ) -> Result<(Patch, Range<usize>), EditError> {
        let name = self.frame_name().ok_or(EditError::WrongKind)?;
        if !call.starts_with(&format!("#{name}(")) && !call.starts_with(&format!("#{name}[")) {
            return Err(EditError::WrongKind);
        }
        self.put_call(after, call, "")
    }

    /// Writes `call` on lines of its own after block `after`, and `import`
    /// at the top.
    fn put_call(
        &self,
        after: Option<usize>,
        call: &str,
        import: &str,
    ) -> Result<(Patch, Range<usize>), EditError> {
        let s = self.source();
        let spot = match after {
            Some(block) => {
                self.blocks
                    .get(block)
                    .ok_or(EditError::OutOfBounds)?
                    .range
                    .end
            }
            None => 0,
        };
        // A blank line either side keeps the frame a block of its own.
        let before = s[..spot].trim_end_matches([' ', '\t']);
        let lead = match before.len() - before.trim_end_matches('\n').len() {
            _ if before.is_empty() => "",
            0 => "\n\n",
            1 => "\n",
            _ => "",
        };
        let rest = s[spot..].trim_start_matches([' ', '\t']);
        let trail = match rest.len() - rest.trim_start_matches('\n').len() {
            _ if rest.is_empty() => "\n",
            0 => "\n\n",
            1 => "\n",
            _ => "",
        };
        // The import and the call go in as one patch, so one undo takes
        // both away.
        let from = if import.is_empty() { spot } else { 0 };
        let start = import.len() + spot + lead.len();
        Ok((
            Patch {
                range: from..spot,
                text: format!("{import}{}{lead}{call}{trail}", &s[from..spot]),
            },
            start..start + call.len(),
        ))
    }

    /// The smallest patch that turns this document's source into `source`.
    pub fn patch_to(&self, source: &str) -> Patch {
        difference(self.source(), source, 0)
    }

    /// Patch to take away the frame at `call` and what it holds, with the
    /// blank line after it. The words of a linked frame stay, in the next
    /// frame of its chain.
    pub fn delete_frame(&self, call: Range<usize>) -> Result<Patch, EditError> {
        let frames = self.frames();
        let Some(at) = frames.iter().position(|f| f.range == call) else {
            return Err(EditError::WrongKind);
        };
        let link = &frames[at].link;
        if link.is_none() || frames.iter().filter(|f| f.link == *link).count() < 2 {
            return self.cut_frame(call);
        }
        let mut next = self.unlinked(&call, false)?;
        let patch = next.cut_frame(next.frames()[at].range.clone())?;
        next.apply(&patch)?;
        Ok(self.patch_to(next.source()))
    }

    /// Patch to take the frame at `call` out just as it is, to write it
    /// back somewhere else with [`Document::put_frame`].
    pub fn cut_frame(&self, call: Range<usize>) -> Result<Patch, EditError> {
        if !self.frames().iter().any(|f| f.range == call) {
            return Err(EditError::WrongKind);
        }
        self.owned_block_for(&call)?;
        let s = self.source();
        let alone = (call.start == 0 || s[..call.start].ends_with('\n'))
            && (call.end == s.len() || s[call.end..].starts_with('\n'));
        let mut end = call.end;
        if alone {
            end += s[call.end..].len() - s[call.end..].trim_start_matches('\n').len();
        }
        Ok(Patch {
            range: call.start..end,
            text: String::new(),
        })
    }

    /// Patch to change what the frame at `call` is drawn over. `page` lists
    /// the frames on its page, `call` among them, in any order. The calls
    /// trade places in the source, so the text between them stays where it
    /// is. Frames its text runs on to or from keep their order, so they go
    /// along when they must. Answers the patch and where the frame's call
    /// is afterwards.
    pub fn layer_frame(
        &self,
        call: Range<usize>,
        page: &[Range<usize>],
        to: Layer,
    ) -> Result<(Patch, Range<usize>), EditError> {
        let known = self.frames();
        let mut stack = Vec::new();
        for r in page {
            let at = known.iter().position(|f| f.range == *r);
            stack.push(at.ok_or(EditError::WrongKind)?);
        }
        stack.sort_unstable();
        stack.dedup();
        let from = stack
            .iter()
            .position(|&i| known[i].range == call)
            .ok_or(EditError::WrongKind)?;
        let link = &known[stack[from]].link;
        let linked = |i: usize| link.is_some() && known[i].link == *link;
        let mut order = stack.clone();
        match to {
            Layer::Forward => {
                if let Some(over) = (from + 1..stack.len()).find(|&n| !linked(stack[n])) {
                    let passed = order.remove(over);
                    order.insert(from, passed);
                }
            }
            Layer::Backward => {
                if let Some(under) = (0..from).rev().find(|&n| !linked(stack[n])) {
                    let passed = order.remove(under);
                    order.insert(from, passed);
                }
            }
            // A stable sort: only the frames it passes change sides.
            Layer::Front => order[from..].sort_by_key(|&i| i == stack[from] || linked(i)),
            Layer::Back => order[..=from].sort_by_key(|&i| i != stack[from] && !linked(i)),
        }
        if order == stack {
            return Err(EditError::NoNeighbour);
        }
        let patch = self.reorder_frames(&stack, &order)?;
        let mut next = self.clone();
        next.apply(&patch)?;
        let slot = order.iter().position(|&i| i == stack[from]);
        let lands = slot.map(|n| next.frames()[stack[n]].range.clone());
        Ok((patch, lands.ok_or(EditError::WrongKind)?))
    }

    /// Patch that writes the calls of the frames in `order` where those in
    /// `stack` are, both as places in [`Document::frames`].
    pub(crate) fn reorder_frames(
        &self,
        stack: &[usize],
        order: &[usize],
    ) -> Result<Patch, EditError> {
        let frames = self.frames();
        let calls: Vec<Range<usize>> = stack.iter().map(|&i| frames[i].range.clone()).collect();
        for r in &calls {
            self.owned_block_for(r)?;
        }
        let (Some(first), Some(last)) = (calls.first(), calls.last()) else {
            return Err(EditError::WrongKind);
        };
        let s = self.source();
        let mut text = String::new();
        let mut at = first.start;
        for (slot, &which) in calls.iter().zip(order) {
            text.push_str(&s[at..slot.start]);
            text.push_str(&s[frames[which].range.clone()]);
            at = slot.end;
        }
        Ok(difference(&s[first.start..last.end], &text, first.start))
    }

    /// Whether the document defines or imports `name` itself.
    fn has_name(&self, name: &str) -> bool {
        crate::local_names(self.src.root())
            .iter()
            .any(|n| n == name)
            || self.config.template_functions.iter().any(|n| n == name)
    }
}

/// The names in one import item: `frame`, or `frame as box-at`.
fn idents(node: &SyntaxNode) -> Vec<String> {
    if node.kind() == SyntaxKind::Ident {
        return vec![node.leaf_text().to_string()];
    }
    node.children().flat_map(idents).collect()
}

/// The smallest patch that turns `old`, which starts at `at`, into `new`.
fn difference(old: &str, new: &str, at: usize) -> Patch {
    let same = |a: &mut dyn Iterator<Item = (char, char)>| {
        a.take_while(|(x, y)| x == y)
            .map(|(x, _)| x.len_utf8())
            .sum::<usize>()
    };
    let head = same(&mut old.chars().zip(new.chars()));
    let tail = same(&mut old[head..].chars().rev().zip(new[head..].chars().rev()));
    Patch {
        range: at + head..at + old.len() - tail,
        text: new[head..new.len() - tail].to_string(),
    }
}
