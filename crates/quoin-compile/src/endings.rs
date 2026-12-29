// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures whose names end as another kind's do (issue #580): a photo that
//! is a JPEG and called `picture.png`. Typst goes by the ending, and stops at
//! the first that is not what it says, with no pages at all. Many programs
//! never look, so there are a lot of them about.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use typst::foundations::Bytes;
use typst::utils::hash128;
use typst::visualize::{ExchangeFormat, RasterImage};

use crate::crop;

/// How well a picture is kept as a JPEG, of 100.
const QUALITY: u8 = 93;
/// For how many times that the files are read again one is kept unused.
const KEPT: u32 = 4;

/// The ending for the picture in `bytes`, by how it starts, if it is of a
/// kind that a document can have.
pub fn ending(bytes: &[u8]) -> Option<&'static str> {
    if let Some(format) = ExchangeFormat::detect(bytes) {
        return Some(match format {
            ExchangeFormat::Png => "png",
            ExchangeFormat::Jpg => "jpg",
            ExchangeFormat::Gif => "gif",
            ExchangeFormat::Webp => "webp",
        });
    }
    if bytes.starts_with(b"%PDF-") {
        return Some("pdf");
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]);
    (head.contains("<svg") && !head.contains("<html")).then_some("svg")
}

/// The kind that Typst takes a file for by the `ending` of its name.
fn named(ending: &str) -> Option<ExchangeFormat> {
    Some(match ending {
        "png" => ExchangeFormat::Png,
        "jpg" | "jpeg" => ExchangeFormat::Jpg,
        "gif" => ExchangeFormat::Gif,
        "webp" => ExchangeFormat::Webp,
        _ => return None,
    })
}

/// Those pictures as the kinds that their names say, for all that work on the
/// document at once.
#[derive(Clone, Default)]
pub(crate) struct AsNamed(Arc<Mutex<Known>>);

#[derive(Default)]
struct Known {
    /// Each by what is in its file and the kind it is to be, with the turn it
    /// was last asked for in.
    made: HashMap<(u128, ExchangeFormat), (Bytes, u32)>,
    /// How many times the files have been read again.
    turn: u32,
}

impl AsNamed {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// `file` as the kind that `ending` says. Nearly every one is that.
    pub(crate) fn of(&self, ending: Option<&str>, file: Bytes) -> Bytes {
        let Some(kind) = ending.and_then(named) else {
            return file;
        };
        if ExchangeFormat::detect(&file).is_none_or(|is| is == kind) {
            return file;
        }
        let key = (hash128(&file), kind);
        {
            let mut known = self.known();
            let turn = known.turn;
            if let Some((made, used)) = known.made.get_mut(&key) {
                *used = turn;
                return made.clone();
            }
        }
        // Others can go on reading while this one is made.
        let made = made_as(kind, &file).map_or(file, Bytes::new);
        let mut known = self.known();
        let turn = known.turn;
        known.made.insert(key, (made.clone(), turn));
        made
    }

    /// The files are read again. Those not asked for in a while go.
    pub(crate) fn reread(&self) {
        let mut known = self.known();
        known.turn += 1;
        let turn = known.turn;
        known.made.retain(|_, (_, used)| *used + KEPT >= turn);
    }
}

/// The picture in `file` as a `kind` of file, as large on the page and in the
/// same colours.
fn made_as(kind: ExchangeFormat, file: &Bytes) -> Option<Vec<u8>> {
    let format = ExchangeFormat::detect(file)?;
    // As Typst draws it: a photo that says it lies on its side is turned.
    let whole = RasterImage::plain(file.clone(), format).ok()?;
    let (picture, colours, dpi) = (whole.dynamic(), whole.icc(), whole.dpi());
    let mut out = Vec::new();
    match kind {
        ExchangeFormat::Png => {
            crop::write(PngEncoder::new(&mut out), colours, picture).ok()?;
            if let Some(dpi) = dpi {
                crop::set_size(&mut out, (dpi / 0.0254).round() as u32);
            }
        }
        ExchangeFormat::Jpg => {
            let mut to = JpegEncoder::new_with_quality(&mut out, QUALITY);
            if let Some(dpi) = dpi {
                to.set_pixel_density(PixelDensity::dpi(dpi.round() as u16));
            }
            crop::write(to, colours, &on_white(picture)).ok()?;
        }
        ExchangeFormat::Webp => {
            let picture = DynamicImage::from(picture.to_rgba8());
            crop::write(WebPEncoder::new_lossless(&mut out), colours, &picture).ok()?;
        }
        ExchangeFormat::Gif => {
            let mut to = std::io::Cursor::new(&mut out);
            let picture = DynamicImage::from(picture.to_rgba8());
            picture.write_to(&mut to, ImageFormat::Gif).ok()?;
        }
    }
    Some(out)
}

/// `picture` with nothing to see through, which a JPEG cannot have.
fn on_white(picture: &DynamicImage) -> DynamicImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8().into();
    }
    let clear = picture.to_rgba8();
    RgbImage::from_fn(clear.width(), clear.height(), |x, y| {
        let [r, g, b, a] = clear.get_pixel(x, y).0;
        let over = |c: u8| ((u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8;
        Rgb([over(r), over(g), over(b)])
    })
    .into()
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;

    const KINDS: [(&str, ExchangeFormat); 4] = [
        ("png", ExchangeFormat::Png),
        ("jpg", ExchangeFormat::Jpg),
        ("gif", ExchangeFormat::Gif),
        ("webp", ExchangeFormat::Webp),
    ];

    /// A red picture with a clear half.
    fn png() -> Bytes {
        let picture = RgbaImage::from_fn(20, 10, |x, _| {
            Rgba([200, 0, 0, if x < 10 { 255 } else { 0 }])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, ImageFormat::Png).unwrap();
        Bytes::new(out.into_inner())
    }

    #[test]
    fn each_kind_is_made_of_each_other_one() {
        for (_, from) in KINDS {
            let file = match from {
                ExchangeFormat::Png => png(),
                _ => Bytes::new(made_as(from, &png()).unwrap()),
            };
            for (ending, to) in KINDS {
                let known = AsNamed::default();
                let made = known.of(Some(ending), file.clone());
                assert_eq!(made == file, from == to, "{from:?} to {to:?}");
                // It is what Typst reads by that name, and looks the same.
                let read = RasterImage::plain(made, to).unwrap();
                assert_eq!((read.width(), read.height()), (20, 10));
                let [r, g, b, _] = read.dynamic().to_rgba8().get_pixel(4, 5).0;
                assert!(r > 180 && g < 25 && b < 25, "{from:?} to {to:?}");
                let [r, g, b, a] = read.dynamic().to_rgba8().get_pixel(16, 5).0;
                assert!(a == 0 || r.min(g).min(b) > 230, "{from:?} to {to:?}");
            }
        }
    }

    #[test]
    fn it_is_made_once_and_let_go_when_it_is_not_used() {
        let known = AsNamed::default();
        let made = known.of(Some("jpg"), png());
        assert_eq!(known.of(Some("jpeg"), png()), made);
        assert_eq!(known.known().made.len(), 1);
        for _ in 0..=KEPT {
            known.reread();
        }
        assert!(known.known().made.is_empty());
    }

    #[test]
    fn what_is_no_picture_stays_as_it_is() {
        let known = AsNamed::default();
        for (ending, bytes) in [
            (Some("png"), "none"),
            (Some("csv"), "a,b"),
            (None, "a"),
            (Some("jpg"), ""),
        ] {
            let file = Bytes::new(bytes.as_bytes());
            assert_eq!(known.of(ending, file.clone()), file);
        }
        // One cut short is for Typst to say.
        let cut = Bytes::new(png()[..20].to_vec());
        assert_eq!(known.of(Some("jpg"), cut.clone()), cut);
    }

    #[test]
    fn the_ending_is_that_of_what_is_in_the_file() {
        for (is, kind) in KINDS {
            let file = made_as(kind, &png());
            let file = file.unwrap();
            assert_eq!(ending(&file), Some(is));
        }
        assert_eq!(ending(b"%PDF-1.7"), Some("pdf"));
        assert_eq!(ending(b"<?xml version=\"1.0\"?><svg/>"), Some("svg"));
        assert_eq!(ending(b"<!DOCTYPE html><html><svg/></html>"), None);
        assert_eq!(ending(b"BM\x9a\x00"), None);
        assert_eq!(ending(b""), None);
    }
}
