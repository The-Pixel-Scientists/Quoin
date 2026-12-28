// SPDX-License-Identifier: AGPL-3.0-or-later
//! The picture behind the words of the pages, such as a letterhead (issue
//! #471), for Word and LaTeX.

use quoin_source::Running;
use typst::layout::{Frame, FrameItem, Point, Size};
use typst::syntax::Span;
use typst::visualize::{ExchangeFormat, Image, ImageKind, RasterFormat};
use typst_layout::PagedDocument;

use crate::docx;
use crate::drawn::{self, Picture};

pub(crate) struct Behind {
    /// As large as it is by itself.
    pub(crate) picture: Picture,
    /// Only on the first page.
    pub(crate) first: bool,
}

/// The picture that `running` says is behind the pages, read off the first of
/// them as they were `drawn`.
pub(crate) fn of(drawn: Option<&PagedDocument>, running: &Running) -> Option<Behind> {
    let behind = running.behind.as_ref()?;
    let page = &drawn?.pages().first()?.frame;
    let image = as_large_as(page, page.size())?;
    let size = Size::new(
        typst::layout::Abs::pt(image.width()),
        typst::layout::Abs::pt(image.height()),
    );
    let ext = match image.kind() {
        ImageKind::Raster(raster) => match raster.format() {
            RasterFormat::Exchange(ExchangeFormat::Png) => Some(("png", raster.data())),
            RasterFormat::Exchange(ExchangeFormat::Jpg) => Some(("jpeg", raster.data())),
            RasterFormat::Exchange(ExchangeFormat::Gif) => Some(("gif", raster.data())),
            _ => None,
        },
        _ => None,
    };
    let picture = match ext {
        Some((ext, bytes)) => Picture {
            ext,
            bytes: bytes.to_vec(),
            width: size.x.to_pt(),
            height: size.y.to_pt(),
        },
        // Drawn as wide as the page is.
        None => {
            let wide = page.width();
            let size = Size::new(wide, size.y * (wide / size.x));
            let mut frame = Frame::soft(size);
            let item = FrameItem::Image(image.clone(), size, Span::detached());
            frame.push(Point::zero(), item);
            drawn::draw(frame)?
        }
    };
    Some(Behind {
        picture,
        first: behind.first,
    })
}

/// The first picture in `frame` that covers a page of this `size`.
fn as_large_as(frame: &Frame, size: Size) -> Option<&Image> {
    let nearly = 0.99;
    frame.items().find_map(|(_, item)| match item {
        FrameItem::Group(group) => as_large_as(&group.frame, size),
        FrameItem::Image(image, area, _) => {
            (area.x >= size.x * nearly && area.y >= size.y * nearly).then_some(image)
        }
        _ => None,
    })
}

impl Behind {
    /// How much of the picture is over at each side, and at the top and the
    /// foot, where it covers paper of this size: a share of the whole.
    fn over(&self, [across, down]: [f64; 2]) -> [f64; 2] {
        let Picture { width, height, .. } = self.picture;
        let by = (across / width).max(down / height);
        [across / (width * by), down / (height * by)].map(|seen| ((1.0 - seen) / 2.0).max(0.0))
    }

    /// For the header of a section of a Word document with paper of this
    /// size, in points. The picture in that is called `id`.
    pub(crate) fn in_word(&self, n: usize, id: &str, paper: [f64; 2]) -> String {
        let cut = self.over(paper).map(|share| (share * 100_000.0).round());
        docx::anchored((n, id), paper, [0.0; 2], cut)
    }

    /// For the preamble of a LaTeX document with paper of this size. What
    /// is over goes past the edges of the paper.
    pub(crate) fn in_latex(&self, file: &str, paper: [f64; 2]) -> String {
        let size = match self.over(paper)[0] > 0.0 {
            true => "height=\\paperheight",
            false => "width=\\paperwidth",
        };
        let picture = format!(
            "\\put(.5\\paperwidth,-.5\\paperheight){{\\makebox(0,0){{\\includegraphics[{size}]{{pictures/{file}}}}}}}"
        );
        match self.first {
            true => format!(
                "\\newif\\ifletterhead\\letterheadtrue\n\\AddToHook{{shipout/background}}{{\\ifletterhead{picture}\\global\\letterheadfalse\\fi}}\n"
            ),
            false => format!("\\AddToHook{{shipout/background}}{{{picture}}}\n"),
        }
    }
}
