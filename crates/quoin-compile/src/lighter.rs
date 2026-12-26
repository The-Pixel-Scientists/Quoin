// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lighter pictures for the pages on screen (issue #412). Typst keeps each
//! picture on the pages unpacked for as long as the document is open: 36 MB
//! for a photo from a phone, so a report with a hundred of them took more
//! memory than many a computer has. The pages on screen are set with photos
//! that have as many dots as a screen can show. Exports get them whole.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use typst::foundations::Bytes;
use typst::utils::hash128;

use crate::fewer::{self, Near};

/// How many dots the longer side gets at least, on a page as large as a sheet
/// of A4: over 200 to the inch when the picture is as wide as the text.
const DOTS: f64 = 1800.0;
/// How wide such a page is, in points.
const PAGE: f64 = 595.0;
/// One with hardly more dots stays as it is.
const WORTH: f64 = 0.7;
/// So does one that weighs little, in bytes, which is one with few dots.
const LIGHT: usize = 200_000;
/// How well a photo is kept, of 100.
const QUALITY: u8 = 88;
/// For how many times that the files are read again one is kept unused.
const KEPT: u32 = 4;

/// The lighter pictures there are, for all that work on the document at once.
#[derive(Clone, Default)]
pub(crate) struct Lighter(Arc<Mutex<Known>>);

#[derive(Default)]
struct Known {
    asked: bool,
    /// How much larger than A4 the largest page is, or 1. A poster is looked
    /// at more closely than it is far away.
    page: f64,
    /// What there is for each picture, by what is in its file. `None` where
    /// that is the file itself.
    made: HashMap<u128, Kept>,
    /// How many times the files have been read again.
    turn: u32,
}

struct Kept {
    made: Option<Made>,
    /// The turn it was last asked for in.
    used: u32,
}

#[derive(Clone)]
struct Made {
    light: Bytes,
    whole: Bytes,
}

impl Lighter {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// What to show for `file`: itself, unless it is a large picture.
    pub(crate) fn of(&self, file: Bytes) -> Bytes {
        if file.len() <= LIGHT {
            return file;
        }
        let key = hash128(&file);
        let page = {
            let mut known = self.known();
            let turn = known.turn;
            if let Some(kept) = known.made.get_mut(&key) {
                kept.used = turn;
                return kept.made.as_ref().map_or(file, |m| m.light.clone());
            }
            known.page.max(1.0)
        };
        // Others can go on reading while this one is made.
        let made = lighter(&file, page).map(|light| Made {
            light,
            whole: file.clone(),
        });
        let shown = made.as_ref().map_or(file, |m| m.light.clone());
        let mut known = self.known();
        let used = known.turn;
        known.made.insert(key, Kept { made, used });
        shown
    }

    /// The whole of a picture that [`Lighter::of`] made `light`.
    pub(crate) fn whole(&self, light: &Bytes) -> Option<Bytes> {
        let (known, light) = (self.known(), hash128(light));
        let mut made = known.made.values().filter_map(|kept| kept.made.as_ref());
        let is = |m: &&Made| hash128(&m.light) == light;
        made.find(is).map(|m| m.whole.clone())
    }

    /// Makes those for `files`, several at once.
    pub(crate) fn make(&self, files: &[Bytes]) {
        fewer::at_once(files, |file| self.of(file.clone()));
    }

    /// The files are read again. Those of pictures that have changed, or have
    /// not been on the pages for a while, go.
    pub(crate) fn reread(&self) {
        let mut known = self.known();
        known.turn += 1;
        let turn = known.turn;
        known.made.retain(|_, kept| kept.used + KEPT >= turn);
    }

    /// Whether this is the first time that it is asked, when the document
    /// has just been opened.
    pub(crate) fn is_new(&self) -> bool {
        !std::mem::replace(&mut self.known().asked, true)
    }

    /// Says how wide the widest page is, in points. Answers whether the
    /// pictures are to be made again for it.
    pub(crate) fn for_page(&self, wide: f64) -> bool {
        let mut known = self.known();
        let page = (wide / PAGE).max(1.0);
        if page <= known.page.max(1.0) * 1.5 {
            return false;
        }
        known.page = page;
        let before = known.made.len();
        known.made.retain(|_, kept| kept.made.is_none());
        known.made.len() < before
    }
}

/// `file` with as many dots as show on a page `page` times as large as A4, if
/// it has many more.
fn lighter(file: &Bytes, page: f64) -> Option<Bytes> {
    let (wide, high) = fewer::dots(file)?;
    let share = DOTS * page / f64::from(wide.max(high));
    (share < WORTH).then(|| fewer::fewer(file, share, Near::Same, QUALITY))?
}

#[cfg(test)]
mod tests {
    use image::{DynamicImage, ImageFormat, RgbImage};
    use std::io::Cursor;

    use super::*;

    #[test]
    fn a_picture_that_is_no_longer_there_is_let_go() {
        let noise = RgbImage::from_fn(2700, 300, |x, y| {
            image::Rgb([(x * 7 + y * y) as u8, (x * y) as u8, (x ^ y) as u8])
        });
        let mut file = Cursor::new(Vec::new());
        let noise = DynamicImage::from(noise);
        noise.write_to(&mut file, ImageFormat::Png).unwrap();
        let file = Bytes::new(file.into_inner());
        assert!(file.len() > LIGHT);

        let lighter = Lighter::default();
        let light = lighter.of(file.clone());
        assert!(light.len() < file.len());
        for _ in 0..KEPT {
            lighter.reread();
        }
        assert_eq!(lighter.whole(&light), Some(file.clone()));
        // Asked for again, it stays for as long.
        lighter.of(file);
        lighter.reread();
        assert!(lighter.whole(&light).is_some());
        for _ in 0..KEPT {
            lighter.reread();
        }
        assert_eq!(lighter.whole(&light), None);
    }
}
