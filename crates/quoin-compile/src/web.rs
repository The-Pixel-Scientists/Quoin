// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Writing a document as one web page.
//!
//! Typst writes the page. What is added here is what a screen reader needs to
//! find its way about: a title, a main landmark, a first-level heading, and
//! footnote marks whose role is on the link itself.

use typst_html::{HtmlAttr, HtmlDocument, HtmlElement, HtmlNode, HtmlTag};

use typst::World;

use crate::dom::{attr, collapse, find_title, tag, words_of};
use crate::look::Look;
use crate::web_look;

pub(crate) fn web_page(
    document: &HtmlDocument,
    look: &Look,
    world: &dyn World,
) -> Result<Vec<u8>, String> {
    let mut document = document.clone();
    arrange(document.root_mut(), look, world)?;
    let options = typst_html::HtmlOptions { pretty: true };
    typst_html::html(&document, &options)
        .map(String::into_bytes)
        .map_err(|e| {
            let all: Vec<&str> = e.iter().map(|d| d.message.as_str()).collect();
            all.join("; ")
        })
}

fn arrange(root: &mut HtmlElement, look: &Look, world: &dyn World) -> Result<(), String> {
    let up = highest_heading(root).map_or(0, |level| level - 1);
    let landmark = !any(root, &|e| {
        tag(e) == "main" || attr(e, "role") == Some("main")
    });
    let title = first_heading(root).unwrap_or_else(|| "Untitled".to_owned());
    if let Some(head) = elements(root).find(|e| tag(e) == "head")
        && find_title(head).is_none_or(|t| t.trim().is_empty())
    {
        head.children
            .retain(|c| !matches!(c, HtmlNode::Element(e) if tag(e) == "title"));
        let mut el = HtmlElement::new(HtmlTag::intern("title")?);
        el.children.push(HtmlNode::text(title, el.span));
        head.children.push(HtmlNode::Element(el));
    }
    // A page with a style of its own keeps it.
    let plain = !any(root, &|e| {
        tag(e) == "link" && attr(e, "rel") == Some("stylesheet")
            || tag(e) == "style" && !e.span.is_detached()
    });
    if plain && let Some(head) = elements(root).find(|e| tag(e) == "head") {
        let mut style = HtmlElement::new(HtmlTag::intern("style")?);
        let css = web_look::page(look, up, world);
        style.children.push(HtmlNode::text(css, style.span));
        // First, so that Typst's own rules for maths come after.
        head.children.insert(0, HtmlNode::Element(style));
    }
    let body = elements(root).find(|e| tag(e) == "body");
    let Some(body) = body else {
        return Ok(());
    };
    each(body, &mut |e| {
        raise_heading(e, up)?;
        mark_footnote(e)
    })?;
    if plain {
        scroll_tables(body)?;
    }
    if landmark {
        let mut main = HtmlElement::new(HtmlTag::intern("main")?);
        main.children = std::mem::take(&mut body.children);
        body.children.push(HtmlNode::Element(main));
    }
    Ok(())
}

/// Puts each table in a box that scrolls where the window is narrower.
fn scroll_tables(el: &mut HtmlElement) -> Result<(), String> {
    for child in el.children.make_mut() {
        let HtmlNode::Element(inside) = child else {
            continue;
        };
        if tag(inside) != "table" {
            scroll_tables(inside)?;
            continue;
        }
        let mut scrolls = HtmlElement::new(HtmlTag::intern("div")?);
        scrolls.attrs.push(HtmlAttr::intern("class")?, "wide");
        scrolls.children.push(child.clone());
        *child = HtmlNode::Element(scrolls);
    }
    Ok(())
}

fn elements(el: &mut HtmlElement) -> impl Iterator<Item = &mut HtmlElement> {
    el.children.make_mut().iter_mut().filter_map(|c| match c {
        HtmlNode::Element(e) => Some(e),
        _ => None,
    })
}

fn any(el: &HtmlElement, test: &dyn Fn(&HtmlElement) -> bool) -> bool {
    el.children.iter().any(|c| match c {
        HtmlNode::Element(e) => test(e) || any(e, test),
        _ => false,
    })
}

fn each(
    el: &mut HtmlElement,
    change: &mut dyn FnMut(&mut HtmlElement) -> Result<(), String>,
) -> Result<(), String> {
    for child in elements(el) {
        change(child)?;
        each(child, change)?;
    }
    Ok(())
}

/// A heading's level. Below `h6` Typst writes it as an attribute.
fn heading_level(el: &HtmlElement) -> Option<u32> {
    match tag(el).as_bytes() {
        [b'h', n @ b'1'..=b'6'] => Some(u32::from(n - b'0')),
        _ if attr(el, "role") == Some("heading") => {
            attr(el, "aria-level")?.parse().ok().filter(|n| *n > 0)
        }
        _ => None,
    }
}

fn highest_heading(el: &HtmlElement) -> Option<u32> {
    let below = el.children.iter().filter_map(|c| match c {
        HtmlNode::Element(e) => highest_heading(e),
        _ => None,
    });
    heading_level(el).into_iter().chain(below).min()
}

/// The words of the first heading that is not a table of contents' own, for a
/// document with no title in its settings.
fn first_heading(el: &HtmlElement) -> Option<String> {
    el.children.iter().find_map(|c| match c {
        HtmlNode::Element(e) if attr(e, "role") == Some("doc-toc") => None,
        HtmlNode::Element(e) if heading_level(e).is_some() => {
            let words = collapse(&words_of(e), true).trim().to_owned();
            (!words.is_empty()).then_some(words)
        }
        HtmlNode::Element(e) => first_heading(e),
        _ => None,
    })
}

/// Typst keeps `h1` for a title it is asked to print, so a document without
/// one starts at `h2` or lower. Every heading moves up by the same amount, so
/// that the highest is `h1` and the order is kept.
fn raise_heading(el: &mut HtmlElement, up: u32) -> Result<(), String> {
    let Some(level) = heading_level(el).filter(|_| up > 0) else {
        return Ok(());
    };
    let level = level - up;
    if attr(el, "role") == Some("heading") {
        if let Some(value) = el.attrs.get_mut(HtmlAttr::intern("aria-level")?) {
            *value = level.to_string().into();
        }
    } else {
        el.tag = HtmlTag::intern(&format!("h{level}"))?;
    }
    Ok(())
}

/// Moves the role of a footnote's mark, and of the way back to it, from the
/// raised text, where it is not allowed, to the link inside.
fn mark_footnote(el: &mut HtmlElement) -> Result<(), String> {
    let kind = attr(el, "role").filter(|r| matches!(*r, "doc-noteref" | "doc-backlink"));
    let (true, Some(kind)) = (tag(el) == "sup", kind.map(str::to_owned)) else {
        return Ok(());
    };
    let role = HtmlAttr::intern("role")?;
    let mut moved = false;
    // The link may be inside the writer's own styling, such as an underline.
    each(el, &mut |e| {
        if !moved && tag(e) == "a" {
            e.attrs.push(role, kind.as_str());
            moved = true;
        }
        Ok(())
    })?;
    if !moved {
        return Ok(());
    }
    el.attrs.0.retain(|(name, _)| *name != role);
    Ok(())
}
