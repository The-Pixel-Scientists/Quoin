//! A template's slots (#30, #31). A template names its slots in
//! `[[tool.quoin.slots]]` and a document fills them with markers:
//! `#slot("summary")` on a line of its own starts the slot, and every block
//! up to the next marker is in it. So what a slot holds is ordinary blocks,
//! edited like any others, and the marker is the only thing the editor
//! draws differently.

use std::ops::Range;

use serde::Serialize;
use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::{BlockKind, DeclarationError, Document, EditError, Patch};

/// What a slot is meant for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SlotKind {
    /// A line or two, such as a title.
    Line,
    /// Any writing.
    #[default]
    Text,
    /// A picture.
    Picture,
}

/// A slot the template declares.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotDecl {
    pub name: String,
    pub label: String,
    pub hint: String,
    pub kind: SlotKind,
    /// The slot that takes whatever no marker claims.
    pub main: bool,
}

/// A slot as the editor shows it, with what the document put in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Slot {
    pub name: String,
    pub label: String,
    pub hint: String,
    pub kind: SlotKind,
    pub main: bool,
    /// False for a name the document uses and the template does not have.
    /// The template puts what it holds in the main slot.
    pub declared: bool,
    /// The marker, `#slot("...")`; missing when the document has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker: Option<Range<usize>>,
    /// The source the slot holds: from its marker to the next.
    pub content: Range<usize>,
    /// Holds no writing, picture or anything else that shows.
    pub empty: bool,
    /// The first words in it.
    pub text: String,
}

/// How much of a slot's words the panel shows.
const MOST_WORDS: usize = 90;

/// Reads a template's `slots`, a list of tables with a `name` each.
pub(crate) fn declared(value: &toml::Value) -> Result<Vec<SlotDecl>, DeclarationError> {
    let wrong = |what: &str| DeclarationError(format!("`slots` {what}"));
    let list = value
        .as_array()
        .ok_or_else(|| wrong("must be a list of tables"))?;
    let mut out: Vec<SlotDecl> = Vec::new();
    for item in list {
        let text = |key: &str| item.get(key).and_then(|v| v.as_str()).map(str::to_string);
        let name = text("name").ok_or_else(|| wrong("each need a `name`"))?;
        if !is_slot_name(&name) {
            return Err(wrong(
                "are named with letters, digits, `-` and `_`, starting with a letter",
            ));
        }
        if out.iter().any(|s| s.name == name) {
            return Err(wrong(&format!("has two called `{name}`")));
        }
        let kind = match text("kind").as_deref() {
            None | Some("text") => SlotKind::Text,
            Some("line") => SlotKind::Line,
            Some("picture") => SlotKind::Picture,
            Some(_) => return Err(wrong("have a `kind` of line, text or picture")),
        };
        out.push(SlotDecl {
            label: text("label").unwrap_or_else(|| crate::styles::label(&name)),
            hint: text("hint").unwrap_or_default(),
            kind,
            main: item.get("main").and_then(|v| v.as_bool()) == Some(true),
            name,
        });
    }
    Ok(out)
}

fn is_slot_name(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_alphabetic)
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}

/// The name in `slot("name")`, when `node` is exactly that.
fn marker_name(node: &SyntaxNode) -> Option<String> {
    if node.kind() != SyntaxKind::FuncCall {
        return None;
    }
    let mut kids = node.children();
    if kids.next()?.leaf_text() != "slot" {
        return None;
    }
    let mut args = kids
        .next()?
        .children()
        .filter(|c| !c.kind().is_trivia() && c.kind() != SyntaxKind::Space);
    let (open, name, close) = (args.next()?, args.next()?, args.next()?);
    let plain = open.kind() == SyntaxKind::LeftParen
        && name.kind() == SyntaxKind::Str
        && close.kind() == SyntaxKind::RightParen;
    let name = name.leaf_text().trim_matches('"').to_string();
    (plain && args.next().is_none() && is_slot_name(&name)).then_some(name)
}

impl Document {
    /// Every marker at the top of the document: its name and its range,
    /// `#` included.
    pub(crate) fn markers(&self) -> Vec<(String, Range<usize>)> {
        // A document without a template has no markers to look for.
        if !self.config.template_functions.iter().any(|f| f == "slot") {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut at = 0;
        let mut hash = false;
        for node in self.src.root().children() {
            if hash && let Some(name) = marker_name(node) {
                out.push((name, at - 1..at + node.len()));
            }
            hash = node.kind() == SyntaxKind::Hash;
            at += node.len();
        }
        out
    }

    /// The slot that block `block` starts, when the block is one marker and
    /// nothing else.
    pub fn slot_marker(&self, block: usize) -> Option<String> {
        let b = self.blocks.get(block)?;
        if b.kind != BlockKind::Paragraph {
            return None;
        }
        let text = &self.src.text()[b.range.clone()];
        // Quick to say no: this is asked of every block on every keystroke.
        if !text.starts_with("#slot(") {
            return None;
        }
        let end = b.range.start + text.trim_end().len();
        self.markers()
            .into_iter()
            .find(|(_, r)| r.start == b.range.start && r.end == end)
            .map(|(name, _)| name)
    }

    /// The template's slots in its order, then any the document names that
    /// the template does not have. Empty for a document with no template.
    pub fn slots(&self) -> Vec<Slot> {
        let markers = self.markers();
        let declared = &self.config.slots;
        if declared.is_empty() && markers.is_empty() {
            return Vec::new();
        }
        let len = self.src.text().len();
        let until = |i: usize| markers.get(i + 1).map_or(len, |(_, r)| r.start);
        let mut out: Vec<Slot> = Vec::new();
        for d in declared {
            let found = markers.iter().position(|(n, _)| *n == d.name);
            let (marker, content) = match found {
                Some(i) => {
                    let r = markers[i].1.clone();
                    (Some(r.clone()), r.end..until(i))
                }
                // Writing before the first marker goes to the main slot.
                None if d.main => (
                    None,
                    self.after_settings()..markers.first().map_or(len, |(_, r)| r.start),
                ),
                None => (None, len..len),
            };
            out.push(self.slot(d, true, marker, content));
        }
        for (i, (name, r)) in markers.iter().enumerate() {
            if out.iter().any(|s| s.name == *name) {
                continue;
            }
            let d = SlotDecl {
                name: name.clone(),
                label: crate::styles::label(name),
                ..Default::default()
            };
            out.push(self.slot(&d, false, Some(r.clone()), r.end..until(i)));
        }
        out
    }

    /// Where writing starts: after the last of the set, show and import rules
    /// that open the document. Other code there, such as a chapter brought in
    /// with `#include`, is the person's.
    pub(crate) fn after_settings(&self) -> usize {
        self.blocks
            .iter()
            .take_while(|b| {
                matches!(
                    b.kind,
                    BlockKind::Break | BlockKind::Comment | BlockKind::Locked
                )
            })
            .filter(|b| {
                b.kind == BlockKind::Locked
                    && crate::is_setting(self.src.text()[b.range.clone()].trim())
            })
            .last()
            .map_or(0, |b| b.range.end)
    }

    fn slot(
        &self,
        d: &SlotDecl,
        declared: bool,
        marker: Option<Range<usize>>,
        content: Range<usize>,
    ) -> Slot {
        let empty = !self.blocks.iter().any(|b| {
            b.range.start < content.end
                && b.range.end > content.start
                && !matches!(b.kind, BlockKind::Break | BlockKind::Comment)
                && !self.src.text()[b.range.start.max(content.start)..b.range.end.min(content.end)]
                    .trim()
                    .is_empty()
        });
        let mut text = String::new();
        if !empty {
            // Block by block, so a heading does not run into what follows.
            for b in &self.blocks {
                let r = b.range.start.max(content.start)..b.range.end.min(content.end);
                if r.start >= r.end || text.len() > MOST_WORDS * 4 {
                    continue;
                }
                for word in self.plain_text(r).split_whitespace() {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(word);
                }
            }
            if let Some((cut, _)) = text.char_indices().nth(MOST_WORDS) {
                text.truncate(cut);
                text = format!("{}…", text.trim_end());
            }
        }
        Slot {
            name: d.name.clone(),
            label: d.label.clone(),
            hint: d.hint.clone(),
            kind: d.kind,
            main: d.main,
            declared,
            marker,
            content,
            empty,
            text,
        }
    }

    /// The document with its slots emptied: what a template made from it
    /// starts with. The markers, settings and imports stay. Nothing when it
    /// has no slots.
    pub fn with_empty_slots(&self) -> Option<String> {
        let markers = self.markers();
        if self.config.slots.is_empty() && markers.is_empty() {
            return None;
        }
        // Not from `slots`, which has one place for each name: writing can
        // also stand before the first marker, or after a second one of the
        // same name, and none of it may stay.
        let s = self.src.text();
        let until = |i: usize| markers.get(i).map_or(s.len(), |(_, r)| r.start);
        let early = self.after_settings().min(until(0))..until(0);
        let mut places = Vec::new();
        if !s[early.clone()].trim().is_empty() {
            places.push(early);
        }
        places.extend((0..markers.len()).map(|i| markers[i].1.end..until(i + 1)));
        let mut out = String::new();
        let mut at = 0;
        for place in places {
            out.push_str(&s[at..place.start]);
            out.push_str("\n\n\n\n");
            at = place.end;
        }
        out.push_str(&s[at..]);
        Some(format!("{}\n", out.trim_end()))
    }

    /// Where the writing goes on once `patch` has put a picture in at `at`,
    /// in a slot that is for one: in the next slot with room for words.
    /// `None` where there is no such slot, or no line in it yet.
    pub fn past_picture_slot(&self, at: usize, patch: &Patch) -> Option<usize> {
        let slots = self.slots();
        let here = slots.iter().find(|s| {
            s.kind == SlotKind::Picture && s.marker.is_some() && {
                s.content.start <= at && at <= s.content.end
            }
        })?;
        let mut made = self.source().to_string();
        made.replace_range(patch.range.clone(), &patch.text);
        let made = Document::open(made, self.config.clone());
        let slots = made.slots();
        let marked = |s: &Slot| Some(s.marker.as_ref()?.start);
        let from = slots
            .iter()
            .find(|s| s.name == here.name)
            .and_then(marked)?;
        let next = slots
            .iter()
            .filter(|s| s.kind != SlotKind::Picture && marked(s).is_some_and(|m| m > from))
            .min_by_key(|s| marked(s))?;
        let (room, caret) = made.open_slot(&next.name).ok()?;
        (room.range.is_empty() && room.text.is_empty()).then_some(caret)
    }

    /// Patch to make room to write in the empty slot `name`: a blank line
    /// after its marker, and the marker too when the document has none.
    /// Answers the patch and where the cursor goes once it is applied. A
    /// slot that holds something already answers the first prompt in it, or
    /// else its start, and no change.
    pub fn open_slot(&self, name: &str) -> Result<(Patch, usize), EditError> {
        let slots = self.slots();
        let slot = slots
            .iter()
            .find(|s| s.name == name)
            .ok_or(EditError::UnknownSlot)?;
        let s = self.src.text();
        let nothing = |at: usize| Patch {
            range: at..at,
            text: String::new(),
        };
        if !slot.empty {
            let inner = &s[slot.content.clone()];
            let prompt = (0..self.blocks.len())
                .filter(|b| slot.content.contains(&self.blocks[*b].range.start))
                .find_map(|b| self.prompt(b));
            let at = match prompt {
                Some((call, _)) => call.start,
                None => slot.content.start + inner.len() - inner.trim_start().len(),
            };
            return Ok((nothing(at), at));
        }
        if let Some(marker) = &slot.marker {
            let gap = &s[slot.content.clone()];
            // Comments and set rules in an empty slot stay where they are.
            let lead = gap.len() - gap.trim_start_matches([' ', '\t', '\r', '\n']).len();
            let last = marker.end + lead == s.len();
            let have = gap[..lead].matches('\n').count();
            let want = if last { 3 } else { 4 };
            let caret = marker.end + 2;
            if have >= want && gap.starts_with("\n\n") {
                return Ok((nothing(caret), caret));
            }
            return Ok((
                Patch {
                    range: marker.end..marker.end + lead,
                    text: "\n".repeat(want),
                },
                caret,
            ));
        }
        // No marker yet: before the next slot in the template's order that
        // has one, or at the end.
        let here = slots.iter().position(|x| x.name == name).unwrap_or(0);
        let next = slots[here + 1..]
            .iter()
            .filter(|x| x.declared)
            .find_map(|x| x.marker.as_ref().map(|m| m.start));
        let mark = format!("#slot(\"{name}\")");
        Ok(match next {
            Some(at) => (
                Patch {
                    range: at..at,
                    text: format!("{mark}\n\n\n\n"),
                },
                at + mark.len() + 2,
            ),
            None => {
                let end = s.trim_end().len();
                let lead = if end == 0 { "" } else { "\n\n" };
                (
                    Patch {
                        range: end..s.len(),
                        text: format!("{lead}{mark}\n\n\n"),
                    },
                    end + lead.len() + mark.len() + 2,
                )
            }
        })
    }
}
