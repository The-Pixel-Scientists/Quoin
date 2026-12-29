// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cuts a part out of a picture (issue #410), in a circle if asked for (issue
//! #508), or turns it (issue #496), into a file of its own that is as large on the page and in the same colours.

use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageEncoder};
use serde::Deserialize;
use typst::foundations::Bytes;
use typst::visualize::{ExchangeFormat, RasterFormat, RasterImage, SvgImage};

/// How well a photo is kept, of 100. At this nobody sees that it was saved
/// again.
const QUALITY: u8 = 93;
/// The most dots across a circle. A PNG of all that a camera has would be many
/// times as heavy as the photo, and this many are sharp at 10 cm.
const ACROSS: u32 = 1200;
/// The part of a picture to keep, each side as a share of its width or its
/// height from the top left.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Area {
    /// The same part of the picture once that is turned to the right by
    /// `quarters` of a full turn.
    pub fn turned(self, quarters: u8) -> Self {
        (0..quarters % 4).fold(self, |a, _| Self {
            left: 1.0 - a.bottom,
            top: a.left,
            right: 1.0 - a.top,
            bottom: a.right,
        })
    }

    /// Where it starts and how large it is, in the pixels of a picture that
    /// is `wide` by `high`.
    fn pixels(self, wide: u32, high: u32) -> Option<(u32, u32, u32, u32)> {
        let ordered = |a: f64, b: f64| (0.0..=1.0).contains(&a) && b <= 1.0 && a < b;
        if !ordered(self.left, self.right) || !ordered(self.top, self.bottom) {
            return None;
        }
        // A part of a pixel is less than half of one off.
        let side = |from: f64, to: f64, all: u32| {
            let from = ((from * f64::from(all)).round() as u32).min(all.saturating_sub(1));
            let to = (to * f64::from(all)).round() as u32;
            (from, to.min(all).max(from + 1) - from)
        };
        let (x, w) = side(self.left, self.right, wide);
        let (y, h) = side(self.top, self.bottom, high);
        Some((x, y, w, h))
    }
}

/// The `area` of the picture in `bytes`, as a file, and the kind of file that
/// is. A photo stays a JPEG and anything else becomes a PNG.
pub fn crop(bytes: &[u8], area: Area) -> Result<(Vec<u8>, &'static str), String> {
    let whole = read(bytes, "crop")?;
    let (x, y, w, h) = area
        .pixels(whole.width(), whole.height())
        .ok_or("That leaves nothing of the picture.")?;
    save(bytes, &whole, &whole.dynamic().crop_imm(x, y, w, h))
        .map_err(|e| format!("The picture could not be cropped: {e}"))
}

/// The circle that fits in the `area` of the picture in `bytes`, as a PNG that
/// has nothing round it.
pub fn round(bytes: &[u8], area: Area) -> Result<Vec<u8>, String> {
    let whole = read(bytes, "crop")?;
    let (x, y, w, h) = area
        .pixels(whole.width(), whole.height())
        .ok_or("That leaves nothing of the picture.")?;
    let part = whole.dynamic().crop_imm(x, y, w, h);
    let part = match w.max(h) > ACROSS {
        true => part.resize(ACROSS, ACROSS, FilterType::Lanczos3),
        false => part,
    };
    let mut part = part.into_rgba8();
    let half = [part.width(), part.height()].map(|n| f64::from(n) / 2.0);
    for (x, y, dot) in part.enumerate_pixels_mut() {
        let off = |n: u32, half: f64| (f64::from(n) + 0.5 - half) / half;
        let far = off(x, half[0]).hypot(off(y, half[1]));
        // Those on the edge are partly in it, so that it looks smooth.
        let inside = ((1.0 - far) * half[0].min(half[1]) + 0.5).clamp(0.0, 1.0);
        dot[3] = (f64::from(dot[3]) * inside).round() as u8;
    }
    let share = f64::from(part.width()) / f64::from(w);
    let mut out = Vec::new();
    write(PngEncoder::new(&mut out), whole.icc(), &part.into())
        .map_err(|e| format!("The picture could not be cropped: {e}"))?;
    // As large on the page as that part of it was.
    let dots = dots_in_a_metre(bytes).map(f64::from);
    let dots = dots.unwrap_or(whole.dpi().unwrap_or(72.0) / 0.0254);
    set_size(&mut out, (dots * share).round() as u32);
    Ok(out)
}

/// The picture in `bytes` turned to the right by `quarters` of a full turn,
/// as a file, the kind of file that is, and how many times as wide it is.
pub fn turn(bytes: &[u8], quarters: u8) -> Result<(Vec<u8>, &'static str, f64), String> {
    let whole = read(bytes, "turn")?;
    let was = whole.dynamic();
    let turned = match quarters % 4 {
        0 => was.as_ref().clone(),
        1 => was.rotate90(),
        2 => was.rotate180(),
        _ => was.rotate270(),
    };
    let wider = f64::from(turned.width()) / f64::from(was.width());
    let (file, kind) = save(bytes, &whole, &turned)
        .map_err(|e| format!("The picture could not be turned: {e}"))?;
    Ok((file, kind, wider))
}

/// By how many quarters to the right the photo in `bytes` says that it is to
/// be turned, which Typst does and most other programs don't.
pub fn turns_itself(bytes: &[u8]) -> u8 {
    match crate::fewer::turn(bytes) {
        Some(5 | 6) => 1,
        Some(3 | 4) => 2,
        Some(7 | 8) => 3,
        _ => 0,
    }
}

/// How wide and high the picture in `bytes` is by its dots, in points, before
/// it turns itself. One that doesn't say how close they are has `usual` in an
/// inch.
pub fn size(bytes: &[u8], usual: f64) -> Option<(f64, f64)> {
    let whole = read(bytes, "crop").ok()?;
    let point = 72.0 / whole.dpi().unwrap_or(usual);
    let sides = (f64::from(whole.width()), f64::from(whole.height()));
    let (wide, high) = match turns_itself(bytes) % 2 {
        1 => (sides.1, sides.0),
        _ => sides,
    };
    Some((wide * point, high * point))
}

/// The picture in `bytes`, to `change` in some way.
fn read(bytes: &[u8], change: &str) -> Result<RasterImage, String> {
    let format = ExchangeFormat::detect(bytes).ok_or_else(|| {
        format!("Quoin can {change} PNG, JPEG, GIF and WebP pictures. This is another kind.")
    })?;
    // As Typst draws it: a photo that says it lies on its side is turned.
    RasterImage::plain(Bytes::new(bytes.to_vec()), format)
        .map_err(|e| format!("The picture could not be read: {e}"))
}

/// What was made of the `whole` picture in `bytes`, as a file, and the kind of
/// file that is.
fn save(
    bytes: &[u8],
    whole: &RasterImage,
    made: &DynamicImage,
) -> image::ImageResult<(Vec<u8>, &'static str)> {
    let colours = whole.icc();
    let mut out = Vec::new();
    if whole.format() == RasterFormat::Exchange(ExchangeFormat::Jpg) {
        let mut to = JpegEncoder::new_with_quality(&mut out, QUALITY);
        if let Some(dpi) = whole.dpi() {
            to.set_pixel_density(PixelDensity::dpi(dpi.round() as u16));
        }
        write(to, colours, made)?;
        return Ok((out, "jpg"));
    }
    write(PngEncoder::new(&mut out), colours, made)?;
    if let Some(size) = size_chunk(bytes) {
        out.splice(FIRST_CHUNK..FIRST_CHUNK, size.iter().copied());
    }
    Ok((out, "png"))
}

/// How wide the picture in `file` is in dots, for those that can be cropped.
pub fn width(file: &[u8]) -> Option<u32> {
    crate::fewer::dots(file).map(|(wide, _)| wide)
}

/// How many times as wide as it is high the picture in `file` is, as it is
/// drawn. Nothing for a page of a PDF.
pub fn shape(file: &[u8]) -> Option<f64> {
    if let Some((wide, high)) = crate::fewer::dots(file) {
        return Some(f64::from(wide) / f64::from(high));
    }
    let bytes = Bytes::new(file.to_vec());
    if let Some(format) = ExchangeFormat::detect(file) {
        let whole = RasterImage::plain(bytes, format).ok()?;
        return Some(f64::from(whole.width()) / f64::from(whole.height()));
    }
    let drawing = SvgImage::new(bytes).ok()?;
    Some(drawing.width() / drawing.height())
}

/// Whether a profile is for the kind of colours that `picture` has now. One
/// for the four inks of a printer is not, once they have been read.
fn goes_with(profile: &[u8], picture: &DynamicImage) -> bool {
    let kind: &[u8] = if picture.color().has_color() {
        b"RGB "
    } else {
        b"GRAY"
    };
    profile.get(16..20) == Some(kind)
}

/// Writes `picture`, and says which `colours` its numbers stand for.
pub(crate) fn write(
    mut to: impl ImageEncoder,
    colours: Option<&Bytes>,
    picture: &DynamicImage,
) -> image::ImageResult<()> {
    if let Some(profile) = colours.filter(|p| goes_with(p, picture)) {
        // One that cannot be kept leaves the picture as a web page has it.
        let _ = to.set_icc_profile(profile.to_vec());
    }
    let colour = ExtendedColorType::from(picture.color());
    to.write_image(
        picture.as_bytes(),
        picture.width(),
        picture.height(),
        colour,
    )
}

/// Where the second chunk of a PNG starts: after its signature and `IHDR`.
const FIRST_CHUNK: usize = 8 + 25;

/// How many dots of the picture in `png` go in a metre, if it says so.
pub(crate) fn dots_in_a_metre(png: &[u8]) -> Option<u32> {
    // The length, the name, two numbers of four bytes and what they are for.
    let chunk = size_chunk(png)?.first_chunk::<17>()?;
    let four = |at: usize| u32::from_be_bytes(std::array::from_fn(|n| chunk[at + n]));
    (chunk[16] == 1).then(|| four(8).max(four(12)))
}

/// Says in `png`, which says nothing of it, how many of its dots go in a metre.
pub(crate) fn set_size(png: &mut Vec<u8>, metre: u32) {
    let mut chunk = b"pHYs".to_vec();
    chunk.extend(metre.to_be_bytes());
    chunk.extend(metre.to_be_bytes());
    chunk.push(1);
    let sum = checksum(&chunk);
    chunk.extend(sum.to_be_bytes());
    let length = 9_u32.to_be_bytes();
    png.splice(FIRST_CHUNK..FIRST_CHUNK, length.into_iter().chain(chunk));
}

/// The CRC-32 that ends each chunk of a PNG.
fn checksum(bytes: &[u8]) -> u32 {
    let mut sum = !0_u32;
    for byte in bytes {
        sum ^= u32::from(*byte);
        for _ in 0..8 {
            sum = (sum >> 1) ^ (0xEDB8_8320 & (sum & 1).wrapping_neg());
        }
    }
    !sum
}

/// The chunk of a PNG that says how many of its pixels go in a metre, which
/// is how large it is on the page when nothing else says so.
fn size_chunk(png: &[u8]) -> Option<&[u8]> {
    let mut rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    loop {
        let (length, _) = rest.split_first_chunk::<4>()?;
        // The length, the name, what it holds and its checksum.
        let whole = (u32::from_be_bytes(*length) as usize).checked_add(12)?;
        let chunk = rest.get(..whole)?;
        match &chunk[4..8] {
            b"pHYs" => return Some(chunk),
            b"IDAT" => return None,
            _ => rest = &rest[whole..],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    use image::{GenericImageView, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

    const LEFT_HALF: Area = Area {
        left: 0.0,
        top: 0.0,
        right: 0.5,
        bottom: 1.0,
    };

    /// Forty wide and twenty high, red on the left and blue on the right.
    fn two_sided() -> RgbImage {
        RgbImage::from_fn(40, 20, |x, _| {
            Rgb(if x < 20 { [220, 20, 20] } else { [20, 20, 220] })
        })
    }

    fn png(picture: DynamicImage) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        picture.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_crop_has_what_is_in_the_area_and_no_more() {
        let (made, kind) = crop(&png(two_sided().into()), LEFT_HALF).unwrap();
        let made = image::load_from_memory(&made).unwrap();
        assert_eq!((kind, made.dimensions()), ("png", (20, 20)));
        let red = Rgba([220, 20, 20, 255]);
        assert!(made.pixels().all(|(_, _, p)| p == red));
    }

    #[test]
    fn what_shows_through_still_does() {
        let glass = RgbaImage::from_pixel(8, 8, Rgba([10, 20, 30, 40]));
        let (made, _) = crop(&png(glass.into()), LEFT_HALF).unwrap();
        let made = image::load_from_memory(&made).unwrap();
        assert_eq!(made.get_pixel(0, 0), Rgba([10, 20, 30, 40]));
    }

    #[test]
    fn a_photo_on_its_side_is_cropped_as_it_is_seen() {
        let mut photo = Vec::new();
        let mut to = JpegEncoder::new_with_quality(&mut photo, 95);
        // Turn it a quarter to the right: red is then at the top.
        let turn = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        to.set_exif_metadata(turn.to_vec()).unwrap();
        to.write_image(&two_sided(), 40, 20, ExtendedColorType::Rgb8)
            .unwrap();
        let top = Area {
            right: 1.0,
            bottom: 0.5,
            ..LEFT_HALF
        };
        let (made, kind) = crop(&photo, top).unwrap();
        let made = image::load_from_memory(&made).unwrap();
        assert_eq!((kind, made.dimensions()), ("jpg", (20, 20)));
        let Rgba([r, _, b, _]) = made.get_pixel(10, 5);
        assert!(r > 180 && b < 60, "{r} {b}");

        // Other programs crop it as it is in the file.
        let turns = turns_itself(&photo);
        assert_eq!((turns, size(&photo, 72.0)), (1, Some((40.0, 20.0))));
        let left = LEFT_HALF.turned(turns);
        assert_eq!([left.left, left.top], [0.0, 0.0]);
        assert_eq!([left.right, left.bottom], [1.0, 0.5]);
    }

    #[test]
    fn the_shape_of_a_picture_is_that_of_the_drawn_one() {
        assert_eq!(shape(&png(RgbImage::new(40, 20).into())), Some(2.0));
        let drawing = br#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="40"/>"#;
        assert_eq!(shape(drawing), Some(0.75));
        assert_eq!(shape(b"%PDF-1.7"), None);
    }

    #[test]
    fn a_circle_has_nothing_round_it() {
        let made = round(&png(two_sided().into()), LEFT_HALF).unwrap();
        let circle = image::load_from_memory(&made).unwrap();
        assert_eq!(circle.dimensions(), (20, 20));
        assert_eq!(circle.get_pixel(10, 10), Rgba([220, 20, 20, 255]));
        assert!(circle.get_pixel(0, 10)[3] > 240);
        assert_eq!(circle.get_pixel(0, 0)[3], 0);
        let edge = circle.pixels().filter(|(_, _, p)| (1..255).contains(&p[3]));
        assert!(edge.count() > 8);
        // 72 to the inch, as Typst takes one that does not say.
        assert_eq!(dots_in_a_metre(&made), Some(2835));
        // One of a camera has fewer dots, and is as large on the page.
        let photo = RgbImage::from_pixel(2400, 2400, Rgb([90, 90, 90]));
        let made = round(
            &png(photo.into()),
            Area {
                right: 1.0,
                ..LEFT_HALF
            },
        )
        .unwrap();
        assert_eq!(
            (width(&made), dots_in_a_metre(&made)),
            (Some(1200), Some(1417))
        );
    }

    #[test]
    fn a_picture_turns_to_the_right_by_quarters() {
        let whole = png(two_sided().into());
        let red = Rgba([220, 20, 20, 255]);
        // Red is on the left to begin with, so then at the top, and so on.
        for (quarters, size, corner, by) in [
            (1, (20, 40), (0, 0), 0.5),
            (2, (40, 20), (39, 0), 1.0),
            (3, (20, 40), (0, 39), 0.5),
        ] {
            let (made, kind, wider) = turn(&whole, quarters).unwrap();
            let made = image::load_from_memory(&made).unwrap();
            assert_eq!((kind, made.dimensions(), wider), ("png", size, by));
            assert_eq!(made.get_pixel(corner.0, corner.1), red, "{quarters}");
        }
        assert!(turn(b"<svg/>", 1).unwrap_err().contains("turn PNG"));
    }

    #[test]
    fn a_crop_is_as_large_on_the_page_as_it_was() {
        let mut whole = png(two_sided().into());
        // 300 to the inch.
        set_size(&mut whole, 11_811);
        let chunk = [
            0, 0, 0, 9, b'p', b'H', b'Y', b's', 0, 0, 0x2E, 0x23, 0, 0, 0x2E, 0x23, 1, 0x78, 0xA5,
            0x3F, 0x76,
        ];
        let (made, _) = crop(&whole, LEFT_HALF).unwrap();
        assert_eq!(size_chunk(&made), Some(&chunk[..]));
        assert!(image::load_from_memory(&made).is_ok());
    }

    #[test]
    fn an_area_with_nothing_in_it_is_refused() {
        let whole = png(two_sided().into());
        for (left, right) in [(0.5, 0.5), (0.6, 0.4), (-0.1, 0.5), (0.0, 1.1)] {
            let area = Area {
                left,
                right,
                ..LEFT_HALF
            };
            assert!(crop(&whole, area).is_err(), "{left} {right}");
        }
        assert!(
            crop(
                &whole,
                Area {
                    right: f64::NAN,
                    ..LEFT_HALF
                }
            )
            .is_err()
        );
        // A sliver is one pixel wide.
        let sliver = Area {
            left: 0.999,
            right: 1.0,
            ..LEFT_HALF
        };
        assert_eq!(sliver.pixels(40, 20), Some((39, 0, 1, 20)));
        assert!(crop(b"no picture", LEFT_HALF).is_err());
    }
}
