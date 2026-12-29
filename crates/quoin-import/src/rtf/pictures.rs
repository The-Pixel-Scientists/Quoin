// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures, and the shapes that some of them and some text stand in.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::Reader;
use super::look::Para;
use super::story::{Bit, Boxed, Piece};
use crate::odt::write::escaped;

/// Twentieths of a point, as drawings are measured.
fn emu(twips: i64) -> i64 {
    twips.clamp(0, 100_000) * 635
}

#[derive(Debug, Default)]
pub(super) struct Picture {
    pub(super) bytes: Vec<u8>,
    /// The first digit of a byte whose second is still to come.
    pub(super) half: Option<u8>,
    pub(super) ending: &'static str,
    /// As it is in the file.
    pub(super) size: [i32; 2],
    /// As it is to be, before that is scaled.
    pub(super) goal: [i32; 2],
    pub(super) scale: [Option<i32>; 2],
    /// What is cut off at the top, right, bottom and left.
    pub(super) cut: [i32; 4],
    /// The name of the value that comes next, and those that have.
    pub(super) name: String,
    pub(super) values: HashMap<String, String>,
}

#[derive(Debug, Default)]
pub(super) struct Shape {
    /// At the left, top, right and bottom.
    pub(super) edges: [i32; 4],
    pub(super) name: String,
    pub(super) values: HashMap<String, String>,
    pub(super) picture: Option<Picture>,
    pub(super) text: Option<Vec<Piece>>,
}

impl Picture {
    /// How wide and high it is on the page.
    fn shown(&self) -> [i64; 2] {
        let [top, right, bottom, left] = self.cut.map(i64::from);
        let cut = [left + right, top + bottom];
        [0, 1].map(|n| {
            let whole = match i64::from(self.goal[n]) {
                // Dots, or hundredths of a millimetre.
                0 if matches!(self.ending, "emf" | "wmf") => i64::from(self.size[n]) * 1440 / 2540,
                0 => i64::from(self.size[n]) * 15,
                goal => goal,
            };
            let scale = self.scale[n].filter(|s| *s > 0).unwrap_or(100);
            (whole - cut[n]).max(0) * i64::from(scale) / 100
        })
    }
}

impl Reader {
    /// The picture as Word has one, `size` being that of the shape it is in.
    pub(super) fn drawn(&mut self, picture: Picture, shape: Option<&Shape>) -> Option<String> {
        if picture.bytes.is_empty() || picture.ending.is_empty() {
            return None;
        }
        let [mut wide, mut high] = picture.shown();
        if let Some(Shape { edges, .. }) = shape {
            let [left, top, right, bottom] = edges.map(i64::from);
            if right > left && bottom > top {
                (wide, high) = (right - left, bottom - top);
            }
        }
        let said = |name: &str| {
            let of_shape = shape.and_then(|s| s.values.get(name));
            let value = picture.values.get(name).or(of_shape);
            value.map(|v| v.trim()).filter(|v| !v.is_empty())
        };
        let alt = escaped(said("wzDescription").unwrap_or_default());
        let part = |cut: i32, whole: i32| match whole {
            0 => 0,
            _ => i64::from(cut) * 100_000 / i64::from(whole),
        };
        let [top, right, bottom, left] = picture.cut;
        let [across, down] = picture.goal;
        let mut cut = String::new();
        if picture.cut.iter().any(|c| *c > 0) {
            let _ = write!(
                cut,
                "<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>",
                part(left, across),
                part(top, down),
                part(right, across),
                part(bottom, down)
            );
        }
        let name = format!("media/image{}.{}", self.parts.count() + 1, picture.ending);
        let id = self.parts.add("image", &name, picture.bytes);
        let (wide, high) = (emu(wide), emu(high));
        Some(format!(
            "<w:drawing><wp:inline><wp:extent cx=\"{wide}\" cy=\"{high}\"/><wp:docPr descr=\"{alt}\"/><pic:pic><pic:blipFill><a:blip r:embed=\"{id}\"/>{cut}</pic:blipFill><pic:spPr><a:xfrm><a:ext cx=\"{wide}\" cy=\"{high}\"/></a:xfrm><a:prstGeom prst=\"rect\"/></pic:spPr></pic:pic></wp:inline></w:drawing>"
        ))
    }

    pub(super) fn end_picture(&mut self, in_shape: bool) {
        let Some(picture) = self.picture.take() else {
            return;
        };
        if in_shape {
            if let Some(shape) = self.shapes.last_mut() {
                shape.picture = Some(picture);
            }
        } else if let Some(xml) = self.drawn(picture, None) {
            self.inside(xml);
        }
    }

    pub(super) fn end_shape(&mut self) {
        let Some(mut shape) = self.shapes.pop() else {
            return;
        };
        if let Some(picture) = shape.picture.take()
            && let Some(xml) = self.drawn(picture, Some(&shape))
        {
            return self.inside(xml);
        }
        let on =
            |name: &str, usual: bool| shape.values.get(name).map_or(usual, |v| v.trim() != "0");
        if let Some(text) = shape.text.take() {
            // Blue, green and red, in that order.
            let fill = (shape.values.get("fillColor"))
                .and_then(|v| v.trim().parse::<u32>().ok())
                .map(|c| [c & 0xff, c >> 8 & 0xff, c >> 16 & 0xff])
                .filter(|_| on("fFilled", true));
            let run = self.state().run.clone();
            if self.to() == super::To::Text {
                self.story().bits.push(Bit::Box(
                    run,
                    Boxed {
                        fill,
                        lined: on("fLine", true),
                        text,
                    },
                ));
            }
        } else if on("fLine", true) || on("fFilled", true) {
            self.inside("<w:pict><v:shape/></w:pict>".into());
        }
    }

    /// The text of the part that ends here.
    pub(super) fn end_story(&mut self, look: &Para) -> Vec<Piece> {
        let story = self.stories.pop().unwrap_or_default();
        story.done(look)
    }
}
