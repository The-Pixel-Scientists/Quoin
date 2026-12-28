// SPDX-License-Identifier: AGPL-3.0-or-later
//! A picture that a header has behind the words of the whole page, such as a
//! letterhead (issue #471).

use quoin_source::Behind;
use roxmltree::Node;

use super::Word;
use crate::edges::{Edge, Under};
use crate::notes::Kind;
use crate::pictures::MAX_PICTURE_BYTES;
use crate::xml::{attr, child};

/// The picture that `drawing` puts behind the words, if it is one alone.
pub(super) fn under(drawing: Node) -> Option<Under> {
    let find = |name: &str| drawing.descendants().find(|n| n.tag_name().name() == name);
    let (picture, size) = match find("anchor") {
        Some(anchor) => {
            let behind = attr(anchor, "behindDoc").is_some_and(|b| matches!(b, "1" | "true"));
            let extent = child(anchor, "extent").filter(|_| behind)?;
            let side = |name: &str| Some(attr(extent, name)?.parse::<f64>().ok()? / 360_000.0);
            let picture = attr(find("blip")?, "embed")?;
            (picture, [side("cx")?, side("cy")?])
        }
        // As Word wrote them before 2010, and still does for a picture that
        // is a watermark.
        None => {
            let style = attr(find("shape")?, "style")?;
            let said = |name: &str| {
                let mut all = style.split(';').filter_map(|s| s.trim().split_once(':'));
                all.find_map(|(k, v)| (k == name).then_some(v.trim()))
            };
            let side = |name: &str| {
                let points: f64 = said(name)?.strip_suffix("pt")?.parse().ok()?;
                Some(points / 72.0 * 2.54)
            };
            let behind = said("z-index").is_some_and(|z| z.starts_with('-'));
            let picture = attr(find("imagedata").filter(|_| behind)?, "id")?;
            (picture, [side("width")?, side("height")?])
        }
    };
    let picture = picture.to_string();
    Some(Under { picture, size })
}

impl Under {
    /// Whether it is nearly as large as a page of this size, or larger.
    fn covers(&self, page: [f64; 2]) -> bool {
        self.size
            .iter()
            .zip(page)
            .all(|(own, page)| *own > page * 0.8)
    }
}

impl Word<'_> {
    /// The picture behind pages of this size, in centimetres: that of `most`
    /// of them, or of the first alone. Those with another say that they have
    /// a picture, for a note.
    pub(super) fn behind(
        &mut self,
        most: &mut [Edge],
        first: &mut [Edge],
        others: &mut [Edge],
        page: [f64; 2],
    ) -> Option<Behind> {
        let of = |edges: &[Edge]| {
            let mut all = edges.iter().filter_map(|e| e.behind.as_ref());
            all.find(|u| u.covers(page)).map(|u| u.picture.clone())
        };
        let every = of(most);
        let alone = every.is_none();
        let name = every.or_else(|| of(first));
        let path = name.as_ref().and_then(|name| {
            let bytes = self.package.bytes(name, MAX_PICTURE_BYTES)?;
            self.pictures.add(name, bytes)
        });
        if let Some(name) = name.as_ref().filter(|_| path.is_none()) {
            let name = name.rsplit('/').next().unwrap_or(name);
            self.notes.add(Kind::PictureUnreadable, name);
        }
        for edge in most.iter_mut().chain(first).chain(others) {
            let left = |u: Under| Some(&u.picture) != name.as_ref();
            edge.pictures |= edge.behind.take().is_some_and(left);
        }
        let path = path?;
        Some(Behind { path, first: alone })
    }
}
