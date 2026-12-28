// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Pictures for the formats that take only PNG, JPEG and GIF (Word and
//! PowerPoint): drawings Typst laid out itself, SVG files and WebP are
//! drawn as PNG by the renderer that makes Quoin's picture exports.

use base64::Engine as _;
use typst::World;
use typst::comemo::Track;
use typst::foundations::{Bytes, Content, Smart};
use typst::layout::{Abs, Frame, FrameItem, Point, Sides, Size};
use typst::syntax::Span;
use typst::visualize::{ExchangeFormat, Image, ImageKind, RasterFormat, RasterImage, SvgImage};

use typst_html::HtmlElement;

use crate::dom::{attr, data_uri, pixel_size};
use crate::sizes;

/// A picture and the size to show it, in points.
#[derive(Clone)]
pub(crate) struct Picture {
    pub ext: &'static str,
    pub bytes: Vec<u8>,
    pub width: f64,
    pub height: f64,
}

/// How wide the text of a Word page is, in points.
const TEXT: f64 = 432.0;

/// The picture the element `img` shows, as wide as it was asked to be.
pub(crate) fn shown(img: &HtmlElement, world: &dyn World) -> Option<Picture> {
    let mut picture = picture(attr(img, "src")?, world)?;
    if let Some(wide) = sizes::wide(img) {
        let width = wide.points(TEXT);
        picture.height *= width / picture.width;
        picture.width = width;
    }
    Some(picture)
}

/// Three pixels to the point is 216 to the inch: sharp on a projector.
const SHARP: f64 = 3.0;
/// The most pixels along one side, so a huge drawing stays a usable file.
const MOST: f64 = 4000.0;

/// The font Typst brings with it and falls back on.
const FONT: &str = "Libertinus Serif";
/// Room round a drawing, in points, for lines whose middle runs along its edge.
pub(crate) const EDGE: f64 = 2.0;

/// The picture an `<img>`'s `src` holds, if it is in the document.
fn picture(src: &str, world: &dyn World) -> Option<Picture> {
    if let Some((ext, bytes)) = data_uri(src) {
        let (w, h) = pixel_size(ext, &bytes)?;
        // 96 pixels to the inch, as browsers have it.
        return Some(Picture {
            ext,
            bytes,
            width: f64::from(w) * 0.75,
            height: f64::from(h) * 0.75,
        });
    }
    let (kind, data) = src.strip_prefix("data:")?.split_once(";base64,")?;
    let bytes = Bytes::new(
        base64::engine::general_purpose::STANDARD
            .decode(data.trim())
            .ok()?,
    );
    let image: ImageKind = match kind {
        // Words in a font this computer lacks come out in Typst's own.
        "image/svg+xml" => SvgImage::with_fonts_images(bytes, world.track(), &[FONT], None)
            .ok()?
            .into(),
        "image/webp" => {
            let format = RasterFormat::Exchange(ExchangeFormat::Webp);
            RasterImage::plain(bytes, format).ok()?.into()
        }
        _ => return None,
    };
    let image = Image::plain(image);
    let size = Size::new(
        Abs::pt(image.width() * 0.75),
        Abs::pt(image.height() * 0.75),
    );
    let mut frame = Frame::soft(size);
    frame.push(
        Point::zero(),
        FrameItem::Image(image, size, Span::detached()),
    );
    draw(frame)
}

/// Something Typst laid out, on a clear background.
pub(crate) fn drawing(frame: &Frame) -> Option<Picture> {
    let size = frame.size() + Size::splat(Abs::pt(EDGE * 2.0));
    let mut around = Frame::soft(size);
    around.push_frame(Point::splat(Abs::pt(EDGE)), frame.clone());
    draw(around)
}

pub(crate) fn draw(frame: Frame) -> Option<Picture> {
    let (width, height) = (frame.width().to_pt(), frame.height().to_pt());
    if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
        return None;
    }
    let page = typst_layout::Page {
        frame,
        bleed: Sides::default(),
        fill: Smart::Custom(None),
        numbering: None,
        supplement: Content::empty(),
        number: 1,
    };
    let scale = SHARP.min(MOST / width).min(MOST / height);
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(scale),
        render_bleed: false,
    };
    let bytes = typst_render::render(&page, &options).encode_png().ok()?;
    Some(Picture {
        ext: "png",
        bytes,
        width,
        height,
    })
}
