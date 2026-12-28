// SPDX-License-Identifier: AGPL-3.0-or-later
//! The theme of the slides: the document's fonts and colours (issue #360),
//! or a plain one, dark ink on white. It is what **Design** in PowerPoint
//! changes, so a house design can take its place in one go.

use std::fmt::Write as _;

use super::write::XML;
use crate::dress::Part;
use crate::look::{self, Look};

/// What the slides take from the document.
pub(super) struct Theme {
    pub(super) xml: String,
    /// Which of the theme's colours the titles have.
    pub(super) titles: &'static str,
    pub(super) bold: bool,
    /// The sign of every bulleted list, where it has one of its own.
    pub(super) bullet: Option<char>,
}

/// The font for `font` on slides. PowerPoint puts any other in place of one
/// that is not on the computer, so those that come with Quoin alone give way
/// to the nearest that comes with PowerPoint.
fn there(font: Option<&str>) -> &str {
    match font {
        None | Some("Source Sans 3") => "Calibri",
        Some("Source Serif 4" | look::DEFAULT) => "Cambria",
        Some("DejaVu Sans Mono") => "Consolas",
        Some(font) => font,
    }
}

pub(super) fn theme(look: &Look) -> Theme {
    let heading = look.letters(Part::Heading(1));
    let colour = look.heading_colour(Part::Heading(1));
    let accent = look.sheet().and_then(|s| s.accent);
    let digits = |colour: Option<crate::dress::Colour>, usual: &str| {
        colour.map_or(usual.to_string(), |c| c.digits())
    };
    let rule = look.sheet().and_then(|s| s.lines.as_ref());
    let rule = rule.map_or("D5DAE0".to_string(), |[_, rule]| rule.to_uppercase());
    let mut colours = String::new();
    for (name, value) in [
        ("dk1", "1B1F23".to_string()),
        ("lt1", "FFFFFF".to_string()),
        ("dk2", colour.clone().unwrap_or("4A5560".to_string())),
        ("lt2", rule),
        ("accent1", digits(accent, "B83A20")),
        ("accent2", "1F6F8B".to_string()),
        ("accent3", "5B7F3A".to_string()),
        ("accent4", "8A5A9E".to_string()),
        ("accent5", "B07A1E".to_string()),
        ("accent6", "4A5560".to_string()),
        ("hlink", digits(accent, "0B5CAD")),
        ("folHlink", "6B4A9E".to_string()),
    ] {
        let _ = write!(colours, "<a:{name}><a:srgbClr val=\"{value}\"/></a:{name}>");
    }
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = format!("<a:ln w=\"9525\">{fill}</a:ln>");
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    let font = |font: &str| {
        let font = crate::dom::escape(font);
        format!("<a:latin typeface=\"{font}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>")
    };
    let words = there(look.font());
    let headings = look.heading_font().map_or(words, |f| there(Some(f)));
    let (headings, words) = (font(headings), font(words));
    let xml = format!(
        "{XML}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Quoin\"><a:themeElements><a:clrScheme name=\"Quoin\">{colours}</a:clrScheme><a:fontScheme name=\"Quoin\"><a:majorFont>{headings}</a:majorFont><a:minorFont>{words}</a:minorFont></a:fontScheme><a:fmtScheme name=\"Quoin\"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{line}{line}{line}</a:lnStyleLst><a:effectStyleLst>{effect}{effect}{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"
    );
    Theme {
        xml,
        titles: if colour.is_some() { "tx2" } else { "tx1" },
        bold: heading.is_none_or(|h| h.bold),
        bullet: look.bullet(),
    }
}
