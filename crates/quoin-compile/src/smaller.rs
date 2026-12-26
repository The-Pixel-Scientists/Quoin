// SPDX-License-Identifier: AGPL-3.0-or-later
//! Smaller pictures for a file that goes in an email (issue #411). A photo
//! from a phone has many times the dots that a page can show, and forty of
//! them make a file that no email takes. While such a file is made, Typst is
//! given each picture with as many dots as it needs at the size it is drawn.
//! What it says of its own size stays the same, so nothing on the pages moves.

use std::collections::HashMap;

use typst::foundations::Bytes;
use typst::layout::{Frame, FrameItem, Transform};
use typst::utils::hash128;
use typst::visualize::ImageKind;
use typst_layout::PagedDocument;

use crate::fewer::{self, Near};
use crate::lighter::Lighter;

/// Dots to the inch: sharp on a screen, and on paper from most printers.
const DOTS: f64 = 200.0;
/// One with few more dots than that stays as it is.
const WORTH: f64 = 0.8;
/// So does one that weighs little, in bytes.
const LIGHT: usize = 60_000;
/// How well a photo is kept, of 100.
const QUALITY: u8 = 82;

/// Files to be read in place of others, by what is in those.
#[derive(Clone, Default)]
pub(crate) struct Smaller(HashMap<u128, Bytes>);

impl Smaller {
    /// What to read in place of `file`.
    pub(crate) fn of(&self, file: Bytes) -> Bytes {
        if self.0.is_empty() {
            return file;
        }
        self.0.get(&hash128(&file)).cloned().unwrap_or(file)
    }

    /// Those for the pictures that are larger than their place in `drawn`,
    /// where `lighter` may stand in for them.
    pub(crate) fn new(drawn: &PagedDocument, lighter: &Lighter) -> Self {
        let large = large(drawn, lighter);
        // One after the other, forty photos take as long as making the file.
        let made = fewer::at_once(&large, |picture| {
            let small = fewer::fewer(&picture.file, picture.share(), Near::Close, QUALITY)?;
            Some((hash128(&picture.file), small))
        });
        Self(made.into_iter().flatten().collect())
    }
}

/// How much the pictures weigh that are larger than their place in `drawn`,
/// in bytes.
pub(crate) fn weight(drawn: &PagedDocument, lighter: &Lighter) -> usize {
    large(drawn, lighter).iter().map(|d| d.file.len()).sum()
}

/// A picture, and how wide and high in inches it is where it is largest.
struct Drawn {
    file: Bytes,
    dots: (u32, u32),
    inches: (f64, f64),
}

fn large(drawn: &PagedDocument, lighter: &Lighter) -> Vec<Drawn> {
    let mut found = HashMap::new();
    for page in drawn.pages() {
        find(&page.frame, Transform::identity(), &mut found);
    }
    let whole = found.into_values().filter_map(|(shown, inches)| {
        let file = lighter.whole(&shown).unwrap_or(shown);
        let dots = fewer::dots(&file)?;
        Some(Drawn { file, dots, inches })
    });
    let worth = |d: &Drawn| d.file.len() > LIGHT && d.share() < WORTH;
    whole.filter(worth).collect()
}

/// The pictures in `frame`, each with how large it is there.
fn find(frame: &Frame, above: Transform, found: &mut HashMap<u128, (Bytes, (f64, f64))>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => {
                find(&group.frame, above.pre_concat(group.transform), found);
            }
            FrameItem::Image(image, size, _) => {
                let ImageKind::Raster(raster) = image.kind() else {
                    continue;
                };
                // How long a line across it, and one down it, become.
                let long = |x: f64, y: f64| x.hypot(y);
                let across = long(above.sx.get(), above.ky.get());
                let down = long(above.kx.get(), above.sy.get());
                let (_, inches) = found
                    .entry(hash128(raster.data()))
                    .or_insert_with(|| (raster.data().clone(), (0.0, 0.0)));
                inches.0 = inches.0.max(size.x.to_inches() * across);
                inches.1 = inches.1.max(size.y.to_inches() * down);
            }
            _ => {}
        }
    }
}

impl Drawn {
    /// How many of its dots it needs, of 1, across or down.
    fn share(&self) -> f64 {
        let (wide, high) = self.inches;
        let across = wide * DOTS / f64::from(self.dots.0);
        let down = high * DOTS / f64::from(self.dots.1);
        across.max(down)
    }
}
