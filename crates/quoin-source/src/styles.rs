//! Paragraph and character styles (#17). A style is a function the
//! template declares in `paragraph-styles` or `character-styles` and that
//! takes one content block: `#note[A paragraph.]` or `#term[a word]`.
//! Choosing a style changes one call in the source and nothing else:
//! wrapping a paragraph, renaming the call, or taking the call away.

use std::ops::Range;

use serde::Serialize;
use typst_syntax::{LinkedNode, Side, SyntaxKind, ast};

use crate::title::TITLE;
use crate::{BlockKind, Document, EditError, OwnStyle, Patch, STYLES_FILE, StyleLook};

/// One style the template offers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Style {
    /// The function's name, as written in the source.
    pub name: String,
    /// The name as a person reads it: `key-point` is "Key point".
    pub label: String,
    /// How it looks, for one the document made for itself in Quoin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<StyleLook>,
}

/// The styles the template offers, in the order it declares them.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Styles {
    pub paragraph: Vec<Style>,
    pub character: Vec<Style>,
}

/// A name in the source as a person reads it: `key-point` is "Key point".
pub(crate) fn label(name: &str) -> String {
    let words = name.replace(['-', '_'], " ");
    let mut chars = words.trim().chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => name.to_string(),
    }
}

/// A call written exactly `#name[body]`.
#[derive(Debug, Clone)]
pub(crate) struct Styled {
    pub name: String,
    /// The whole call, `#` included.
    pub call: Range<usize>,
    /// The function's name.
    callee: Range<usize>,
    /// What is inside the brackets.
    pub body: Range<usize>,
    /// The body holds a paragraph break.
    breaks: bool,
    /// Of a prompt that says what a heading is to be: that heading's level.
    pub level: Option<u8>,
}

/// The `n` of `level: n`, where that is all there is in the brackets.
fn only_level(inside: &[LinkedNode]) -> Option<u8> {
    let [open, named, close] = inside else {
        return None;
    };
    if open.kind() != SyntaxKind::LeftParen || close.kind() != SyntaxKind::RightParen {
        return None;
    }
    let named = named.cast::<ast::Named>()?;
    match named.expr() {
        ast::Expr::Int(n) if named.name().as_str() == "level" => {
            u8::try_from(n.get()).ok().filter(|n| (1..=6).contains(n))
        }
        _ => None,
    }
}

/// Reads `node` as `name[body]`: an identifier and one content block, with
/// no other arguments but the level of a heading, `name(level: 1)[body]`.
pub(crate) fn styled(node: &LinkedNode, text: &str) -> Option<Styled> {
    if node.kind() != SyntaxKind::FuncCall {
        return None;
    }
    let callee = node.children().next()?;
    if callee.kind() != SyntaxKind::Ident {
        return None;
    }
    let args = node.children().find(|c| c.kind() == SyntaxKind::Args)?;
    let mut parts: Vec<LinkedNode> = args.children().collect();
    let content = parts.pop()?;
    if content.kind() != SyntaxKind::ContentBlock {
        return None;
    }
    let level = match parts.as_slice() {
        [] => None,
        inside => Some(only_level(inside)?),
    };
    let markup = content
        .children()
        .find(|c| c.kind() == SyntaxKind::Markup)?;
    let start = node.range().start;
    let call_start = if text[..start].ends_with('#') {
        start - 1
    } else {
        start
    };
    Some(Styled {
        name: text[callee.range()].to_string(),
        call: call_start..node.range().end,
        callee: callee.range(),
        body: markup.range(),
        breaks: markup.children().any(|c| c.kind() == SyntaxKind::Parbreak),
        level,
    })
}

impl Document {
    /// The styles the template declares.
    pub fn styles(&self) -> Styles {
        let own = &self.config.own_styles;
        let style = |name: &String| Style {
            name: name.clone(),
            label: label(name),
            look: (own.iter().find(|s| s.name == *name)).and_then(|s| s.look.clone()),
        };
        Styles {
            paragraph: self.config.paragraph_styles.iter().map(style).collect(),
            character: self.config.character_styles.iter().map(style).collect(),
        }
    }

    /// The styles the document made for itself, whether or not this file
    /// uses them.
    pub fn own_styles(&self) -> &[OwnStyle] {
        &self.config.own_styles
    }

    /// Takes in the document's own styles again, once their file, now
    /// `source`, has changed.
    pub fn use_own_styles(&mut self, source: &str) {
        let mut config = self.config.clone();
        let old: Vec<String> = config.own_styles.drain(..).map(|s| s.name).collect();
        for list in [&mut config.paragraph_styles, &mut config.character_styles] {
            list.retain(|n| !old.contains(n));
        }
        config.add_own_styles(source);
        *self = Document::open(self.source(), config);
    }

    /// Patch to import the style `name`, or nothing when the document did not
    /// make it for itself or the file has it. Apply it with
    /// [`Document::apply_locked`].
    pub fn import_style(&self, name: &str) -> Option<Patch> {
        (self.config.own_styles.iter()).find(|s| s.name == name)?;
        self.import_names(STYLES_FILE, &[name])
    }

    /// The call to a paragraph style or a prompt that makes up block
    /// `block`, if it is one.
    pub(crate) fn paragraph_call(&self, block: usize) -> Option<Styled> {
        let b = self.blocks.get(block)?;
        if b.kind != BlockKind::Paragraph {
            return None;
        }
        let text = self.src.text();
        // Quick to say no: this is asked of every block on every keystroke.
        if !text[b.range.clone()].starts_with('#') {
            return None;
        }
        let end = b.range.start + text[b.range.clone()].trim_end().len();
        let root = LinkedNode::new(self.src.root());
        let mut inside = root
            .children()
            .filter(|n| n.range().start >= b.range.start && n.range().end <= end)
            .filter(|n| n.kind() != SyntaxKind::Space);
        let (hash, call) = (inside.next()?, inside.next()?);
        if hash.kind() != SyntaxKind::Hash || inside.next().is_some() {
            return None;
        }
        let s = styled(&call, text)?;
        (s.call.start == b.range.start
            && s.call.end == end
            && !s.breaks
            && (self.config.prompts.contains(&s.name)
                || s.level.is_none()
                    && (self.config.paragraph_styles.contains(&s.name)
                        || s.name == TITLE && self.title_is_typsts())))
        .then_some(s)
    }

    /// The paragraph style of block `block`: the name of the style call
    /// that holds the whole paragraph, or `None` for a plain paragraph.
    pub fn paragraph_style(&self, block: usize) -> Option<String> {
        self.paragraph_call(block)
            .map(|s| s.name)
            .filter(|name| !self.config.prompts.contains(name))
    }

    /// Patch to give paragraph `block` the style `style`, or take its
    /// style away with `None`. Changes one call: wraps the paragraph in
    /// `#style[...]`, renames the call it has, or removes the call.
    pub fn set_paragraph_style(
        &self,
        block: usize,
        style: Option<&str>,
    ) -> Result<Patch, EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if b.kind != BlockKind::Paragraph {
            return Err(EditError::WrongKind);
        }
        if let Some(s) = style
            && !self.config.paragraph_styles.iter().any(|p| p == s)
        {
            return Err(EditError::UnknownStyle);
        }
        let text = self.src.text();
        Ok(match (self.paragraph_call(block), style) {
            (Some(now), Some(s)) => Patch {
                range: now.callee,
                text: s.to_string(),
            },
            (Some(now), None) => Patch {
                range: now.call,
                text: text[now.body].to_string(),
            },
            (None, Some(s)) => {
                let end = b.range.start + text[b.range.clone()].trim_end().len();
                Patch {
                    range: b.range.start..end,
                    text: format!("#{s}[{}]", &text[b.range.start..end]),
                }
            }
            (None, None) => Patch {
                range: b.range.start..b.range.start,
                text: String::new(),
            },
        })
    }

    /// Patch to give the text in `range` the character style `style`, as
    /// `#style[...]`.
    pub fn set_character_style(
        &self,
        range: Range<usize>,
        style: &str,
    ) -> Result<Patch, EditError> {
        if !self.config.character_styles.iter().any(|c| c == style) {
            return Err(EditError::UnknownStyle);
        }
        if range.is_empty() {
            return Err(EditError::OutOfBounds);
        }
        let range = self.whole_dress(range);
        self.owned_block_for(&range)?;
        let text = self.src.text();
        let inner = &text[range.clone()];
        // A bracket straight after would join the call as another
        // argument; a semicolon ends the call and is not shown.
        let end = if text[range.end..].starts_with('[') {
            ";"
        } else {
            ""
        };
        Ok(Patch {
            text: format!("#{style}[{inner}]{end}"),
            range,
        })
    }

    /// The character style call at `at`, innermost first: its name and
    /// the range of the whole call.
    pub fn character_style_at(&self, at: usize) -> Option<(String, Range<usize>)> {
        let text = self.src.text();
        let root = LinkedNode::new(self.src.root());
        let mut node = root.leaf_at(at, Side::After)?;
        loop {
            if let Some(s) = styled(&node, text)
                && s.level.is_none()
                && self.config.character_styles.contains(&s.name)
            {
                return Some((s.name, s.call));
            }
            node = node.parent()?.clone();
        }
    }

    /// Patch to take away the character style call at `at`, keeping its
    /// text.
    pub fn clear_character_style(&self, at: usize) -> Result<Patch, EditError> {
        let (_, call) = self.character_style_at(at).ok_or(EditError::WrongKind)?;
        self.owned_block_for(&call)?;
        let root = LinkedNode::new(self.src.root());
        let node = root
            .leaf_at(call.end, Side::Before)
            .and_then(|mut n| {
                loop {
                    if n.kind() == SyntaxKind::FuncCall && n.range().end == call.end {
                        break Some(n);
                    }
                    n = n.parent()?.clone();
                }
            })
            .ok_or(EditError::WrongKind)?;
        let s = styled(&node, self.src.text()).ok_or(EditError::WrongKind)?;
        Ok(Patch {
            range: s.call,
            text: self.src.text()[s.body].to_string(),
        })
    }
}
