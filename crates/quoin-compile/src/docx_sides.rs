// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arabic, Hebrew and other writing that runs from the right, in Word (issue
//! #379).
//!
//! Word has a second set of everything for it. Paragraphs, tables and
//! sections say that they start at the right, each run says that its words do,
//! and bold, italic and size are said again for them. All of it goes in once
//! the rest is written, so nothing else has to know about it.

use std::ops::Range;

/// The side a paragraph's words start from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Left,
    Right,
}

/// The way `c` runs, or nothing for a space, a number or a sign.
fn way(c: char) -> Option<Way> {
    let right = matches!(u32::from(c),
        0x0590..=0x05FF | 0x0600..=0x065F | 0x066A..=0x06EF | 0x06FA..=0x08FF
        | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFE | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF);
    match c {
        _ if right => Some(Way::Right),
        _ if c.is_alphabetic() => Some(Way::Left),
        _ => None,
    }
}

/// Whether any of `text` runs from the right.
pub(crate) fn any(text: &str) -> bool {
    text.chars().any(|c| way(c) == Some(Way::Right))
}

/// The parts of `text`, as it stands in XML, and whether each runs from the
/// right, where the paragraph runs from the right if `rtl`.
fn parts(text: &str, rtl: bool) -> Vec<(Range<usize>, bool)> {
    let (base, other) = match rtl {
        true => (Way::Right, Way::Left),
        false => (Way::Left, Way::Right),
    };
    let mut out: Vec<(Range<usize>, bool)> = Vec::new();
    // Where words that run the other way start, and how far they go. Numbers
    // after them are of them, and so are signs between them.
    let mut run: Option<Range<usize>> = None;
    let mut done = 0;
    let mut end = |run: Range<usize>, out: &mut Vec<(Range<usize>, bool)>| {
        if done < run.start {
            out.push((done..run.start, rtl));
        }
        done = run.end;
        out.push((run, !rtl));
    };
    let mut entity = false;
    for (at, c) in text.char_indices() {
        // What stands for a sign, such as `&amp;`, has no letters in it.
        entity = c == '&' || entity;
        let kind = if entity { None } else { way(c) };
        entity = entity && c != ';';
        let after = at + c.len_utf8();
        if kind == Some(other) {
            run = Some(run.map_or(at, |r| r.start)..after);
        } else if kind == Some(base) {
            if let Some(run) = run.take() {
                end(run, &mut out);
            }
        } else if c.is_numeric()
            && !entity
            && let Some(run) = &mut run
        {
            run.end = after;
        }
    }
    if let Some(run) = run.take() {
        end(run, &mut out);
    }
    if done < text.len() {
        out.push((done..text.len(), rtl));
    }
    out
}

/// `xml` with `change` made to each stretch from `open` to `close`, the
/// innermost where one is in another.
fn each(xml: &str, open: &str, close: &str, mut change: impl FnMut(&str) -> String) -> String {
    let mut out = String::with_capacity(xml.len() + xml.len() / 8);
    let mut rest = xml;
    while let Some(at) = rest.find(open) {
        let inside = &rest[at + open.len()..];
        let Some(end) = inside.find(close) else {
            break;
        };
        if let Some(inner) = inside[..end].find(open) {
            let upto = at + open.len() + inner;
            out.push_str(&rest[..upto]);
            rest = &rest[upto..];
            continue;
        }
        out.push_str(&rest[..at]);
        out.push_str(&change(&inside[..end]));
        rest = &inside[end + close.len()..];
    }
    out + rest
}

/// Bold, italic and sizes said a second time, for the other set.
fn said_twice(xml: &str) -> String {
    let mut out = xml.to_owned();
    for (one, two) in [("<w:b", "<w:bCs"), ("<w:i", "<w:iCs"), ("<w:sz", "<w:szCs")] {
        let mut made = String::with_capacity(out.len() + out.len() / 16);
        let mut rest = out.as_str();
        while let Some(at) = rest.find(one) {
            let after = at + one.len();
            made.push_str(&rest[..after]);
            rest = &rest[after..];
            if rest.starts_with(['/', ' '])
                && let Some(end) = rest.find("/>")
            {
                let settings = &rest[..end + 2];
                made.push_str(settings);
                made.push_str(two);
                made.push_str(settings);
                rest = &rest[end + 2..];
            }
        }
        made.push_str(rest);
        out = made;
    }
    out
}

/// The runs that `inside` of one makes, each with the way it runs.
fn runs(inside: &str, rtl: bool) -> String {
    const PROPS: &str = "<w:rPr>";
    const PROPS_END: &str = "</w:rPr>";
    let (props, content) = match inside.strip_prefix(PROPS) {
        Some(rest) => rest.split_once(PROPS_END).unwrap_or(("", rest)),
        None => ("", inside),
    };
    let run = |content: &str, right: bool| match (props, right) {
        ("", false) => format!("<w:r>{content}</w:r>"),
        (_, false) => format!("<w:r>{PROPS}{props}{PROPS_END}{content}</w:r>"),
        (_, true) => format!("<w:r>{PROPS}{props}<w:rtl/>{PROPS_END}{content}</w:r>"),
    };
    let mut out = String::new();
    let mut rest = content;
    while let Some(at) = rest.find("<w:t ").or_else(|| rest.find("<w:t>")) {
        let Some(start) = rest[at..].find('>').map(|n| at + n + 1) else {
            break;
        };
        let Some(end) = rest[start..].find("</w:t>").map(|n| start + n) else {
            break;
        };
        if at > 0 {
            out.push_str(&run(&rest[..at], rtl));
        }
        let text = &rest[start..end];
        for (part, right) in parts(text, rtl) {
            let text = format!("<w:t xml:space=\"preserve\">{}</w:t>", &text[part]);
            out.push_str(&run(&text, right));
        }
        rest = &rest[end + "</w:t>".len()..];
    }
    if !rest.is_empty() || out.is_empty() {
        out.push_str(&run(rest, rtl));
    }
    out
}

/// What comes after the side a paragraph starts from, in Word's order.
const LATER: [&str; 8] = [
    "<w:spacing",
    "<w:ind",
    "<w:contextualSpacing",
    "<w:jc",
    "<w:outlineLvl",
    "<w:rPr",
    "<w:sectPr",
    "<w:pPrChange",
];

/// The `inside` of a paragraph's settings for one that starts at the right.
/// There, Word takes left to mean the side that lines start from.
fn from_the_right(inside: &str, bidi: &str) -> String {
    let swapped = inside
        .replace("<w:jc w:val=\"left\"/>", "<w:jc w:val=\"\"/>")
        .replace("<w:jc w:val=\"right\"/>", "<w:jc w:val=\"left\"/>")
        .replace("<w:jc w:val=\"\"/>", "<w:jc w:val=\"right\"/>");
    let at = LATER.iter().filter_map(|n| swapped.find(n)).min();
    let at = at.unwrap_or(swapped.len());
    format!("{}{bidi}{}", &swapped[..at], &swapped[at..])
}

const BIDI: &str = "<w:bidi/>";

/// The file `name` of a Word document with all of that in it, where it holds
/// any writing.
pub(crate) fn settle(name: &str, bytes: &[u8], rtl: bool) -> Option<String> {
    const WRITING: [&str; 5] = ["document", "footnotes", "comments", "header", "footer"];
    let name = name.strip_prefix("word/")?.strip_suffix(".xml")?;
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let xml = std::str::from_utf8(bytes).ok()?;
    match name {
        "styles" => Some(styles(xml, rtl)),
        _ if WRITING.contains(&name) => Some(part(xml, rtl)),
        _ => None,
    }
}

/// A part of a Word document whose paragraphs run from the right if `rtl`,
/// or else have words in them that do.
fn part(xml: &str, rtl: bool) -> String {
    let xml = said_twice(&each(xml, "<w:r>", "</w:r>", |inside| runs(inside, rtl)));
    if !rtl {
        return xml;
    }
    let xml = xml.replace("<w:p>", "<w:p><w:pPr></w:pPr>");
    let xml = xml.replace("<w:p><w:pPr></w:pPr><w:pPr>", "<w:p><w:pPr>");
    let xml = each(&xml, "<w:pPr>", "</w:pPr>", |inside| {
        // Code runs from the left whatever is around it.
        let code = inside.contains("<w:pStyle w:val=\"CodeBlock\"/>");
        if code {
            let inside = from_the_right(inside, "<w:bidi w:val=\"0\"/>");
            return format!("<w:pPr>{inside}</w:pPr>");
        }
        // A number that Word writes itself goes by the end of the paragraph.
        let inside = from_the_right(inside, BIDI);
        let at = inside.find("<w:sectPr").unwrap_or(inside.len());
        let (settings, section) = inside.split_at(at);
        format!("<w:pPr>{settings}<w:rPr><w:rtl/></w:rPr>{section}</w:pPr>")
    });
    // The first column of a table and of a page is at the right.
    xml.replace("<w:tblW ", "<w:bidiVisual/><w:tblW ")
        .replace("</w:sectPr>", &format!("{BIDI}</w:sectPr>"))
}

/// The styles of such a document.
fn styles(xml: &str, rtl: bool) -> String {
    let xml = said_twice(xml);
    if !rtl {
        return xml;
    }
    let xml = each(&xml, "<w:pPr>", "</w:pPr>", |inside| {
        // Only what is set to a side is turned round.
        format!("<w:pPr>{}</w:pPr>", from_the_right(inside, ""))
    });
    xml.replacen(
        "<w:pPrDefault><w:pPr>",
        &format!("<w:pPrDefault><w:pPr>{BIDI}"),
        1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str, rtl: bool) -> Vec<(&str, bool)> {
        let parts = parts(text, rtl);
        parts
            .into_iter()
            .map(|(r, right)| (&text[r], right))
            .collect()
    }

    #[test]
    fn words_that_run_the_other_way_are_parts_of_their_own() {
        assert_eq!(
            shown("نحو 12 (PDF 1.7) في", true),
            [("نحو 12 (", true), ("PDF 1.7", false), (") في", true)]
        );
        assert_eq!(
            shown("See דו 3, and &amp; on", false),
            [("See ", false), ("דו 3", true), (", and &amp; on", false)]
        );
        assert_eq!(shown("ב &lt; ג", true), [("ב &lt; ג", true)]);
        assert_eq!(shown("12", true), [("12", true)]);
        assert_eq!(shown("", true), []);
    }

    #[test]
    fn a_paragraph_a_table_and_a_section_start_at_the_right() {
        let xml = "<w:p><w:pPr><w:pStyle w:val=\"X\"/><w:jc w:val=\"right\"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">דו a</w:t><w:br/></w:r></w:p>\
                   <w:p><w:r><w:t xml:space=\"preserve\">3</w:t></w:r></w:p><w:tblW w:w=\"0\"/><w:sectPr></w:sectPr>";
        assert_eq!(
            part(xml, true),
            "<w:p><w:pPr><w:pStyle w:val=\"X\"/><w:bidi/><w:jc w:val=\"left\"/><w:rPr><w:rtl/></w:rPr></w:pPr>\
             <w:r><w:rPr><w:b/><w:bCs/><w:rtl/></w:rPr><w:t xml:space=\"preserve\">דו </w:t></w:r>\
             <w:r><w:rPr><w:b/><w:bCs/></w:rPr><w:t xml:space=\"preserve\">a</w:t></w:r>\
             <w:r><w:rPr><w:b/><w:bCs/><w:rtl/></w:rPr><w:br/></w:r></w:p>\
             <w:p><w:pPr><w:bidi/><w:rPr><w:rtl/></w:rPr></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t xml:space=\"preserve\">3</w:t></w:r></w:p>\
             <w:bidiVisual/><w:tblW w:w=\"0\"/><w:sectPr><w:bidi/></w:sectPr>"
        );
    }

    #[test]
    fn what_is_in_a_text_box_is_seen_to_as_well() {
        let xml = "<w:r><w:pict><w:p><w:r><w:t>דו</w:t></w:r></w:p></w:pict></w:r>";
        let made = part(xml, true);
        assert!(made.contains("<w:pict><w:p><w:pPr><w:bidi/><w:rPr><w:rtl/></w:rPr></w:pPr><w:r>"));
    }

    #[test]
    fn styles_say_sizes_twice() {
        let xml = "<w:pPrDefault><w:pPr><w:spacing/></w:pPr></w:pPrDefault><w:rPr><w:b w:val=\"0\"/><w:sz w:val=\"22\"/></w:rPr>";
        let twice = "<w:rPr><w:b w:val=\"0\"/><w:bCs w:val=\"0\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr>";
        assert!(styles(xml, false).ends_with(twice));
        assert!(styles(xml, true).starts_with("<w:pPrDefault><w:pPr><w:bidi/><w:spacing/>"));
    }
}
