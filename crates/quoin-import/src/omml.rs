// SPDX-License-Identifier: AGPL-3.0-or-later
//! Word's equations (Office MathML) as Typst's.

use roxmltree::Node;

use crate::tex_math::{FUNCTIONS, Item, character, join};
use crate::xml::{attr, child, elements, is_on};

/// Equations nested deeper than this are cut off, so a file made to nest
/// without end cannot exhaust the stack.
const MAX_DEPTH: usize = 40;

/// The Typst for one `m:oMath`, or `None` if there is nothing in it.
pub fn convert(node: Node) -> Option<String> {
    let typst = join(&children(node, 0), false);
    if typst.is_empty() {
        return None;
    }
    if crate::typst::broken(&typst_syntax::parse_math(&typst)) {
        let words: String = node.descendants().filter_map(|n| n.text()).collect();
        return Some(crate::typst::string(words.trim()));
    }
    Some(typst)
}

fn children(node: Node, depth: usize) -> Vec<Item> {
    items(elements(node), depth)
}

fn items<'a, 'i: 'a>(nodes: impl Iterator<Item = Node<'a, 'i>>, depth: usize) -> Vec<Item> {
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    let mut out = Vec::new();
    // Some write an upright word a letter at a time.
    let mut word = String::new();
    for n in nodes {
        if let Some(letters) = upright_letters(n) {
            word.push_str(&letters);
            continue;
        }
        out.extend(upright_word(&mut word));
        out.extend(one(n, depth + 1));
    }
    out.extend(upright_word(&mut word));
    out
}

/// The letters of a run that is upright and nothing but letters.
fn upright_letters(node: Node) -> Option<String> {
    if node.tag_name().name() != "r" {
        return None;
    }
    let settings = child(node, "rPr")?;
    let upright = attr(child(settings, "sty")?, "val") == Some("p");
    if !upright || child(settings, "scr").is_some() || child(settings, "nor").is_some() {
        return None;
    }
    let text = run_text(node);
    (!text.is_empty() && text.chars().all(char::is_alphabetic)).then_some(text)
}

fn upright_word(word: &mut String) -> Option<Item> {
    let word = std::mem::take(word);
    match word.chars().count() {
        0 => None,
        _ if FUNCTIONS.contains(&word.as_str()) => Some(plain(word)),
        1 => Some(call("upright", &characters(&word))),
        _ => Some(plain(format!("op({})", crate::typst::string(&word)))),
    }
}

fn run_text(node: Node) -> String {
    elements(node)
        .filter(|n| n.tag_name().name() == "t")
        .filter_map(|n| n.text())
        .collect()
}

/// What `name` holds, or nothing when it is missing.
fn part(node: Node, name: &str, depth: usize) -> Vec<Item> {
    child(node, name).map_or_else(Vec::new, |n| children(n, depth))
}

/// A setting such as `m:chr` in the element's properties.
fn setting<'a>(node: Node<'a, '_>, properties: &str, name: &str) -> Option<&'a str> {
    child(node, properties)
        .and_then(|p| child(p, name))
        .map(|n| attr(n, "val").unwrap_or(""))
}

fn hidden(node: Node, properties: &str, name: &str) -> bool {
    child(node, properties)
        .and_then(|p| child(p, name))
        .is_some_and(is_on)
}

fn plain(text: impl Into<String>) -> Item {
    Item::Plain(text.into())
}

fn call(name: &str, body: &[Item]) -> Item {
    plain(format!("{name}({})", join(body, true)))
}

fn one(node: Node, depth: usize) -> Vec<Item> {
    let part = |name: &str| part(node, name, depth);
    match node.tag_name().name() {
        "r" => run(node),
        "f" => {
            let (above, below) = (part("num"), part("den"));
            match setting(node, "fPr", "type") {
                Some("lin") => [above, vec![character('/')], below].concat(),
                Some("noBar") => vec![plain(format!(
                    "mat(delim: #none, {}; {})",
                    join(&above, true),
                    join(&below, true)
                ))],
                _ => vec![plain(format!(
                    "frac({}, {})",
                    join(&above, true),
                    join(&below, true)
                ))],
            }
        }
        "sSup" => scripts(part("e"), Vec::new(), part("sup")),
        "sSub" => scripts(part("e"), part("sub"), Vec::new()),
        "sSubSup" => scripts(part("e"), part("sub"), part("sup")),
        "sPre" => {
            let mut out = scripts(vec![plain("\"\"")], part("sub"), part("sup"));
            out.extend(part("e"));
            out
        }
        "rad" => {
            let index = part("deg");
            vec![if index.is_empty() || hidden(node, "radPr", "degHide") {
                call("sqrt", &part("e"))
            } else {
                plain(format!(
                    "root({}, {})",
                    join(&index, true),
                    join(&part("e"), true)
                ))
            }]
        }
        "nary" => {
            let sign = setting(node, "naryPr", "chr").unwrap_or("∫");
            let sign = match sign {
                "" => "\"\"",
                "∑" => "sum",
                "∏" => "product",
                "∫" => "integral",
                s => s,
            };
            let keep = |name: &str, off: &str| {
                if hidden(node, "naryPr", off) {
                    Vec::new()
                } else {
                    part(name)
                }
            };
            let mut out = scripts(
                vec![plain(sign)],
                keep("sub", "subHide"),
                keep("sup", "supHide"),
            );
            out.extend(part("e"));
            out
        }
        "d" => fenced(node, depth),
        "func" => {
            let mut out = part("fName");
            out.extend(part("e"));
            out
        }
        "fName" => children(node, depth),
        "acc" => {
            let name = match setting(node, "accPr", "chr") {
                None | Some("\u{302}" | "^" | "ˆ") => "hat",
                Some("\u{303}" | "~" | "˜") => "tilde",
                Some("\u{304}" | "¯" | "ˉ") => "macron",
                Some("\u{305}" | "‾") => "overline",
                Some("\u{20d7}" | "→") => "arrow",
                Some("\u{307}" | "˙") => "dot",
                Some("\u{308}" | "¨") => "dot.double",
                Some("\u{301}" | "´") => "acute",
                Some("\u{300}" | "`") => "grave",
                Some("\u{306}" | "˘") => "breve",
                Some("\u{30c}" | "ˇ") => "caron",
                Some(_) => return part("e"),
            };
            vec![call(name, &part("e"))]
        }
        "bar" => {
            let top = setting(node, "barPr", "pos") == Some("top");
            vec![call(if top { "overline" } else { "underline" }, &part("e"))]
        }
        "groupChr" => match setting(node, "groupChrPr", "chr") {
            None | Some("⏟") => vec![call("underbrace", &part("e"))],
            Some("⏞") => vec![call("overbrace", &part("e"))],
            Some(_) => part("e"),
        },
        "limLow" => limits(part("e"), part("lim"), '_'),
        "limUpp" => limits(part("e"), part("lim"), '^'),
        "m" if lines_up(node) => {
            let mut out = Vec::new();
            for row in elements(node).filter(|n| n.tag_name().name() == "mr") {
                if !out.is_empty() {
                    out.push(Item::Row);
                }
                let cells = elements(row).filter(|n| n.tag_name().name() == "e");
                for (i, cell) in cells.enumerate() {
                    if i > 0 {
                        out.push(character('&'));
                    }
                    out.extend(children(cell, depth));
                }
            }
            out
        }
        "m" => vec![matrix(node, "#none", depth)],
        "eqArr" if spread(node) => before_number(node, depth),
        "eqArr" => lines(node, depth),
        // Settings, and what a change was from.
        name if name.ends_with("Pr") || matches!(name, "del" | "moveFrom") => Vec::new(),
        // Boxes, tracked insertions and anything else: what is inside.
        _ => children(node, depth),
    }
}

fn scripts(mut base: Vec<Item>, below: Vec<Item>, above: Vec<Item>) -> Vec<Item> {
    if base.is_empty() {
        base.push(plain("\"\""));
    } else if base.len() > 1
        && !matches!(
            (base.first(), base.last()),
            (Some(Item::Opening(_)), Some(Item::Closing(_)))
        )
    {
        // The script belongs to all of it.
        let whole = join(&base, true);
        base = vec![plain(format!("lr({whole})"))];
    }
    let primes = !above.is_empty() && above.iter().all(|i| matches!(i, Item::Prime(_)));
    let above = match primes {
        true => {
            base.extend(above);
            Vec::new()
        }
        false => above,
    };
    if !below.is_empty() {
        base.push(Item::Script('_', below));
    }
    if !above.is_empty() {
        base.push(Item::Script('^', above));
    }
    base
}

fn limits(base: Vec<Item>, script: Vec<Item>, sign: char) -> Vec<Item> {
    // A brace may be written as a limit of its own.
    if let [Item::Plain(mark)] = script.as_slice()
        && let Some(brace) = match (mark.as_str(), sign) {
            ("⏟", '_') => Some("underbrace"),
            ("⏞", '^') => Some("overbrace"),
            _ => None,
        }
    {
        return vec![call(brace, &base)];
    }
    // What is written on a brace belongs to it.
    if let [Item::Plain(p)] = base.as_slice()
        && let Some(open) = p.strip_suffix(')')
        && ((sign == '_' && p.starts_with("underbrace("))
            || (sign == '^' && p.starts_with("overbrace(")))
        && !script.is_empty()
    {
        return vec![plain(format!("{open}, {})", join(&script, true)))];
    }
    let own = matches!(base.as_slice(), [Item::Plain(p)]
        if FUNCTIONS.contains(&p.as_str()) || p.starts_with("underbrace") || p.starts_with("overbrace"));
    let mut out = if own {
        base
    } else {
        vec![call("limits", &base)]
    };
    if !script.is_empty() {
        out.push(Item::Script(sign, script));
    }
    out
}

/// Whether a matrix is there to line equations up: its columns lean on
/// each other in pairs, right then left.
fn lines_up(node: Node) -> bool {
    let sides: Vec<&str> = child(node, "mPr")
        .and_then(|p| child(p, "mcs"))
        .into_iter()
        .flat_map(elements)
        .filter_map(|c| child(child(c, "mcPr")?, "mcJc"))
        .filter_map(|j| attr(j, "val"))
        .collect();
    sides.len() > 1
        && sides
            .chunks(2)
            .all(|pair| matches!(pair, ["right", "left"] | ["right"]))
}

fn matrix(node: Node, delimiter: &str, depth: usize) -> Item {
    let rows = cells(node, ", ", depth).join("; ");
    plain(format!("mat(delim: {delimiter}, {rows})"))
}

/// The rows of a matrix, with `between` the cells of each.
fn cells(node: Node, between: &str, depth: usize) -> Vec<String> {
    elements(node)
        .filter(|n| n.tag_name().name() == "mr")
        .map(|row| {
            let cells: Vec<String> = elements(row)
                .filter(|n| n.tag_name().name() == "e")
                .map(|cell| join(&children(cell, depth), true))
                .collect();
            cells.join(between)
        })
        .collect()
}

/// An equation array: its lines, lined up at `&`.
fn lines(node: Node, depth: usize) -> Vec<Item> {
    let mut out = Vec::new();
    for line in elements(node).filter(|n| n.tag_name().name() == "e") {
        if !out.is_empty() {
            out.push(Item::Row);
        }
        out.extend(children(line, depth));
    }
    out
}

/// Whether this array is as wide as the line, which Word uses to keep a
/// number, written after a "#", away from its equation.
fn spread(node: Node) -> bool {
    let wide = child(node, "eqArrPr").and_then(|p| child(p, "maxDist"));
    let mut lines = elements(node).filter(|n| n.tag_name().name() == "e");
    wide.is_some_and(is_on) && lines.any(|line| number_at(line).is_some())
}

/// How many parts of a line come before the one with the "#" of its number.
/// The equation may have one of its own.
fn number_at(line: Node) -> Option<usize> {
    let mut last = None;
    let mut after = String::new();
    for (i, n) in elements(line).enumerate() {
        let run = (n.tag_name().name() == "r").then(|| run_text(n));
        if let Some((_, rest)) = run.as_deref().and_then(|t| t.rsplit_once('#')) {
            last = Some(i);
            after = rest.into();
        } else if last.is_some() && after.len() < 20 {
            after.extend(n.descendants().filter_map(|n| n.text()));
        }
    }
    let number = after.trim();
    let is_number = number.len() < 20
        && number.contains(|c: char| c.is_ascii_digit())
        && number
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "()[].-–".contains(c));
    last.filter(|_| is_number)
}

/// Whether an equation has a number at its side.
pub fn has_number(node: Node) -> bool {
    elements(node).any(|n| n.tag_name().name() == "eqArr" && spread(n))
}

/// The lines of an equation without their numbers.
fn before_number(node: Node, depth: usize) -> Vec<Item> {
    let mut out = Vec::new();
    if depth > MAX_DEPTH {
        return out;
    }
    for line in elements(node).filter(|n| n.tag_name().name() == "e") {
        if !out.is_empty() {
            out.push(Item::Row);
        }
        let Some(at) = number_at(line) else {
            out.extend(children(line, depth + 1));
            continue;
        };
        out.extend(items(elements(line).take(at), depth + 1));
        if let Some(run) = elements(line).nth(at).map(run_text)
            && let Some((before, _)) = run.rsplit_once('#')
        {
            out.extend(characters(before));
        }
    }
    out
}

/// Something in brackets, which Word keeps apart from what is in them.
fn fenced(node: Node, depth: usize) -> Vec<Item> {
    let open = setting(node, "dPr", "begChr").unwrap_or("(");
    let close = setting(node, "dPr", "endChr").unwrap_or(")");
    let parts: Vec<Node> = elements(node)
        .filter(|n| n.tag_name().name() == "e")
        .collect();
    // Brackets around only a matrix or a list of cases are its own.
    if let [only] = parts.as_slice() {
        let mut inside = elements(*only).filter(|n| n.tag_name().name() != "ctrlPr");
        if let (Some(inner), None) = (inside.next(), inside.next()) {
            let delimiter = match (open, close) {
                ("(", ")") => Some("\"(\""),
                ("[", "]") => Some("\"[\""),
                ("{", "}") => Some("\"{\""),
                ("|", "|") => Some("\"|\""),
                ("‖", "‖") => Some("\"‖\""),
                _ => None,
            };
            match inner.tag_name().name() {
                "m" if delimiter.is_some() => {
                    return vec![matrix(inner, delimiter.unwrap_or_default(), depth)];
                }
                "m" if open == "{" && close.is_empty() => {
                    let cases = cells(inner, " & ", depth).join(", ");
                    return vec![plain(format!("cases({cases})"))];
                }
                "eqArr" if open == "{" && close.is_empty() => {
                    let rows: Vec<String> = lines(inner, depth)
                        .split(|i| *i == Item::Row)
                        .map(|r| join(r, true))
                        .collect();
                    return vec![plain(format!("cases({})", rows.join(", ")))];
                }
                "f" if (open, close) == ("(", ")")
                    && setting(inner, "fPr", "type") == Some("noBar") =>
                {
                    return vec![plain(format!(
                        "binom({}, {})",
                        join(&part(inner, "num", depth), true),
                        join(&part(inner, "den", depth), true)
                    ))];
                }
                _ => {}
            }
        }
    }
    let separator = setting(node, "dPr", "sepChr").unwrap_or("|");
    let mut body = Vec::new();
    for (i, p) in parts.into_iter().enumerate() {
        if i > 0 {
            body.extend(separator.chars().next().map(character));
        }
        body.extend(children(p, depth));
    }
    let side = |s: &str| s.chars().next().map(character);
    match (side(open), side(close)) {
        (Some(o @ Item::Opening(_)), Some(c @ Item::Closing(_))) => {
            [vec![o], body, vec![c]].concat()
        }
        (o, c) => {
            let side = |i: Option<Item>| i.map(|i| join(&[i], true)).unwrap_or_default();
            let whole = [side(o), join(&body, true), side(c)];
            let whole: Vec<&str> = whole
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            vec![plain(format!("lr({})", whole.join(" ")))]
        }
    }
}

fn run(node: Node) -> Vec<Item> {
    let text = run_text(node);
    let settings = child(node, "rPr");
    let normal = settings.and_then(|p| child(p, "nor")).is_some_and(is_on);
    let set = |name: &str| {
        settings
            .and_then(|p| child(p, name))
            .and_then(|s| attr(s, "val"))
    };
    let word = text.trim();
    if normal && !word.is_empty() {
        return vec![plain(crate::typst::string(&text))];
    }
    if FUNCTIONS.contains(&word) && word.is_ascii() {
        return vec![plain(word)];
    }
    let out = characters(&text);
    if out.is_empty() {
        return out;
    }
    let letters = match set("scr") {
        Some("double-struck") => Some("bb"),
        Some("script") => Some("cal"),
        Some("fraktur") => Some("frak"),
        Some("sans-serif") => Some("sans"),
        Some("monospace") => Some("mono"),
        _ => None,
    };
    let bold = match set("sty") {
        Some("b") => Some("bold(upright("),
        Some("bi") => Some("bold("),
        _ => None,
    };
    if letters.is_none() && bold.is_none() {
        return out;
    }
    let mut inner = join(&out, true);
    if let Some(name) = letters {
        inner = format!("{name}({inner})");
    }
    if let Some(open) = bold {
        inner = format!("{open}{inner}{}", ")".repeat(open.matches('(').count()));
    }
    vec![plain(inner)]
}

/// Letters one by one, and numbers whole.
fn characters(text: &str) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    let mut number = String::new();
    let chars: Vec<char> = text.chars().map(upright).collect();
    for (i, &c) in chars.iter().enumerate() {
        let digits = |n: usize| {
            let after = chars.get(i + 1..i + 1 + n);
            after.is_some_and(|d| d.iter().all(char::is_ascii_digit))
        };
        // 1,000 is one number, and so is 0.5.
        let thousand = c == ',' && digits(3) && !chars.get(i + 4).is_some_and(char::is_ascii_digit);
        let inside = !number.is_empty() && ((c == '.' && digits(1)) || thousand);
        if c.is_ascii_digit() || inside {
            number.push(c);
            continue;
        }
        if !number.is_empty() {
            out.push(whole(std::mem::take(&mut number)));
        }
        match c {
            '\u{2003}' => out.push(plain("quad")),
            c if c.is_whitespace() || c.is_control() => {}
            // Marks Word adds for itself: invisible times and the like.
            '\u{2061}'..='\u{2064}' | '\u{200b}' => {}
            '−' => out.push(plain("-")),
            '′' => out.push(Item::Prime(1)),
            '″' => out.push(Item::Prime(2)),
            c => out.push(character(c)),
        }
    }
    if !number.is_empty() {
        out.push(whole(number));
    }
    out
}

/// A comma would split a number, so one that has them is quoted.
fn whole(number: String) -> Item {
    if number.contains(',') {
        plain(crate::typst::string(&number))
    } else {
        plain(number)
    }
}

/// Unicode's slanted letters as plain ones, which Typst slants itself.
fn upright(c: char) -> char {
    let letter = |base: u32, first: char| char::from_u32(first as u32 + (c as u32 - base));
    match c {
        '\u{210e}' => 'h',
        '\u{1d434}'..='\u{1d44d}' => letter(0x1d434, 'A').unwrap_or(c),
        '\u{1d44e}'..='\u{1d467}' => letter(0x1d44e, 'a').unwrap_or(c),
        '\u{1d6e2}'..='\u{1d6fa}' => letter(0x1d6e2, 'Α').unwrap_or(c),
        '\u{1d6fc}'..='\u{1d714}' => letter(0x1d6fc, 'α').unwrap_or(c),
        c => c,
    }
}
