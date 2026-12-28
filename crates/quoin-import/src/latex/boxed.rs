// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boxes round several blocks (#454), as tcolorbox, mdframed and framed make
//! them, and the environments that a document makes of those.

use std::collections::HashMap;

use super::names::COLOURS;
use super::source::settings;
use super::{Macro, Reader, Theorem, centimetres, lookup};
use crate::boxes::{NAME, look};
use crate::docx::style_name;
use crate::model::{Block, Inline, Mark};

/// The setting that carries what the document calls a box of its own. No
/// package has one like it.
const CALLED: &str = "quoin called";

/// What the document says of all its boxes, and of those that name it.
#[derive(Default)]
pub(super) struct Said {
    all: Vec<(String, String)>,
    named: HashMap<String, String>,
}

impl Said {
    /// Reads `\tcbset` or `\mdfsetup`.
    fn set(&mut self, text: &str) {
        for (key, value) in settings(text) {
            match key.strip_suffix("/.style") {
                Some(name) => {
                    self.named.insert(name.trim().into(), value);
                }
                None => self.all.push((key, value)),
            }
        }
    }

    /// The settings in `text`, with those that it names in their place, after
    /// those for all.
    fn settings(&self, text: &str) -> Vec<(String, String)> {
        let mut out = self.all.clone();
        for (key, value) in settings(text) {
            let name = if key == "style" { &value } else { &key };
            match self.named.get(name) {
                Some(more) => out.extend(settings(more)),
                None => out.push((key, value)),
            }
        }
        out
    }
}

/// The environments that put a box round what is in them.
pub(super) fn is_box(name: &str) -> bool {
    matches!(
        name,
        "tcolorbox"
            | "mdframed"
            | "framed"
            | "shaded"
            | "shaded*"
            | "snugshade"
            | "snugshade*"
            | "leftbar"
            | "oframed"
    )
}

impl Reader<'_> {
    /// The commands that say how boxes look or make new kinds.
    pub(super) fn define_box(&mut self, name: &str) -> bool {
        match name {
            "tcbset" | "tcbsetforeverylayer" | "mdfsetup" => {
                let said = self.input.group();
                self.boxes.set(&said);
            }
            "mdfdefinestyle" => {
                let called = self.input.group();
                let said = self.input.group();
                self.boxes.named.insert(called.trim().into(), said);
            }
            "newtcolorbox" | "renewtcolorbox" | "DeclareTColorBox" | "NewTColorBox" => {
                // How it counts itself.
                self.input.option();
                let called = self.input.group();
                let mut made = match name.starts_with('D') || name.starts_with('N') {
                    true => arguments(&self.input.group()),
                    false => {
                        let takes = self.input.option().and_then(|n| n.trim().parse().ok());
                        let default = self.input.option();
                        (takes.unwrap_or(0), default)
                    }
                };
                made.0 = made.0.min(9);
                let said = self.input.group();
                self.make_box("tcolorbox", called.trim(), made, &said, "", "");
            }
            "newtcbtheorem" | "renewtcbtheorem" => {
                let how = settings(&self.input.option().unwrap_or_default());
                let kind = self.input.group().trim().to_string();
                let shown = self.input.group();
                let said = self.input.group();
                let prefix = self.input.group();
                let counter = how
                    .iter()
                    .find(|(k, _)| k == "use counter from")
                    .map(|(_, from)| format!("{from}-inside"));
                let inside = format!("{kind}-inside");
                let theorem = Theorem {
                    name: shown,
                    counter,
                };
                self.theorems.insert(inside.clone(), theorem);
                let start = format!("\\begin{{{inside}}}[{{#2}}]\\label{{{}:#3}}", prefix.trim());
                let end = format!("\\end{{{inside}}}");
                let made = (3, Some(String::new()));
                let said = format!("{said},#1");
                self.make_box("tcolorbox", &kind, made, &said, &start, &end);
            }
            "newmdenv" | "renewmdenv" => {
                let said = self.input.option().unwrap_or_default();
                let called = self.input.group();
                self.make_box("mdframed", called.trim(), (0, None), &said, "", "");
            }
            "tcbuselibrary" => {
                self.input.group();
            }
            "tcblower" | "tcbline" => self.input.push("\\par "),
            "tcbsubtitle" => {
                self.input.option();
                let words = self.input.group();
                self.input.push(&format!("\\par\\textbf{{{words}}}\\par "));
            }
            _ => return false,
        }
        true
    }

    /// Makes `called` one of `package`'s boxes that takes and says so much,
    /// with `start` and `end` in it.
    fn make_box(
        &mut self,
        package: &str,
        called: &str,
        (takes, default): (usize, Option<String>),
        said: &str,
        start: &str,
        end: &str,
    ) {
        let body = format!("\\begin{{{package}}}[{CALLED}={{{called}}},{said}]{start}");
        let made = Macro {
            takes,
            default,
            body,
        };
        let end = format!("{end}\\end{{{package}}}");
        self.environments.insert(called.into(), (made, end));
    }

    /// One of the boxes that `is_box` knows, whose name has been read.
    pub(super) fn boxed_blocks(&mut self, name: &str) {
        let takes = matches!(name, "tcolorbox" | "mdframed");
        let said = takes.then(|| self.input.option()).flatten();
        let said = self.boxes.settings(&said.unwrap_or_default());
        let get = |names: &[&str]| {
            let mut from = said.iter().rev();
            from.find(|(key, _)| names.contains(&key.as_str()))
                .map(|(_, value)| value.as_str())
        };
        let colour = |names: &[&str]| get(names).and_then(|c| self.mixed(c));
        let zero = |key: &str| get(&[key]).and_then(centimetres) == Some(0.0);
        let (fill, bar) = match name {
            "leftbar" => (None, Some("000000".into())),
            "shaded" | "shaded*" | "snugshade" | "snugshade*" => {
                (self.colours.get("shadecolor").cloned(), None)
            }
            "tcolorbox" => {
                let clear = get(&["opacityback"]).is_some_and(|o| o.trim() == "0");
                let fill = colour(&["colback"]).filter(|_| !clear);
                let line = get(&["borderline west"]).and_then(|line| {
                    // `{2pt}{0pt}{red}`, whose first and last may be gone.
                    let last = line.trim().trim_end_matches('}').rsplit('{').next()?;
                    self.mixed(last.split(',').next()?)
                });
                let bare = get(&["frame hidden"]).is_some()
                    || get(&["frame empty"]).is_some()
                    || zero("boxrule") && get(&["leftrule"]).is_none();
                let line = line.or_else(|| {
                    let line = get(&["colframe"]).filter(|_| !bare)?;
                    self.mixed(line)
                });
                (fill, line)
            }
            _ => {
                let fill = colour(&["backgroundcolor"]);
                let bare = get(&["hidealllines"]) == Some("true")
                    && get(&["leftline"]) != Some("true")
                    || get(&["leftline"]) == Some("false");
                let line = get(&["linecolor"]).filter(|_| !bare);
                (fill, line.and_then(|c| self.mixed(c)))
            }
        };
        let white = |c: &String| c == "ffffff";
        let fill = fill.filter(|c| !white(c));
        let bar = bar.filter(|c| !white(c));
        let mut look = look(fill.as_deref(), bar.as_deref());
        look.indent = get(&["left skip", "leftmargin"])
            .and_then(centimetres)
            .filter(|cm| (0.1..=8.0).contains(cm));
        let title = get(&["title", "frametitle"]).map(str::to_string);
        let called = get(&[CALLED]).map_or(NAME, |c| c.strip_suffix("-box").unwrap_or(c));
        let called = style_name(called);
        let inside = self.input.environment(name);
        self.end_paragraph();
        let title = title.map(|t| self.runs(&t)).filter(|t| !t.is_empty());
        let mut blocks = self.blocks(&inside);
        if !self.body || blocks.is_empty() {
            return;
        }
        if let Some(title) = title {
            let title = Inline::Marked(Mark::Strong, title);
            blocks.insert(0, Block::Paragraph(vec![title]));
        }
        let style = self.doc.style(&called, look);
        self.out.push(Block::Boxed(style, blocks));
    }

    /// A colour as xcolor writes one, such as `blue!60!black`, which is that
    /// much blue and the rest black.
    pub(super) fn mixed(&self, said: &str) -> Option<String> {
        let mut parts = said.split('!').map(str::trim);
        let mut now = self.named(parts.next()?)?;
        while let Some(share) = parts.next().filter(|s| !s.is_empty()) {
            let share = share.parse::<f64>().ok()?.clamp(0.0, 100.0) / 100.0;
            let other = match parts.next() {
                Some(name) => self.named(name)?,
                None => [255.0; 3],
            };
            for (now, other) in now.iter_mut().zip(other) {
                *now = *now * share + other * (1.0 - share);
            }
        }
        let hex = |part: &f64| format!("{:02x}", part.round() as u8);
        Some(now.iter().map(hex).collect())
    }

    fn named(&self, name: &str) -> Option<[f64; 3]> {
        let known = match (self.colours.get(name), name) {
            (Some(own), _) => own,
            (None, "black") => "000000",
            (None, "white") => "ffffff",
            _ => lookup(COLOURS, name)?,
        };
        let n = u32::from_str_radix(known, 16).ok()?;
        let [_, r, g, b] = n.to_be_bytes();
        Some([r, g, b].map(f64::from))
    }
}

/// How many arguments `O{} m m` stands for, and what the first is when it is
/// left out.
fn arguments(said: &str) -> (usize, Option<String>) {
    let (mut takes, mut default) = (0, None);
    let mut rest = said.trim();
    while let Some(kind) = rest.chars().next() {
        rest = &rest[kind.len_utf8()..];
        match kind {
            'm' => takes += 1,
            'o' | 'O' => {
                let (given, after) = match rest.trim_start().strip_prefix('{') {
                    Some(inner) if kind == 'O' => inner.split_once('}').unwrap_or((inner, "")),
                    _ => ("", rest),
                };
                if takes == 0 {
                    default = Some(given.to_string());
                }
                takes += 1;
                rest = after;
            }
            _ => {}
        }
    }
    (takes, default)
}
