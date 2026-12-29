// SPDX-License-Identifier: AGPL-3.0-or-later
//! The same picture with fewer dots, as large as it was on the page: for an
//! export to send by email ([`crate::smaller`]) and for the pages on screen
//! ([`crate::lighter`]).

use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering};

use exif::{In, Tag, Value};
use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage};
use typst::foundations::Bytes;
use typst::visualize::Image;

use crate::crop;

/// An inch in metres.
const INCH: f64 = 0.0254;
/// A picture that is wider than this, in inches, is on no page at its own
/// size: it is as wide as there is room for, and only its shape matters.
const NO_PAGE: f64 = 20.0;
/// How far a side may be off, of 1, for nobody and nothing to see it.
const SAME: f64 = 1e-5;

/// How near to the picture the one with fewer dots is to be, in size and shape.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Near {
    /// So near that no word on the pages can move for it, or not at all.
    Same,
    /// As near as it gets with hardly more dots than were asked for.
    Close,
}

impl Near {
    /// How many more dots there may be, and how far a side may be off, of 1.
    fn room(self) -> (f64, f64) {
        match self {
            Near::Same => (1.5, SAME),
            Near::Close => (1.12, 1.0),
        }
    }
}

/// The picture in `file` with `share` of its dots across and down, or a few
/// more, if that is a smaller file. A photo is kept `quality` well, of 100.
pub(crate) fn fewer(file: &[u8], share: f64, near: Near, quality: u8) -> Option<Bytes> {
    let reader = reader(file)?;
    let is_photo = reader.format() == Some(ImageFormat::Jpeg);
    let dpi = density(file, is_photo);
    let unit = if is_photo { 1.0 } else { 1.0 / INCH };
    let Fit { wide, high, says } = fit(dots(file)?, dpi, share, unit, near)?;

    let mut decoder = reader.into_decoder().ok()?;
    let turn = decoder.orientation().ok()?;
    let colours = decoder.icc_profile().ok().flatten().map(Bytes::new);
    let mut whole = DynamicImage::from_decoder(decoder).ok()?;
    whole.apply_orientation(turn);
    let small = match near {
        Near::Same => reduced(&whole, wide, high),
        Near::Close => whole.resize_exact(wide, high, FilterType::CatmullRom),
    };
    drop(whole);

    let mut out = Vec::new();
    if is_photo {
        let mut to = JpegEncoder::new_with_quality(&mut out, quality);
        to.set_pixel_density(PixelDensity::dpi(u16::try_from(says).ok()?));
        crop::write(to, colours.as_ref(), &small).ok()?;
    } else {
        let how = (CompressionType::Default, PngFilter::Adaptive);
        let to = PngEncoder::new_with_quality(&mut out, how.0, how.1);
        crop::write(to, colours.as_ref(), &small).ok()?;
        crop::set_size(&mut out, says);
    }
    (out.len() < file.len()).then(|| Bytes::new(out))
}

/// Does `work` on each of `all`, as many at a time as the computer can.
pub(crate) fn at_once<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let some = || {
        let mut done = Vec::new();
        while let Some(one) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
            done.push(work(one));
        }
        done
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        let running: Vec<_> = (0..threads.min(all.len()))
            .map(|_| scope.spawn(some))
            .collect();
        // What one could not do is as if it had not been asked for.
        let done = running.into_iter().filter_map(|r| r.join().ok());
        done.flatten().collect()
    })
}

/// How wide and high the picture in `file` is in dots, as it is drawn, for
/// the kinds that can be made again with fewer.
pub(crate) fn dots(file: &[u8]) -> Option<(u32, u32)> {
    let (wide, high) = reader(file)?.into_dimensions().ok()?;
    Some(if on_its_side(file) {
        (high, wide)
    } else {
        (wide, high)
    })
}

/// The JPEG and PNG pictures. The other kinds are drawings, or have no way to
/// say how large they are.
fn reader(file: &[u8]) -> Option<ImageReader<Cursor<&[u8]>>> {
    let reader = ImageReader::new(Cursor::new(file));
    let reader = reader.with_guessed_format().ok()?;
    let known = matches!(reader.format()?, ImageFormat::Jpeg | ImageFormat::Png);
    known.then_some(reader)
}

fn on_its_side(file: &[u8]) -> bool {
    turn(file).is_some_and(|turn| (5..=8).contains(&turn))
}

/// How the camera was held, by the numbers that photos have for it.
pub(crate) fn turn(file: &[u8]) -> Option<u32> {
    said(file, Tag::Orientation)?.get_uint(0)
}

/// What the camera wrote in `file` for `tag`.
fn said(file: &[u8], tag: Tag) -> Option<Value> {
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(file));
    Some(exif.ok()?.get_field(tag, In::PRIMARY)?.value.clone())
}

/// `whole` in `wide` by `high` dots, quickly. Each is the mean of those it is
/// made of, which for a photo on screen is as good as the slower ways.
fn reduced(whole: &DynamicImage, wide: u32, high: u32) -> DynamicImage {
    let by = whole.width() / wide;
    let even = wide * by == whole.width() && high * by == whole.height();
    if let DynamicImage::ImageRgb8(rgb) = whole
        && even
        && let Some(small) = RgbImage::from_raw(wide, high, means(rgb, by as usize))
    {
        return small.into();
    }
    whole.thumbnail_exact(wide, high)
}

/// The mean of each `by` by `by` dots of `rgb`, whose sides are so many times
/// those.
fn means(rgb: &RgbImage, by: usize) -> Vec<u8> {
    let row = rgb.width() as usize * 3;
    let all = (by * by) as u32;
    let mut out = Vec::with_capacity(rgb.as_raw().len() / (by * by));
    let mut sums = vec![0_u32; row / by];
    for rows in rgb.as_raw().chunks_exact(row * by) {
        sums.fill(0);
        for row in rows.chunks_exact(row) {
            for (sum, dots) in sums.chunks_exact_mut(3).zip(row.chunks_exact(by * 3)) {
                for dot in dots.chunks_exact(3) {
                    sum[0] += u32::from(dot[0]);
                    sum[1] += u32::from(dot[1]);
                    sum[2] += u32::from(dot[2]);
                }
            }
        }
        out.extend(sums.iter().map(|sum| ((sum + all / 2) / all) as u8));
    }
    out
}

/// How many dots of the picture go in an inch when nothing else says how
/// large it is, as Typst reads it.
fn density(file: &[u8], is_photo: bool) -> f64 {
    let from_camera = [Tag::XResolution, Tag::YResolution]
        .into_iter()
        .filter_map(|tag| match said(file, tag)? {
            Value::Rational(value) => value.first().map(exif::Rational::to_f64),
            _ => None,
        })
        .reduce(f64::max);
    let written = || {
        if !is_photo {
            return crop::dots_in_a_metre(file).map(|dots| f64::from(dots) * INCH);
        }
        let start = file.first_chunk::<18>()?;
        if !start.starts_with(b"\xFF\xD8\xFF\xE0") || start[6..12] != *b"JFIF\0\x01" {
            return None;
        }
        let two = |at: usize| f64::from(u16::from_be_bytes([start[at], start[at + 1]]));
        let most = two(14).max(two(16));
        match start[13] {
            1 => Some(most),
            2 => Some(most * 2.54),
            _ => None,
        }
    };
    from_camera
        .or_else(written)
        .filter(|dpi| *dpi > 0.0)
        .unwrap_or(Image::DEFAULT_DPI)
}

/// How many dots a picture gets, and what its file says of how many go in an
/// inch, or for a PNG in a metre.
struct Fit {
    wide: u32,
    high: u32,
    says: u32,
}

/// What is nearest to `share` of a picture of `wide` by `high` with `dpi`
/// dots to the inch. There are whole dots only, and both kinds of file say
/// how many go in `unit` inches as a whole number too.
fn fit((wide, high): (u32, u32), dpi: f64, share: f64, unit: f64, near: Near) -> Option<Fit> {
    let (w, h) = (f64::from(wide), f64::from(high));
    let (room, most) = near.room();
    let from = share.max(1.0 / w.min(h));
    let to = (from * room).min(1.0);
    let steps = |all: f64| (all * from).ceil() as u32..=(all * to).floor() as u32;
    let off = |n: f64| (n - n.round()).abs() / n;
    let shares: Vec<f64> = if w / dpi > NO_PAGE {
        steps(w).map(|n| f64::from(n) / w).collect()
    } else {
        let all = dpi * unit;
        steps(all).map(|n| f64::from(n) / all).collect()
    };
    let error = |share: &f64| off(w * share).max(off(h * share));
    // Two, three or four dots for one are the quickest to make.
    let even = (2..=8_u32).rev().map(|by| 1.0 / f64::from(by));
    let says_whole = |share: &f64| w / dpi > NO_PAGE || off(dpi * share * unit) <= SAME;
    let even = even.filter(|share| (from..=to).contains(share));
    let even = even.filter(says_whole).find(|share| error(share) <= SAME);
    // The first that is as good as the picture itself, or the best.
    let share = even
        .as_ref()
        .or_else(|| shares.iter().find(|share| error(share) <= SAME))
        .or_else(|| (shares.iter()).min_by(|a, b| error(a).total_cmp(&error(b))))?;
    (error(share) <= most).then(|| Fit {
        wide: (w * share).round() as u32,
        high: (h * share).round() as u32,
        says: (dpi * share * unit).round().max(1.0) as u32,
    })
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    fn fitted(size: (u32, u32), dpi: f64, share: f64, near: Near) -> Option<(u32, u32, u32)> {
        let fit = fit(size, dpi, share, 1.0, near)?;
        Some((fit.wide, fit.high, fit.says))
    }

    #[test]
    fn a_picture_keeps_its_shape_to_the_dot() {
        // From a phone, which says 72 and means nothing by it.
        let phone = fitted((4032, 3024), 72.0, 0.5, Near::Same);
        assert_eq!(phone, Some((2016, 1512, 36)));
        let (wide, high, _) = fitted((3989, 2003), 72.0, 0.5, Near::Close).unwrap();
        let (was, is) = (3989.0 / 2003.0, f64::from(wide) / f64::from(high));
        assert!((was / is - 1.0_f64).abs() < 1e-3, "{wide} by {high}");
    }

    #[test]
    fn dots_are_the_mean_of_those_they_stand_for() {
        let two = RgbImage::from_fn(6, 4, |x, y| Rgb([(x * 10) as u8, (y * 10) as u8, 7]));
        let means = means(&two, 2);
        assert_eq!(means[..6], [5, 5, 7, 25, 5, 7]);
        assert_eq!(means[means.len() - 3..], [45, 25, 7]);
        let whole = DynamicImage::from(two);
        assert_eq!(reduced(&whole, 3, 2).as_bytes(), means);
        // No whole number of dots for one.
        let small = reduced(&whole, 4, 3);
        assert_eq!((small.width(), small.height()), (4, 3));
    }

    #[test]
    fn one_that_may_be_at_its_own_size_keeps_that() {
        // 6 by 4 inches.
        let scan = fitted((3600, 2400), 600.0, 0.5, Near::Same);
        assert_eq!(scan, Some((1800, 1200, 300)));
        // No whole number of dots is a third of these.
        assert_eq!(
            fitted((1000, 700), 100.0, 0.333, Near::Same),
            Some((340, 238, 34))
        );
        assert_eq!(fitted((1001, 701), 100.0, 0.333, Near::Same), None);
    }
}
