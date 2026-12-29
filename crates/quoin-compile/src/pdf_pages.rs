// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pages of a PDF that is in a document, such as a paper that goes with a
//! set of minutes (issue #531).
//!
//! Typst puts them in a plain PDF as they are, and stops where the file is to
//! keep to a standard, as it can't answer for what is in them. There they are
//! drawn instead: they look the same, and what says what each page is stays.

use std::borrow::Cow;

use hayro_syntax::Pdf;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::{Abs, Frame, FrameItem, Point, Size};
use typst::model::Document as _;
use typst::syntax::{FileId, RootedPath, Source, Span, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::visualize::{ExchangeFormat, Image, ImageKind, PdfImage, RasterImage, SvgImage};
use typst::{Library, LibraryExt, World};
use typst_layout::{Page, PagedDocument};

const NOT_READ: &str = "This PDF could not be read. It may be damaged.";
const LOCKED: &str = "This PDF is locked with a password, so its pages can't go in a document. Save a copy of it without the password first.";

/// How wide and high each page of the PDF `file` is, in points, or why it
/// can't be read.
pub fn pages_of(file: Vec<u8>) -> Result<Vec<(f32, f32)>, String> {
    let pdf = Pdf::new(file).map_err(|e| match e {
        hayro_syntax::LoadPdfError::Decryption(_) => LOCKED,
        hayro_syntax::LoadPdfError::Invalid => NOT_READ,
    })?;
    let pages: Vec<_> = pdf.pages().iter().map(|p| p.render_dimensions()).collect();
    if pages.is_empty() {
        return Err(NOT_READ.into());
    }
    Ok(pages)
}

/// Page `page` of the PDF `file`, counted from 1, as a PNG picture. Its longer
/// side has `dots` dots.
pub fn picture_of_page(file: Vec<u8>, page: usize, dots: u32) -> Result<Vec<u8>, String> {
    let world = OnePage::new(file, page);
    let made = typst::compile::<PagedDocument>(&world).output;
    let document = made.map_err(|e| {
        let said = e.first().map(|e| e.message.to_string());
        said.unwrap_or_else(|| NOT_READ.into())
    })?;
    let sheet = document.pages().first().ok_or(NOT_READ)?;
    let size = sheet.frame.size();
    let longest = size.x.max(size.y).to_pt().max(1.0);
    png(sheet, f64::from(dots) / longest)
}

/// A document that is one page of a PDF and nothing else.
struct OnePage {
    library: LazyHash<Library>,
    fonts: LazyHash<FontBook>,
    main: Source,
    file: Bytes,
}

impl OnePage {
    fn new(file: Vec<u8>, page: usize) -> Self {
        let path = VirtualPath::new("one.typ").expect("a plain name");
        let id = FileId::new(RootedPath::new(VirtualRoot::Project, path));
        let text = format!(
            "#set page(width: auto, height: auto, margin: 0pt)\n#image(\"it.pdf\", page: {page})"
        );
        Self {
            library: LazyHash::new(Library::default()),
            fonts: LazyHash::new(FontBook::new()),
            main: Source::new(id, text),
            file: Bytes::new(file),
        }
    }
}

impl World for OnePage {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.fonts
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        match id == self.main.id() {
            true => Ok(self.main.clone()),
            false => Err(FileError::AccessDenied),
        }
    }

    fn file(&self, _: FileId) -> FileResult<Bytes> {
        Ok(self.file.clone())
    }

    fn font(&self, _: usize) -> Option<Font> {
        None
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// `document` with the pages of PDFs in it drawn, or as it is where it has
/// none.
pub(crate) fn drawn(document: PagedDocument) -> PagedDocument {
    if !document.pages().iter().any(|p| holds_pdf(&p.frame)) {
        return document;
    }
    let info = document.info().clone();
    let pages = document.pages().iter().map(|page| {
        let mut page = page.clone();
        change(&mut page.frame, &|pdf| {
            let svg = SvgImage::new(Bytes::from_string(svg_of(pdf))).ok()?;
            Some(svg.into())
        });
        page
    });
    PagedDocument::new(pages.collect(), info)
}

/// How many dots a page of a PDF has on the screen, where it is a picture. As a
/// drawing, one full of words has each letter anew, which is some 3 MB, and a
/// paper of a hundred pages would keep the window busy for half a minute.
/// These are 2.5 to a point for A4, which the finest screens show.
const DOTS: f64 = 3_200_000.0;
/// The most to a point, for a small chart or a logo.
const SHARP: f64 = 6.0;

/// `page` with the PDFs in it as pictures.
pub(crate) fn for_screen(page: &Page) -> Cow<'_, Page> {
    if !holds_pdf(&page.frame) {
        return Cow::Borrowed(page);
    }
    let mut page = page.clone();
    change(&mut page.frame, &|pdf| dotted(pdf).map(Into::into));
    Cow::Owned(page)
}

/// The page as a picture. One that is behind every page is made once.
#[comemo::memoize]
fn dotted(pdf: &PdfImage) -> Option<RasterImage> {
    let area = f64::from(pdf.width()) * f64::from(pdf.height());
    let dots = (DOTS / area.max(1.0)).sqrt().min(SHARP);
    let png = png(&sheet_of(pdf), dots).ok()?;
    RasterImage::plain(Bytes::new(png), ExchangeFormat::Png).ok()
}

fn holds_pdf(frame: &Frame) -> bool {
    frame.items().any(|(_, item)| match item {
        FrameItem::Group(group) => holds_pdf(&group.frame),
        FrameItem::Image(image, ..) => matches!(image.kind(), ImageKind::Pdf(_)),
        _ => false,
    })
}

/// Puts what `to` makes of each PDF in `frame` in its place, if anything.
fn change(frame: &mut Frame, to: &impl Fn(&PdfImage) -> Option<ImageKind>) {
    if !holds_pdf(frame) {
        return;
    }
    frame.retain(|item| {
        match item {
            FrameItem::Group(group) => change(&mut group.frame, to),
            FrameItem::Image(image, ..) => {
                if let ImageKind::Pdf(pdf) = image.kind()
                    && let Some(other) = to(pdf)
                {
                    *image = Image::new(other, image.alt().map(Into::into), image.scaling());
                }
            }
            _ => {}
        }
        true
    });
}

/// A sheet with nothing but `pdf` on it.
fn sheet_of(pdf: &PdfImage) -> Page {
    let size = Size::new(
        Abs::pt(f64::from(pdf.width())),
        Abs::pt(f64::from(pdf.height())),
    );
    let mut frame = Frame::hard(size);
    let image = Image::plain(ImageKind::Pdf(pdf.clone()));
    let image = FrameItem::Image(image, size, Span::detached());
    frame.push(Point::zero(), image);
    crate::booklet::sheet_of(frame)
}

/// The page as a drawing.
fn svg_of(pdf: &PdfImage) -> String {
    typst_svg::svg(&sheet_of(pdf), &typst_svg::SvgOptions::default())
}

/// `sheet` as a PNG picture, with so many dots to a point.
fn png(sheet: &Page, dots: f64) -> Result<Vec<u8>, String> {
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(dots),
        render_bleed: false,
    };
    typst_render::render(sheet, &options)
        .encode_png()
        .map_err(|e| e.to_string())
}
