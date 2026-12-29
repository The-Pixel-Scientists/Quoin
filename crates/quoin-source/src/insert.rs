// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Typst for a picture or a table added from the Insert bar (#121). Every
// piece a person typed is quoted or escaped here, so what they write is
// always words, never Typst.

use crate::table::{Lines, Room};
use crate::wide::UNCOUNTED;
use crate::{DataItem, escape_markup, quote};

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

/// The same with words for people who cannot see it that the page reads
/// from a file, so they follow the picture when both are changed.
pub fn described_picture_markup(path: &str, alt: &DataItem, caption: &str) -> String {
    let path = quote(&format!("/{}", path.trim_start_matches('/')));
    figure(&format!("image({path}, alt: {})", alt.to_call()), caption)
}

/// The most columns that a new table has all as wide as each other.
const MOST_EVEN: usize = 6;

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
    // As wide as the text, as in other programs. Many columns are better off
    // with the room that their words need.
    let widths = match columns {
        1 => "(1fr,)".to_owned(),
        2..=MOST_EVEN => format!("({})", vec!["1fr"; columns].join(", ")),
        _ => columns.to_string(),
    };
    let mut lines = vec![format!("columns: {widths},")];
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

/// Most people that one table of places to sign is for.
const MOST_SIGN: usize = 12;

/// Places for `people` to sign (issue #417), two next to each other, with a
/// line to write on after each of `words`, such as "Signed" and "Date". They
/// are a table in a figure, which keeps them on one page. Nobody named is
/// one place without a name.
pub fn signing_markup(people: &[String], words: &[String]) -> Option<String> {
    let clean = |all: &[String]| -> Vec<String> {
        let all = all.iter().map(|w| w.split_whitespace().collect::<Vec<_>>());
        let all = all.filter(|w| !w.is_empty());
        all.map(|w| escape_markup(&w.join(" "))).collect()
    };
    let (people, words) = (clean(people), clean(words));
    if words.is_empty() || words.len() > MOST_CELLS || people.len() > MOST_SIGN {
        return None;
    }
    let beside = people.len().min(2);
    let columns = vec!["auto, 1fr"; beside.max(1)].join(", ");
    let mut lines = vec![
        format!("columns: ({columns}),"),
        "rows: 2.2em,".into(),
        "align: left + bottom,".into(),
        format!("stroke: {},", Lines::Signing.typst()?),
    ];
    let mut add = |names: &[String]| {
        let mut row = |cell: &dyn Fn(&str) -> String| {
            let mut cells: Vec<_> = names.iter().map(|n| cell(n)).collect();
            if !names.is_empty() && names.len() < beside {
                cells.push("table.cell(colspan: 2, stroke: none)[]".into());
            }
            if names.is_empty() {
                cells.push(cell(""));
            }
            lines.push(format!("{},", cells.join(", ")));
        };
        if !names.is_empty() {
            row(&|name| format!("table.cell(colspan: 2)[*{name}*]"));
        }
        for word in &words {
            row(&|_| format!("[{word}], []"));
        }
    };
    match people.is_empty() {
        true => add(&[]),
        false => people.chunks(2).for_each(add),
    }
    let table = format!("table(\n    {}\n  )", lines.join("\n    "));
    Some(figure(&table, ""))
}

/// A month as a table (issue #513): its name in `title`, over the seven
/// `days` of a week as people write them, and a cell with room to write in
/// for each of its `count` days, after `before` cells that are empty.
pub fn month_markup(title: &str, days: &[String], before: usize, count: usize) -> Option<String> {
    if days.len() != 7 || before > 6 || !(28..=31).contains(&count) {
        return None;
    }
    let cells = |all: Vec<String>| -> String {
        let all: Vec<_> = all.iter().map(|c| format!("[{c}]")).collect();
        all.join(", ")
    };
    let of_days = cells(days.iter().map(|d| escape_markup(d.trim())).collect());
    let mut lines = vec![
        "columns: (1fr, 1fr, 1fr, 1fr, 1fr, 1fr, 1fr),".to_owned(),
        "align: left,".into(),
        format!("inset: {},", Room::Write.typst()?),
        "table.header(".into(),
        format!("  table.cell(colspan: 7)[{}],", escape_markup(title.trim())),
        format!("  {of_days},"),
        "),".into(),
    ];
    for week in (0..(before + count).div_ceil(7)).map(|w| w * 7..w * 7 + 7) {
        let day = |cell: usize| match (cell + 1).checked_sub(before) {
            Some(n @ 1..) if n <= count => n.to_string(),
            _ => String::new(),
        };
        lines.push(format!("{},", cells(week.map(day).collect())));
    }
    let table = format!("table(\n    {}\n  )", lines.join("\n    "));
    Some(figure(&table, ""))
}

fn figure(body: &str, caption: &str) -> String {
    let caption = caption.trim();
    if caption.is_empty() {
        format!("#figure(\n  {body},\n  {UNCOUNTED},\n)")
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
            "#figure(\n  image(\"/a.png\"),\n  numbering: none,\n)"
        );
        let alt = DataItem::Value {
            file: "tally/a.json".into(),
            at: vec!["results".into(), "1".into(), "Q1. Age".into()],
            style: Default::default(),
        };
        assert_eq!(
            described_picture_markup("tally/a.svg", &alt, "Age"),
            "#figure(\n  image(\"/tally/a.svg\", alt: data-value(\"/tally/a.json\", (\"results\", \"1\", \"Q1. Age\"))),\n  caption: [Age],\n)"
        );
    }

    #[test]
    fn a_table_starts_empty_with_a_header() {
        assert_eq!(
            table_markup(3, 2, true, "").unwrap(),
            "#figure(\n  table(\n    columns: (1fr, 1fr),\n    table.header([Heading 1], [Heading 2]),\n    [], [],\n    [], [],\n  ),\n  numbering: none,\n)"
        );
        assert!(table_markup(0, 2, false, "").is_none());
        assert!(table_markup(2, MOST_CELLS + 1, false, "").is_none());
        assert!(
            table_markup(1, 1, false, "Sales")
                .unwrap()
                .ends_with("caption: [Sales],\n)")
        );
    }

    #[test]
    fn places_to_sign_are_next_to_each_other() {
        let all = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let words = all(&["Signed", "Date"]);
        let signing = Lines::Signing.typst().unwrap();
        let one = signing_markup(&all(&["", " "]), &words).unwrap();
        assert_eq!(
            one,
            format!(
                "#figure(\n  table(\n    columns: (auto, 1fr),\n    rows: 2.2em,\n    align: left + bottom,\n    stroke: {signing},\n    [Signed], [],\n    [Date], [],\n  ),\n  numbering: none,\n)"
            )
        );
        let three = signing_markup(&all(&["For A*B", "For C", "Witness"]), &words).unwrap();
        assert!(
            three.contains("columns: (auto, 1fr, auto, 1fr),"),
            "{three}"
        );
        assert!(
            three.contains("    table.cell(colspan: 2)[*For A\\*B*], table.cell(colspan: 2)[*For C*],\n    [Signed], [], [Signed], [],\n"),
            "{three}"
        );
        assert!(
            three.contains("    [Date], [], table.cell(colspan: 2, stroke: none)[],\n  )"),
            "{three}"
        );
        assert!(signing_markup(&[], &[]).is_none());
    }

    #[test]
    fn a_month_has_its_days_under_those_of_the_week() {
        let days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(String::from);
        let made = month_markup("January 2027", &days, 4, 31).unwrap();
        for has in [
            "table.cell(colspan: 7)[January 2027],",
            "[Mon], [Tue], [Wed],",
            "    [], [], [], [], [1], [2], [3],\n",
            "    [25], [26], [27], [28], [29], [30], [31],\n  ),\n",
        ] {
            assert!(made.contains(has), "{has}: {made}");
        }
        // A month that ends inside a week, and one of exactly four of them.
        let may = month_markup("May", &days, 5, 31).unwrap();
        assert!(
            may.contains("    [31], [], [], [], [], [], [],\n  ),\n"),
            "{may}"
        );
        let february = month_markup("February", &days, 0, 28).unwrap();
        assert!(february.contains("[28],\n  ),\n"), "{february}");
        assert!(month_markup("", &days, 7, 31).is_none());
        assert!(month_markup("", &days[1..], 0, 31).is_none());
        assert!(month_markup("", &days, 0, 40).is_none());
    }
}
