// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the cross-references print, such as "Table 1", so that the writing
//! can say the same as the page. Only Typst knows: the number comes from what
//! is before the thing, and the word from the language and the template.

use std::collections::BTreeMap;

use typst::foundations::{Packed, Smart, StyleChain};
use typst::introspection::{Location, Tag};
use typst::layout::{Frame, FrameItem};
use typst::model::{RefElem, RefForm, Supplement};
use typst_layout::PagedDocument;

use crate::Compiler;

impl Compiler {
    /// The words each reference prints, from the last good compile, by how it
    /// is written: `days` for `@days`, `days[Tab.]` for `@days[Tab.]`, and
    /// `days(page)` for one that gives the page. Citations are left out.
    pub fn references(&self) -> BTreeMap<String, String> {
        self.last.as_ref().map(read).unwrap_or_default()
    }
}

fn read(document: &PagedDocument) -> BTreeMap<String, String> {
    let mut walk = Walk::default();
    for page in document.pages() {
        walk.frame(&page.frame);
    }
    walk.out
}

/// How a reference that says what it points at is written, without its `@`.
fn written(reference: &Packed<RefElem>) -> Option<String> {
    let plain = StyleChain::default();
    let name = reference.target.resolve();
    if reference.form.get(plain) == RefForm::Page {
        return Some(format!("{name}(page)"));
    }
    // A citation points at no element.
    if !matches!(reference.element, Some(Some(_))) {
        return None;
    }
    match reference.supplement.get_ref(plain) {
        Smart::Auto => Some(name.to_string()),
        Smart::Custom(None) => Some(format!("{name}[]")),
        Smart::Custom(Some(Supplement::Content(own))) => {
            Some(format!("{name}[{}]", own.plain_text()))
        }
        Smart::Custom(Some(Supplement::Func(_))) => None,
    }
}

#[derive(Default)]
struct Walk {
    out: BTreeMap<String, String>,
    /// The reference being drawn: where it ends, how it is written and its
    /// words so far.
    open: Option<(Location, String, String)>,
}

impl Walk {
    fn frame(&mut self, frame: &Frame) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => self.frame(&group.frame),
                FrameItem::Text(text) => {
                    if let Some((.., words)) = &mut self.open {
                        words.push_str(&text.text);
                    }
                }
                FrameItem::Tag(Tag::Start(content, _)) => {
                    if self.open.is_none()
                        && let Some(at) = content.location()
                        && let Some(name) = content.to_packed().and_then(written)
                        && !self.out.contains_key(&name)
                    {
                        self.open = Some((at, name, String::new()));
                    }
                }
                FrameItem::Tag(Tag::End(at, ..)) => {
                    if self.open.as_ref().is_some_and(|open| open.0 == *at)
                        && let Some((_, name, words)) = self.open.take()
                    {
                        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
                        if !words.is_empty() {
                            self.out.insert(name, words);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
