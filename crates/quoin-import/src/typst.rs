// SPDX-License-Identifier: AGPL-3.0-or-later
//! Writes a [`Doc`] as Typst in the house subset (docs/HOUSE-SUBSET.md),
//! so the visual editor can edit everything an import brings in. The
//! settings at the top are the only code it cannot, as in any document.
//!
//! A paragraph is one line of source, however long, because that is what
//! the editor writes.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use quoin_source::{
    APPENDIX, CAPTIONS_ABOVE, CHAPTERS, CHAPTERS_RIGHT, CLAUSES, COLUMNS, Config, DATA_FILE,
    DATA_FUNCTIONS, Document, EVEN_COLUMNS, HEADING_LINES, INDEX_FILE, ITEMS, LIGHT_WORDS,
    LONG_TABLES, NextPage, STYLES_FILE, TAB, TITLE_ACROSS, TOGETHER, TOGETHER_FITS, UNNUMBERED,
    code_lines, code_words, round_blocks, unnumbered_rule, with_tabs, with_ticks,
};

use crate::model::{
    Align, Block, Captioned, Cell, Cited, Doc, Equations, Inline, Mark, Page, PageSize, Pattern,
    Picture, Reference, Space, Table, Width, plain,
};

/// The same lines as in src-tauri/starters/plain/main.typ.
const LOOKS: &str = "#show link: it => if type(it.dest) == str { underline(it) } else { it }\n#show table.cell: set align(start)\n#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }\n";

/// Code has a kind and a name of its own in Typst.
fn is_code(name: &str) -> bool {
    name.eq_ignore_ascii_case("listing")
}

/// The kind of the figures that their captions call `name`.
fn kind(name: &str) -> String {
    match is_code(name) {
        true => "raw".into(),
        false => string(&name.to_lowercase()),
    }
}

/// The whole `main.typ`.
pub fn write(doc: &Doc) -> String {
    let mut out = String::new();
    let title = doc
        .title
        .as_deref()
        .or_else(|| first_heading(&doc.blocks, true))
        .map(plain)
        .filter(|t| !t.trim().is_empty())
        .or_else(|| doc.detail.clone())
        .or_else(|| large_line(&doc.blocks))
        // The first of several numbered headings is no name for them all.
        .or_else(|| doc.name.clone().filter(|_| doc.numbered))
        .or_else(|| first_heading(&doc.blocks, false).map(plain))
        .filter(|t| !t.trim().is_empty())
        .or_else(|| doc.name.clone())
        .unwrap_or_else(|| "Untitled".into());
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let _ = write!(out, "#set document(title: {}", string(title.trim()));
    match doc.authors.as_slice() {
        [] => {}
        [one] => {
            let _ = write!(out, ", author: {}", string(one));
        }
        many => {
            let names: Vec<String> = many.iter().map(|a| string(a)).collect();
            let _ = write!(out, ", author: ({})", names.join(", "));
        }
    }
    let _ = write!(out, ")\n{}", page(&doc.page));
    let (lang, region) = language(doc.language.as_deref());
    let _ = write!(out, "#set text(lang: {}", string(&lang));
    if let Some(region) = region {
        let _ = write!(out, ", region: {}", string(&region));
    }
    if let Some(size) = doc.text_size {
        let _ = write!(out, ", size: {}pt", number(size));
    }
    if let Some(broken) = doc.hyphens.filter(|h| *h != doc.justified) {
        let _ = write!(out, ", hyphenate: {broken}");
    }
    out.push_str(")\n");
    // Links and the heading rows of tables look like what they are, as in a
    // new document of Quoin's own.
    out.push_str(LOOKS);
    out.push_str(LONG_TABLES);
    let kept = |b: &Block| matches!(b, Block::Boxed(name, _) if name == TOGETHER);
    if doc.blocks.iter().any(kept) {
        out.push_str(TOGETHER_FITS);
    }
    let columns = |b: &Block| matches!(b, Block::Boxed(name, _) if COLUMNS.contains(&&**name));
    if doc.blocks.iter().any(columns) {
        out.push_str(EVEN_COLUMNS);
    }
    if doc.dark_cells {
        out.push_str(LIGHT_WORDS);
    }
    let mut paragraphs = Vec::new();
    if let Some(ems) = doc.indent.filter(|e| (0.1..10.0).contains(e)) {
        // No more between them than between lines, which is Typst's own.
        let ems = number((ems * 10.0).round() / 10.0);
        paragraphs.push(match doc.all_indented {
            true => format!("first-line-indent: (amount: {ems}em, all: true)"),
            false => format!("first-line-indent: {ems}em"),
        });
    }
    let lines = doc.apart.ems();
    if let Some((leading, _)) = lines {
        paragraphs.push(format!("leading: {leading}"));
    }
    let between = match paragraphs.first().is_some_and(|p| p.starts_with('f')) {
        true => Some(lines.map_or("0.65em", |(leading, _)| leading)),
        false => lines.map(|(_, between)| between),
    };
    if let Some(between) = between {
        paragraphs.push(format!("spacing: {between}"));
    }
    if doc.justified {
        paragraphs.push("justify: true".into());
    }
    if !paragraphs.is_empty() {
        let _ = writeln!(out, "#set par({})", paragraphs.join(", "));
    }
    if doc.numbered {
        let pattern = doc.pattern.as_ref().map_or("1.1".into(), Pattern::typst);
        let _ = writeln!(out, "#set heading(numbering: {})", string(&pattern));
    }
    let mut without = BTreeSet::new();
    numberless(&doc.blocks, &mut without);
    for name in without {
        out.push_str(&unnumbered_rule(name));
    }
    if doc.chapters {
        out.push_str(if doc.right_hand {
            CHAPTERS_RIGHT
        } else {
            CHAPTERS
        });
    }
    if let Some(sign) = doc.bullet {
        let _ = writeln!(out, "#set list(marker: [{sign}])");
    }
    if doc.items {
        out.push_str(ITEMS);
    }
    if doc.clauses {
        let _ = writeln!(out, "#set enum(full: true, numbering: {CLAUSES})");
    }
    if doc.equations != Equations::Unnumbered {
        out.push_str("#set math.equation(numbering: \"(1)\")\n");
    }
    if doc.equations == Equations::Labelled {
        out.push_str(
            "#show math.equation.where(block: true): it => if it.numbering == none or it.has(\"label\") { it } else { counter(math.equation).update(n => n - 1); math.equation(block: true, numbering: none, it.body) }\n",
        );
    }
    if let Some(colour) = &doc.heading_colour {
        let _ = writeln!(
            out,
            "#show selector(heading).or(title): set text(fill: rgb({}))",
            string(&format!("#{colour}"))
        );
    }
    if doc.ruled {
        out.push_str(HEADING_LINES);
    }
    if doc.captions_above {
        out.push_str(CAPTIONS_ABOVE);
    }
    if doc.centred_title {
        out.push_str("#show title: set align(center)\n");
    }
    for (level, at) in &doc.heading_sides {
        let side = side(*at);
        let _ = writeln!(
            out,
            "#show heading.where(level: {level}): set align({side})"
        );
    }
    let titled = doc.title.is_some() || first_heading(&doc.blocks, true).is_some();
    if doc.page.columns > 1 && doc.page.title_across && titled {
        out.push_str(TITLE_ACROSS);
    }
    if !doc.styles.is_empty() {
        let names: Vec<&str> = doc.styles.iter().map(|s| s.name.as_str()).collect();
        let _ = writeln!(out, "\n#import \"/{STYLES_FILE}\": {}", names.join(", "));
    }
    if doc.index {
        let _ = writeln!(out, "\n#import \"/{INDEX_FILE}\": index-mark, index-list");
    }
    if doc.charts {
        let functions = DATA_FUNCTIONS.join(", ");
        let _ = writeln!(out, "\n#import \"/{DATA_FILE}\": {functions}");
    }

    if let Some(title) = &doc.title {
        let _ = write!(out, "\n#title[{}]\n", content(title));
    }
    // A title among the blocks has the names under it too.
    let (above, below) = doc.blocks.split_at(match doc.blocks.first() {
        Some(Block::Heading { level: 0, .. }) if doc.byline => 1,
        _ => 0,
    });
    if !above.is_empty() {
        let _ = write!(out, "\n{}\n", blocks(above));
    }
    if doc.byline {
        let mut by = doc.authors.join(", ");
        if let Some(date) = &doc.date {
            if !by.is_empty() {
                by.push_str(", ");
            }
            by.push_str(date);
        }
        if !by.is_empty() {
            let _ = write!(out, "\n{}\n", content(&[Inline::Text(by)]));
        }
    }
    let body = blocks(below);
    if !body.is_empty() {
        out.push('\n');
        out.push_str(&body);
        out.push('\n');
    }
    with_tabs(with_ticks(out))
}

/// The rule for the pages, as Quoin's own settings write it.
fn page(page: &Page) -> String {
    let mut out = match &page.size {
        PageSize::Named(name, flipped) => {
            let flipped = if *flipped { ", flipped: true" } else { "" };
            format!("paper: {}{flipped}", string(name))
        }
        PageSize::Custom(w, h) => format!("width: {}cm, height: {}cm", number(*w), number(*h)),
    };
    if let Some(sides) = page.margins {
        let [top, right, bottom, left] = sides.map(number);
        let _ = if page.facing && left != right && top == bottom {
            write!(
                out,
                ", margin: (inside: {left}cm, outside: {right}cm, y: {top}cm)"
            )
        } else if page.facing && left != right {
            write!(
                out,
                ", margin: (inside: {left}cm, outside: {right}cm, top: {top}cm, bottom: {bottom}cm)"
            )
        } else if top == bottom && left == right {
            write!(out, ", margin: (x: {left}cm, y: {top}cm)")
        } else {
            write!(
                out,
                ", margin: (top: {top}cm, right: {right}cm, bottom: {bottom}cm, left: {left}cm)"
            )
        };
    }
    if page.columns > 1 {
        let _ = write!(out, ", columns: {}", page.columns);
    }
    if let Some(fill) = &page.fill {
        let _ = write!(out, ", fill: rgb(\"#{}\")", fill.to_ascii_lowercase());
    }
    out = format!("#set page({out})\n");
    let rule = Document::open(&out, Config::default()).set_running(&page.running);
    if let Ok(patch) = rule {
        out.replace_range(patch.range, &patch.text);
    }
    if page.lines {
        out.push_str("#set par.line(numbering: \"1\")\n");
    }
    out
}

/// A number with no more than two decimals and no trailing noughts.
pub fn number(n: f64) -> String {
    let text = format!("{n:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The title, or the first heading that is not one.
fn first_heading(blocks: &[Block], title: bool) -> Option<&[Inline]> {
    blocks.iter().find_map(|b| match b {
        Block::Heading { level, body, .. } if (*level == 0) == title => Some(body.as_slice()),
        _ => None,
    })
}

/// The words of the first line, where it is in larger letters and only looks
/// like a title.
fn large_line(blocks: &[Block]) -> Option<String> {
    fn is_large(run: &Inline) -> bool {
        match run {
            Inline::Marked(Mark::Size(size), _) => *size >= 120,
            Inline::Marked(_, body) | Inline::Coloured(_, body) => {
                matches!(&body[..], [one] if is_large(one))
            }
            _ => false,
        }
    }
    let mut first = blocks.iter().find(|b| {
        !matches!(
            b,
            Block::Space(_) | Block::PageBreak | Block::NewPage(..) | Block::Picture(_)
        )
    })?;
    if let Block::Aligned(_, inside) = first
        && let [one] = &inside[..]
    {
        first = one;
    }
    match first {
        Block::Paragraph(runs) => match &runs[..] {
            [one] if is_large(one) => Some(plain(runs)),
            _ => None,
        },
        _ => None,
    }
}

/// The labels of the headings without a number, which `block` gives them.
fn numberless<'a>(blocks: &'a [Block], out: &mut BTreeSet<&'a str>) {
    for b in blocks {
        match b {
            Block::Heading {
                level: 1..,
                body,
                label,
                unnumbered: true,
            } if !body.is_empty() => {
                out.insert(label.as_deref().unwrap_or(UNNUMBERED));
            }
            Block::Quote(inner) | Block::Aligned(_, inner) | Block::Boxed(_, inner) => {
                numberless(inner, out)
            }
            Block::List { items, .. } => items.iter().for_each(|i| numberless(i, out)),
            Block::Terms(items) => items.iter().for_each(|(_, m)| numberless(m, out)),
            Block::Table(t) => {
                for cell in t.header.iter().chain(&t.rows).flatten() {
                    numberless(&cell.blocks, out);
                }
            }
            _ => {}
        }
    }
}

/// Typst's language and region from a tag such as `en-GB`; British English
/// when there is none, as in a new document.
pub fn language(tag: Option<&str>) -> (String, Option<String>) {
    let mut parts = tag.unwrap_or("en-GB").split(['-', '_']);
    let lang = parts.next().unwrap_or_default().to_ascii_lowercase();
    if !(2..=3).contains(&lang.len()) || !lang.bytes().all(|b| b.is_ascii_lowercase()) {
        return ("en".into(), Some("gb".into()));
    }
    // A script subtag such as `Hans` may sit before the region.
    let region = parts
        .find(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_alphabetic()))
        .map(str::to_ascii_lowercase);
    (lang, region)
}

/// A Typst string literal.
pub fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Whether Typst would refuse this.
pub fn broken(node: &typst_syntax::SyntaxNode) -> bool {
    node.kind() == typst_syntax::SyntaxKind::Error || node.children().any(broken)
}

/// Blocks with a blank line between them.
pub fn blocks(all: &[Block]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut numbered_before = false;
    let mut tight = false;
    let mut all = all.iter().peekable();
    while let Some(b) = all.next() {
        // One that passes over numbers goes on from the last, and space
        // between them would set the items of both apart.
        let goes_on = matches!(
            b,
            Block::List {
                start: Some(2..),
                loose: false,
                ..
            }
        );
        let part = match b {
            Block::List {
                start: Some(start),
                loose,
                items,
                ..
            } => list(
                Some((*start, numbered_before || *start != 1)),
                *loose,
                items,
            ),
            Block::List {
                start: None,
                loose,
                items,
                ..
            } => list(None, *loose, items),
            Block::Quote(body) if last_says_who(body).is_none() => {
                // Lines with a dash each are a list, or people talking.
                let mut after = all.clone().skip(1);
                let alone = after.next().is_none_or(|b| spoken_by(b).is_none());
                let who = all.peek().and_then(|next| spoken_by(next));
                let who = who.filter(|_| alone);
                if who.is_some() {
                    all.next();
                }
                quote(body, who.as_deref())
            }
            other => block(other),
        };
        if let Some(last) = parts.last_mut().filter(|_| goes_on && tight) {
            let _ = write!(last, "\n{part}");
        } else if !part.is_empty() {
            parts.push(part);
        } else {
            continue;
        }
        tight = matches!(
            b,
            Block::List {
                start: Some(_),
                loose: false,
                ..
            }
        );
        // Two lists with only this between them are still neighbours.
        if !matches!(b, Block::Numbers(_)) {
            numbered_before = matches!(b, Block::List { start: Some(_), .. });
        }
    }
    parts.join("\n\n")
}

fn quote(body: &[Block], who: Option<&[Inline]>) -> String {
    let who = who.map_or_else(String::new, |who| {
        format!(", attribution: [{}]", content(who))
    });
    let body = blocks(body);
    if body.contains('\n') {
        format!("#quote(block: true{who})[\n{}\n]", indent_all(&body))
    } else {
        format!("#quote(block: true{who})[{body}]")
    }
}

/// The words of a quotation and who it is from, when its last line says so.
fn last_says_who(body: &[Block]) -> Option<(&[Block], Vec<Inline>)> {
    let (last, rest) = body.split_last()?;
    let who = spoken_by(last)?;
    // Two lines with a dash are people talking.
    if spoken_by(rest.last()?).is_some() {
        return None;
    }
    Some((rest, who))
}

/// Who a quotation is from, when `b` is a short line after it that says so
/// with a dash. Typst writes the dash itself.
fn spoken_by(b: &Block) -> Option<Vec<Inline>> {
    let runs = match b {
        Block::Paragraph(runs) => runs,
        Block::Aligned(_, inner) => match &inner[..] {
            [Block::Paragraph(runs)] => runs,
            _ => return None,
        },
        _ => return None,
    };
    let words = plain(runs);
    let more = words.ends_with(['.', '?', '!', ':', ';', ',']);
    if more || words.split_whitespace().count() > 15 {
        return None;
    }
    let mut runs = runs.clone();
    without_dash(&mut runs)?;
    Some(runs)
}

/// Takes the dash off the start, if there is one with words after it.
fn without_dash(runs: &mut [Inline]) -> Option<()> {
    match runs.first_mut()? {
        Inline::Text(text) => {
            let rest = text.trim_start().strip_prefix(['—', '–', '―'])?;
            let rest = rest.trim_start_matches([' ', '\u{a0}']).to_owned();
            if rest.is_empty() && runs.len() == 1 {
                return None;
            }
            runs[0] = Inline::Text(rest);
            Some(())
        }
        Inline::Marked(_, body) => without_dash(body),
        _ => None,
    }
}

fn block(b: &Block) -> String {
    match b {
        Block::Paragraph(body) => content(body),
        Block::Heading {
            level,
            body,
            label,
            unnumbered,
        } => {
            let body = content(body);
            if body.is_empty() {
                return body;
            }
            if *level == 0 {
                let label = label
                    .as_ref()
                    .map_or_else(String::new, |l| format!(" <{l}>"));
                return format!("#title[{body}]{label}");
            }
            let marks = "=".repeat((*level).clamp(1, 6) as usize);
            let none = unnumbered.then_some(UNNUMBERED);
            match label.as_deref().or(none) {
                Some(label) => format!("{marks} {body} <{label}>"),
                None => format!("{marks} {body}"),
            }
        }
        // Lists are written by `blocks`, which knows what came before.
        Block::List { .. } => String::new(),
        Block::Numbers(counting) => format!("#set enum({counting})"),
        Block::Terms(items) => {
            let items: Vec<String> = items
                .iter()
                .map(|(term, meaning)| {
                    let term = Writer::term(term);
                    format!("/ {term}: {}", indent(&blocks(meaning)))
                })
                .collect();
            items.join("\n")
        }
        Block::Quote(body) => match last_says_who(body) {
            Some((rest, who)) => quote(rest, Some(&who)),
            None => quote(body, None),
        },
        Block::Code { language, text } => code_lines(text, language.as_deref()),
        Block::Table(t) => table(t),
        // Only a figure can say what a chart shows.
        Block::Picture(Picture {
            chart: Some(call),
            alt,
            ..
        }) => format!(
            "#figure(\n  {call},\n  numbering: none,\n  alt: {},\n)",
            string(alt)
        ),
        Block::Picture(picture) => match picture.side {
            Align::Centre => format!("#align(center, {})", image(picture)),
            Align::Right => format!("#align(right, {})", image(picture)),
            Align::Auto | Align::Left => format!("#{}", image(picture)),
        },
        Block::Figure {
            content: inside,
            caption,
            label,
            kind: named,
            across,
        } => {
            // A figure is in the middle as it is.
            let written = match &**inside {
                Block::Picture(picture) => format!("#{}", image(picture)),
                other => block(other),
            };
            let shown = match &**inside {
                Block::Picture(picture) => picture.chart.as_ref().map(|_| picture.alt.as_str()),
                _ => None,
            };
            // Inside a call the `#` in front of another call goes.
            let inside = match (&**inside, written.strip_prefix('#')) {
                (Block::Picture(_) | Block::Table(_), Some(call)) => indent(call),
                _ => format!("[{}]", indent(&written)),
            };
            let mut out = String::from("#figure(\n");
            const ACROSS: &str = "  placement: auto,\n  scope: \"parent\",\n";
            // Last where the figure is there for them alone, which is how
            // Quoin knows to take it away with them.
            let alone = *across && caption.is_none() && named.is_none() && label.is_none();
            if *across && !alone {
                out.push_str(ACROSS);
            }
            let _ = writeln!(out, "  {inside},");
            if alone {
                // Typst would count it, though it shows no number.
                out.push_str("  numbering: none,\n");
                out.push_str(ACROSS);
            }
            if let Some(caption) = caption {
                let caption = content(caption);
                let _ = writeln!(out, "  caption: [{caption}],");
            }
            if let Some(alt) = shown {
                let _ = writeln!(out, "  alt: {},", string(alt));
            }
            if let Some(name) = named {
                let _ = writeln!(out, "  kind: {},", kind(name));
                if !is_code(name) {
                    let words = content(&[Inline::Text(name.clone())]);
                    let _ = writeln!(out, "  supplement: [{words}],");
                }
            }
            out.push(')');
            if let Some(label) = label {
                let _ = write!(out, " <{label}>");
            }
            out
        }
        Block::Styled { style, body } => {
            let body = content(body);
            if body.is_empty() {
                body
            } else {
                format!("#{style}[{body}]")
            }
        }
        Block::Boxed(style, body) => match blocks(body) {
            body if body.is_empty() => body,
            body => format!("#{}[\n\n{body}\n\n]", round_blocks(style)),
        },
        Block::Aligned(align, body) => {
            if let [Block::Picture(picture)] = body.as_slice() {
                // As Quoin writes it, to be taken for a picture at a side.
                return block(&Block::Picture(Picture {
                    side: *align,
                    ..picture.clone()
                }));
            }
            let body = blocks(body);
            let side = match align {
                Align::Centre => "center",
                Align::Right => "right",
                Align::Left => "left",
                Align::Auto => return body,
            };
            if body.is_empty() {
                body
            } else if body.contains('\n') {
                format!("#align({side})[\n{}\n]", indent_all(&body))
            } else {
                format!("#align({side})[{body}]")
            }
        }
        Block::PageBreak => "#pagebreak()".into(),
        Block::ColumnBreak => "#colbreak()".into(),
        Block::NewPage(next, count) => {
            let count = count.as_ref().and_then(|c| c.write(*next).ok());
            count.unwrap_or_else(|| match next {
                NextPage::Any => "#pagebreak()".into(),
                NextPage::Odd => "#pagebreak(to: \"odd\")".into(),
                NextPage::Even => "#pagebreak(to: \"even\")".into(),
            })
        }
        Block::Turn(side) => format!("#set page(flipped: {side})"),
        Block::Outline { depth, title } => {
            let title = title
                .as_ref()
                .map(|t| format!("title: [{}]", content(&[Inline::Text(t.clone())])));
            let depth = depth.map(|d| format!("depth: {d}"));
            let said: Vec<String> = title.into_iter().chain(depth).collect();
            format!("#outline({})", said.join(", "))
        }
        Block::Captions { of, title } => {
            let kind = match of {
                Captioned::Pictures => "image".into(),
                Captioned::Tables => "table".into(),
                Captioned::Named(name) => kind(name),
            };
            let title = title.as_ref().map_or_else(
                || "none".into(),
                |t| format!("[{}]", content(&[Inline::Text(t.clone())])),
            );
            format!("#outline(title: {title}, target: figure.where(kind: {kind}))")
        }
        Block::Appendix => APPENDIX.trim_end().into(),
        Block::Index(columns) => format!("#index-list(title: none, columns: {columns})"),
        Block::Math { typst, label } => {
            let label = label
                .as_ref()
                .map_or_else(String::new, |l| format!(" <{l}>"));
            format!("$ {} ${label}", typst.trim())
        }
        Block::Bibliography {
            path,
            style,
            titled,
            full,
        } => {
            let title = if *titled { "" } else { ", title: none" };
            let full = if *full { ", full: true" } else { "" };
            format!(
                "#bibliography({}{title}, style: {}{full})",
                string(path),
                string(style)
            )
        }
        Block::Rule => "#line(length: 100%)".into(),
        Block::Space(space) => format!("#v({})", high(space)),
    }
}

/// Space down the page, as Typst has it.
fn high(space: &Space) -> String {
    let short = |n: f64| (n * 100.0).round() / 100.0;
    match space {
        // A line is one and a half times its letters.
        Space::Lines(n) => format!("{}em", f64::from(u32::try_from(*n).unwrap_or(1)) * 1.5),
        Space::High(cm) => format!("{}cm", short(*cm)),
        Space::Rest(share) => format!("{}fr", short(*share)),
    }
}

fn image(p: &Picture) -> String {
    if let Some(chart) = &p.chart {
        return chart.clone();
    }
    let mut out = format!("image({}", string(&p.path));
    let alt = p.alt.split_whitespace().collect::<Vec<_>>().join(" ");
    if !alt.is_empty() {
        let _ = write!(out, ", alt: {}", string(&alt));
    }
    match p.width {
        Some(Width::Cm(w)) => {
            let _ = write!(out, ", width: {}cm", number(w));
        }
        Some(Width::Percent(w)) => {
            let _ = write!(out, ", width: {}%", number(w));
        }
        None => {}
    }
    out.push(')');
    out
}

/// `number` is the first number, and whether it has to be written out
/// because Typst would otherwise count differently.
fn list(number: Option<(u64, bool)>, loose: bool, items: &[Vec<Block>]) -> String {
    let mut out = String::new();
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(if loose { "\n\n" } else { "\n" });
        }
        let marker = match number {
            None => "-".to_string(),
            Some((start, true)) if i == 0 => format!("{start}."),
            Some(_) => "+".to_string(),
        };
        let body = tight(item, loose);
        out.push_str(&marker);
        if !body.is_empty() {
            out.push(' ');
            out.push_str(&indent(&body));
        }
    }
    out
}

/// An item's blocks. In a list without space between its items, a nested
/// list follows the item's text on the next line.
fn tight(item: &[Block], loose: bool) -> String {
    match item {
        [first @ Block::Paragraph(_), rest @ ..]
            if !loose
                && !rest.is_empty()
                && rest.iter().all(|b| matches!(b, Block::List { .. })) =>
        {
            format!("{}\n{}", block(first), blocks(rest))
        }
        all => blocks(all),
    }
}

/// Indents every line but the first, to sit under a list marker.
fn indent(text: &str) -> String {
    let mut lines = text.lines();
    let mut out = lines.next().unwrap_or_default().to_string();
    for line in lines {
        out.push('\n');
        if !line.is_empty() {
            out.push_str("  ");
            out.push_str(line);
        }
    }
    out
}

fn indent_all(text: &str) -> String {
    format!("  {}", indent(text))
}

/// The most pictures next to each other that are taken for a row of them,
/// and not for a table with pictures in it.
const MOST_BESIDE: usize = 6;

/// A picture in a row fills its place when it is this much of it.
const FILLS: f64 = 80.0;

/// Pictures this wide together, in centimetres, fill the page's width.
const ROW_FILLS: f64 = 10.0;

fn picture_in(block: &Block) -> Option<&Picture> {
    match block {
        Block::Picture(p) => Some(p),
        Block::Figure { content, .. } => picture_in(content),
        _ => None,
    }
}

/// The cells of `t`, without the empty ones after the last where it has no
/// lines that would show them.
fn in_a_row(t: &Table) -> impl Iterator<Item = &Cell> {
    let used = |c: &Cell| !c.blocks.is_empty() || c.columns > 1 || c.rows > 1;
    let all: Vec<&Cell> = t.rows.iter().flatten().collect();
    let last = all.iter().rposition(|c| used(c)).map_or(0, |n| n + 1);
    let count = match t.lines {
        quoin_source::Lines::None if last > 0 => last,
        _ => all.len(),
    };
    all.into_iter().take(count)
}

/// Whether a table is there only to stand pictures side by side, which is
/// how Word documents do it.
pub(crate) fn is_row(t: &Table) -> bool {
    let columns = t.rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut cells = in_a_row(t);
    t.beside
        || t.header.is_empty()
            && (2..=MOST_BESIDE).contains(&columns)
            && cells.all(|c| {
                let one = matches!(&c.blocks[..], [b] if picture_in(b).is_some());
                one && c.columns == 1 && c.rows == 1
            })
}

/// Things side by side, as Quoin's editor writes them.
fn beside(t: &Table) -> String {
    let columns = t.rows.iter().map(Vec::len).max().unwrap_or(1);
    let widths = match t.widths.iter().copied().reduce(f64::max) {
        Some(most) if t.widths.len() == columns && t.widths.iter().any(|w| *w < most * 0.9) => {
            let widths = t.widths.iter().map(|w| format!("{}fr", number(*w)));
            widths.collect()
        }
        _ => vec!["1fr".to_string(); columns],
    };
    let wide = |row: &Vec<Cell>| {
        let pictures = row.iter().flat_map(|c| &c.blocks).filter_map(picture_in);
        let widths = pictures.map(|p| match p.width {
            Some(Width::Cm(w)) => w,
            _ => 0.0,
        });
        // With as much for each empty one after them.
        let shown = row.iter().take_while(|c| !c.blocks.is_empty()).count();
        let share = |n: usize| t.widths.get(..n).map_or(n as f64, |w| w.iter().sum());
        widths.sum::<f64>() * share(row.len()) / share(shown).max(f64::EPSILON)
    };
    let fill = t.rows.iter().any(|row| wide(row) >= ROW_FILLS);
    let comma = if columns == 1 { "," } else { "" };
    let mut out = format!(
        "#grid(\n  columns: ({}{comma}),\n  gutter: 1em,\n",
        widths.join(", ")
    );
    for cell in in_a_row(t) {
        let mut held = cell.blocks.clone();
        for block in &mut held {
            let mut block = block;
            while let Block::Figure { content, .. } = block {
                block = content;
            }
            if let Block::Picture(p) = block {
                p.width = p.width.filter(|w| match w {
                    Width::Cm(_) => !fill,
                    Width::Percent(w) => *w < FILLS,
                });
            }
        }
        let _ = writeln!(out, "  [{}],", indent(&blocks(&held)));
    }
    out.push(')');
    out
}

fn table(t: &Table) -> String {
    if is_row(t) {
        return beside(t);
    }
    let width = |row: &Vec<Cell>| row.iter().map(|c| c.columns).sum::<usize>();
    let columns = t
        .rows
        .iter()
        .chain(&t.header)
        .map(width)
        .chain([t.align.len(), t.widths.len()])
        .max()
        .unwrap_or(0);
    if columns == 0 {
        return String::new();
    }
    // One value in brackets is not an array without its comma.
    let comma = if columns == 1 { "," } else { "" };
    let mut out = String::from("#table(\n");
    if t.widths.len() == columns {
        let widths: Vec<String> = t
            .widths
            .iter()
            .map(|w| format!("{}fr", number(*w)))
            .collect();
        let _ = writeln!(out, "  columns: ({}{comma}),", widths.join(", "));
    } else if t.lines == quoin_source::Lines::Signing {
        // Nothing is on the lines yet that would make them long.
        let widths: Vec<_> = ["auto", "1fr"].into_iter().cycle().take(columns).collect();
        let _ = writeln!(out, "  columns: ({}{comma}),", widths.join(", "));
    } else {
        let _ = writeln!(out, "  columns: {columns},");
    }
    if t.align.iter().any(|a| *a != Align::Auto) {
        let names: Vec<&str> = (0..columns)
            .map(|i| side(t.align.get(i).copied().unwrap_or_default()))
            .collect();
        let _ = writeln!(out, "  align: ({}{comma}),", names.join(", "));
    } else if t.lines == quoin_source::Lines::Signing {
        out.push_str("  align: left + bottom,\n");
    }
    for (name, value) in [
        ("inset", t.room.typst().map(str::to_owned)),
        ("stroke", t.lines.typst().map(str::to_owned)),
        ("fill", t.shades.typst(t.colour)),
    ] {
        if let Some(value) = value {
            let _ = writeln!(out, "  {name}: {value},");
        }
    }
    let spans = t.rows.iter().chain(&t.header).flatten().any(|c| c.rows > 1);
    // Rows cut short are filled out, unless a cell from above fills them.
    let filled = |row: &Vec<Cell>| -> Vec<(bool, String)> {
        let mut cells: Vec<(bool, String)> = row.iter().map(cell).collect();
        if !spans {
            cells.resize(cells.len() + columns - width(row), (false, "[]".into()));
        }
        cells
    };
    if !t.header.is_empty() {
        let cells: Vec<(bool, String)> = t.header.iter().flat_map(filled).collect();
        if cells.iter().any(|(call, _)| *call) || t.header.len() > 1 {
            let cells: Vec<String> = cells.into_iter().map(|(_, c)| c).collect();
            let _ = writeln!(out, "  table.header({}),", cells.join(", "));
        } else {
            let cells: String = cells.into_iter().map(|(_, c)| c).collect();
            let _ = writeln!(out, "  table.header{cells},");
        }
    }
    for row in &t.rows {
        let cells: Vec<String> = filled(row).into_iter().map(|(_, c)| c).collect();
        // A row wholly covered by cells from above has none of its own.
        if !cells.is_empty() {
            let _ = writeln!(out, "  {},", cells.join(", "));
        }
    }
    out.push(')');
    out
}

fn side(align: Align) -> &'static str {
    match align {
        Align::Auto => "auto",
        Align::Left => "left",
        Align::Centre => "center",
        Align::Right => "right",
    }
}

/// A cell, and whether it is a call and not only brackets.
fn cell(c: &Cell) -> (bool, String) {
    let body = blocks(&c.blocks);
    let body = if body.contains('\n') {
        format!("[\n    {}\n  ]", indent(&indent(&body)))
    } else {
        // Only words go on their side, and not many of them.
        let words = matches!(c.blocks[..], [Block::Paragraph(_)]);
        match c.turned.filter(|_| words) {
            Some(way) => format!("[{}]", way.typst(&body)),
            None => format!("[{body}]"),
        }
    };
    let mut settings = Vec::new();
    if c.columns > 1 {
        settings.push(format!("colspan: {}", c.columns));
    }
    if c.rows > 1 {
        settings.push(format!("rowspan: {}", c.rows));
    }
    if c.align != Align::Auto {
        settings.push(format!("align: {}", side(c.align)));
    }
    let sides = ["top", "right", "bottom", "left"].iter().zip(c.lines);
    let sides: Vec<String> = sides
        .filter(|(_, on)| *on)
        .map(|(side, _)| format!("{side}: 0.5pt"))
        .collect();
    if !sides.is_empty() {
        settings.push(format!("stroke: ({})", sides.join(", ")));
    }
    if let Some([r, g, b]) = c.fill {
        settings.push(format!("fill: rgb(\"#{r:02x}{g:02x}{b:02x}\")"));
    }
    if settings.is_empty() {
        (false, body)
    } else {
        (true, format!("table.cell({}){body}", settings.join(", ")))
    }
}

/// Runs as one line of markup.
pub fn content(inlines: &[Inline]) -> String {
    let mut w = Writer::default();
    w.inlines(&tidy(inlines), None);
    w.out
}

/// The words of a link without the links in them. One of those is part of
/// the outer link, such as a picture on the web that is itself a link.
fn unlinked(inlines: &[Inline]) -> Vec<Inline> {
    let mut out = Vec::with_capacity(inlines.len());
    for inline in inlines {
        match inline {
            Inline::Link { url, body } if body.is_empty() => out.push(Inline::Text(url.clone())),
            Inline::Link { body, .. } | Inline::Jump { body, .. } => out.extend(unlinked(body)),
            Inline::Marked(mark, body) => out.push(Inline::Marked(*mark, unlinked(body))),
            Inline::Coloured(colour, body) => {
                out.push(Inline::Coloured(colour.clone(), unlinked(body)));
            }
            Inline::Styled { style, body } => out.push(Inline::Styled {
                style: style.clone(),
                body: unlinked(body),
            }),
            other => out.push(other.clone()),
        }
    }
    out
}

/// Joins runs of text, moves spaces out of marks, and takes off spaces and
/// line breaks at either end.
fn tidy(inlines: &[Inline]) -> Vec<Inline> {
    fn push(out: &mut Vec<Inline>, next: Inline) {
        // The space between two bold words is bold too.
        if let [.., Inline::Marked(m, _), Inline::Text(t)] = out.as_slice()
            && let Inline::Marked(n, _) = &next
            && m == n
            && t == " "
        {
            out.pop();
            if let Some(Inline::Marked(_, a)) = out.last_mut() {
                push(a, Inline::Text(" ".into()));
            }
        }
        match (out.last_mut(), next) {
            (_, Inline::Text(t)) if t.is_empty() => {}
            (Some(Inline::Text(a)), Inline::Tab) if a.ends_with(' ') => {
                a.truncate(a.trim_end_matches(' ').len());
                if a.is_empty() {
                    out.pop();
                }
                out.push(Inline::Tab);
            }
            // The words after a tab start where it stops.
            (Some(Inline::Tab), Inline::Text(t)) if t.starts_with(' ') => {
                push(out, Inline::Text(t.trim_start_matches(' ').into()));
            }
            (Some(Inline::Text(a)), Inline::Text(b)) => {
                a.push_str(&b);
                *a = collapse(a);
            }
            (Some(Inline::Marked(m, a)), Inline::Marked(n, b)) if *m == n => {
                for i in b {
                    push(a, i);
                }
            }
            (Some(Inline::Coloured(m, a)), Inline::Coloured(n, b)) if *m == n => {
                for i in b {
                    push(a, i);
                }
            }
            (Some(Inline::Styled { style: m, body: a }), Inline::Styled { style: n, body: b })
                if *m == n =>
            {
                for i in b {
                    push(a, i);
                }
            }
            (Some(Inline::Code(a)), Inline::Code(b)) => a.push_str(&b),
            (_, next) => out.push(next),
        }
    }
    fn walk(inlines: &[Inline], out: &mut Vec<Inline>) {
        for i in inlines {
            match i {
                Inline::Text(t) => push(out, Inline::Text(collapse(t))),
                Inline::Marked(mark, body) => {
                    let mut inner = Vec::new();
                    walk(body, &mut inner);
                    let before = take_space(&mut inner, true);
                    let after = take_space(&mut inner, false);
                    if before {
                        push(out, Inline::Text(" ".into()));
                    }
                    if !inner.is_empty() {
                        push(out, Inline::Marked(*mark, inner));
                    }
                    if after {
                        push(out, Inline::Text(" ".into()));
                    }
                }
                Inline::Coloured(colour, body) => {
                    let mut inner = Vec::new();
                    walk(body, &mut inner);
                    push(out, Inline::Coloured(colour.clone(), inner));
                }
                Inline::Styled { style, body } => {
                    let mut inner = Vec::new();
                    walk(body, &mut inner);
                    push(
                        out,
                        Inline::Styled {
                            style: style.clone(),
                            body: inner,
                        },
                    );
                }
                Inline::Code(t) if t.trim().is_empty() => push(out, Inline::Text(" ".into())),
                other => push(out, other.clone()),
            }
        }
    }
    /// Takes the space off one end; whether there was any.
    fn take_space(body: &mut Vec<Inline>, start: bool) -> bool {
        let at = if start {
            0
        } else {
            body.len().saturating_sub(1)
        };
        let Some(Inline::Text(t)) = body.get_mut(at) else {
            return false;
        };
        let trimmed = if start {
            t.trim_start_matches(' ')
        } else {
            t.trim_end_matches(' ')
        };
        if trimmed.len() == t.len() {
            return false;
        }
        *t = trimmed.to_string();
        if t.is_empty() {
            body.remove(at);
        }
        true
    }
    let mut out = Vec::new();
    walk(inlines, &mut out);
    loop {
        let spaces = take_space(&mut out, true) | take_space(&mut out, false);
        let first = matches!(out.first(), Some(Inline::LineBreak));
        if first {
            out.remove(0);
        }
        let last = matches!(out.last(), Some(Inline::LineBreak));
        if last {
            out.pop();
        }
        if !(spaces || first || last) {
            return out;
        }
    }
}

/// Runs of spaces and line ends become one space, as they do in Typst.
/// A no-break space stays.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, ' ' | '\n' | '\r' | '\t') {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

#[derive(Default)]
struct Writer {
    out: String,
    /// The last thing written was a `#` call, which goes on if a bracket or
    /// a field follows it.
    after_call: bool,
    /// Inside a term, where a colon would end it.
    term: bool,
    /// Inside a link, which can hold no other.
    link: bool,
}

impl Writer {
    fn term(inlines: &[Inline]) -> String {
        let mut w = Writer {
            term: true,
            ..Default::default()
        };
        w.inlines(&tidy(inlines), None);
        w.out
    }

    /// Markup inside brackets, in the same surroundings.
    fn inner(&self, inlines: &[Inline]) -> String {
        let mut w = Writer {
            link: self.link,
            ..Default::default()
        };
        w.inlines(inlines, None);
        w.out
    }

    /// The same for the words of a link.
    fn inner_link(&self, inlines: &[Inline]) -> String {
        let mut w = Writer {
            link: true,
            ..Default::default()
        };
        w.inlines(inlines, None);
        w.out
    }

    /// `after` is the letter that follows these runs, if text does.
    fn inlines(&mut self, inlines: &[Inline], after: Option<char>) {
        for (i, inline) in inlines.iter().enumerate() {
            let next = match inlines.get(i + 1) {
                Some(Inline::Text(t)) => t.chars().next(),
                Some(_) => None,
                None => after,
            };
            let last = i + 1 == inlines.len() && after.is_none();
            if last && matches!(inline, Inline::Name(_)) && !self.out.ends_with(' ') {
                self.after_call = false;
                self.out.push(' ');
            }
            self.inline(inline, next);
        }
    }

    fn call(&mut self, text: &str) {
        self.out.push('#');
        self.out.push_str(text);
        self.after_call = true;
    }

    fn inline(&mut self, inline: &Inline, next: Option<char>) {
        match inline {
            Inline::Text(t) => self.text(t),
            Inline::Marked(mark, body) => {
                let name = match mark {
                    Mark::Strong => "strong",
                    Mark::Emphasis => "emph",
                    Mark::Underline => "underline",
                    Mark::Strike => "strike",
                    Mark::Highlight => "highlight",
                    Mark::Superscript => "super",
                    Mark::Subscript => "sub",
                    Mark::SmallCaps => "smallcaps",
                    Mark::Colour([r, g, b]) => {
                        &format!("text(fill: rgb(\"#{r:02x}{g:02x}{b:02x}\"))")
                    }
                    Mark::Size(n) => &format!("text(size: {}em)", f64::from(*n) / 100.0),
                    Mark::Language(l) => &format!("text(lang: \"{}\")", l.code()),
                };
                let sign = match mark {
                    Mark::Strong => Some('*'),
                    Mark::Emphasis => Some('_'),
                    _ => None,
                };
                let body = self.inner(body);
                if body.is_empty() {
                    return;
                }
                // `*` and `_` between two letters are only characters.
                let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                let opens = !(letter(self.out.chars().next_back()) && letter(body.chars().next()));
                let closes = !(letter(body.chars().next_back()) && letter(next));
                // `/*` starts a comment and `*/` ends one.
                let slash = self.out.ends_with('/') || next == Some('/');
                match sign {
                    Some(sign) if !slash && opens && closes && !body.contains(sign) => {
                        self.after_call = false;
                        self.out.push(sign);
                        self.out.push_str(&body);
                        self.out.push(sign);
                    }
                    _ => self.call(&format!("{name}[{body}]")),
                }
            }
            Inline::Code(t) => {
                self.after_call = false;
                self.out.push_str(&code_words(&collapse(t)));
            }
            Inline::Math(m) => {
                self.after_call = false;
                let _ = write!(self.out, "${}$", m.trim());
            }
            Inline::DisplayMath(m) => {
                self.after_call = false;
                let _ = write!(self.out, "$ {} $", m.trim());
            }
            Inline::Link { url, body } => {
                let body = self.inner_link(&tidy(&unlinked(body)));
                if body.is_empty() || body == self.inner_link(&[Inline::Text(url.clone())]) {
                    self.call(&format!("link({})", string(url)));
                } else {
                    self.call(&format!("link({})[{body}]", string(url)));
                }
            }
            Inline::Jump { label, body, .. } => {
                let body = self.inner_link(&tidy(&unlinked(body)));
                self.call(&format!("link(<{label}>)[{body}]"));
            }
            Inline::Footnote { name, body } => {
                let body = blocks(body);
                if name.is_empty() {
                    self.call(&format!("footnote[{body}]"));
                    return;
                }
                self.call(&format!("footnote[{body}]<{name}>"));
                // The label ended the call.
                self.after_call = false;
            }
            Inline::Reference(label, how) => {
                let how = match how {
                    Reference::Full => "",
                    Reference::Number => ", supplement: none",
                    Reference::Page => ", form: \"page\"",
                };
                self.call(&format!("ref(<{label}>{how})"));
            }
            Inline::Cite { key, how, detail } => {
                let mut call = format!("cite(<{key}>");
                call.push_str(match how {
                    Cited::Plain => "",
                    Cited::Prose => ", form: \"prose\"",
                    Cited::Year => ", form: \"year\"",
                    Cited::Full => ", form: \"full\"",
                    Cited::OnlyAuthors => ", form: \"author\"",
                    Cited::OnlyYear => ", form: \"year\"",
                });
                let detail = content(detail);
                if !detail.is_empty() {
                    let _ = write!(call, ", supplement: [{detail}]");
                }
                self.call(&format!("{call})"));
            }
            Inline::Styled { style, body } => {
                let body = self.inner(body);
                if !body.is_empty() {
                    self.call(&format!("{style}[{body}]"));
                }
            }
            Inline::Coloured(colour, body) => {
                let body = self.inner(body);
                if !body.is_empty() {
                    self.call(&format!("text(fill: rgb(\"#{colour}\"))[{body}]"));
                }
            }
            Inline::Call(call) => self.call(call),
            Inline::Tab => {
                self.after_call = false;
                self.out.push_str(TAB);
            }
            Inline::Name(name) => {
                self.after_call = false;
                let _ = write!(self.out, "<{name}>");
            }
            Inline::FootnoteAgain(name) => self.call(&format!("footnote(<{name}>)")),
            Inline::Picture(p) => {
                let image = image(p);
                self.call(&format!("box({image})"));
            }
            Inline::LineBreak => {
                self.after_call = false;
                if !self.out.ends_with(' ') {
                    self.out.push(' ');
                }
                self.out.push_str("\\ ");
            }
        }
    }

    /// Text, escaped only where Typst would read it as something else, and
    /// with web addresses as links.
    fn text(&mut self, text: &str) {
        let mut rest = text;
        // A space after a line break is already there.
        if self.out.ends_with("\\ ") {
            rest = rest.trim_start_matches(' ');
        }
        // In a link an address is only its words.
        while let Some((before, url, after)) = find_url(rest).filter(|_| !self.link) {
            self.words(before);
            self.call(&format!("link({})", string(url)));
            rest = after;
        }
        self.words(rest);
    }

    fn words(&mut self, text: &str) {
        let chars: Vec<char> = text.chars().collect();
        let start = self.out.is_empty();
        for (i, &c) in chars.iter().enumerate() {
            let next = chars.get(i + 1).copied();
            let prev = if i == 0 {
                self.out.chars().next_back()
            } else {
                Some(chars[i - 1])
            };
            if i == 0 && self.after_call {
                let goes_on = match c {
                    '(' | ';' => true,
                    '.' => next.is_some_and(|n| n.is_alphabetic() || n == '_'),
                    _ => false,
                };
                if goes_on {
                    self.out.push(';');
                }
            }
            if c == '\u{a0}' {
                self.out.push('~');
                continue;
            }
            let first = start && i == 0;
            let escape = match c {
                '\\' | '*' | '_' | '`' | '$' | '#' | '[' | ']' | '<' | '@' | '~' => true,
                // At the start of a line these make headings and lists.
                '=' | '+' if first => true,
                '-' => {
                    first
                        || matches!(next, Some('-' | '?'))
                        || (next.is_some_and(char::is_numeric)
                            && !prev.is_some_and(char::is_alphanumeric))
                }
                '/' => first || matches!(next, Some('/' | '*')) || prev == Some('/'),
                '.' => {
                    (next == Some('.') && chars.get(i + 2) == Some(&'.'))
                        || (start
                            && i > 0
                            && next.is_none_or(char::is_whitespace)
                            && chars[..i].iter().all(char::is_ascii_digit))
                }
                ':' => self.term,
                _ => false,
            };
            if escape {
                self.out.push('\\');
            }
            self.out.push(c);
        }
        if !chars.is_empty() {
            self.after_call = false;
        }
    }
}

/// The first web address in `text`, with what comes before and after it.
/// Punctuation that ends a sentence is not part of an address, nor is a
/// closing bracket that was not opened in it.
fn find_url(text: &str) -> Option<(&str, &str, &str)> {
    let start = ["https://", "http://"]
        .iter()
        .filter_map(|s| text.find(s))
        .min()?;
    let mut end = start;
    let mut depth = 0i32;
    for (i, c) in text[start..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    break;
                }
            }
            c if c.is_whitespace() || matches!(c, '<' | '>' | '"' | '“' | '”' | '’' | '\u{a0}') =>
            {
                break;
            }
            _ => {}
        }
        end = start + i + c.len_utf8();
    }
    let url = text[start..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'']);
    // Only the scheme: nothing to link to.
    if url.ends_with("//") || url.len() < "http://a".len() {
        return None;
    }
    Some((&text[..start], url, &text[start + url.len()..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Inline {
        Inline::Text(s.into())
    }
    fn strong(s: &str) -> Inline {
        Inline::Marked(Mark::Strong, vec![t(s)])
    }

    #[test]
    fn text_is_escaped_only_where_typst_would_read_it_otherwise() {
        for (text, typst) in [
            ("a well-known 3-4 day, 50/50", "a well-known 3-4 day, 50/50"),
            ("- not a list", "\\- not a list"),
            ("1. not a list", "1\\. not a list"),
            ("1.5 kg", "1.5 kg"),
            ("= not a heading", "\\= not a heading"),
            ("x = 1 + 2", "x = 1 + 2"),
            ("cost -5 -- or so...", "cost \\-5 \\-- or so\\..."),
            ("a@b.com #1 $5 [x]", "a\\@b.com \\#1 \\$5 \\[x\\]"),
            ("a\u{a0}b", "a~b"),
            ("// note", "\\/\\/ note"),
        ] {
            assert_eq!(content(&[t(text)]), typst);
        }
    }

    #[test]
    fn marks_in_a_word_are_calls_and_spaces_leave_them() {
        assert_eq!(content(&[strong("a"), t(" b")]), "*a* b");
        assert_eq!(content(&[strong("a"), t("b")]), "#strong[a]b");
        assert_eq!(content(&[t("a"), strong(" b ")]), "a *b*");
        assert_eq!(content(&[strong("a"), strong("b")]), "*ab*");
        assert_eq!(
            content(&[strong("a"), t("/"), strong("b")]),
            "#strong[a]/#strong[b]"
        );
        assert_eq!(
            content(&[strong("a"), t("b"), strong("(c)")]),
            "#strong[a]b*(c)*"
        );
        let sup = Inline::Marked(Mark::Superscript, vec![t("2")]);
        assert_eq!(content(&[t("m"), sup.clone(), t("(x)")]), "m#super[2];(x)");
        assert_eq!(content(&[t("m"), sup.clone(), t(".")]), "m#super[2].");
        assert_eq!(content(&[t("m"), sup, t(".x")]), "m#super[2];.x");
    }

    #[test]
    fn a_quotation_says_who_it_is_from() {
        let p = |words: &str| Block::Paragraph(vec![t(words)]);
        let quote = Block::Quote(vec![p("Read the bar.")]);
        let from = "#quote(block: true, attribution: [Ada])[Read the bar.]";
        let aside = Block::Aligned(Align::Right, vec![p("–\u{a0}Ada")]);
        assert_eq!(blocks(&[quote.clone(), p("— Ada")]), from);
        assert_eq!(blocks(&[quote.clone(), aside]), from);
        let both = Block::Quote(vec![p("Read the bar."), p("— Ada")]);
        assert_eq!(blocks(&[both, p("— Bo")]), format!("{from}\n\n— Bo"));
        // A list, or people talking.
        let lines = [quote.clone(), p("– Bring boots"), p("– Bring rope")];
        assert_eq!(
            blocks(&lines),
            "#quote(block: true)[Read the bar.]\n\n– Bring boots\n\n– Bring rope"
        );
        // Words that someone says next, and a dash with nothing after it.
        for next in ["— And you, Ada?", "— I never said so.", "—", "Ada"] {
            let text = blocks(&[quote.clone(), p(next)]);
            assert_eq!(
                text,
                format!("#quote(block: true)[Read the bar.]\n\n{next}")
            );
        }
        assert_eq!(blocks(&[p("— Ada")]), "— Ada");
    }

    #[test]
    fn addresses_become_links() {
        assert_eq!(
            content(&[t("See https://a.org/x_(y), or not.")]),
            "See #link(\"https://a.org/x_(y)\"), or not."
        );
        assert_eq!(
            content(&[t("(https://a.org)")]),
            "(#link(\"https://a.org\"))"
        );
        assert_eq!(content(&[t("https://")]), "https:\\/\\/");
    }

    #[test]
    fn code_keeps_its_backticks() {
        assert_eq!(content(&[Inline::Code("a".into())]), "`a`");
        assert_eq!(content(&[Inline::Code("a`".into())]), "``` a` ```");
    }

    #[test]
    fn line_breaks_never_end_a_line() {
        assert_eq!(
            content(&[t("a"), Inline::LineBreak, t(" b"), Inline::LineBreak]),
            "a \\ b"
        );
    }

    #[test]
    fn language_tags() {
        assert_eq!(language(None), ("en".into(), Some("gb".into())));
        assert_eq!(
            language(Some("zh-Hans-CN")),
            ("zh".into(), Some("cn".into()))
        );
        assert_eq!(language(Some("fr")), ("fr".into(), None));
        assert_eq!(language(Some("x\"")), ("en".into(), Some("gb".into())));
    }
}
