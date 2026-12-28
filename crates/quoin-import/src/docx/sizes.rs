// SPDX-License-Identifier: AGPL-3.0-or-later
//! Words in a Word file that are larger or smaller than those round them
//! (#475). Word gives every run its size in points, and many a file repeats it
//! on all of them, so only one that stands out says anything.

use std::collections::HashMap;

use roxmltree::Node;

use super::styles::{Look, Role, Styles, half_points};
use crate::xml::{attr, child, elements};

/// What Quoin's own menu offers, in hundredths.
const STEPS: [u16; 6] = [65, 80, 125, 150, 200, 300];
/// Between these it is as large as the rest to the eye, or was meant to be.
const SAME: std::ops::Range<f64> = 0.88..1.15;

/// What Word gives text whose styles say nothing of its size, in points.
const UNSAID: f64 = 10.0;

/// How large `size` is among words of the size `usual`, where that shows.
pub(super) fn share(size: f64, usual: f64) -> Option<u16> {
    let share = size / usual;
    if !share.is_finite() || SAME.contains(&share) {
        return None;
    }
    // Word rounds to half a point.
    let near = |step: &&u16| (f64::from(**step) / 100.0 - share).abs() <= 0.03;
    let step = STEPS.iter().find(near).copied();
    let share = step.unwrap_or_else(|| (share * 20.0).round() as u16 * 5);
    (20..=1000).contains(&share).then_some(share)
}

/// The style of the paragraph `node`.
fn style_of<'a>(node: Node<'a, '_>, styles: &'a Styles) -> Option<&'a str> {
    let style = child(child(node, "pPr")?, "pStyle").and_then(|s| attr(s, "val"));
    style.or(styles.normal.as_deref())
}

/// Each run in `node` with how many letters it has, and its size where it
/// says one itself.
fn runs(node: Node) -> impl Iterator<Item = (Option<f64>, usize)> {
    let runs = node.descendants().filter(|n| n.tag_name().name() == "r");
    runs.filter_map(|run| {
        let words = elements(run).filter(|n| n.tag_name().name() == "t");
        let letters = words.filter_map(|n| n.text());
        let letters = letters.flat_map(str::chars).filter(|c| !c.is_whitespace());
        let many = letters.count();
        let size = child(run, "rPr").and_then(|p| child(p, "sz"));
        (many > 0).then(|| (size.and_then(half_points), many))
    })
}

/// The size of the ordinary paragraphs in `node`: the text's, unless next to
/// none of the letters have it, and then the one that the most have.
pub(super) fn usual(node: Node, styles: &Styles) -> Option<f64> {
    let text = styles.text_size().unwrap_or(UNSAID);
    let mut sizes: HashMap<u32, usize> = HashMap::new();
    let paragraphs = node.descendants().filter(|n| n.tag_name().name() == "p");
    for paragraph in paragraphs {
        let own = style_of(paragraph, styles).and_then(|s| styles.look(s).size);
        if own.is_some_and(|own| own != text) {
            continue;
        }
        for (size, many) in runs(paragraph) {
            let halves = (size.unwrap_or(text) * 2.0).round() as u32;
            *sizes.entry(halves).or_default() += many;
        }
    }
    let all: usize = sizes.values().sum();
    let as_said = sizes.get(&((text * 2.0).round() as u32));
    if as_said.is_some_and(|many| many * 50 >= all) {
        return Some(text);
    }
    let most = sizes.into_iter().max_by_key(|(size, many)| (*many, *size));
    most.map(|(size, _)| f64::from(size) / 2.0)
}

/// Whether the paragraph `node` is only the large first letter of the next.
pub(super) fn is_drop_cap(node: Node) -> bool {
    let frame = child(node, "pPr").and_then(|p| child(p, "framePr"));
    let drop = frame.and_then(|f| attr(f, "dropCap"));
    drop.is_some_and(|d| d != "none")
}

/// What the runs of the paragraph `node` are larger or smaller than, where
/// ordinary words are `usual` high. `None` where a size says nothing.
pub(super) fn round(node: Node, role: &Role, styles: &Styles, usual: Option<f64>) -> Option<f64> {
    let text = styles.text_size().unwrap_or(UNSAID);
    let style = style_of(node, styles).map(|s| styles.look(s));
    let own = style.and_then(|look: Look| look.size);
    let base = own.filter(|own| *own != text).or(usual).unwrap_or(text);
    match role {
        Role::Body | Role::Own(_) | Role::Quote => Some(base),
        // One whose words are all of a size has another look than the
        // template's, not larger words.
        _ => {
            let mut sizes = runs(node).map(|(size, _)| size.unwrap_or(base));
            let first = sizes.next()?;
            sizes.any(|s| s != first).then_some(base)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn a_share_is_one_that_shows() {
        assert_eq!(share(12.0, 11.0), None);
        assert_eq!(share(10.0, 11.0), None);
        assert_eq!(share(14.0, 11.0), Some(125));
        assert_eq!(share(7.0, 11.0), Some(65));
        assert_eq!(share(9.0, 11.0), Some(80));
        assert_eq!(share(33.0, 11.0), Some(300));
        assert_eq!(share(28.0, 12.0), Some(235));
        assert_eq!(share(12.0, 0.0), None);
    }
}
