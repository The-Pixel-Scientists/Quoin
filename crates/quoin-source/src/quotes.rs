//! Quotations set apart from the text (#198): `#quote(block: true)[..]`
//! around whole paragraphs, with who or what they are from.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::{BlockKind, Document, EditError, Patch, escape_markup, joins_call};

/// A quotation that is a block of its own.
struct Quote<'a> {
    /// The whole call, `#` included.
    call: Range<usize>,
    args: LinkedNode<'a>,
    /// What is inside the brackets.
    body: Range<usize>,
}

impl Document {
    fn quote_in(&self, block: usize) -> Option<Quote<'_>> {
        let b = self.blocks.get(block)?;
        if b.kind != BlockKind::Paragraph {
            return None;
        }
        let root = LinkedNode::new(self.syntax());
        let node = root
            .children()
            .find(|n| n.range().start == b.range.start + 1 && n.kind() == SyntaxKind::FuncCall)?;
        let mut parts = node.children();
        if parts.next()?.leaf_text() != "quote" {
            return None;
        }
        let args = parts.find(|n| n.kind() == SyntaxKind::Args)?;
        let set_apart = args.children().any(|a| {
            a.kind() == SyntaxKind::Named && {
                let text = &self.source()[a.range()];
                text.split_once(':')
                    .is_some_and(|(n, v)| n.trim() == "block" && v.trim() == "true")
            }
        });
        let body = args.children().next_back()?;
        (set_apart && body.kind() == SyntaxKind::ContentBlock).then(|| Quote {
            call: node.range().start - 1..node.range().end,
            body: body.range().start + 1..body.range().end - 1,
            args,
        })
    }

    pub(crate) fn is_quotation(&self, block: usize) -> bool {
        self.quote_in(block).is_some()
    }

    /// The words a quotation holds, and whether it does not say whose they
    /// are.
    pub(crate) fn quoted_words(&self, block: usize) -> Option<(Range<usize>, bool)> {
        let quote = self.quote_in(block)?;
        let body = &self.source()[quote.body.clone()];
        let start = quote.body.start + body.len() - body.trim_start().len();
        let words = start..start + body.trim().len();
        Some((words, self.attribution(&quote).is_none()))
    }

    /// What a paragraph that starts with a quotation says after it.
    pub(crate) fn after_quotation(&self, block: usize) -> Option<&str> {
        let quote = self.quote_in(block)?;
        let rest = &self.source()[quote.call.end..self.blocks[block].range.end];
        Some(rest.trim().trim_start_matches(';').trim_start())
    }

    /// The value of the quotation's `attribution`, and the whole argument.
    fn attribution<'a>(&self, quote: &Quote<'a>) -> Option<(LinkedNode<'a>, LinkedNode<'a>)> {
        let named = |a: &LinkedNode<'a>| {
            let name = a.children().next();
            a.kind() == SyntaxKind::Named && name.is_some_and(|n| n.leaf_text() == "attribution")
        };
        let whole = quote.args.children().find(named)?;
        Some((whole.children().next_back()?, whole))
    }

    /// Patch to set the paragraphs from block `first` to block `last` apart
    /// as one quotation, or to take that away from the one they are.
    /// Whoever it is from is then a paragraph after it. The second answer is
    /// how far the words after the start of `first` move.
    pub fn set_quotation(
        &self,
        first: usize,
        last: usize,
        on: bool,
    ) -> Result<(Patch, isize), EditError> {
        let s = self.source();
        if !on {
            let quote = self.quote_in(first).ok_or(EditError::WrongKind)?;
            let body = &s[quote.body.clone()];
            let lead = body.len() - body.trim_start().len();
            let mut text = body.trim().to_string();
            if let Some((value, _)) = self.attribution(&quote) {
                let raw = &s[value.range()];
                let inner = raw.strip_prefix('[').and_then(|r| r.strip_suffix(']'));
                let from = inner.map_or_else(|| format!("#{raw}"), |i| i.trim().to_string());
                if !from.is_empty() && from != "#none" {
                    text = format!("{text}\n\n{from}");
                }
            }
            let moved = (quote.body.start + lead - quote.call.start) as isize;
            // A semicolon that ended the call is not words.
            let end = quote.call.end + usize::from(s[quote.call.end..].starts_with(';'));
            let range = quote.call.start..end;
            return Ok((Patch { range, text }, -moved));
        }
        let blocks = self
            .blocks
            .get(first..=last)
            .ok_or(EditError::OutOfBounds)?;
        let plain = |i: usize| match self.blocks[i].kind {
            BlockKind::Paragraph => self.quote_in(i).is_none() && !self.is_page_break(i),
            BlockKind::Break => true,
            _ => false,
        };
        let ends = [&blocks[0], &blocks[blocks.len() - 1]];
        if !(first..=last).all(plain) || ends.iter().any(|b| b.kind != BlockKind::Paragraph) {
            return Err(EditError::WrongKind);
        }
        let start = ends[0].range.start;
        let end = ends[1].range.start + s[ends[1].range.clone()].trim_end().len();
        let open = "#quote(block: true)[";
        let close = if joins_call(&s[end..]) { "];" } else { "]" };
        Ok((
            Patch {
                range: start..end,
                text: format!("{open}{}{close}", &s[start..end]),
            },
            open.len() as isize,
        ))
    }

    /// Patch to start a quotation on the empty line at `at`, with where its
    /// words go.
    pub fn start_quotation(&self, at: usize) -> Result<(Patch, usize), EditError> {
        let block = self.owned_block_for(&(at..at))?;
        if block.kind != BlockKind::Break {
            return Err(EditError::WrongKind);
        }
        let open = "#quote(block: true)[";
        let patch = self.write_in_blank(block.range.clone(), at, format!("{open}]"))?;
        let caret = patch.range.start + open.len();
        Ok((patch, caret))
    }

    /// Patch to say who or what the quotation in `block` is from. No words
    /// take that away.
    pub fn set_quotation_source(&self, block: usize, words: &str) -> Result<Patch, EditError> {
        let quote = self.quote_in(block).ok_or(EditError::WrongKind)?;
        let words = words.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
        let value = format!("[{}]", escape_markup(&words));
        let s = self.source();
        Ok(match self.attribution(&quote) {
            Some((was, _)) if !words.is_empty() => Patch {
                range: was.range(),
                text: value,
            },
            // With the comma before it. `block: true` is always there too.
            Some((_, whole)) => {
                let r = whole.range();
                let before = s[..r.start].trim_end();
                if before.ends_with(',') {
                    Patch {
                        range: before.len() - 1..r.end,
                        text: String::new(),
                    }
                } else {
                    let after = s[r.end..].trim_start().trim_start_matches(',').trim_start();
                    Patch {
                        range: r.start..s.len() - after.len(),
                        text: String::new(),
                    }
                }
            }
            None if words.is_empty() => Patch {
                range: quote.call.start..quote.call.start,
                text: String::new(),
            },
            None => {
                let named = quote
                    .args
                    .children()
                    .rfind(|a| a.kind() == SyntaxKind::Named);
                let at = named.ok_or(EditError::WrongKind)?.range().end;
                Patch {
                    range: at..at,
                    text: format!(", attribution: {value}"),
                }
            }
        })
    }
}
