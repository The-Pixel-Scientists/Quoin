// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pages of a section.

use std::fmt::Write as _;

#[derive(Debug, Clone, Default)]
pub(super) struct Pages {
    pub(super) wide: Option<i32>,
    pub(super) high: Option<i32>,
    /// At the top, right, bottom and left.
    pub(super) margins: [Option<i32>; 4],
    /// How far the header and the footer are from the edge.
    pub(super) edges: [Option<i32>; 2],
    pub(super) across: bool,
    pub(super) columns: i32,
    pub(super) apart: Option<i32>,
    pub(super) line_between: bool,
    pub(super) kind: &'static str,
    pub(super) first_differs: bool,
    pub(super) counts: &'static str,
    pub(super) counts_from: Option<i32>,
    /// The headers and footers that begin here, as Word refers to them.
    pub(super) edges_here: String,
}

impl Pages {
    /// What Word says of the pages, where the file says anything of them.
    pub(super) fn written(&self) -> String {
        let mut out = format!("<w:sectPr>{}", self.edges_here);
        if !self.kind.is_empty() {
            let _ = write!(out, "<w:type w:val=\"{}\"/>", self.kind);
        }
        if let (Some(wide), Some(high)) = (self.wide, self.high) {
            let across = if self.across {
                " w:orient=\"landscape\""
            } else {
                ""
            };
            let _ = write!(out, "<w:pgSz w:w=\"{wide}\" w:h=\"{high}\"{across}/>");
        }
        if self.margins.iter().any(Option::is_some) {
            // What rich text has where a file says nothing of one.
            let [top, right, bottom, left] = self.margins;
            let [header, footer] = self.edges.map(|e| e.unwrap_or(720));
            let _ = write!(
                out,
                "<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{header}\" w:footer=\"{footer}\"/>",
                top.unwrap_or(1440),
                right.unwrap_or(1800),
                bottom.unwrap_or(1440),
                left.unwrap_or(1800)
            );
        }
        if self.counts_from.is_some() || !self.counts.is_empty() {
            let start = self.counts_from.map(|n| format!(" w:start=\"{n}\""));
            let counts = match self.counts {
                "" => "decimal",
                counts => counts,
            };
            let _ = write!(
                out,
                "<w:pgNumType w:fmt=\"{counts}\"{}/>",
                start.unwrap_or_default()
            );
        }
        if self.columns > 1 {
            let apart = self.apart.unwrap_or(720);
            let line = if self.line_between {
                " w:sep=\"1\""
            } else {
                ""
            };
            let _ = write!(
                out,
                "<w:cols w:num=\"{}\" w:space=\"{apart}\"{line}/>",
                self.columns
            );
        }
        if self.first_differs {
            out += "<w:titlePg/>";
        }
        out + "</w:sectPr>"
    }
}
