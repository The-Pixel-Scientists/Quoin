// SPDX-License-Identifier: AGPL-3.0-or-later
//! Maths in a LaTeX file, from Typst's MathML, and the signs that LaTeX has
//! names for. It is written as people write it, so that it can be edited, and
//! in names rather than Unicode, so that pdfLaTeX takes it too.

use typst_html::{HtmlElement, HtmlNode};

use crate::dom::{attr, contains, tag, text_of};
use crate::latex::escape;

/// `el`, MathML as Typst writes it, as LaTeX maths.
pub(crate) fn math(el: &HtmlElement) -> String {
    let parts = parts(el);
    // Maths of its own is an only thing, and needs no brackets.
    parts.join(" ").trim().to_owned()
}

fn elements(el: &HtmlElement) -> Vec<&HtmlElement> {
    let found = el.children.iter().filter_map(|c| match c {
        HtmlNode::Element(e) => Some(e),
        _ => None,
    });
    found.collect()
}

/// What `el` holds, with brackets that stand alone as they would in the text.
fn parts(el: &HtmlElement) -> Vec<String> {
    let mut out = Vec::new();
    for child in &el.children {
        match child {
            HtmlNode::Element(e) => out.push(one(e)),
            HtmlNode::Text(t, _) if !t.trim().is_empty() => out.push(signs(t)),
            _ => {}
        }
    }
    out.retain(|p| !p.is_empty());
    out
}

/// `el` as a thing of its own.
fn one(el: &HtmlElement) -> String {
    let inside = elements(el);
    let arg = |i: usize| inside.get(i).map(|e| one(e)).unwrap_or_default();
    // What a script stands at. LaTeX takes one sign, or one in brackets.
    let base = |i: usize| match inside.get(i) {
        Some(e) if tag(e) == "mrow" && elements(e).len() > 1 && !is_fenced(e) => {
            format!("{{{}}}", one(e))
        }
        Some(e) if is_script(e) => format!("{{{}}}", one(e)),
        Some(e) => one(e),
        None => "{}".into(),
    };
    match tag(el).as_str() {
        "mi" | "mn" => letters(
            text_of(el).trim(),
            attr(el, "mathvariant") == Some("normal"),
        ),
        "mo" => operator(text_of(el).trim()),
        "mtext" | "ms" => words(&text_of(el)),
        "mspace" => space(el).into(),
        "mfrac" if attr(el, "linethickness") == Some("0") => {
            format!("\\genfrac{{}}{{}}{{0pt}}{{}}{{{}}}{{{}}}", arg(0), arg(1))
        }
        "mfrac" => format!("\\frac{{{}}}{{{}}}", arg(0), arg(1)),
        "msqrt" => format!("\\sqrt{{{}}}", math(el)),
        "mroot" => format!("\\sqrt[{}]{{{}}}", arg(1), arg(0)),
        "msup" if arg(1).replace("\\prime", "").trim().is_empty() => {
            format!(
                "{}{}",
                base(0),
                "'".repeat(arg(1).matches("\\prime").count())
            )
        }
        "msup" => format!("{}^{}", base(0), script(&arg(1))),
        "msub" => format!("{}_{}", base(0), script(&arg(1))),
        "msubsup" => format!("{}_{}^{}", base(0), script(&arg(1)), script(&arg(2))),
        "munder" => match inside.get(1).and_then(|e| mark(e, inside[0])) {
            Some(mark) => format!("\\{mark}{{{}}}", arg(0)),
            None if takes_limits(el) => format!("{}_{}", limits(inside[0]), script(&arg(1))),
            None => format!("\\underset{{{}}}{{{}}}", arg(1), arg(0)),
        },
        "mover" => match inside.get(1).and_then(|e| mark(e, inside[0])) {
            Some(mark) => format!("\\{mark}{{{}}}", arg(0)),
            None if takes_limits(el) => format!("{}^{}", limits(inside[0]), script(&arg(1))),
            None => format!("\\overset{{{}}}{{{}}}", arg(1), arg(0)),
        },
        "munderover" if takes_limits(el) => format!(
            "{}_{}^{}",
            limits(inside[0]),
            script(&arg(1)),
            script(&arg(2))
        ),
        "munderover" => format!(
            "\\underset{{{}}}{{\\overset{{{}}}{{{}}}}}",
            arg(1),
            arg(2),
            arg(0)
        ),
        "mtable" => {
            let class = attr(el, "class").unwrap_or_default();
            table(
                el,
                if class.contains("aligned") {
                    "aligned"
                } else if class.contains("multiline") {
                    "gathered"
                } else {
                    "matrix"
                },
            )
        }
        "annotation" | "annotation-xml" => String::new(),
        "semantics" => arg(0),
        "mrow" => row(el),
        _ => math(el),
    }
}

/// A row of things, which are often in brackets.
fn row(el: &HtmlElement) -> String {
    let inside = elements(el);
    let fence = |e: &HtmlElement| {
        let sign = text_of(e);
        (tag(e) == "mo").then(|| sign.trim().to_owned())
    };
    let ends = |i: usize| inside.get(i).and_then(|e| fence(e)).unwrap_or_default();
    if let [_, table_el, rest @ ..] = &inside[..]
        && tag(table_el) == "mtable"
        && rest.len() < 2
    {
        let cases = attr(table_el, "class").is_some_and(|c| c.contains("cases"));
        let env = match (ends(0).as_str(), ends(2).as_str()) {
            ("{", "") if cases => "cases",
            ("(", ")") => "pmatrix",
            ("[", "]") => "bmatrix",
            ("{", "}") => "Bmatrix",
            ("|", "|") => "vmatrix",
            ("‖", "‖") => "Vmatrix",
            _ => "",
        };
        if !env.is_empty() {
            return table(table_el, env);
        }
    }
    if let [_, frac, _] = &inside[..]
        && tag(frac) == "mfrac"
        && attr(frac, "linethickness") == Some("0")
        && (ends(0).as_str(), ends(2).as_str()) == ("(", ")")
    {
        let two = elements(frac);
        let arg = |i: usize| two.get(i).map(|e| one(e)).unwrap_or_default();
        return format!("\\binom{{{}}}{{{}}}", arg(0), arg(1));
    }
    let tall = ["mfrac", "mtable", "munder", "mover", "munderover", "msqrt"];
    if !is_fenced(el) || !tall.iter().any(|name| contains(el, name)) {
        return math(el);
    }
    // Brackets as tall as what is in them.
    let mut out = Vec::new();
    for (i, part) in inside.iter().enumerate() {
        let sign = match i {
            0 => "\\left",
            i if i + 1 == inside.len() && fence(part).is_some() => "\\right",
            _ => "",
        };
        out.push(format!("{sign}{}", one(part)));
    }
    if fence(inside[inside.len() - 1]).is_none() {
        out.push("\\right.".into());
    }
    out.join(" ")
}

/// Whether the row `el` starts with a bracket.
fn is_fenced(el: &HtmlElement) -> bool {
    let inside = elements(el);
    let open = inside.first().filter(|e| tag(e) == "mo");
    tag(el) == "mrow"
        && inside.len() > 2
        && open.is_some_and(|e| {
            let sign = text_of(e);
            matches!(
                sign.trim(),
                "(" | "[" | "{" | "|" | "‖" | "⌊" | "⌈" | "⟨" | "⟦"
            )
        })
}

fn is_script(el: &HtmlElement) -> bool {
    matches!(tag(el).as_str(), "msup" | "msub" | "msubsup")
}

/// What goes up or down: one sign as it is, more in brackets.
fn script(tex: &str) -> String {
    let name = |t: &str| t.chars().all(|c| c.is_ascii_alphabetic());
    let one = tex.chars().count() == 1 || tex.strip_prefix('\\').is_some_and(name);
    if one {
        tex.to_owned()
    } else {
        format!("{{{tex}}}")
    }
}

fn table(el: &HtmlElement, env: &str) -> String {
    let rows: Vec<String> = elements(el)
        .iter()
        .map(|row| {
            let cells: Vec<String> = elements(row).iter().map(|cell| math(cell)).collect();
            let row = cells.join(" & ");
            // LaTeX would take one here to be about the line.
            match row.trim_start().starts_with('[') {
                true => format!("{{}}{row}"),
                false => row,
            }
        })
        .collect();
    format!("\\begin{{{env}}} {} \\end{{{env}}}", rows.join(" \\\\ "))
}

fn space(el: &HtmlElement) -> &'static str {
    let wide = attr(el, "width")
        .and_then(|w| w.trim_end_matches("em").parse::<f64>().ok())
        .unwrap_or(0.0);
    match wide {
        w if w >= 1.9 => "\\qquad",
        w if w >= 0.9 => "\\quad",
        w if w >= 0.25 => "\\;",
        w if w >= 0.2 => "\\:",
        w if w > 0.0 => "\\,",
        w if w < 0.0 => "\\!",
        _ => "",
    }
}

/// Whether what is over or under the first thing in `el` stands where the
/// limits of a sum do.
fn takes_limits(el: &HtmlElement) -> bool {
    let Some(first) = elements(el).first().copied() else {
        return false;
    };
    let sign = text_of(first);
    let sign = sign.trim();
    // A brace over or under some of it has words at its own.
    let braced = matches!(tag(first).as_str(), "munder" | "mover")
        && (elements(first).get(1)).is_some_and(|m| matches!(text_of(m).trim(), "⏞" | "⏟"));
    braced
        || tag(first) == "mo"
            && (sign.chars().all(char::is_alphabetic) || "∑∏∐∫∬∭∮⋃⋂⨁⨂⋁⋀⨀⨄⨆".contains(sign))
}

/// The operator `el` with room for limits.
fn limits(el: &HtmlElement) -> String {
    let tex = one(el);
    match tex.strip_prefix("\\operatorname{") {
        Some(rest) => format!("\\operatorname*{{{rest}"),
        None => tex,
    }
}

/// The command for the mark `el` over or under `base`.
fn mark(el: &HtmlElement, base: &HtmlElement) -> Option<&'static str> {
    if tag(el) != "mo" {
        return None;
    }
    let sign = text_of(el);
    let mut signs = sign.trim().chars();
    let (sign, None) = (signs.next()?, signs.next()) else {
        return None;
    };
    // Over more than a letter, the mark is as wide as all of it.
    let wide = text_of(base).trim().chars().count() > 1;
    Some(match (sign, wide) {
        ('\u{302}' | '^', false) => "hat",
        ('\u{302}' | '^', true) => "widehat",
        ('\u{303}' | '~', false) => "tilde",
        ('\u{303}' | '~', true) => "widetilde",
        ('\u{304}' | '¯', false) => "bar",
        ('\u{304}' | '¯', true) | ('\u{305}' | '‾', _) => "overline",
        ('\u{332}', _) => "underline",
        ('\u{20d7}' | '→', false) => "vec",
        ('\u{20d7}' | '→', true) => "overrightarrow",
        ('\u{20d6}' | '←', _) => "overleftarrow",
        ('\u{307}', _) => "dot",
        ('\u{308}', _) => "ddot",
        ('\u{20db}', _) => "dddot",
        ('\u{301}', _) => "acute",
        ('\u{300}', _) => "grave",
        ('\u{306}', _) => "breve",
        ('\u{30c}', _) => "check",
        ('\u{30a}', _) => "mathring",
        ('⏞', _) => "overbrace",
        ('⏟', _) => "underbrace",
        _ => return None,
    })
}

fn operator(sign: &str) -> String {
    match sign {
        "min" | "max" | "sup" | "inf" | "lim" | "sin" | "cos" | "tan" | "cot" | "sec" | "csc"
        | "sinh" | "cosh" | "tanh" | "coth" | "arcsin" | "arccos" | "arctan" | "log" | "ln"
        | "lg" | "exp" | "det" | "dim" | "ker" | "hom" | "deg" | "gcd" | "arg" | "Pr" => {
            format!("\\{sign}")
        }
        s if s.chars().count() > 1 && s.chars().all(|c| c.is_alphabetic() || c == ' ') => {
            format!("\\operatorname{{{s}}}")
        }
        // The d of an integral.
        s if s.chars().count() == 1 && s.chars().all(|c| c.is_ascii_alphabetic()) => {
            format!("\\mathrm{{{s}}}")
        }
        // As brackets and in sets, where the space is that of no relation.
        "‖" => "\\|".into(),
        s => signs(s),
    }
}

/// How a letter is written: the command for it, or none for the way that
/// maths has it.
type Face = Option<&'static str>;

/// The letters or digits `text`. One that is `upright` is so on purpose.
fn letters(text: &str, upright: bool) -> String {
    let mut out: Vec<(Face, String)> = Vec::new();
    let long = text.chars().count() > 1;
    for c in text
        .chars()
        .filter(|c| !('\u{fe00}'..='\u{fe0f}').contains(c))
    {
        let (mut face, letter) = plain(c);
        if letter == c && c.is_alphabetic() && (upright || long) && sign(c).is_none() {
            face = Some("mathrm");
        }
        let tex = sign(letter).map_or_else(|| escape_in_maths(letter), |s| format!("\\{s}"));
        match out.last_mut().filter(|(last, _)| *last == face) {
            Some((_, words)) => {
                push(words, &tex);
            }
            None => out.push((face, tex)),
        }
    }
    let each = out.into_iter().map(|(face, words)| match face {
        // Bold letters that lean, and all in Greek.
        Some(face) if face != "mathrm" && words.contains('\\') => {
            format!("\\boldsymbol{{{words}}}")
        }
        Some(face) => format!("\\{face}{{{words}}}"),
        None => words,
    });
    each.collect::<Vec<_>>().join(" ")
}

/// Text among maths.
fn words(text: &str) -> String {
    if text.chars().any(|c| plain(c).1 != c) {
        return letters(text.trim(), false);
    }
    format!("\\text{{{}}}", escape(text))
}

/// Any other signs.
fn signs(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        match c {
            '\u{2061}'..='\u{2064}' | '\u{fe00}'..='\u{fe0f}' => {}
            c => match sign(c) {
                Some(name) => push(&mut out, &format!("\\{name}")),
                None => {
                    let (face, letter) = plain(c);
                    match face {
                        None => push(&mut out, &escape_in_maths(letter)),
                        Some(_) => push(&mut out, &letters(&c.to_string(), false)),
                    }
                }
            },
        }
    }
    out
}

/// Adds `tex` to `out`, apart from a command that a letter would run into.
fn push(out: &mut String, tex: &str) {
    let name = out.rsplit('\\').next().unwrap_or_default();
    let open =
        out.contains('\\') && !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic());
    if open && tex.starts_with(|c: char| c.is_ascii_alphabetic()) {
        out.push(' ');
    }
    out.push_str(tex);
}

fn escape_in_maths(c: char) -> String {
    match c {
        '{' | '}' | '#' | '$' | '%' | '&' | '_' => format!("\\{c}"),
        '\\' => "\\backslash".into(),
        '~' => "\\sim".into(),
        '^' => "\\hat{}".into(),
        '\u{2212}' => "-".into(),
        '\u{2236}' => ":".into(),
        '≔' => ":=".into(),
        '\u{2215}' => "/".into(),
        c => c.into(),
    }
}

/// The letter that `c` is another cut of, and which.
fn plain(c: char) -> (Face, char) {
    // Unicode had some of them before it had the rest.
    let old = match c {
        'ℎ' => Some((None, 'h')),
        'ℬ' | 'ℰ' | 'ℱ' | 'ℋ' | 'ℐ' | 'ℒ' | 'ℳ' | 'ℛ' => {
            let at = "ℬℰℱℋℐℒℳℛ".chars().position(|o| o == c);
            at.and_then(|at| "BEFHILMR".chars().nth(at))
                .map(|l| (Some("mathcal"), l))
        }
        'ℭ' | 'ℌ' | 'ℨ' => {
            let at = "ℭℌℨ".chars().position(|o| o == c);
            at.and_then(|at| "CHZ".chars().nth(at))
                .map(|l| (Some("mathfrak"), l))
        }
        'ℂ' | 'ℍ' | 'ℕ' | 'ℙ' | 'ℚ' | 'ℝ' | 'ℤ' => {
            let at = "ℂℍℕℙℚℝℤ".chars().position(|o| o == c);
            at.and_then(|at| "CHNPQRZ".chars().nth(at))
                .map(|l| (Some("mathbb"), l))
        }
        _ => None,
    };
    if let Some(old) = old {
        return old;
    }
    let u = c as u32;
    let bold = Some("boldsymbol");
    match u {
        0x1D400..0x1D6A4 => {
            let (cut, at) = ((u - 0x1D400) / 52, (u - 0x1D400) % 52);
            let face = [
                Some("mathbf"),
                None,
                bold,
                Some("mathcal"),
                Some("mathcal"),
                Some("mathfrak"),
                Some("mathbb"),
                Some("mathfrak"),
                Some("mathsf"),
                Some("mathsf"),
                Some("mathsf"),
                Some("mathsf"),
                Some("mathtt"),
            ][cut as usize];
            let letter = match at {
                0..26 => b'A' + at as u8,
                _ => b'a' + (at - 26) as u8,
            };
            (face, letter.into())
        }
        0x1D6A8..0x1D7CA => {
            let (cut, at) = ((u - 0x1D6A8) / 58, (u - 0x1D6A8) % 58);
            let letter = match at {
                0..25 => char::from_u32(0x391 + at),
                25 => Some('∇'),
                26..51 => char::from_u32(0x3B1 + at - 26),
                at => "∂ϵϑϰϕϱϖ".chars().nth((at - 51) as usize),
            };
            // The one gap in the Greek capitals stands for a second theta.
            let letter = letter.map(|l| if l == '\u{3a2}' { 'Θ' } else { l });
            let face = if cut == 1 { None } else { bold };
            (face, letter.unwrap_or(c))
        }
        0x1D7CE..=0x1D7FF => {
            let (cut, at) = ((u - 0x1D7CE) / 10, (u - 0x1D7CE) % 10);
            let faces = ["mathbf", "mathbb", "mathsf", "mathsf", "mathtt"];
            (Some(faces[cut as usize]), char::from(b'0' + at as u8))
        }
        _ => (None, c),
    }
}

/// LaTeX's name for a sign, without the backslash.
pub(crate) fn sign(c: char) -> Option<&'static str> {
    // What needs no name.
    if c.is_ascii() {
        return None;
    }
    let found = SIGNS.iter().find(|(sign, _)| *sign == c);
    found.map(|(_, name)| *name)
}

/// Those that LaTeX has with amsmath and amssymb.
const SIGNS: &[(char, &str)] = &[
    ('α', "alpha"),
    ('β', "beta"),
    ('γ', "gamma"),
    ('δ', "delta"),
    ('ε', "varepsilon"),
    ('ϵ', "epsilon"),
    ('ζ', "zeta"),
    ('η', "eta"),
    ('θ', "theta"),
    ('ϑ', "vartheta"),
    ('ι', "iota"),
    ('κ', "kappa"),
    ('ϰ', "varkappa"),
    ('λ', "lambda"),
    ('μ', "mu"),
    ('ν', "nu"),
    ('ξ', "xi"),
    ('π', "pi"),
    ('ϖ', "varpi"),
    ('ρ', "rho"),
    ('ϱ', "varrho"),
    ('σ', "sigma"),
    ('ς', "varsigma"),
    ('τ', "tau"),
    ('υ', "upsilon"),
    ('φ', "varphi"),
    ('ϕ', "phi"),
    ('χ', "chi"),
    ('ψ', "psi"),
    ('ω', "omega"),
    ('Γ', "Gamma"),
    ('Δ', "Delta"),
    ('Θ', "Theta"),
    ('Λ', "Lambda"),
    ('Ξ', "Xi"),
    ('Π', "Pi"),
    ('Σ', "Sigma"),
    ('Υ', "Upsilon"),
    ('Φ', "Phi"),
    ('Ψ', "Psi"),
    ('Ω', "Omega"),
    ('∆', "Delta"),
    ('ℜ', "Re"),
    ('ℑ', "Im"),
    ('√', "surd"),
    ('∂', "partial"),
    ('∇', "nabla"),
    ('∞', "infty"),
    ('ℓ', "ell"),
    ('ℏ', "hbar"),
    ('ı', "imath"),
    ('ȷ', "jmath"),
    ('ℵ', "aleph"),
    ('∅', "varnothing"),
    ('′', "prime"),
    ('″', "prime\\prime"),
    ('‴', "prime\\prime\\prime"),
    ('∠', "angle"),
    ('⊤', "top"),
    ('⊥', "perp"),
    ('□', "square"),
    ('■', "blacksquare"),
    ('△', "triangle"),
    ('∑', "sum"),
    ('∏', "prod"),
    ('∐', "coprod"),
    ('∫', "int"),
    ('∬', "iint"),
    ('∭', "iiint"),
    ('∮', "oint"),
    ('⋃', "bigcup"),
    ('⋂', "bigcap"),
    ('⨁', "bigoplus"),
    ('⨂', "bigotimes"),
    ('⋁', "bigvee"),
    ('⋀', "bigwedge"),
    ('∪', "cup"),
    ('∩', "cap"),
    ('⊔', "sqcup"),
    ('⊓', "sqcap"),
    ('∖', "setminus"),
    ('⊂', "subset"),
    ('⊃', "supset"),
    ('⊆', "subseteq"),
    ('⊇', "supseteq"),
    ('⊊', "subsetneq"),
    ('⊋', "supsetneq"),
    ('⊄', "not\\subset"),
    ('⊈', "nsubseteq"),
    ('∈', "in"),
    ('∋', "ni"),
    ('∉', "notin"),
    ('∃', "exists"),
    ('∄', "nexists"),
    ('∀', "forall"),
    ('¬', "neg"),
    ('∧', "wedge"),
    ('∨', "vee"),
    ('→', "rightarrow"),
    ('⟶', "longrightarrow"),
    ('←', "leftarrow"),
    ('⟵', "longleftarrow"),
    ('↔', "leftrightarrow"),
    ('⟷', "longleftrightarrow"),
    ('⇒', "Rightarrow"),
    ('⟹', "Longrightarrow"),
    ('⇐', "Leftarrow"),
    ('⟸', "Longleftarrow"),
    ('⇔', "Leftrightarrow"),
    ('⟺', "Longleftrightarrow"),
    ('↦', "mapsto"),
    ('⟼', "longmapsto"),
    ('↪', "hookrightarrow"),
    ('↩', "hookleftarrow"),
    ('⇀', "rightharpoonup"),
    ('↼', "leftharpoonup"),
    ('⇌', "rightleftharpoons"),
    ('↠', "twoheadrightarrow"),
    ('⇝', "rightsquigarrow"),
    ('↑', "uparrow"),
    ('↓', "downarrow"),
    ('↕', "updownarrow"),
    ('⇑', "Uparrow"),
    ('⇓', "Downarrow"),
    ('↗', "nearrow"),
    ('↘', "searrow"),
    ('↙', "swarrow"),
    ('↖', "nwarrow"),
    ('≤', "leq"),
    ('⩽', "leqslant"),
    ('≥', "geq"),
    ('⩾', "geqslant"),
    ('≪', "ll"),
    ('≫', "gg"),
    ('≠', "neq"),
    ('≮', "nless"),
    ('≯', "ngtr"),
    ('≰', "nleq"),
    ('≱', "ngeq"),
    ('≈', "approx"),
    ('≊', "approxeq"),
    ('≡', "equiv"),
    ('≢', "not\\equiv"),
    ('∼', "sim"),
    ('≁', "nsim"),
    ('≃', "simeq"),
    ('≅', "cong"),
    ('≍', "asymp"),
    ('∝', "propto"),
    ('≐', "doteq"),
    ('≜', "triangleq"),
    ('≺', "prec"),
    ('≻', "succ"),
    ('⪯', "preceq"),
    ('⪰', "succeq"),
    ('≲', "lesssim"),
    ('≳', "gtrsim"),
    ('∥', "parallel"),
    ('∦', "nparallel"),
    ('∣', "mid"),
    ('∤', "nmid"),
    ('⊧', "models"),
    ('⊨', "vDash"),
    ('⊢', "vdash"),
    ('⊣', "dashv"),
    ('⋈', "bowtie"),
    ('±', "pm"),
    ('∓', "mp"),
    ('×', "times"),
    ('÷', "div"),
    ('⋅', "cdot"),
    ('·', "cdot"),
    ('•', "bullet"),
    ('∗', "ast"),
    ('⋆', "star"),
    ('∘', "circ"),
    ('⊕', "oplus"),
    ('⊖', "ominus"),
    ('⊗', "otimes"),
    ('⊙', "odot"),
    ('…', "dots"),
    ('⋯', "cdots"),
    ('⋮', "vdots"),
    ('⋱', "ddots"),
    ('∴', "therefore"),
    ('∵', "because"),
    ('⌊', "lfloor"),
    ('⌋', "rfloor"),
    ('⌈', "lceil"),
    ('⌉', "rceil"),
    ('⟨', "langle"),
    ('⟩', "rangle"),
    ('‖', "Vert"),
    ('†', "dagger"),
    ('‡', "ddagger"),
    ('✓', "checkmark"),
];
