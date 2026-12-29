// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boxes round several blocks (#454): a table of one cell in Word, a callout
//! in Markdown, `tcolorbox` and its like in LaTeX. Each is one of the
//! document's own styles round them, as Quoin makes one.

use quoin_source::{COLUMNS, StyleLook, TOGETHER, is_dark, round_blocks};

use crate::model::{Block, Doc, Style};

/// What a box is called that has no name, and the colour behind it when the
/// file says none: those that Find anything gives one.
pub const NAME: &str = "boxed";
pub const FILL: &str = "#eef2f7";

/// A box with `fill` behind it and a line of `bar` down its side.
pub fn look(fill: Option<&str>, bar: Option<&str>) -> StyleLook {
    let hex = |c: &str| format!("#{}", c.trim_start_matches('#').to_ascii_lowercase());
    let fill = fill.map(hex).or_else(|| match bar {
        Some(_) => None,
        None => Some(FILL.into()),
    });
    // Word's own words are white there, and so are those of most others.
    let dark = fill.as_deref().is_some_and(|f| {
        let part = |at: usize| {
            f.get(at..at + 2)
                .and_then(|p| u8::from_str_radix(p, 16).ok())
        };
        let parts = [part(1), part(3), part(5)];
        matches!(parts, [Some(r), Some(g), Some(b)] if is_dark([r, g, b]))
    });
    StyleLook {
        colour: dark.then(|| "#ffffff".into()),
        fill,
        bar: bar.map(hex),
        ..StyleLook::default()
    }
}

/// Which of the five callouts that GitHub has is most like the one of
/// Quarto's or Obsidian's called `kind`.
pub fn callout(kind: &str) -> &'static str {
    match kind {
        "tip" | "hint" | "success" | "check" | "done" => "tip",
        "important" | "example" => "important",
        "warning" | "attention" | "question" | "help" | "faq" => "warning",
        "caution" | "danger" | "error" | "failure" | "fail" | "missing" | "bug" => "caution",
        _ => "note",
    }
}

/// How a callout looks: the colour behind, and that of the line.
fn callout_look(kind: &str) -> StyleLook {
    let [fill, bar] = match kind {
        "tip" => ["#eaf6ee", "#1a7f37"],
        "important" => ["#f5effb", "#7a45c4"],
        "warning" => ["#fdf5e3", "#9a6700"],
        "caution" => ["#fdeeee", "#c4302b"],
        _ => ["#eaf2fb", "#0b62c4"],
    };
    look(Some(fill), Some(bar))
}

/// Where a box stands.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// On the page itself, the only place where Quoin draws one.
    Page,
    /// There too, in columns that are for part of it.
    Columns,
    /// In a list, a quotation or another box.
    Within,
    Cell,
}

impl Doc {
    /// The name of the document's own style that looks like `look`, called
    /// `name` or something like it where it is new.
    pub fn style(&mut self, name: &str, look: StyleLook) -> String {
        if let Some(there) = self.styles.iter().find(|s| s.look == look && !s.character) {
            return there.name.clone();
        }
        let names = |n: usize| match n {
            0 => name.to_string(),
            n => format!("{name}-{}", n + 1),
        };
        let taken = |name: &String| self.styles.iter().any(|s| s.name == *name);
        let name = (0..).map(names).find(|n| !taken(n)).unwrap_or_default();
        self.styles.push(Style {
            name: name.clone(),
            character: false,
            look,
            next: None,
        });
        name
    }

    /// Leaves boxes only where Quoin draws them: on the page itself, and
    /// round what Typst takes in one. Callouts get their styles here.
    pub fn settle_boxes(&mut self) {
        let blocks = std::mem::take(&mut self.blocks);
        self.blocks = settle(blocks, Place::Page);
        named(&self.blocks, &mut self.styles);
    }

    /// Puts what is between two signs that Word files leave (see
    /// `docx::blocks`) together, to be kept on one page.
    pub fn join_kept(&mut self) {
        let mut out: Vec<Block> = Vec::new();
        let mut from = None;
        for block in std::mem::take(&mut self.blocks) {
            match block {
                Block::Boxed(name, inside) if inside.is_empty() => {
                    let inside = from.take().map(|at| out.split_off(at));
                    if name == TOGETHER {
                        out.extend(inside.unwrap_or_default());
                        from = Some(out.len());
                    } else if let Some(inside) = inside.filter(|i| !i.is_empty()) {
                        out.push(Block::Boxed(TOGETHER.into(), inside));
                    }
                }
                block => out.push(block),
            }
        }
        self.blocks = out;
    }

    /// Paragraphs in a row in a style with a colour behind or a line down the
    /// side. Word draws one box round them.
    pub fn join_boxes(&mut self) {
        let boxes = |s: &&Style| s.look.fill.is_some() || s.look.bar.is_some();
        let boxes: Vec<String> = (self.styles.iter().filter(boxes))
            .map(|s| s.name.clone())
            .collect();
        let mut out: Vec<Block> = Vec::new();
        // The style of the last of them, where that is such paragraphs and no
        // table.
        let mut open: Option<String> = None;
        for block in std::mem::take(&mut self.blocks) {
            let style = match &block {
                Block::Styled { style, .. } => Some(style),
                Block::Aligned(_, inside) => match inside.as_slice() {
                    [Block::Styled { style, .. }] => Some(style),
                    _ => None,
                },
                _ => None,
            };
            let Some(style) = style.filter(|s| boxes.contains(s)).cloned() else {
                out.push(block);
                open = None;
                continue;
            };
            let inside = unstyled(block);
            match out.last_mut() {
                Some(Block::Boxed(_, all)) if open.as_ref() == Some(&style) => all.push(inside),
                _ => {
                    out.push(Block::Boxed(style.clone(), vec![inside]));
                    open = Some(style);
                }
            }
        }
        self.blocks = out;
    }
}

/// `block` as a paragraph in no style, at the side it is at.
fn unstyled(block: Block) -> Block {
    match block {
        Block::Styled { body, .. } => Block::Paragraph(body),
        Block::Aligned(side, inside) => {
            Block::Aligned(side, inside.into_iter().map(unstyled).collect())
        }
        block => block,
    }
}

/// Whether `style` stands for one of Typst's own calls round blocks.
fn typsts(style: &str) -> bool {
    round_blocks(style) != style
}

/// Has `styles` hold that of each callout in `blocks`.
fn named(blocks: &[Block], styles: &mut Vec<Style>) {
    for block in blocks {
        let Block::Boxed(name, inside) = block else {
            continue;
        };
        if typsts(name) {
            named(inside, styles);
        } else if !styles.iter().any(|s| s.name == *name) {
            styles.push(Style {
                name: name.clone(),
                character: false,
                look: callout_look(name),
                next: None,
            });
        }
    }
}

fn settle(blocks: Vec<Block>, place: Place) -> Vec<Block> {
    let mut out = Vec::new();
    for mut block in blocks {
        match &mut block {
            Block::Quote(inside) | Block::Aligned(_, inside) => {
                *inside = settle(std::mem::take(inside), Place::Within);
            }
            Block::List { items, .. } => {
                for item in items {
                    *item = settle(std::mem::take(item), Place::Within);
                }
            }
            Block::Terms(items) => {
                for (_, meaning) in items {
                    *meaning = settle(std::mem::take(meaning), Place::Within);
                }
            }
            Block::Table(t) => {
                for cell in t.header.iter_mut().chain(&mut t.rows).flatten() {
                    cell.blocks = settle(std::mem::take(&mut cell.blocks), Place::Cell);
                }
            }
            Block::Boxed(..) => {
                if let Block::Boxed(style, inside) = block {
                    // A box can go in what is kept on one page, or in columns.
                    let within = match typsts(&style) {
                        true if COLUMNS.contains(&&*style) && place == Place::Page => {
                            Place::Columns
                        }
                        true => place,
                        false => Place::Within,
                    };
                    out.extend(one(style, settle(inside, within), place));
                }
                continue;
            }
            _ => {}
        }
        out.push(block);
    }
    out
}

/// A box round `inside`, or what is most like it where there can be none.
fn one(style: String, mut inside: Vec<Block>, place: Place) -> Vec<Block> {
    let refused = |b: &Block| {
        matches!(
            b,
            Block::PageBreak
                | Block::NewPage(..)
                | Block::Turn(_)
                | Block::Appendix
                | Block::Outline { .. }
                | Block::Captions { .. }
                | Block::Index(_)
                | Block::Bibliography { .. }
        )
    };
    let columns = COLUMNS.contains(&&*style);
    if place == Place::Cell
        || inside.is_empty()
        || inside.iter().any(refused)
        || (place == Place::Within && typsts(&style))
        || (place == Place::Columns && columns)
    {
        if columns {
            inside.retain(|b| !matches!(b, Block::ColumnBreak));
        }
        return inside;
    }
    if place == Place::Within {
        return vec![Block::Quote(inside)];
    }
    for block in &mut inside {
        // Nothing in a box runs across the columns of the page.
        if let Block::Figure { across, .. } = block {
            *across = false;
        }
    }
    match &mut inside[..] {
        [Block::Paragraph(body)] if !typsts(&style) => vec![Block::Styled {
            style,
            body: std::mem::take(body),
        }],
        _ => vec![Block::Boxed(style, inside)],
    }
}
