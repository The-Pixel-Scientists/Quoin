// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! The .pptx file: its slides, the design they start from, and the parts
//! that tie them together.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write};

use super::layout::*;
use super::theme::Theme;
use super::{Kind, Look, Para, Table, say};
use crate::colours;
use crate::docx_language;
use crate::dom::escape;
use crate::drawn::Picture;
use crate::table_look::Line;

fn emu(points: f64) -> i64 {
    (points * 12_700.0).round() as i64
}

fn frame(place: Place, name: &str) -> String {
    format!(
        "<{name}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></{name}>",
        emu(place.0),
        emu(place.1),
        emu(place.2),
        emu(place.3)
    )
}

pub(super) struct Deck {
    pub(super) slides: Vec<Slide>,
    pub(super) notes: HashMap<String, String>,
    pub(super) lang: String,
    pub(super) rtl: bool,
    pub(super) media: Vec<(String, Vec<u8>)>,
    /// The slide each link target is on, from 1.
    pub(super) places: HashMap<String, usize>,
}

/// A slide being written, and what it points at.
#[derive(Default)]
struct Sheet {
    rels: Vec<(&'static str, String, bool)>,
}

impl Sheet {
    fn rel(&mut self, kind: &'static str, target: String, external: bool) -> usize {
        let have = self
            .rels
            .iter()
            .position(|(k, t, _)| *k == kind && *t == target);
        have.unwrap_or_else(|| {
            self.rels.push((kind, target, external));
            self.rels.len() - 1
        }) + 1
    }

    fn write(&self) -> String {
        let mut out = format!("{XML}<Relationships xmlns=\"{PACKAGE_NS}/relationships\">");
        for (i, (kind, target, external)) in self.rels.iter().enumerate() {
            let _ = write!(
                out,
                "<Relationship Id=\"rId{}\" Type=\"{OFFICE_NS}/relationships/{kind}\" Target=\"{}\"{}/>",
                i + 1,
                escape(target),
                if *external {
                    " TargetMode=\"External\""
                } else {
                    ""
                }
            );
        }
        out.push_str("</Relationships>");
        out
    }
}

/// How large the text of a slide is at each level, in hundredths of a point.
const BODY_SIZES: [u32; 3] = [2000, 1800, 1600];

impl Deck {
    /// A paragraph. `equations` writes maths as equations, which only
    /// newer programs take, and otherwise as words.
    fn para(
        &self,
        para: &Para,
        first: &mut HashMap<usize, usize>,
        equations: bool,
        size: Option<u32>,
        sheet: &mut Sheet,
    ) -> String {
        let mut props = String::new();
        let mut inside = String::new();
        let rtl = if self.rtl {
            " algn=\"r\" rtl=\"1\""
        } else {
            ""
        };
        match para.kind {
            Kind::Bullet { level } => {
                let _ = write!(props, " lvl=\"{level}\"");
            }
            Kind::Number {
                level,
                value,
                list,
                form,
            } => {
                let _ = write!(props, " lvl=\"{level}\"");
                // Every item says where the list starts on this slide.
                let start = *first.entry(list).or_insert(value);
                let start = if start > 1 {
                    format!(" startAt=\"{}\"", start.min(32_767))
                } else {
                    String::new()
                };
                let _ = write!(
                    inside,
                    "<a:buFont typeface=\"+mj-lt\"/><a:buAutoNum type=\"{form}\"{start}/>"
                );
            }
            Kind::Under { level } => {
                let _ = write!(props, " lvl=\"{level}\" indent=\"0\"");
                inside.push_str("<a:buNone/>");
            }
            Kind::Quote => {
                props.push_str(" marL=\"342900\" indent=\"0\"");
                inside.push_str("<a:buNone/>");
            }
            _ => {
                props.push_str(" marL=\"0\" indent=\"0\"");
                inside.push_str("<a:buNone/>");
            }
        }
        let mut out = format!("<a:p><a:pPr{props}{rtl}>{inside}</a:pPr>");
        for run in &para.runs {
            if equations && let Some(maths) = &run.maths {
                let maths =
                    maths.replacen("<m:oMath>", &format!("<m:oMath xmlns:m=\"{MATHS_NS}\">"), 1);
                if para.kind == Kind::Maths {
                    let _ = write!(
                        out,
                        "<a14:m><m:oMathPara xmlns:m=\"{MATHS_NS}\"><m:oMathParaPr><m:jc m:val=\"centerGroup\"/></m:oMathParaPr>{maths}</m:oMathPara></a14:m>"
                    );
                } else {
                    let _ = write!(out, "<a14:m>{maths}</a14:m>");
                }
                continue;
            }
            let look = run.look;
            let own = look.language.and_then(|l| docx_language::tag(l.code()));
            let lang = own.as_deref().unwrap_or(&self.lang);
            let mut props = format!(" lang=\"{}\"", escape(lang));
            let size = if para.kind == Kind::Code {
                size.or(Some(14))
            } else {
                size
            };
            if look.size.is_some() {
                // The master's, where nothing says otherwise.
                let level = para.kind.level().min(2);
                let base = size.map_or(BODY_SIZES[level], |s| s * 100);
                let size = (f64::from(base) * run.share()).round();
                let _ = write!(props, " sz=\"{}\"", size.clamp(100.0, 400_000.0));
            } else if let Some(size) = size {
                let _ = write!(props, " sz=\"{size}00\"");
            }
            if look.bold || para.kind == Kind::Heading {
                props.push_str(" b=\"1\"");
            }
            if look.italic || para.kind == Kind::Quote {
                props.push_str(" i=\"1\"");
            }
            if look.underline {
                props.push_str(" u=\"sng\"");
            }
            if look.strike {
                props.push_str(" strike=\"sngStrike\"");
            }
            if look.sup {
                props.push_str(" baseline=\"30000\"");
            } else if look.sub {
                props.push_str(" baseline=\"-25000\"");
            }
            let mut inside = String::new();
            if let Some(colour) = look.colour {
                let _ = write!(
                    inside,
                    "<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>",
                    colours::digits(colour)
                );
            }
            if look.highlight {
                inside.push_str("<a:highlight><a:srgbClr val=\"FFFF00\"/></a:highlight>");
            }
            // Tables and boxes do not take the slide's font by themselves.
            let own = size.is_some() && !look.code && para.kind != Kind::Code;
            if own {
                inside.push_str("<a:latin typeface=\"+mn-lt\"/>");
            }
            if look.code || para.kind == Kind::Code {
                inside.push_str("<a:latin typeface=\"Consolas\"/><a:cs typeface=\"Consolas\"/>");
            }
            match run.link.as_deref() {
                Some(link) if link.starts_with('#') => {
                    if let Some(slide) = self.places.get(&link[1..]) {
                        let id = sheet.rel("slide", format!("slide{slide}.xml"), false);
                        let _ = write!(
                            inside,
                            "<a:hlinkClick r:id=\"rId{id}\" action=\"ppaction://hlinksldjump\"/>"
                        );
                    }
                }
                Some(link)
                    if ["http://", "https://", "mailto:"]
                        .iter()
                        .any(|s| link.starts_with(s)) =>
                {
                    let id = sheet.rel("hyperlink", link.to_owned(), true);
                    let _ = write!(inside, "<a:hlinkClick r:id=\"rId{id}\"/>");
                }
                _ => {}
            }
            for (i, line) in run.text.split('\n').enumerate() {
                if i > 0 {
                    let _ = write!(out, "<a:br><a:rPr{props}/></a:br>");
                }
                if !line.is_empty() {
                    let _ = write!(
                        out,
                        "<a:r><a:rPr{props}>{inside}</a:rPr><a:t>{}</a:t></a:r>",
                        escape(line)
                    );
                }
            }
        }
        out.push_str("</a:p>");
        out
    }

    fn paras(
        &self,
        paras: &[Para],
        equations: bool,
        size: Option<u32>,
        sheet: &mut Sheet,
    ) -> String {
        let mut first = HashMap::new();
        let out: String = paras
            .iter()
            .map(|p| self.para(p, &mut first, equations, size, sheet))
            .collect();
        if out.is_empty() { "<a:p/>".into() } else { out }
    }

    /// A box of text: the placeholder `holder` if it has one, where the
    /// layout puts it unless `place` says otherwise.
    #[allow(clippy::too_many_arguments)]
    fn words(
        &self,
        id: usize,
        name: &str,
        holder: Option<&str>,
        place: Option<Place>,
        paras: &[Para],
        size: Option<u32>,
        sheet: &mut Sheet,
    ) -> String {
        let shape = place.map_or(String::new(), |p| frame(p, "a:xfrm"));
        let (kind, shape) = match holder {
            Some(holder) => (
                format!(
                    "<p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {holder}/></p:nvPr>"
                ),
                shape,
            ),
            None => (
                "<p:cNvSpPr txBox=\"1\"/><p:nvPr/>".into(),
                format!("{shape}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/>"),
            ),
        };
        let mut write = |equations: bool| {
            format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/>{kind}</p:nvSpPr><p:spPr>{shape}</p:spPr><p:txBody><a:bodyPr>{}</a:bodyPr><a:lstStyle/>{}</p:txBody></p:sp>",
                if holder.is_some() {
                    "<a:normAutofit/>"
                } else {
                    "<a:spAutoFit/>"
                },
                self.paras(paras, equations, size, sheet)
            )
        };
        let plain = write(false);
        if !paras
            .iter()
            .any(|p| p.runs.iter().any(|r| r.maths.is_some()))
        {
            return plain;
        }
        // How PowerPoint itself writes a box with an equation in it.
        format!(
            "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\">{}</mc:Choice><mc:Fallback>{plain}</mc:Fallback></mc:AlternateContent>",
            write(true)
        )
    }

    fn table(&self, id: usize, table: &Table, top: f64, sheet: &mut Sheet) -> (String, f64) {
        let widths = table.widths();
        let columns = widths.len();
        let mut grid = String::new();
        for w in &widths {
            let _ = write!(grid, "<a:gridCol w=\"{}\"/>", emu(*w));
        }
        // Rows still held by a cell above, and how wide that cell is.
        let mut held = vec![(0usize, false); columns];
        let mut rows = String::new();
        let mut high = 0.0;
        let count = table.rows.len();
        for (r, row) in table.rows.iter().enumerate() {
            let height = table.row_height(r, &widths);
            high += height;
            let _ = write!(rows, "<a:tr h=\"{}\">", emu(height));
            let mut cells = row.iter();
            let mut at = 0;
            while at < columns {
                if held[at].0 > 0 {
                    held[at].0 -= 1;
                    let across = if held[at].1 { " hMerge=\"1\"" } else { "" };
                    let _ = write!(rows, "<a:tc vMerge=\"1\"{across}>{NO_CELL}</a:tc>");
                    at += 1;
                    continue;
                }
                let Some(cell) = cells.next() else {
                    let _ = write!(rows, "<a:tc>{NO_CELL}</a:tc>");
                    at += 1;
                    continue;
                };
                let across = cell.across.min(columns - at);
                let down = cell.down.min(count - r);
                let mut span = String::new();
                if across > 1 {
                    let _ = write!(span, " gridSpan=\"{across}\"");
                }
                if down > 1 {
                    let _ = write!(span, " rowSpan=\"{down}\"");
                }
                let mut paras = cell.paras.clone();
                if cell.head {
                    for run in paras.iter_mut().flat_map(|p| &mut p.runs) {
                        run.look.bold = true;
                    }
                }
                // A cell takes no equations or marks a list could lose.
                let text = self.paras(&paras, false, Some(14), sheet);
                // Rules under the rows, a firm one under the headings. Where
                // two cells meet, both name the same line.
                let rule = |side: &str, head: bool| {
                    let (w, colour) = if head {
                        (19_050, "tx1")
                    } else {
                        (6_350, "bg2")
                    };
                    format!(
                        "<a:{side} w=\"{w}\"><a:solidFill><a:schemeClr val=\"{colour}\"/></a:solidFill></a:{side}>"
                    )
                };
                let above = match r.checked_sub(1).map(|r| &table.rows[r]) {
                    Some(row) => rule("lnT", row.iter().all(|c| c.head)),
                    None => "<a:lnT w=\"0\"><a:noFill/></a:lnT>".into(),
                };
                let below = rule("lnB", cell.head);
                let lines = match &cell.lines {
                    Some([top, right, bottom, left]) => {
                        let sides = [("L", left), ("R", right), ("T", top), ("B", bottom)];
                        sides.map(|(side, l)| line(side, l.as_ref())).concat()
                    }
                    None => format!("{}{}{above}{below}", line("L", None), line("R", None)),
                };
                let anchor = cell.anchor.map(|a| format!(" anchor=\"{a}\""));
                let anchor = anchor.unwrap_or_default();
                let vert = cell.vert.map(|v| format!(" vert=\"{v}\""));
                let vert = vert.unwrap_or_default();
                let fill = match &cell.fill {
                    Some(fill) => {
                        format!("<a:solidFill><a:srgbClr val=\"{fill}\"/></a:solidFill>")
                    }
                    None => "<a:noFill/>".into(),
                };
                let _ = write!(
                    rows,
                    "<a:tc{span}><a:txBody><a:bodyPr/><a:lstStyle/>{text}</a:txBody><a:tcPr{vert}{anchor}>{lines}{fill}</a:tcPr></a:tc>"
                );
                for i in 0..across {
                    held[at + i] = (down - 1, i > 0);
                    if i > 0 {
                        let down = if down > 1 {
                            format!(" rowSpan=\"{down}\"")
                        } else {
                            String::new()
                        };
                        let _ = write!(rows, "<a:tc{down} hMerge=\"1\">{NO_CELL}</a:tc>");
                    }
                }
                at += across;
            }
            rows.push_str("</a:tr>");
        }
        let head = table.rows.first().is_some_and(|r| r.iter().all(|c| c.head));
        let wide: f64 = widths.iter().sum();
        // At the side that the words start from.
        let left = if self.rtl {
            BODY.0 + BODY.2 - wide
        } else {
            BODY.0
        };
        let place = (left, top, wide, high);
        (
            format!(
                "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"Table {id}\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>{}<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr{}{}/><a:tblGrid>{grid}</a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
                frame(place, "p:xfrm"),
                if self.rtl { " rtl=\"1\"" } else { "" },
                if head { " firstRow=\"1\"" } else { "" }
            ),
            top + high,
        )
    }

    /// One slide's XML, what it points at, and its speaker notes.
    fn slide(&mut self, n: usize) -> (String, Sheet, Vec<String>) {
        let slide = &self.slides[n];
        let mut sheet = Sheet::default();
        let half = matches!(slide.thing, Some(Thing::Picture(..))) && !slide.text.is_empty();
        let layout = match slide.shape {
            Shape::Title => 1,
            Shape::Divider => 3,
            Shape::Content if half => 4,
            Shape::Content if slide.text.is_empty() => 5,
            Shape::Content => 2,
        };
        sheet.rel(
            "slideLayout",
            format!("../slideLayouts/slideLayout{layout}.xml"),
            false,
        );
        let mut shapes = String::new();
        if let Some(title) = &slide.title {
            let mut title = title.clone();
            title.kind = Kind::Body;
            // The look of a title is the design's, and so is its size.
            for run in &mut title.runs {
                run.look.size = None;
            }
            if let Some((part, of)) = slide.part {
                say(
                    &mut title,
                    &format!(" ({part}/{of})"),
                    Look::default(),
                    None,
                );
            }
            let holder = if layout == 1 {
                "type=\"ctrTitle\""
            } else {
                "type=\"title\""
            };
            shapes.push_str(&self.words(
                2,
                "Title",
                Some(holder),
                None,
                &[title],
                None,
                &mut sheet,
            ));
        }
        let mut pictures: Vec<(Picture, String, Place)> = Vec::new();
        match slide.shape {
            Shape::Title => {
                if !slide.text.is_empty() {
                    let lines: Vec<Para> = slide
                        .text
                        .iter()
                        .map(|p| Para {
                            kind: Kind::Body,
                            ..p.clone()
                        })
                        .collect();
                    shapes.push_str(&self.words(
                        3,
                        "Subtitle",
                        Some("type=\"subTitle\" idx=\"1\""),
                        None,
                        &lines,
                        None,
                        &mut sheet,
                    ));
                }
            }
            Shape::Divider => {}
            Shape::Content => {
                let over = slide.lines(ACROSS) * LINE;
                let place = match &slide.thing {
                    Some(Thing::Table(_) | Thing::Row(..)) => Some((BODY.0, BODY.1, BODY.2, over)),
                    _ => None,
                };
                if !slide.text.is_empty() {
                    let holder = if half {
                        "sz=\"half\" idx=\"1\""
                    } else {
                        "idx=\"1\""
                    };
                    shapes.push_str(&self.words(
                        3,
                        "Content",
                        Some(holder),
                        place,
                        &slide.text,
                        None,
                        &mut sheet,
                    ));
                }
                let caption = slide.caption.as_ref().filter(|c| !c.is_empty());
                match &slide.thing {
                    Some(Thing::Table(table)) => {
                        let (xml, end) = self.table(4, table, BODY.1 + over, &mut sheet);
                        shapes.push_str(&xml);
                        if let Some(caption) = caption {
                            let place = (BODY.0, end + 6.0, BODY.2, 26.0);
                            shapes.push_str(&self.words(
                                5,
                                "Caption",
                                None,
                                Some(place),
                                std::slice::from_ref(caption),
                                Some(14),
                                &mut sheet,
                            ));
                        }
                    }
                    Some(Thing::Picture(shown, alt)) => {
                        let mut room = if half { RIGHT } else { BODY };
                        if caption.is_some() {
                            room.3 -= CAPTION;
                        }
                        // As large as fits, up to twice its own size.
                        let scale = (room.2 / shown.width).min(room.3 / shown.height).min(2.0);
                        let (w, h) = (shown.width * scale, shown.height * scale);
                        let place = (room.0 + (room.2 - w) / 2.0, room.1 + 6.0, w, h);
                        let under = place.1 + h + 6.0;
                        pictures.push((shown.clone(), alt.clone(), place));
                        if let Some(caption) = caption {
                            let wide = room.0 + room.2 - place.0;
                            let place = (place.0, under, wide, 26.0);
                            shapes.push_str(&self.words(
                                5,
                                "Caption",
                                None,
                                Some(place),
                                std::slice::from_ref(caption),
                                Some(14),
                                &mut sheet,
                            ));
                        }
                    }
                    Some(Thing::Row(row, shares)) => {
                        let columns = shares.len();
                        let top = BODY.1 + over;
                        let under = if caption.is_some() { CAPTION } else { 0.0 };
                        let lines = row.len().div_ceil(columns) as f64;
                        let high = (BODY.3 - over - under) / lines;
                        let room = BODY.2 - APART * (columns as f64 - 1.0);
                        // The captions of a row are all at one height.
                        let words = match row.iter().any(|b| b.caption.is_some()) {
                            true => CAPTION + 18.0,
                            false => 6.0,
                        };
                        for (n, one) in row.iter().enumerate() {
                            let nth = n % columns;
                            let before: f64 = shares[..nth].iter().sum();
                            let left = BODY.0 + room * before + APART * nth as f64;
                            let wide = room * shares[nth];
                            let from = top + (n / columns) as f64 * high;
                            let shown = &one.picture;
                            let fits = |p: &Picture, nth: usize| {
                                let wide = room * shares[nth] / p.width;
                                wide.min((high - words) / p.height).min(2.0)
                            };
                            let scale = fits(shown, nth);
                            let (w, h) = (shown.width * scale, shown.height * scale);
                            let place = (left + (wide - w) / 2.0, from + 6.0, w, h);
                            pictures.push((shown.clone(), one.alt.clone(), place));
                            if let Some(caption) = one.caption.as_ref().filter(|c| !c.is_empty()) {
                                let beside = row.chunks(columns).nth(n / columns).unwrap_or(row);
                                let tallest = beside
                                    .iter()
                                    .enumerate()
                                    .map(|(nth, b)| b.picture.height * fits(&b.picture, nth))
                                    .fold(0.0, f64::max);
                                let place = (left, from + tallest + 12.0, wide, words - 12.0);
                                shapes.push_str(&self.words(
                                    5 + 10 * n,
                                    "Caption",
                                    None,
                                    Some(place),
                                    std::slice::from_ref(caption),
                                    Some(14),
                                    &mut sheet,
                                ));
                            }
                        }
                        if let Some(caption) = caption {
                            let place = (BODY.0, BODY.1 + BODY.3 - 26.0, BODY.2, 26.0);
                            shapes.push_str(&self.words(
                                6,
                                "Caption",
                                None,
                                Some(place),
                                std::slice::from_ref(caption),
                                Some(14),
                                &mut sheet,
                            ));
                        }
                    }
                    None => {}
                }
            }
        }
        let mut notes: Vec<String> = Vec::new();
        let cells = slide.thing.as_ref().map(Thing::paras).unwrap_or_default();
        for para in slide
            .title
            .iter()
            .chain(&slide.text)
            .chain(cells)
            .chain(&slide.caption)
        {
            for id in &para.notes {
                if let Some(note) = self.notes.get(id)
                    && !notes.contains(note)
                {
                    notes.push(note.clone());
                }
            }
        }
        for (n, (shown, alt, place)) in pictures.into_iter().enumerate() {
            let name = self.media(shown);
            let id = sheet.rel("image", format!("../media/{name}"), false);
            let _ = write!(
                shapes,
                "<p:pic><p:nvPicPr><p:cNvPr id=\"{}\" name=\"Picture\" descr=\"{}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId{id}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
                4 + 10 * n,
                escape(&alt),
                frame(place, "a:xfrm")
            );
        }
        let xml = format!(
            "{XML}<p:sld {NS}><p:cSld><p:spTree>{GROUP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
        );
        (xml, sheet, notes)
    }

    fn media(&mut self, picture: Picture) -> String {
        if let Some((name, _)) = self.media.iter().find(|(_, b)| *b == picture.bytes) {
            return name.clone();
        }
        let name = format!("picture{}.{}", self.media.len() + 1, picture.ext);
        self.media.push((name.clone(), picture.bytes));
        name
    }

    pub(super) fn package(mut self, title: &str, look: &Theme) -> Result<Vec<u8>, String> {
        use zip::write::SimpleFileOptions;
        for (i, slide) in self.slides.iter().enumerate() {
            let cells = slide.thing.as_ref().map(Thing::paras).unwrap_or_default();
            for para in slide
                .title
                .iter()
                .chain(&slide.text)
                .chain(cells)
                .chain(&slide.caption)
            {
                for id in &para.ids {
                    self.places.entry(id.clone()).or_insert(i + 1);
                }
            }
        }
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut parts: Vec<(String, String)> = Vec::new();
        let mut types = String::new();
        let mut typed = |parts: &mut Vec<(String, String)>,
                         name: String,
                         kind: &str,
                         xml: String| {
            let _ = write!(
                types,
                "<Override PartName=\"/{name}\" ContentType=\"application/vnd.openxmlformats-officedocument.{kind}+xml\"/>"
            );
            parts.push((name, xml));
        };
        let one = |kind: &'static str, target: &str| {
            let mut sheet = Sheet::default();
            sheet.rel(kind, target.to_owned(), false);
            sheet
        };

        let mut deck = Sheet::default();
        deck.rel("slideMaster", "slideMasters/slideMaster1.xml".into(), false);
        let mut ids = String::new();
        let mut any_notes = false;
        for n in 0..self.slides.len() {
            let (xml, mut sheet, notes) = self.slide(n);
            let name = format!("slide{}.xml", n + 1);
            if !notes.is_empty() {
                any_notes = true;
                sheet.rel(
                    "notesSlide",
                    format!("../notesSlides/notesSlide{}.xml", n + 1),
                    false,
                );
                let mut own = one("notesMaster", "../notesMasters/notesMaster1.xml");
                own.rel("slide", format!("../slides/{name}"), false);
                typed(
                    &mut parts,
                    format!("ppt/notesSlides/notesSlide{}.xml", n + 1),
                    "presentationml.notesSlide",
                    self.notes_page(&notes),
                );
                parts.push((
                    format!("ppt/notesSlides/_rels/notesSlide{}.xml.rels", n + 1),
                    own.write(),
                ));
            }
            let id = deck.rel("slide", format!("slides/{name}"), false);
            let _ = write!(ids, "<p:sldId id=\"{}\" r:id=\"rId{id}\"/>", 256 + n);
            typed(
                &mut parts,
                format!("ppt/slides/{name}"),
                "presentationml.slide",
                xml,
            );
            parts.push((format!("ppt/slides/_rels/{name}.rels"), sheet.write()));
        }
        let mut notes_list = String::new();
        if any_notes {
            let id = deck.rel("notesMaster", "notesMasters/notesMaster1.xml".into(), false);
            notes_list = format!(
                "<p:notesMasterIdLst><p:notesMasterId r:id=\"rId{id}\"/></p:notesMasterIdLst>"
            );
            typed(
                &mut parts,
                "ppt/notesMasters/notesMaster1.xml".into(),
                "presentationml.notesMaster",
                notes_master(),
            );
            parts.push((
                "ppt/notesMasters/_rels/notesMaster1.xml.rels".into(),
                one("theme", "../theme/theme2.xml").write(),
            ));
            typed(
                &mut parts,
                "ppt/theme/theme2.xml".into(),
                "theme",
                look.xml.clone(),
            );
        }
        deck.rel("theme", "theme/theme1.xml".into(), false);
        typed(
            &mut parts,
            "ppt/theme/theme1.xml".into(),
            "theme",
            look.xml.clone(),
        );

        let mut master = Sheet::default();
        for (i, layout) in layouts(look).into_iter().enumerate() {
            let name = format!("slideLayout{}.xml", i + 1);
            master.rel("slideLayout", format!("../slideLayouts/{name}"), false);
            typed(
                &mut parts,
                format!("ppt/slideLayouts/{name}"),
                "presentationml.slideLayout",
                layout,
            );
            parts.push((
                format!("ppt/slideLayouts/_rels/{name}.rels"),
                one("slideMaster", "../slideMasters/slideMaster1.xml").write(),
            ));
        }
        let layouts = master.rels.len();
        master.rel("theme", "../theme/theme1.xml".into(), false);
        typed(
            &mut parts,
            "ppt/slideMasters/slideMaster1.xml".into(),
            "presentationml.slideMaster",
            slide_master(layouts, look),
        );
        parts.push((
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".into(),
            master.write(),
        ));
        typed(
            &mut parts,
            "ppt/presentation.xml".into(),
            "presentationml.presentation.main",
            format!(
                "{XML}<p:presentation {NS}{}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>{notes_list}<p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>",
                if self.rtl { " rtl=\"1\"" } else { "" }
            ),
        );
        parts.push(("ppt/_rels/presentation.xml.rels".into(), deck.write()));

        let mut pictures = String::new();
        for ext in ["png", "jpeg", "gif"] {
            if self.media.iter().any(|(n, _)| n.ends_with(ext)) {
                let _ = write!(
                    pictures,
                    "<Default Extension=\"{ext}\" ContentType=\"image/{ext}\"/>"
                );
            }
        }
        let first = [
            (
                "[Content_Types].xml".to_owned(),
                format!(
                    "{XML}<Types xmlns=\"{PACKAGE_NS}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{pictures}{types}<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>"
                ),
            ),
            (
                "_rels/.rels".to_owned(),
                format!(
                    "{XML}<Relationships xmlns=\"{PACKAGE_NS}/relationships\"><Relationship Id=\"rId1\" Type=\"{OFFICE_NS}/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/><Relationship Id=\"rId2\" Type=\"{PACKAGE_NS}/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>"
                ),
            ),
            (
                "docProps/core.xml".to_owned(),
                format!(
                    "{XML}<cp:coreProperties xmlns:cp=\"{PACKAGE_NS}/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title><dc:language>{}</dc:language></cp:coreProperties>",
                    escape(title),
                    escape(&self.lang)
                ),
            ),
        ];
        let texts = first
            .iter()
            .chain(&parts)
            .map(|(n, x)| (n.clone(), x.as_bytes()));
        let pictures = self
            .media
            .iter()
            .map(|(n, b)| (format!("ppt/media/{n}"), b.as_slice()));
        for (name, bytes) in texts.chain(pictures) {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())?;
        }
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }

    fn notes_page(&self, notes: &[String]) -> String {
        let mut text = String::new();
        for note in notes {
            let _ = write!(
                text,
                "<a:p><a:r><a:rPr lang=\"{}\"/><a:t>{}</a:t></a:r></a:p>",
                escape(&self.lang),
                escape(note)
            );
        }
        format!(
            "{XML}<p:notes {NS}><p:cSld><p:spTree>{GROUP}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp><p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{text}</p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"
        )
    }
}

pub(super) const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const PACKAGE_NS: &str = "http://schemas.openxmlformats.org/package/2006";
const OFFICE_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006";
const MATHS_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
/// What every sheet's shapes start with.
const GROUP: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";
/// A cell another one covers.
const NO_CELL: &str =
    "<a:txBody><a:bodyPr/><a:lstStyle/><a:p/></a:txBody><a:tcPr><a:noFill/></a:tcPr>";
const COLOURS: &str = "<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>";

/// A placeholder on the master or a layout.
fn holder(
    id: usize,
    name: &str,
    what: &str,
    place: Place,
    body: &str,
    prompt: &str,
    style: &str,
) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {what}/></p:nvPr></p:nvSpPr><p:spPr>{}</p:spPr><p:txBody><a:bodyPr {body}><a:normAutofit/></a:bodyPr><a:lstStyle>{style}</a:lstStyle><a:p><a:r><a:rPr lang=\"en-GB\"/><a:t>{prompt}</a:t></a:r></a:p></p:txBody></p:sp>",
        frame(place, "a:xfrm")
    )
}

fn number(id: usize) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Slide number\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldNum\" sz=\"quarter\" idx=\"12\"/></p:nvPr></p:nvSpPr><p:spPr>{}</p:spPr><p:txBody><a:bodyPr anchor=\"ctr\"/><a:lstStyle><a:lvl1pPr algn=\"r\"><a:defRPr sz=\"1200\"/></a:lvl1pPr></a:lstStyle><a:p><a:fld id=\"{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}\" type=\"slidenum\"><a:rPr lang=\"en-GB\"/><a:t>1</a:t></a:fld></a:p></p:txBody></p:sp>",
        frame((686.4, 496.0, 216.0, 28.0), "a:xfrm")
    )
}

fn slide_master(layouts: usize, look: &Theme) -> String {
    let mut list = String::new();
    for i in 1..=layouts {
        let _ = write!(
            list,
            "<p:sldLayoutId id=\"{}\" r:id=\"rId{i}\"/>",
            2_147_483_648_u32 + i as u32
        );
    }
    let mut body = String::new();
    for level in 0..9 {
        let size = BODY_SIZES[level.min(2)];
        let _ = write!(
            body,
            "<a:lvl{0}pPr marL=\"{1}\" indent=\"-285750\" algn=\"l\"><a:lnSpc><a:spcPct val=\"100000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"800\"/></a:spcBef><a:buFont typeface=\"Arial\"/><a:buChar char=\"{2}\"/><a:defRPr sz=\"{size}\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl{0}pPr>",
            level + 1,
            285_750 * (level + 1),
            look.bullet
                .unwrap_or(if level % 2 == 0 { '•' } else { '–' })
        );
    }
    let (bold, titles) = (u8::from(look.bold), look.titles);
    format!(
        "{XML}<p:sldMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{GROUP}{}{}{}</p:spTree></p:cSld>{COLOURS}<p:sldLayoutIdLst>{list}</p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn=\"l\"><a:lnSpc><a:spcPct val=\"95000\"/></a:lnSpc><a:buNone/><a:defRPr sz=\"3000\" b=\"{bold}\"><a:solidFill><a:schemeClr val=\"{titles}\"/></a:solidFill><a:latin typeface=\"+mj-lt\"/><a:ea typeface=\"+mj-ea\"/><a:cs typeface=\"+mj-cs\"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle>{body}</p:bodyStyle><p:otherStyle/></p:txStyles></p:sldMaster>",
        holder(
            2,
            "Title",
            "type=\"title\"",
            TITLE,
            "anchor=\"b\"",
            "Title",
            ""
        ),
        holder(3, "Text", "type=\"body\" idx=\"1\"", BODY, "", "Text", ""),
        number(4)
    )
}

/// Title, title and content, divider, text beside a picture, title only.
fn layouts(look: &Theme) -> Vec<String> {
    let layout = |name: &str, kind: &str, shapes: String| {
        format!(
            "{XML}<p:sldLayout {NS} type=\"{kind}\" preserve=\"1\"><p:cSld name=\"{name}\"><p:spTree>{GROUP}{shapes}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
            number(9)
        )
    };
    let title = || {
        holder(
            2,
            "Title",
            "type=\"title\"",
            TITLE,
            "anchor=\"b\"",
            "Title",
            "",
        )
    };
    let bold = u8::from(look.bold);
    let big = |size: u32| {
        format!("<a:lvl1pPr algn=\"l\"><a:defRPr sz=\"{size}\" b=\"{bold}\"/></a:lvl1pPr>")
    };
    let quiet = "<a:lvl1pPr marL=\"0\" indent=\"0\"><a:buNone/><a:defRPr sz=\"2200\"><a:solidFill><a:schemeClr val=\"tx2\"/></a:solidFill></a:defRPr></a:lvl1pPr>";
    vec![
        layout(
            "Title slide",
            "title",
            holder(
                2,
                "Title",
                "type=\"ctrTitle\"",
                (57.6, 130.0, 844.8, 150.0),
                "anchor=\"b\"",
                "Title",
                &big(4400),
            ) + &holder(
                3,
                "Subtitle",
                "type=\"subTitle\" idx=\"1\"",
                (57.6, 292.0, 844.8, 130.0),
                "",
                "Subtitle",
                quiet,
            ),
        ),
        layout(
            "Title and content",
            "obj",
            title() + &holder(3, "Content", "idx=\"1\"", BODY, "", "Text", ""),
        ),
        layout(
            "Divider",
            "secHead",
            holder(
                2,
                "Title",
                "type=\"title\"",
                (57.6, 170.0, 844.8, 150.0),
                "anchor=\"ctr\"",
                "Title",
                &big(4000),
            ),
        ),
        layout(
            "Two columns",
            "twoObj",
            title()
                + &holder(3, "Content", "sz=\"half\" idx=\"1\"", LEFT, "", "Text", "")
                + &holder(
                    4,
                    "Second content",
                    "sz=\"half\" idx=\"2\"",
                    RIGHT,
                    "",
                    "Text",
                    "",
                ),
        ),
        layout("Title only", "titleOnly", title()),
    ]
}

fn notes_master() -> String {
    format!(
        "{XML}<p:notesMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{GROUP}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\" idx=\"2\"/></p:nvPr></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln w=\"12700\"><a:solidFill><a:prstClr val=\"black\"/></a:solidFill></a:ln></p:spPr></p:sp>{}</p:spTree></p:cSld>{COLOURS}<p:notesStyle><a:lvl1pPr><a:defRPr sz=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>",
        frame((54.0, 90.0, 432.0, 243.0), "a:xfrm"),
        holder(
            3,
            "Notes",
            "type=\"body\" sz=\"quarter\" idx=\"3\"",
            (54.0, 346.0, 432.0, 283.0),
            "",
            "Notes",
            ""
        )
    )
}

/// A line at one side of a table's cell, which is `L`, `R`, `T` or `B`.
fn line(side: &str, line: Option<&Line>) -> String {
    let Some(line) = line else {
        return format!("<a:ln{side} w=\"0\"><a:noFill/></a:ln{side}>");
    };
    // A black one is light where the slides are dark.
    let colour = match line.colour.as_str() {
        "000000" => "<a:schemeClr val=\"tx1\"/>".to_owned(),
        colour => format!("<a:srgbClr val=\"{colour}\"/>"),
    };
    let dash = match line.kind {
        "dashed" => "<a:prstDash val=\"dash\"/>",
        "dotted" => "<a:prstDash val=\"sysDot\"/>",
        _ => "",
    };
    let wide = emu(line.points);
    format!("<a:ln{side} w=\"{wide}\"><a:solidFill>{colour}</a:solidFill>{dash}</a:ln{side}>")
}
