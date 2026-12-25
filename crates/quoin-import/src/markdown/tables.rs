// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables that Pandoc draws in other ways than with a pipe between cells.
//! Pandoc writes these itself when it turns a Word file into Markdown.

use super::lines::Code;

/// The columns of a table, from the row that draws them.
#[derive(Debug, Default)]
struct Drawn {
    /// Such as `:-` or `:-:`, as Markdown's own tables say it.
    align: Vec<&'static str>,
    /// Empty when there is none.
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Drawn {
    fn write(&self, out: &mut String) {
        let mut row = |cells: &mut dyn Iterator<Item = &str>| {
            out.push('|');
            for cell in cells {
                out.push_str(&format!(" {cell} |"));
            }
            out.push('\n');
        };
        match self.header.is_empty() {
            true => row(&mut self.align.iter().map(|_| "")),
            false => row(&mut self.header.iter().map(String::as_str)),
        }
        row(&mut self.align.iter().copied());
        for cells in &self.rows {
            row(&mut cells.iter().map(String::as_str));
        }
    }
}

/// `text` with those tables drawn as Markdown's own.
pub(super) fn redrawn(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::with_capacity(text.len());
    let mut code = Code::default();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let alone = at == 0 || lines[at - 1].trim().is_empty();
        let found = match code.holds(line) || !alone {
            true => None,
            false => grid(&lines[at..]).or_else(|| dashed(&lines[at..])),
        };
        match found {
            Some((table, taken)) => {
                table.write(&mut out);
                out.push('\n');
                at += taken;
            }
            None => {
                out.push_str(line);
                out.push('\n');
                at += 1;
            }
        }
    }
    out
}

/// The lines of one cell as one line, which is all a cell may have.
fn one_line(lines: &[String]) -> String {
    let mut out = String::new();
    let mut apart = false;
    for line in lines {
        let words = line.trim();
        if words.is_empty() {
            apart = true;
            continue;
        }
        let item = words.starts_with(['-', '*', '+']) && words[1..].starts_with(' ');
        if !out.is_empty() {
            let broken = out.ends_with('\\') && !out.ends_with("\\\\");
            if broken {
                out.pop();
            }
            out.push_str(match (apart, item || broken) {
                (true, _) => "<br><br>",
                (_, true) => "<br>",
                _ => " ",
            });
        }
        out.push_str(words);
        apart = false;
    }
    out
}

/// A table with a line round every cell:
///
/// ```text
/// +-------+-------+
/// | Month | Boats |
/// +=======+=======+
/// | May   | 12    |
/// +-------+-------+
/// ```
fn grid(lines: &[&str]) -> Option<(Drawn, usize)> {
    let border = |line: &str| {
        let line = line.trim();
        line.len() > 2
            && line.starts_with('+')
            && line.ends_with('+')
            && line.chars().all(|c| matches!(c, '+' | '-' | '=' | ':'))
    };
    if !border(lines.first()?) {
        return None;
    }
    let is_part = |l: &&&str| l.trim().starts_with(['+', '|']);
    let length = lines.iter().take_while(is_part).count();
    let columns = lines[0].matches('+').count() - 1;
    let mut table = Drawn::default();
    let mut align = lines[0];
    let mut cells = vec![Vec::new(); columns];
    let mut any = false;
    for line in &lines[1..length] {
        if border(line) {
            // Cells over several rows or columns draw other lines.
            if line.matches('+').count() != columns + 1 {
                return None;
            }
            let row: Vec<String> = cells.iter().map(|c| one_line(c)).collect();
            cells.iter_mut().for_each(Vec::clear);
            if line.contains('=') && table.header.is_empty() && table.rows.is_empty() {
                align = line;
                table.header = row;
            } else {
                table.rows.push(row);
            }
            any = false;
            continue;
        }
        let inside = line.trim().strip_prefix('|')?.strip_suffix('|')?;
        let parts: Vec<&str> = inside.split('|').collect();
        if parts.len() != columns {
            return None;
        }
        for (cell, part) in cells.iter_mut().zip(parts) {
            cell.push(part.to_string());
        }
        any = true;
    }
    if any || (table.header.is_empty() && table.rows.is_empty()) {
        return None;
    }
    let sides = align.trim().trim_matches('+').split('+');
    table.align = sides
        .map(|s| match (s.starts_with(':'), s.ends_with(':')) {
            (true, true) => ":-:",
            (true, false) => ":-",
            (false, true) => "-:",
            (false, false) => "-",
        })
        .collect();
    Some((table, length))
}

/// Where each column starts and ends, in a line of dashes with gaps.
fn dashes(line: &str) -> Option<Vec<(usize, usize)>> {
    if !line.contains("--") || !line.chars().all(|c| matches!(c, '-' | ' ')) {
        return None;
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (at, c) in line.char_indices() {
        match (c, out.last_mut()) {
            ('-', Some((_, end))) if *end == at => *end = at + 1,
            ('-', _) => out.push((at, at + 1)),
            _ => {}
        }
    }
    out.iter().all(|(s, e)| e - s > 1).then_some(out)
}

/// Whether a letter takes the room of two, as Chinese, Japanese and Korean
/// ones do.
fn is_wide(c: char) -> bool {
    matches!(u32::from(c),
        0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff
        | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x1f300..=0x1faff
        | 0x20000..=0x3fffd)
}

/// A table with dashes under its header, whose cells stand under them:
///
/// ```text
///   Month    Boats
///   ------- ------
///   May         12
/// ```
///
/// With a line of dashes above and below, a row can have several lines, and
/// an empty one ends it.
fn dashed(lines: &[&str]) -> Option<(Drawn, usize)> {
    let is_line = |at: usize| lines.get(at).and_then(|l| dashes(l));
    let blank = |at: usize| lines.get(at).is_none_or(|l| l.trim().is_empty());
    let first = is_line(0);
    // One line of dashes above the header, for a table of long rows.
    let above = first
        .as_ref()
        .is_some_and(|f| f.len() == 1 && f[0].1 - f[0].0 > 9);
    let from = usize::from(above);
    let (columns, start) = match first {
        Some(columns) if columns.len() > 1 => (columns, 0),
        _ => {
            let at = (from..from + 9)
                .take_while(|at| !blank(*at))
                .find(|at| is_line(*at).is_some())?;
            (is_line(at)?, at)
        }
    };
    if columns.len() < 2 || (!above && start > 1) || (above && start == from) {
        return None;
    }
    // Pandoc lines cells up by how wide they look, so a wide letter has
    // an empty one after it, which `joined` takes out.
    let cells = |line: &str| -> Vec<String> {
        let letters: Vec<char> = line
            .chars()
            .flat_map(|c| [Some(c), is_wide(c).then_some('\0')])
            .flatten()
            .collect();
        let cut = |n: usize| {
            let start = if n == 0 { 0 } else { columns[n].0 };
            let end = columns.get(n + 1).map_or(letters.len(), |c| c.0);
            letters
                .get(start..end.min(letters.len()))
                .map(|cell| cell.iter().collect())
                .unwrap_or_default()
        };
        (0..columns.len()).map(cut).collect()
    };
    let joined = |rows: &[&str]| -> Vec<String> {
        let rows: Vec<Vec<String>> = rows.iter().map(|l| cells(l)).collect();
        let cell = |n: usize| {
            let parts: Vec<String> = rows.iter().map(|r| r[n].clone()).collect();
            one_line(&parts).replace('\0', "").replace('|', "\\|")
        };
        (0..columns.len()).map(cell).collect()
    };
    let mut table = Drawn::default();
    let headless = start == 0;
    if !headless {
        table.header = joined(&lines[from..start]);
    }
    // To the next line of dashes, or without one to an empty line.
    let empty = (start + 1..).find(|at| blank(*at))?;
    let close = (start + 1..lines.len())
        .take_while(|at| !(blank(*at) && blank(*at + 1)))
        .find(|at| is_line(*at).is_some())
        .filter(|at| above || headless || *at < empty);
    if close.is_none() && (above || headless) {
        return None;
    }
    let end = close.unwrap_or(empty);
    let body = &lines[start + 1..end];
    let long = above || body.iter().any(|l| l.trim().is_empty());
    table.rows = match long {
        true => body
            .split(|l| l.trim().is_empty())
            .filter(|row| !row.is_empty())
            .map(joined)
            .collect(),
        false => body.iter().map(|l| joined(&[l])).collect(),
    };
    if table.rows.is_empty() {
        return None;
    }
    // A header at one end of its dashes has its column at that side.
    let shown = if headless {
        &body[..1]
    } else {
        &lines[from..start]
    };
    let shown: Vec<Vec<String>> = shown.iter().map(|l| cells(l)).collect();
    let sample = |n: usize| {
        let mut parts = shown.iter().rev().map(|row| row[n].as_str());
        parts.find(|cell| !cell.trim().is_empty()).unwrap_or("")
    };
    let sides = columns.iter().enumerate();
    table.align = sides
        .map(|(n, (start, end))| {
            let cell = sample(n);
            let from = if n == 0 { 0 } else { *start };
            let before = cell.chars().take_while(|c| *c == ' ').count();
            let length = cell.trim_end().chars().count();
            match (from + before <= *start, from + length >= *end) {
                _ if cell.trim().is_empty() => "-",
                (true, true) => "-",
                (true, false) => ":-",
                (false, true) => "-:",
                (false, false) => ":-:",
            }
        })
        .collect();
    Some((table, end + usize::from(close.is_some())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_with_lines_round_the_cells() {
        assert_eq!(
            redrawn(
                "a\n\n+------+-----:+\n| Not  | a     |\n\n+---+----+\n| A | B  |\n+===+:==:+\n| 1 | -  a |\n|   | - b |\n+---+----+\n| 2 | c  |\n|   |    |\n|   | d  |\n+---+----+\n: Words"
            ),
            "a\n\n+------+-----:+\n| Not  | a     |\n\n| A | B |\n| - | :-: |\n| 1 | -  a<br>- b |\n| 2 | c<br><br>d |\n\n: Words\n"
        );
        let spans = "+---+---+\n| a | b |\n|   +---+\n|   | c |\n+---+---+\n";
        assert_eq!(redrawn(spans), spans);
    }

    #[test]
    fn tables_with_dashes_under_the_header() {
        assert_eq!(
            redrawn("  Right  Left     Mid    All\n -------  ------ -------  -----\n"),
            "  Right  Left     Mid    All\n -------  ------ -------  -----\n"
        );
        assert_eq!(
            redrawn(
                "  Right Left     Mid   Every\n------- ------ ------- -----\n     12 a|b      c     d\n\nWords"
            ),
            "| Right | Left | Mid | Every |\n| -: | :- | :-: | - |\n| 12 | a\\|b | c | d |\n\n\nWords\n"
        );
        assert_eq!(
            redrawn("Port   Boats\n------ -----\n東京   12\nab     7\n"),
            "| Port | Boats |\n| :- | - |\n| 東京 | 12 |\n| ab | 7 |\n\n"
        );
        assert_eq!(
            redrawn("--- ---\n  1 a\n  2 b\n--- ---\n"),
            "|  |  |\n| -: | :- |\n| 1 | a |\n| 2 | b |\n\n"
        );
    }

    #[test]
    fn tables_of_long_rows() {
        assert_eq!(
            redrawn(
                "  -----------------\n  A       Long\n          name\n  ------- ---------\n  one     goes\n          on\n\n  two     stops\n  -----------------\n\n  : Words"
            ),
            "| A | Long name |\n| :- | :- |\n| one | goes on |\n| two | stops |\n\n\n  : Words\n"
        );
    }

    #[test]
    fn what_is_no_table_stays() {
        for text in [
            "Title\n-----\n\nWords\n",
            "a\n\n---\n\nb\n",
            "```\n\n--- ---\n1   2\n--- ---\n```\n",
            "--- ---\n",
            "- - -\n",
            "----------\n",
        ] {
            assert_eq!(redrawn(text), text);
        }
    }
}
