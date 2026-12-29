// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Word's forms have for people to fill in with Word itself. On a page
//! that is printed, "Click or tap here to enter text." is a line to write
//! on, and a list to choose from is a row of boxes to tick.

use std::borrow::Cow;

use roxmltree::Node;

use super::blocks::all;
use super::runs::symbol;
use super::styles::Role;
use crate::model::BOXES;
use crate::xml::{attr, child, elements};

/// Enough of them for [`crate::model::settle_rules`] to see a line in them.
const LINE: &str = "________";
/// More to choose from than this is better left to be written in.
const MOST_CHOICES: usize = 8;

/// What goes for the words `t`, if they are only Word's own for a place that
/// nobody has filled in. A cell needs no line to write on.
pub(super) fn instead(t: Node, in_cell: bool) -> Option<String> {
    let mut around = t.ancestors().take_while(|a| a.tag_name().name() != "body");
    let control = around.find(|a| a.tag_name().name() == "sdt")?;
    let settings = child(control, "sdtPr")?;
    child(settings, "showingPlcHdr")?;
    let mut parts = all(control, "t");
    let first = parts.next()?;
    let words: String = std::iter::once(first)
        .chain(parts)
        .filter_map(|n| n.text())
        .collect();
    // The title and such that the whole file has, on a cover or in a header.
    if child(settings, "dataBinding").is_some()
        && words.trim_start().starts_with('[')
        && words.trim_end().ends_with(']')
    {
        return Some(String::new());
    }
    // Others may say what goes there, such as "Name of the school".
    let own = ["Click or tap ", "Click here to enter ", "Choose an item"];
    if !own.iter().any(|w| words.trim_start().starts_with(w)) {
        return None;
    }
    if first != t {
        return Some(String::new());
    }
    let list = ["dropDownList", "comboBox"]
        .into_iter()
        .find_map(|name| child(settings, name));
    let choices = list.into_iter().flat_map(elements).filter_map(|item| {
        let value = attr(item, "value").filter(|v| !v.is_empty())?;
        Some(attr(item, "displayText").unwrap_or(value))
    });
    Some(blank(choices, in_cell))
}

/// What the paragraph `p` of a cover is, where all of it is the title of the
/// file or what goes under it.
pub(super) fn on_cover(p: Node) -> Option<Role> {
    // The paragraph is in the control, or the other way round.
    let around = p.parent_element()?.parent_element();
    let around = around.filter(|n| n.tag_name().name() == "sdt");
    let control = all(p, "sdt").next().or(around)?;
    let words = |n: Node| all(n, "t").filter_map(|t| t.text()).collect::<String>();
    if words(control).trim().is_empty() || words(control).trim() != words(p).trim() {
        return None;
    }
    let bound = child(child(control, "sdtPr")?, "dataBinding")?;
    let of = attr(bound, "xpath")?;
    let is = |name: &str| of.contains(name);
    match () {
        () if is(":title[") => Some(Role::Title),
        () if is(":subject[") => Some(Role::Subtitle),
        () => None,
    }
}

/// The same for the field of an older form that starts at `n`, with words to
/// type or a list to choose from.
pub(super) fn blank_field(n: Node, in_cell: bool) -> Option<String> {
    let data = child(n, "ffData")?;
    if let Some(list) = child(data, "ddList") {
        let of = |name| elements(list).filter(move |n: &Node| n.tag_name().name() == name);
        let choices: Vec<&str> = of("listEntry").filter_map(|e| attr(e, "val")).collect();
        let chosen = of("result")
            .next()
            .and_then(|r| attr(r, "val")?.parse().ok());
        return match chosen.and_then(|at: usize| choices.get(at)) {
            Some(chosen) => Some((*chosen).to_owned()),
            None => Some(blank(choices.into_iter(), in_cell)),
        };
    }
    child(data, "textInput")?;
    let run = n.parent_element()?;
    let ends = |r: &Node| {
        let of = |n: &Node| attr(*n, "fldCharType") == Some("end");
        elements(*r).any(|n| of(&n))
    };
    let after = run.next_siblings().skip(1).take_while(|r| !ends(r));
    let typed = after.flat_map(|r| all(r, "t")).filter_map(|t| t.text());
    let empty = typed.collect::<String>().trim().is_empty();
    empty.then(|| blank(std::iter::empty(), in_cell))
}

fn blank<'a>(choices: impl Iterator<Item = &'a str>, in_cell: bool) -> String {
    let choices: Vec<String> = choices
        .map(|c| format!("{}\u{a0}{}", BOXES[0], c.trim()))
        .collect();
    match choices.len() {
        2..=MOST_CHOICES => choices.join("  "),
        _ if in_cell => String::new(),
        _ => LINE.into(),
    }
}

/// The words in `t`, with the signs of Word's symbol fonts in place of the
/// letters that those have them at.
pub(super) fn in_symbols<'a>(t: Node<'a, '_>) -> Cow<'a, str> {
    let words = t.text().unwrap_or_default();
    let run = t.parent_element().and_then(|r| child(r, "rPr"));
    let fonts = run.and_then(|p| child(p, "rFonts"));
    let font = fonts.and_then(|f| attr(f, "ascii").or_else(|| attr(f, "hAnsi")));
    let of_signs = |f: &&str| ["wingdings", "symbol"].contains(&&*f.to_ascii_lowercase());
    let Some(font) = font.filter(of_signs) else {
        return words.into();
    };
    let sign = |c: char| match c {
        c if c.is_whitespace() => c,
        '\0'..='\u{ff}' | '\u{f000}'..='\u{f0ff}' => {
            symbol(Some(font), Some(&format!("{:x}", u32::from(c))))
        }
        c => c,
    };
    words.chars().map(sign).collect::<String>().into()
}
