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

/// Typst counts a figure that has no caption too, and the next one would be
/// Figure 2 with no Figure 1 before it.
pub(crate) const UNCOUNTED: &str = "numbering: none";

/// Has the title stand over all the columns, and not in the first alone.
pub const TITLE_ACROSS: &str =
    "#show title: place.with(top, scope: \"parent\", float: true, clearance: 2em)\n";

const WIDE: &str = "\"parent\"";

/// The most rows a table that runs across the columns can have, which is
/// about a page of them.
pub const ROWS_ACROSS: usize = 30;

/// What can run across the columns.
const CALLS: [&str; 2] = ["image", "table"];

/// What goes when `argument` does: its comma and the space after it. A
/// comment beside it stays. The last one takes the comma before it.
pub(crate) fn without(argument: &LinkedNode, is_last: bool) -> Vec<Range<usize>> {
    let Some(parent) = argument.parent() else {
        return vec![argument.range()];
    };
    let all: Vec<LinkedNode> = parent.children().collect();
    let Some(at) = all.iter().position(|n| n.range() == argument.range()) else {
        return vec![argument.range()];
    };
    let is = |n: usize, kind| all.get(n).is_some_and(|n| n.kind() == kind);
    let comma = (at + 1..all.len())
        .find(|&n| !all[n].kind().is_trivia())
        .filter(|&n| is(n, SyntaxKind::Comma));
    let mut out = vec![argument.range()];
    if let Some(comma) = comma {
        let end = comma + usize::from(is(comma + 1, SyntaxKind::Space));
        out.push(all[comma].range().start..all[end].range().end);
    } else if is_last
        && let Some(comma) = all[..at]
            .iter()
            .rposition(|n| n.kind() == SyntaxKind::Comma)
    {
        out.push(all[comma].range());
        if is(at.wrapping_sub(1), SyntaxKind::Space) {
            out.push(all[at - 1].range());
        }
    }
    out
}

/// `ranges` in order, with those that share something as one: two arguments
/// next to each other may both take the comma between them.
pub(crate) fn apart(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        match out.last_mut() {
            Some(last) if range.start < last.end => last.end = last.end.max(range.end),
            _ => out.push(range),
        }
    }
    out
}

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
                self.fits_a_page(&inner)?;
                let made = format!(
                    "figure({}, {UNCOUNTED}, placement: auto, scope: {WIDE})",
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
        let (placement, scope) = (given("placement"), given("scope"));
        let floats = placement.is_some_and(|i| value(i).1 == "auto");
        let wide = scope.is_some_and(|i| value(i).1 == WIDE);
        let mut changes: Vec<(Range<usize>, String)> = Vec::new();
        if on {
            self.fits_a_page(&inner)?;
            // `placement: auto` goes right before the scope, which tells it
            // from one that was there already.
            let mut added = Vec::new();
            match (placement.map(value), scope) {
                (Some((at, "none")), None) => {
                    changes.push((at, format!("auto, scope: {WIDE}")));
                }
                (Some((at, "none")), _) => changes.push((at, "auto".into())),
                (Some(_), Some(_)) => {}
                (Some(_), None) => added.push(format!("scope: {WIDE},")),
                (None, Some(i)) => {
                    let start = args[i].1.range().start;
                    changes.push((start..start, "placement: auto, ".into()));
                }
                (None, None) => {
                    added.extend(["placement: auto,".into(), format!("scope: {WIDE},")]);
                }
            }
            if let Some(i) = scope.filter(|_| !wide) {
                changes.push((value(i).0, WIDE.into()));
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
        } else if wide {
            let ours = floats && placement.map(|i| i + 1) == scope;
            // Those made before had no `numbering`.
            let uncounted = args.len() == 4 && &s[args[1].1.range()] == UNCOUNTED;
            if ours
                && (args.len() == 3 || uncounted)
                && args[0].1.range() == held.range()
                && scope == Some(args.len() - 1)
            {
                // The figure is there for this alone.
                text.replace_range(figure.range(), &s[held.range()]);
                return Ok(Patch::between(s, &text));
            }
            let gone = placement.filter(|_| ours).into_iter().chain(scope);
            let gone = gone.flat_map(|i| without(&args[i].1, i + 1 == args.len()));
            let gone = apart(gone.collect());
            changes.extend(gone.into_iter().map(|r| (r, String::new())));
        }
        changes.sort_by_key(|(at, _)| at.start);
        for (at, with) in changes.into_iter().rev() {
            text.replace_range(at, &with);
        }
        Ok(Patch::between(s, &text))
    }

    /// Refuses a table that may not fit on one page. Typst does not go on
    /// with a figure that floats on the next, so its last rows would be
    /// lost at the foot of the page.
    fn fits_a_page(&self, call: &LinkedNode) -> Result<(), EditError> {
        match self.rows_of(&call.range()) {
            Some(rows) if rows > ROWS_ACROSS => Err(EditError::TooLong),
            _ => Ok(()),
        }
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
        Ok(self.whole_rules(&text))
    }

    /// The patch that makes `text` of the document. A setting is replaced
    /// whole.
    pub(crate) fn whole_rules(&self, text: &str) -> Patch {
        let old = self.source();
        let mut patch = Patch::between(old, text);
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
        patch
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
    pub(crate) fn alone(&self, call: &LinkedNode) -> Result<(), EditError> {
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
        // One that floated in its column does so again.
        for floats in [
            "#figure(placement: auto, image(\"a.png\"))\n",
            "#figure(image(\"a.png\"), placement: auto)\n",
            "#figure(image(\"a.png\"))\n",
        ] {
            let wide = across(floats, true).unwrap();
            assert!(wide.contains("scope: \"parent\""), "{wide}");
            assert_eq!(across(&wide, false).unwrap(), floats);
        }
        // Where the person said it goes, it stays.
        let top = "#figure(image(\"a.png\"), placement: top)\n";
        let wide = "#figure(scope: \"parent\", image(\"a.png\"), placement: top)\n";
        assert_eq!(across(top, true).unwrap(), wide);
        assert_eq!(across(wide, false).unwrap(), top);
        for none in [
            "#figure(placement: none, scope: \"column\", image(\"a.png\"))\n",
            "#figure(placement: none, image(\"a.png\"))\n",
            "#figure(scope: \"column\", image(\"a.png\"))\n",
        ] {
            let wide = across(none, true).unwrap();
            assert_eq!(
                wide,
                "#figure(placement: auto, scope: \"parent\", image(\"a.png\"))\n"
            );
            assert_eq!(across(&wide, false).unwrap(), "#figure(image(\"a.png\"))\n");
        }
    }

    #[test]
    fn comments_beside_the_settings_stay() {
        for (wide, narrow) in [
            (
                "#figure(placement: auto, scope: \"parent\", /* near two */ image(\"a.png\"), caption: [A])\n",
                "#figure(/* near two */ image(\"a.png\"), caption: [A])\n",
            ),
            (
                "#figure(\n  placement: auto, // near two\n  scope: \"parent\" /* all */,\n  image(\"a.png\"),\n)\n",
                "#figure(\n  // near two\n   /* all */image(\"a.png\"),\n)\n",
            ),
            (
                "#figure(image(\"a.png\"), caption: [A], scope: \"parent\", placement: top)\n",
                "#figure(image(\"a.png\"), caption: [A], placement: top)\n",
            ),
            (
                "#figure(image(\"a.png\"), placement: top, scope: \"parent\")\n",
                "#figure(image(\"a.png\"), placement: top)\n",
            ),
        ] {
            assert_eq!(across(wide, false).unwrap(), narrow);
        }
    }

    #[test]
    fn a_table_longer_than_a_page_does_not_go_across() {
        let table = |rows: usize| {
            let cells = "[a], [b], ".repeat(rows);
            format!("#table(columns: 2, table.header([A], [B]), {cells})\n")
        };
        assert!(across(&table(29), true).is_ok());
        let long = table(30);
        assert_eq!(across(&long, true), Err(EditError::TooLong));
        let figure = format!("#figure({})\n", long[1..].trim_end());
        assert_eq!(across(&figure, true), Err(EditError::TooLong));
        // One that is across already can always come back.
        let wide = figure.replace("#figure(", "#figure(placement: auto, scope: \"parent\", ");
        assert_eq!(across(&wide, false).unwrap(), figure);
    }

    #[test]
    fn one_without_a_figure_gets_one() {
        let made =
            "#figure(image(\"a.png\"), numbering: none, placement: auto, scope: \"parent\")\n";
        for plain in ["#align(right, image(\"a.png\"))\n", "#image(\"a.png\")\n"] {
            assert_eq!(across(plain, true).unwrap(), made);
        }
        // And is without it again.
        assert_eq!(across(made, false).unwrap(), "#image(\"a.png\")\n");
        let table = "#table(columns: 2, [a], [b]) <t>\n";
        let wide = across(table, true).unwrap();
        assert_eq!(
            wide,
            "#figure(table(columns: 2, [a], [b]), numbering: none, placement: auto, scope: \"parent\") <t>\n"
        );
        assert_eq!(across(&wide, false).unwrap(), table);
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
        let made = "#figure(image(\"é.png\", width: 100%), numbering: none, placement: auto, scope: \"parent\")\n";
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
