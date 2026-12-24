// SPDX-License-Identifier: AGPL-3.0-or-later
//! A document's comments in its Word file (issue #278): finding the words of
//! each in what Typst made of them, and the parts of the file that hold them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::Range;

use serde::Deserialize;
use typst::syntax::Span;
use typst::{World, WorldExt};
use typst_html::{HtmlAttr, HtmlDocument, HtmlElement, HtmlNode};

use crate::dom::{attr, escape, tag};

/// One comment with its answers, on the bytes `at` of `file`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Remark {
    pub file: String,
    /// `None` when its words are in the document no more.
    #[serde(default)]
    pub at: Option<(usize, usize)>,
    /// The words it is on, or was.
    pub quote: String,
    #[serde(default)]
    pub resolved: bool,
    pub messages: Vec<Said>,
}

/// What one person said.
#[derive(Debug, Clone, Deserialize)]
pub struct Said {
    pub author: String,
    /// An ISO 8601 time.
    #[serde(default)]
    pub at: String,
    pub text: String,
}

/// On the marks put in Typst's document, for the Word writer to meet: `+2`
/// where the words of the third comment start, and `-2` where they end.
pub(crate) const MARK: &str = "data-quoin-remark";

/// A piece of the document that came straight from the source.
struct Leaf {
    file: String,
    range: Range<usize>,
    /// Whether its text is just as it is in the source.
    same: bool,
    in_note: bool,
}

/// Puts a mark before and after the words of each comment. One whose words
/// are not to be found has both at the very start.
pub(crate) fn mark(
    document: &mut HtmlDocument,
    world: &dyn World,
    remarks: &[Remark],
) -> Result<(), String> {
    if remarks.is_empty() {
        return Ok(());
    }
    let mut leaves = Vec::new();
    gather(document.root(), world, false, &mut leaves);
    // By the number of the leaf, the marks in it: how far in, and what.
    let mut marks: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
    for (n, remark) in remarks.iter().enumerate() {
        let place = remark
            .at
            .and_then(|(from, to)| place(&leaves, &remark.file, from..to));
        let Some(((first, from), (last, to))) = place else {
            continue;
        };
        marks
            .entry(first)
            .or_default()
            .push((from, format!("+{n}")));
        marks.entry(last).or_default().push((to, format!("-{n}")));
    }
    let name = HtmlAttr::intern(MARK)?;
    put(document.root_mut(), &mut 0, &mut marks, name);
    Ok(())
}

/// The first and the last leaf of the words at `at`, and how far in.
#[allow(clippy::type_complexity)]
fn place(
    leaves: &[Leaf],
    file: &str,
    at: Range<usize>,
) -> Option<((usize, usize), (usize, usize))> {
    let hits = |in_note: bool| {
        let mut hits: Vec<usize> = Vec::new();
        for (i, leaf) in leaves.iter().enumerate() {
            let meets = leaf.range.start < at.end && leaf.range.end > at.start;
            if leaf.in_note != in_note || leaf.file != file || !meets {
                continue;
            }
            // Words printed twice over: the first time is enough.
            if hits
                .last()
                .is_some_and(|h| leaves[*h].range.start > leaf.range.start)
            {
                break;
            }
            hits.push(i);
        }
        hits
    };
    // Words with a footnote among them run on past it, not to its text.
    let found = Some(hits(false))
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| hits(true));
    let (first, last) = (*found.first()?, *found.last()?);
    let into = |i: usize, byte: usize, otherwise: usize| {
        let leaf = &leaves[i];
        if leaf.same {
            byte.clamp(leaf.range.start, leaf.range.end) - leaf.range.start
        } else {
            otherwise
        }
    };
    Some((
        (first, into(first, at.start, 0)),
        (last, into(last, at.end, usize::MAX)),
    ))
}

/// Whether `el` counts as one thing, whatever is in it.
fn is_whole(el: &HtmlElement) -> bool {
    matches!(tag(el).as_str(), "math" | "img")
}

fn is_passed_over(el: &HtmlElement) -> bool {
    attr(el, "role") == Some("doc-toc") || tag(el) == "head"
}

/// The leaves of `el` in order. [`put`] must meet them in the same order.
fn gather(el: &HtmlElement, world: &dyn World, in_note: bool, out: &mut Vec<Leaf>) {
    for child in &el.children {
        match child {
            HtmlNode::Text(text, span) => out.push(leaf(*span, Some(text), world, in_note)),
            HtmlNode::Element(e) if is_whole(e) => out.push(leaf(e.span, None, world, in_note)),
            HtmlNode::Element(e) if !is_passed_over(e) => {
                let in_note = in_note || attr(e, "role") == Some("doc-endnotes");
                gather(e, world, in_note, out);
            }
            _ => {}
        }
    }
}

fn leaf(span: Span, text: Option<&str>, world: &dyn World, in_note: bool) -> Leaf {
    let from = span.id().and_then(|id| {
        let range = world.range(span)?;
        Some((id, world.source(id).ok()?, range))
    });
    // What Typst wrote itself is on no words of the person's.
    let Some((id, source, range)) = from else {
        return Leaf {
            file: String::new(),
            range: 0..0,
            same: false,
            in_note,
        };
    };
    Leaf {
        file: crate::file_name(id),
        same: text.is_some() && source.text().get(range.clone()) == text,
        range,
        in_note,
    }
}

fn put(
    el: &mut HtmlElement,
    at: &mut usize,
    marks: &mut BTreeMap<usize, Vec<(usize, String)>>,
    name: HtmlAttr,
) {
    let mut out = Vec::with_capacity(el.children.len());
    for mut node in std::mem::take(&mut el.children) {
        let leaf = match &node {
            HtmlNode::Text(..) => true,
            HtmlNode::Element(e) => is_whole(e),
            _ => false,
        };
        if !leaf {
            if let HtmlNode::Element(e) = &mut node
                && !is_passed_over(e)
            {
                put(e, at, marks, name);
            }
            out.push(node);
            continue;
        }
        let here = marks.remove(at);
        *at += 1;
        let Some(mut here) = here else {
            out.push(node);
            continue;
        };
        here.sort_by_key(|(into, _)| *into);
        let mark = |what: String| {
            let mut mark = HtmlElement::new(typst_html::tag::span);
            mark.attrs.push(name, what);
            HtmlNode::Element(mark)
        };
        let HtmlNode::Text(text, span) = node else {
            // All of it, whichever part was meant.
            let (before, after): (Vec<_>, Vec<_>) = here
                .into_iter()
                .partition(|(_, what)| what.starts_with('+'));
            out.extend(before.into_iter().map(|(_, what)| mark(what)));
            out.push(node);
            out.extend(after.into_iter().map(|(_, what)| mark(what)));
            continue;
        };
        let mut done = 0;
        for (into, what) in here {
            let mut into = into.min(text.len());
            while !text.is_char_boundary(into) {
                into -= 1;
            }
            if into > done {
                out.push(HtmlNode::text(&text[done..into], span));
                done = into;
            }
            out.push(mark(what));
        }
        if done < text.len() {
            out.push(HtmlNode::text(&text[done..], span));
        }
    }
    el.children = out.into_iter().collect();
}

/// The comments of a Word file as they are written.
pub(crate) struct Remarks<'a> {
    all: &'a [Remark],
    /// Which have their marks in the text, or in a footnote's mark.
    met: Vec<bool>,
}

/// The number Word knows the comment `n`'s message `m` by.
fn id(all: &[Remark], n: usize, m: usize) -> usize {
    all[..n].iter().map(|r| r.messages.len()).sum::<usize>() + m
}

/// Word's own number for the paragraph of a message, which its answers name.
fn paragraph(id: usize) -> String {
    format!("{:08X}", 0x5100_0000 + id)
}

impl<'a> Remarks<'a> {
    pub(crate) fn new(all: &'a [Remark]) -> Self {
        Self {
            all,
            met: vec![false; all.len()],
        }
    }

    /// The marks in the text where the words of a comment start or end.
    pub(crate) fn write(&mut self, mark: &str) -> String {
        let Some((sign, n)) = mark.split_at_checked(1) else {
            return String::new();
        };
        let Some(n) = n.parse::<usize>().ok().filter(|n| *n < self.all.len()) else {
            return String::new();
        };
        let mut xml = String::new();
        // Every answer is on the same words, as Word has it.
        for m in 0..self.all[n].messages.len() {
            let id = id(self.all, n, m);
            if sign == "+" {
                self.met[n] = true;
                let _ = write!(xml, "<w:commentRangeStart w:id=\"{id}\"/>");
            } else {
                let _ = write!(
                    xml,
                    "<w:commentRangeEnd w:id=\"{id}\"/><w:r><w:commentReference w:id=\"{id}\"/></w:r>"
                );
            }
        }
        xml
    }

    /// The marks of those whose words are not in the text, for a paragraph
    /// at its start. `None` when there are none.
    pub(crate) fn lost(&mut self) -> Option<String> {
        let mut xml = String::new();
        for n in 0..self.all.len() {
            if !self.met[n] {
                xml.push_str(&self.write(&format!("+{n}")));
                xml.push_str(&self.write(&format!("-{n}")));
                self.met[n] = false;
            }
        }
        (!xml.is_empty()).then_some(xml)
    }

    /// `word/comments.xml` and `word/commentsExtended.xml`, inside their
    /// outermost elements. The second says what answers what, and what is
    /// settled.
    pub(crate) fn parts(&self) -> Option<(String, String)> {
        if self.all.is_empty() {
            return None;
        }
        let (mut comments, mut extended) = (String::new(), String::new());
        for (n, remark) in self.all.iter().enumerate() {
            for (m, said) in remark.messages.iter().enumerate() {
                let id = id(self.all, n, m);
                let author = match said.author.trim() {
                    "" => "Someone",
                    author => author,
                };
                let initials: String = author
                    .split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .take(3)
                    .collect();
                let _ = write!(
                    comments,
                    "<w:comment w:id=\"{id}\" w:author=\"{}\" w:initials=\"{}\"",
                    escape(author),
                    escape(&initials)
                );
                if let Some(date) = date(&said.at) {
                    let _ = write!(comments, " w:date=\"{date}\"");
                }
                comments.push('>');
                let mut lines: Vec<String> = said.text.lines().map(str::to_owned).collect();
                if m == 0 && !self.met[n] && !remark.quote.trim().is_empty() {
                    lines.insert(
                        0,
                        format!(
                            "On words that are not in this file: “{}”",
                            remark.quote.trim()
                        ),
                    );
                }
                if lines.is_empty() {
                    lines.push(String::new());
                }
                for (i, line) in lines.iter().enumerate() {
                    // The last paragraph stands for the whole message.
                    let last = i + 1 == lines.len();
                    comments.push_str("<w:p");
                    if last {
                        let _ = write!(comments, " w14:paraId=\"{}\"", paragraph(id));
                    }
                    comments.push('>');
                    if i == 0 {
                        comments.push_str("<w:r><w:annotationRef/></w:r>");
                    }
                    let _ = write!(
                        comments,
                        "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                        escape(line)
                    );
                }
                comments.push_str("</w:comment>");
                let _ = write!(extended, "<w15:commentEx w15:paraId=\"{}\"", paragraph(id));
                if m > 0 {
                    let _ = write!(extended, " w15:paraIdParent=\"{}\"", paragraph(id - m));
                }
                let _ = write!(extended, " w15:done=\"{}\"/>", u8::from(remark.resolved));
            }
        }
        Some((comments, extended))
    }
}

/// `2026-12-24T10:02:33.123Z` as Word has it, without the parts of a second.
fn date(at: &str) -> Option<String> {
    let whole = at.get(..19)?;
    let shape = |(i, c): (usize, char)| match i {
        4 | 7 => c == '-',
        10 => c == 'T',
        13 | 16 => c == ':',
        _ => c.is_ascii_digit(),
    };
    whole.char_indices().all(shape).then(|| format!("{whole}Z"))
}
