// SPDX-License-Identifier: AGPL-3.0-or-later
//! Words larger or smaller than those round them (#475), in a Word file.
//! Word only knows points, so what a share is of is looked up in its styles
//! once the paragraphs have theirs.

use std::fmt::Write;

use crate::colours::Size;

const SIZE: &str = "<w:sz w:val=\"";
/// Before a share that has still to be worked out, in hundredths.
const SHARE: &str = "<w:sz w:val=\"*";

/// Puts `size` among the settings of a run.
pub(crate) fn put(props: &mut String, size: Size) {
    let _ = match size {
        Size::Share(share) => write!(props, "{SHARE}{share}\"/>"),
        Size::Points(points) => write!(props, "{SIZE}{}\"/>", halves(f64::from(points) / 100.0)),
    };
}

/// `points` as Word counts them, from the least it takes to the most.
fn halves(points: f64) -> f64 {
    (points * 2.0).round().clamp(2.0, 3276.0)
}

/// The part `name` with its shares worked out, if it has any, by the sizes in
/// `styles`.
pub(crate) fn settle(name: &str, part: &[u8], styles: &str) -> Option<String> {
    if !name.ends_with(".xml") {
        return None;
    }
    let xml = str::from_utf8(part).ok()?;
    xml.contains(SHARE).then(|| work_out(xml, styles))
}

fn work_out(xml: &str, styles: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some((before, after)) = rest.split_once(SHARE) {
        out.push_str(before);
        let Some((share, after)) = after.split_once('"') else {
            rest = after;
            break;
        };
        let share: f64 = share.parse().unwrap_or(100.0);
        // Those of the run have the last word.
        let run = &out[out.rfind("<w:r>").unwrap_or(0)..];
        let paragraph = &out[out.rfind("<w:p>").unwrap_or(0)..];
        let base = named(run, "<w:rStyle w:val=\"")
            .and_then(|id| size_of(id, styles))
            .or_else(|| named(paragraph, "<w:pStyle w:val=\"").and_then(|id| size_of(id, styles)))
            .or_else(|| size_in(styles.split("</w:docDefaults>").next()?))
            .unwrap_or(22.0);
        let _ = write!(out, "{SIZE}{}\"", halves(base / 2.0 * share / 100.0));
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The style that `xml` says first, after `what`.
fn named<'a>(xml: &'a str, what: &str) -> Option<&'a str> {
    let (_, after) = xml.split_once(what)?;
    after.split('"').next()
}

/// How large the letters of the style `id` are, in half points, if it says.
fn size_of(id: &str, styles: &str) -> Option<f64> {
    let (_, after) = styles.split_once(&format!("w:styleId=\"{id}\""))?;
    size_in(after.split("</w:style>").next()?)
}

fn size_in(xml: &str) -> Option<f64> {
    named(xml, SIZE)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_of_the_style_round_it() {
        let styles = "<w:docDefaults><w:sz w:val=\"22\"/></w:docDefaults><w:style w:styleId=\"Normal\"></w:style><w:style w:styleId=\"Title\"><w:sz w:val=\"52\"/></w:style><w:style w:styleId=\"Own-key\"><w:sz w:val=\"30\"/></w:style>";
        let run = "<w:r><w:rPr><w:sz w:val=\"*150\"/></w:rPr></w:r>";
        let own = "<w:r><w:rPr><w:rStyle w:val=\"Own-key\"/><w:sz w:val=\"*200\"/></w:rPr></w:r>";
        let title = "<w:pPr><w:pStyle w:val=\"Title\"/></w:pPr>";
        let xml = format!("<w:p>{run}{own}</w:p><w:p>{title}{run}</w:p><w:p>{run}</w:p>");
        let done = work_out(&xml, styles);
        let sizes: Vec<_> = done.split(SIZE).skip(1).map(|s| &s[..2]).collect();
        assert_eq!(sizes, ["33", "60", "78", "33"]);
    }
}
