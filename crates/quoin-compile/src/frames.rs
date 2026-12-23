//! Where frames landed on the pages (#34).
//!
//! Quoin's frame function leaves a note in the document beside each frame
//! it draws (see `quoin-frames.typ` in `quoin-source`): its place, and what
//! the page around it looks like. Typst lays the document out and this
//! reads the notes back, so the interface can draw handles exactly over the
//! frames, wherever the text has carried them.

use serde::Serialize;
use typst::World;
use typst::WorldExt;
use typst::foundations::{Dict, Label, Selector, Smart, Value};
use typst::introspection::MetadataElem;
use typst::layout::{Abs, Length, Margin, Rel};
use typst::utils::PicoStr;
use typst_layout::PagedDocument;

use crate::{Compiler, file_name};

/// The file that draws the frames, which `quoin-source` holds.
pub(crate) const HELPER: &str = "quoin-frames.typ";

/// The label on each frame's note.
const NOTE: &str = "quoin-frame";

/// Typst's own page margin, as a share of the shorter side.
const USUAL_MARGIN: f64 = 2.5 / 21.0;

/// The space between the page's edges and its text, in points.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Margins {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

/// How a frame is drawn, whichever way its source says so.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawnLook {
    /// `#rrggbb`, or `other` for a gradient or a colour that is seen
    /// through. Nothing when it has no colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// The colour of the line round it, in the same way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
    /// How thick that line is, in points.
    pub border_width: f64,
    /// How far its corners are rounded, in points.
    pub radius: f64,
    /// The space between its edge and its words, in points.
    pub inset: f64,
    pub ellipse: bool,
}

/// One frame as drawn. Lengths are points from the page's top left corner,
/// before the frame is turned; `rotate` is degrees clockwise.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawnFrame {
    /// The page it is on, from 0.
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rotate: f64,
    pub margins: Margins,
    /// From one line of the text around it to the next.
    pub line: f64,
    /// The file that holds the frame's content, relative to the document,
    /// and a byte offset inside that content.
    pub file: String,
    pub offset: usize,
    /// The story it shares with other frames, whose text runs on from one
    /// to the next.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// How it is drawn (#189).
    pub look: DrawnLook,
    /// Whether the words are too many for the frame, or for the last frame
    /// of its story.
    pub over: bool,
}

impl Compiler {
    /// The frames on the pages of the last good compile, in the order they
    /// are drawn.
    pub fn frames(&self) -> Vec<DrawnFrame> {
        self.last
            .as_ref()
            .map(|document| drawn(document, &self.world))
            .unwrap_or_default()
    }
}

/// Every frame's note and the page it is on, in the order they are drawn.
pub(crate) fn notes(document: &PagedDocument) -> Vec<(usize, Dict)> {
    let Some(label) = Label::new(PicoStr::intern(NOTE)) else {
        return Vec::new();
    };
    let introspector = document.introspector();
    introspector
        .elements()
        .query(&Selector::Label(label))
        .iter()
        .filter_map(|note| {
            let Value::Dict(note_of) = &note.to_packed::<MetadataElem>()?.value else {
                return None;
            };
            let page = introspector.position(note.location()?)?.page.get() - 1;
            Some((page, note_of.clone()))
        })
        .collect()
}

/// A frame's look, plain where a note from before version 3 has none.
fn look(note: &Dict) -> DrawnLook {
    let line = match note.get("stroke") {
        Ok(Value::Dict(line)) => Some(line),
        _ => None,
    };
    DrawnLook {
        fill: note.get("fill").ok().and_then(paint),
        border: line.and_then(|l| paint(l.get("paint").ok()?)),
        border_width: line.and_then(|l| length(l, "thickness")).unwrap_or(0.0),
        radius: length(note, "radius").unwrap_or(0.0),
        inset: length(note, "inset").unwrap_or(0.0),
        ellipse: matches!(note.get("shape"), Ok(Value::Str(s)) if s.as_str() == "ellipse"),
    }
}

/// A colour for the interface to show.
fn paint(value: &Value) -> Option<String> {
    match value {
        Value::None => None,
        Value::Color(colour) => {
            let hex = colour.to_hex();
            Some(match hex.len() {
                7 => hex.to_string(),
                _ => "other".into(),
            })
        }
        _ => Some("other".into()),
    }
}

fn drawn(document: &PagedDocument, world: &dyn World) -> Vec<DrawnFrame> {
    notes(document)
        .iter()
        .filter_map(|(page, note_of)| {
            let page = *page;
            let size = document.pages().get(page)?.frame.size();
            let body = match note_of.get("body").ok()? {
                Value::Content(body) => body.span(),
                _ => return None,
            };
            Some(DrawnFrame {
                page,
                x: length(note_of, "x")?,
                y: length(note_of, "y")?,
                width: length(note_of, "width")?,
                height: length(note_of, "height")?,
                rotate: match note_of.get("rotate").ok()? {
                    Value::Angle(a) => a.to_deg(),
                    _ => return None,
                },
                margins: margins(note_of, page, size.x, size.y),
                line: length(note_of, "line")?,
                file: file_name(body.id()?),
                offset: world.range(body)?.start,
                link: match note_of.get("link") {
                    Ok(Value::Str(link)) => Some(link.as_str().to_string()),
                    _ => None,
                },
                look: look(note_of),
                over: note_of.get("over") == Ok(&Value::Bool(true)),
            })
        })
        .collect()
}

fn length(note: &Dict, key: &str) -> Option<f64> {
    match note.get(key).ok()? {
        Value::Length(l) => Some(l.abs.to_pt()),
        _ => None,
    }
}

/// The page's margins in points, as Typst works them out from `margin`.
fn margins(note: &Dict, page: usize, width: Abs, height: Abs) -> Margins {
    let usual = width.min(height).to_pt() * USUAL_MARGIN;
    let set = note
        .get("margin")
        .ok()
        .and_then(|v| v.clone().cast::<Smart<Margin<Smart<Rel<Length>>>>>().ok());
    let Some(Smart::Custom(margin)) = set else {
        return Margins {
            top: usual,
            right: usual,
            bottom: usual,
            left: usual,
        };
    };
    let side = |value: Option<Smart<Rel<Length>>>, whole: Abs| match value {
        Some(Smart::Custom(rel)) => rel.rel.get() * whole.to_pt() + rel.abs.abs.to_pt(),
        _ => usual,
    };
    let left = side(margin.sides.left, width);
    let right = side(margin.sides.right, width);
    // Inside and outside margins trade sides on every other page.
    let turned = margin.two_sided == Some(true) && page % 2 == 1;
    Margins {
        top: side(margin.sides.top, height),
        bottom: side(margin.sides.bottom, height),
        left: if turned { right } else { left },
        right: if turned { left } else { right },
    }
}
