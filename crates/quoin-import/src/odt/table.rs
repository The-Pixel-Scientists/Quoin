// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of an OpenDocument file, as Word has them.

use std::collections::HashMap;

use roxmltree::Node;

use super::body::Body;
use super::look::{digits, in_twips, lines, part};
use crate::xml::{attr, child, elements};

/// The most rows or columns that one of the file stands for.
const MOST_AGAIN: usize = 200;
/// The longest words in one that does.
const MOST_SAID: usize = 1000;
/// Word has no more columns than this.
const MOST_COLUMNS: usize = 63;

/// A cell that goes on in the rows under it: for how many more, and how many
/// columns it takes up.
type Reaching = HashMap<usize, (usize, usize)>;

/// How many times `n` comes. Only what is small does so more than once, as
/// what is in it would be there as many times over.
fn again(n: Node, name: &str) -> usize {
    let large =
        |d: Node| d.tag_name().name() == "table" || d.text().is_some_and(|t| t.len() > MOST_SAID);
    match count(n, name) {
        1 => 1,
        _ if n.descendants().any(large) => 1,
        times => times,
    }
}

fn count(n: Node, name: &str) -> usize {
    let said = attr(n, name).and_then(|c| c.parse().ok()).unwrap_or(1);
    said.clamp(1, MOST_AGAIN)
}

/// The rows and columns in `n`, however they are grouped, and whether each is
/// one of those that come again on every page.
fn each<'a>(n: Node<'a, 'a>, name: &str, first: bool, out: &mut Vec<(Node<'a, 'a>, bool)>) {
    for c in elements(n) {
        match c.tag_name().name() {
            this if this == name => out.push((c, first)),
            "table-header-rows" | "table-header-columns" => each(c, name, true, out),
            "table-rows" | "table-row-group" | "table-columns" | "table-column-group" => {
                each(c, name, first, out)
            }
            _ => {}
        }
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn table(&mut self, n: Node<'a, 'a>, out: &mut String) {
        let name = attr(n, "style-name");
        self.pages(name, out);
        let said = |setting: &str| self.styles.said("table", name, "table", setting);
        let breaks = self.breaks.take().is_some() || said("break-before") == Some("page");
        if breaks && !out.is_empty() && !out.ends_with("</w:sectPr></w:pPr></w:p>") {
            *out += "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";
        }
        let mut settings = String::new();
        let side = match said("align") {
            Some("center") => "center",
            Some("right") => "right",
            _ => "left",
        };
        settings += &format!("<w:jc w:val=\"{side}\"/>");
        if let Some(by) = in_twips(said("margin-left")).filter(|by| *by > 0 && side == "left") {
            settings += &format!("<w:tblInd w:w=\"{by}\" w:type=\"dxa\"/>");
        }
        let mut columns = Vec::new();
        each(n, "table-column", false, &mut columns);
        let mut widths = Vec::new();
        for (column, _) in columns {
            let style =
                attr(column, "style-name").and_then(|s| self.styles.find("table-column", s));
            let of = style.and_then(|s| part(s, "table-column"));
            let wide = in_twips(of.and_then(|p| attr(p, "column-width")));
            // Some only say their shares of the table.
            let share =
                of.and_then(|p| attr(p, "rel-column-width")?.strip_suffix('*')?.parse().ok());
            let wide = wide.or(share).unwrap_or(1000);
            let again = count(column, "number-columns-repeated");
            widths.extend(std::iter::repeat_n(wide.max(1), again));
        }
        widths.truncate(MOST_COLUMNS);
        let grid: String = widths
            .iter()
            .map(|w| format!("<w:gridCol w:w=\"{w}\"/>"))
            .collect();
        *out += &format!("<w:tbl><w:tblPr>{settings}</w:tblPr><w:tblGrid>{grid}</w:tblGrid>");
        let mut rows = Vec::new();
        each(n, "table-row", false, &mut rows);
        let mut reaching = Reaching::new();
        for (row, first) in rows {
            for _ in 0..again(row, "number-rows-repeated") {
                self.row(row, first, &mut reaching, out);
            }
        }
        *out += "</w:tbl>";
    }

    fn row(&mut self, n: Node<'a, 'a>, first: bool, reaching: &mut Reaching, out: &mut String) {
        let style = attr(n, "style-name").and_then(|s| self.styles.find("table-row", s));
        let of = style.and_then(|s| part(s, "table-row"));
        let high = |name: &str| in_twips(of.and_then(|p| attr(p, name)));
        *out += "<w:tr><w:trPr>";
        if let Some(high) = high("row-height").or_else(|| high("min-row-height")) {
            *out += &format!("<w:trHeight w:val=\"{}\"/>", high.max(0));
        }
        if first {
            *out += "<w:tblHeader/>";
        }
        *out += "</w:trPr>";
        let mut at = 0;
        // Those that another covers: the ones in this row go with it.
        let mut covered = 0;
        for cell in elements(n) {
            let is_cell = cell.tag_name().name() == "table-cell";
            if !is_cell && cell.tag_name().name() != "covered-table-cell" {
                continue;
            }
            for _ in 0..again(cell, "number-columns-repeated") {
                if at >= MOST_COLUMNS {
                    break;
                }
                if !is_cell {
                    if covered > 0 {
                        covered -= 1;
                    } else if let Some((left, across)) = reaching.get_mut(&at) {
                        *left -= 1;
                        covered = *across - 1;
                        let span = format!("<w:gridSpan w:val=\"{across}\"/>");
                        *out += &format!("<w:tc><w:tcPr>{span}<w:vMerge/></w:tcPr><w:p/></w:tc>");
                    } else {
                        *out += "<w:tc><w:tcPr/><w:p/></w:tc>";
                    }
                    if reaching.get(&at).is_some_and(|(left, _)| *left == 0) {
                        reaching.remove(&at);
                    }
                    at += 1;
                    continue;
                }
                let across = count(cell, "number-columns-spanned").min(MOST_COLUMNS - at);
                let down = count(cell, "number-rows-spanned");
                covered = across - 1;
                if down > 1 {
                    reaching.insert(at, (down - 1, across));
                }
                self.cell(cell, across, down > 1, out);
                at += 1;
            }
        }
        *out += "</w:tr>";
    }

    fn cell(&mut self, n: Node<'a, 'a>, across: usize, down: bool, out: &mut String) {
        let style = attr(n, "style-name").and_then(|s| self.styles.find("table-cell", s));
        let of = style.and_then(|s| part(s, "table-cell"));
        *out += "<w:tc><w:tcPr>";
        if across > 1 {
            *out += &format!("<w:gridSpan w:val=\"{across}\"/>");
        }
        if down {
            *out += "<w:vMerge w:val=\"restart\"/>";
        }
        let sides = lines(of);
        if !sides.is_empty() {
            *out += &format!("<w:tcBorders>{sides}</w:tcBorders>");
        }
        if let Some(colour) = digits(of.and_then(|p| attr(p, "background-color"))) {
            *out += &format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{colour}\"/>");
        }
        let way = of.and_then(|p| attr(p, "writing-mode").or_else(|| attr(p, "rotation-angle")));
        match way {
            Some("bt-lr" | "90") => *out += "<w:textDirection w:val=\"btLr\"/>",
            Some("tb-rl" | "tb-rl90" | "270") => *out += "<w:textDirection w:val=\"tbRl\"/>",
            _ => {}
        }
        let stands = match of.and_then(|p| attr(p, "vertical-align")) {
            Some("middle") => "center",
            Some("bottom") => "bottom",
            _ => "top",
        };
        *out += &format!("<w:vAlign w:val=\"{stands}\"/></w:tcPr>");
        let before = out.len();
        self.blocks(n, out);
        if out.len() == before || child(n, "p").is_none() && out.ends_with("</w:tbl>") {
            *out += "<w:p/>";
        }
        *out += "</w:tc>";
    }
}
