// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Typst for a picture or a table added from the Insert bar (#121). Every
// piece a person typed is quoted or escaped here, so what they write is
// always words, never Typst.

use crate::{escape_markup, quote};

/// Most rows or columns a new table may start with.
pub const MOST_CELLS: usize = 50;

/// A figure holding the picture at `path` (from the document's folder),
/// with `alt` for people who cannot see it and an optional caption.
pub fn picture_markup(path: &str, alt: &str, caption: &str) -> String {
    // A path from the top of the folder, so the picture is found from a
    // file in any subfolder.
    let path = format!("/{}", path.trim_start_matches('/'));
    let alt = alt.trim();
    let image = if alt.is_empty() {
        format!("image({})", quote(&path))
    } else {
        format!("image({}, alt: {})", quote(&path), quote(alt))
    };
    figure(&image, caption)
}

/// A figure holding an empty table of `rows` by `columns`, the first row
/// a header when `header` is set, with an optional caption.
pub fn table_markup(rows: usize, columns: usize, header: bool, caption: &str) -> Option<String> {
    if !(1..=MOST_CELLS).contains(&rows) || !(1..=MOST_CELLS).contains(&columns) {
        return None;
    }
    let row = |text: &dyn Fn(usize) -> String| {
        (1..=columns)
            .map(|c| format!("[{}]", text(c)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut lines = vec![format!("columns: {columns},")];
    let mut body = rows;
    if header {
        lines.push(format!(
            "table.header({}),",
            row(&|c| format!("Heading {c}"))
        ));
        body -= 1;
    }
    for _ in 0..body {
        lines.push(format!("{},", row(&|_| String::new())));
    }
    let table = format!("table(\n    {}\n  )", lines.join("\n    "));
    Some(figure(&table, caption))
}

fn figure(body: &str, caption: &str) -> String {
    let caption = caption.trim();
    if caption.is_empty() {
        format!("#figure(\n  {body},\n)")
    } else {
        format!(
            "#figure(\n  {body},\n  caption: [{}],\n)",
            escape_markup(caption)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_quotes_what_was_typed() {
        assert_eq!(
            picture_markup("assets/dog.png", "A \"good\" dog", "Rex, *aged* 3"),
            "#figure(\n  image(\"/assets/dog.png\", alt: \"A \\\"good\\\" dog\"),\n  caption: [Rex, \\*aged\\* 3],\n)"
        );
        assert_eq!(
            picture_markup("a.png", " ", ""),
            "#figure(\n  image(\"/a.png\"),\n)"
        );
    }

    #[test]
    fn a_table_starts_empty_with_a_header() {
        assert_eq!(
            table_markup(3, 2, true, "").unwrap(),
            "#figure(\n  table(\n    columns: 2,\n    table.header([Heading 1], [Heading 2]),\n    [], [],\n    [], [],\n  ),\n)"
        );
        assert!(table_markup(0, 2, false, "").is_none());
        assert!(table_markup(2, MOST_CELLS + 1, false, "").is_none());
        assert!(
            table_markup(1, 1, false, "Sales")
                .unwrap()
                .ends_with("caption: [Sales],\n)")
        );
    }
}
