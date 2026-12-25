// SPDX-License-Identifier: AGPL-3.0-or-later
//! A picture or table that runs across all the columns of the page (issue
//! #354).
//!
//! Typst does this for a figure that floats, so the figure goes to the top
//! or the foot of the page, and a picture or table that has no figure
//! around it gets one.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::pictures::{arguments, call_of, find};
use crate::{DocSettings, Document, EditError, Patch};

/// Has the title stand over all the columns, and not in the first alone.
pub const TITLE_ACROSS: &str =
    "#show title: place.with(top, scope: \"parent\", float: true, clearance: 2em)\n";

const WIDE: &str = "\"parent\"";

/// What can run across the columns.
const CALLS: [&str; 2] = ["image", "table"];

impl Patch {
    /// What makes `new` of `old`, as small as one patch can be.
    pub(crate) fn between(old: &str, new: &str) -> Patch {
        let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
            a.zip(b)
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum::<usize>()
        };
        let head = same(&mut old.chars(), &mut new.chars());
        let (rest, made) = (&old[head..], &new[head..]);
        let tail = same(&mut rest.chars().rev(), &mut made.chars().rev());
        Patch {
            range: head..old.len() - tail,
            text: made[..made.len() - tail].to_string(),
        }
    }
}

impl Document {
    /// Patch that has the picture or table whose call is at `call` run across
    /// all the columns, or stay in the one it is in.
    pub fn set_across(&self, call: Range<usize>, on: bool) -> Result<Patch, EditError> {
        self.owned_block_for(&call)?;
        let root = LinkedNode::new(self.syntax());
        let inner = find(&root, &call, &CALLS).ok_or(EditError::WrongKind)?;
        // What has it stand at a side, which a figure does not.
        let held = call_of(&inner, "align").unwrap_or_else(|| inner.clone());
        let s = self.source();
        let mut text = s.to_string();
        let Some(figure) = call_of(&held, "figure") else {
            if on {
                self.alone(&held)?;
                let made = format!(
                    "figure(placement: auto, scope: {WIDE}, {})",
                    &s[inner.range()]
                );
                text.replace_range(held.range(), &made);
            }
            return Ok(Patch::between(s, &text));
        };
        let args = arguments(&figure);
        let given = |name: &str| args.iter().position(|(n, _)| n.as_deref() == Some(name));
        let value = |i: usize| {
            let named = &args[i].1;
            let value = named
                .children()
                .next_back()
                .map_or(named.range(), |v| v.range());
            (value.clone(), &s[value])
        };
        let mut changes: Vec<(Range<usize>, String)> = Vec::new();
        if on {
            let mut added = Vec::new();
            for (name, to) in [("placement", "auto"), ("scope", WIDE)] {
                match given(name).map(value) {
                    // At the top, say, is across the columns too.
                    Some((_, now)) if now == to || name == "placement" && now != "none" => {}
                    Some((at, _)) => changes.push((at, to.into())),
                    None => added.push(format!("{name}: {to},")),
                }
            }
            let first = args.first().ok_or(EditError::WrongKind)?.1.range().start;
            let open = s[..first].rfind('(').map_or(first, |i| i + 1);
            // On lines of their own where the others are.
            let gap = match &s[open..first] {
                gap if gap.contains('\n') && gap.trim().is_empty() => gap,
                _ => " ",
            };
            let added: String = added.iter().map(|a| format!("{a}{gap}")).collect();
            changes.push((first..first, added));
        } else {
            for name in ["placement", "scope"] {
                let Some(i) = given(name) else { continue };
                if name == "placement" && value(i).1 != "auto" {
                    continue;
                }
                let start = args[i].1.range().start;
                let end = match args.get(i + 1) {
                    Some(next) => next.1.range().start,
                    None => args[i].1.range().end,
                };
                changes.push((start..end, String::new()));
            }
        }
        changes.sort_by_key(|(at, _)| at.start);
        for (at, with) in changes.into_iter().rev() {
            text.replace_range(at, &with);
        }
        Ok(Patch::between(s, &text))
    }

    /// Whether the title runs across all the columns.
    pub fn title_across(&self) -> bool {
        self.title_rule().is_some()
    }

    /// The line that has the title do so, whatever room it leaves under it.
    fn title_rule(&self) -> Option<Range<usize>> {
        let start = TITLE_ACROSS.split(", clearance").next()?;
        let mut at = 0;
        self.source().split_inclusive('\n').find_map(|line| {
            at += line.len();
            line.starts_with(start).then_some(at - line.len()..at)
        })
    }

    /// Patch that puts the pages in `columns`, or takes that out, and has the
    /// title run across them where there are some.
    pub(crate) fn set_columns(&self, columns: Option<&str>) -> Result<Patch, EditError> {
        let old = self.source();
        let mut doc = Document::open(old, self.config.clone());
        let patch = doc.argument_patch("page", "columns", columns, true)?;
        doc.apply_locked(&patch)?;
        let many = columns.is_some_and(|c| c.trim() != "1");
        let mut text = doc.source().to_string();
        if many && !doc.title_across() && doc.title_names_typsts() {
            let patch = doc.settings_patch(TITLE_ACROSS.to_string());
            text.replace_range(patch.range, &patch.text);
        } else if !many && let Some(rule) = doc.title_rule() {
            text.replace_range(rule, "");
        }
        let mut patch = Patch::between(old, &text);
        // A setting is replaced whole.
        for locked in self.locked_ranges() {
            let Range { start, end } = patch.range.clone();
            if locked.start < end.max(start + 1) && locked.end > start {
                let from = locked.start.min(start);
                let to = locked.end.max(end);
                patch = Patch {
                    text: format!("{}{}{}", &old[from..start], patch.text, &old[end..to]),
                    range: from..to,
                };
            }
        }
        Ok(patch)
    }

    /// Whether the pages have more than one column.
    pub fn in_columns(&self, settings: &DocSettings) -> bool {
        match settings.columns.as_deref().map(str::trim) {
            Some(columns) => columns != "1",
            None => self.config.columns,
        }
    }

    /// Notes whether the pages have more than one column, where this file
    /// does not say.
    pub fn follow_columns(&mut self, columns: bool) {
        self.config.columns = columns;
    }

    /// Whether `call` is all there is in its paragraph, but for its name.
    fn alone(&self, call: &LinkedNode) -> Result<(), EditError> {
        let block = self.owned_block_for(&call.range())?;
        let s = self.source();
        let before = s[block.range.start..call.range().start].trim();
        let after = s[call.range().end..block.range.end.max(call.range().end)].trim();
        let root = call.parent().map(|p| p.kind()) == Some(SyntaxKind::Markup);
        let named = after.is_empty() || after.starts_with('<') && after.ends_with('>');
        (root && before == "#" && named)
            .then_some(())
            .ok_or(EditError::WrongKind)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Config, Document, EditError, PictureLook, Stands};

    fn call(source: &str) -> std::ops::Range<usize> {
        let start = source.find("image(").or(source.find("table(")).unwrap();
        let mut depth = 0;
        let end = source[start..].find(|c| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            c == ')' && depth == 0
        });
        start..start + end.unwrap() + 1
    }

    fn across(source: &str, on: bool) -> Result<String, EditError> {
        let mut doc = Document::open(source, Config::default());
        let patch = doc.set_across(call(source), on)?;
        doc.apply(&patch)?;
        Ok(doc.source().to_string())
    }

    #[test]
    fn a_figure_goes_across_and_back() {
        for (narrow, wide) in [
            (
                "#figure(image(\"a.png\"), caption: [A])\n",
                "#figure(placement: auto, scope: \"parent\", image(\"a.png\"), caption: [A])\n",
            ),
            (
                "Before.\n\n#figure(\n  table(columns: 2, [a], [b]),\n  caption: [A],\n) <tab:a>\n\nAfter.\n",
                "Before.\n\n#figure(\n  placement: auto,\n  scope: \"parent\",\n  table(columns: 2, [a], [b]),\n  caption: [A],\n) <tab:a>\n\nAfter.\n",
            ),
        ] {
            assert_eq!(across(narrow, true).unwrap(), wide);
            assert_eq!(across(wide, true).unwrap(), wide);
            assert_eq!(across(wide, false).unwrap(), narrow);
            assert_eq!(across(narrow, false).unwrap(), narrow);
        }
        // Where the person said it goes, it stays.
        let top = "#figure(image(\"a.png\"), placement: top)\n";
        let wide = "#figure(scope: \"parent\", image(\"a.png\"), placement: top)\n";
        assert_eq!(across(top, true).unwrap(), wide);
        assert_eq!(across(wide, false).unwrap(), top);
        let none = "#figure(placement: none, scope: \"column\", image(\"a.png\"))\n";
        assert_eq!(
            across(none, true).unwrap(),
            "#figure(placement: auto, scope: \"parent\", image(\"a.png\"))\n"
        );
    }

    #[test]
    fn one_without_a_figure_gets_one() {
        assert_eq!(
            across("#align(right, image(\"a.png\"))\n", true).unwrap(),
            "#figure(placement: auto, scope: \"parent\", image(\"a.png\"))\n"
        );
        assert_eq!(
            across("#table(columns: 2, [a], [b]) <t>\n", true).unwrap(),
            "#figure(placement: auto, scope: \"parent\", table(columns: 2, [a], [b])) <t>\n"
        );
        // One in a line of words would leave them.
        let inline = "A #image(\"a.png\") here.\n";
        assert_eq!(across(inline, true), Err(EditError::WrongKind));
    }

    #[test]
    fn the_title_runs_across_the_columns_with_the_text_in_them() {
        let set = |source: &str, columns: Option<&str>| {
            let mut doc = Document::open(source, Config::default());
            let patch = doc.set_doc_setting("page", "columns", columns).unwrap();
            doc.apply_locked(&patch).unwrap();
            doc.source().to_string()
        };
        for (one, two) in [
            (
                "#set page(paper: \"a4\")\n\n#title[Tides]\n",
                "#set page(paper: \"a4\", columns: 2)\n#show title: place.with(top, scope: \"parent\", float: true, clearance: 2em)\n\n#title[Tides]\n",
            ),
            (
                "#set page(paper: \"a4\")\n#set text(lang: \"en\")\n\nWords.\n",
                "#set page(paper: \"a4\", columns: 2)\n#set text(lang: \"en\")\n#show title: place.with(top, scope: \"parent\", float: true, clearance: 2em)\n\nWords.\n",
            ),
        ] {
            assert_eq!(set(one, Some("2")), two);
            assert_eq!(set(two, Some("2")), two);
            assert_eq!(set(two, Some("3")), two.replace("columns: 2", "columns: 3"));
            assert_eq!(set(two, None), one);
        }
        assert!(set("Words.\n", Some("2")).contains(super::TITLE_ACROSS));
        // A title of the document's own is left alone.
        let own = "#let title(it) = it\n\n#title[Tides]\n";
        assert!(!set(own, Some("2")).contains(super::TITLE_ACROSS));
    }

    #[test]
    fn a_picture_changes_its_size_in_the_same_step() {
        let set = |source: &str, look: &PictureLook| {
            let mut doc = Document::open(source, Config::default());
            let patch = doc.set_picture(call(source), look)?;
            doc.apply(&patch)?;
            Ok::<_, EditError>(doc.source().to_string())
        };
        let wide = PictureLook {
            width: Some("100%".into()),
            across: Some(true),
            ..PictureLook::default()
        };
        let made = "#figure(placement: auto, scope: \"parent\", image(\"é.png\", width: 100%))\n";
        assert_eq!(set("#image(\"é.png\")\n", &wide).unwrap(), made);
        let back = PictureLook {
            width: Some(String::new()),
            stands: Some(Stands::Right),
            across: Some(false),
            ..PictureLook::default()
        };
        assert_eq!(
            set(made, &back).unwrap(),
            "#align(right, image(\"é.png\"))\n"
        );
    }
}
