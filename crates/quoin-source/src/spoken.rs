// SPDX-License-Identifier: AGPL-3.0-or-later
//! An equation in English words, for those who hear it instead of seeing it
//! (issue #570). It goes by what is written, so "f (x)" is f of x whatever f
//! is, and whoever wrote the equation has the last word.

use std::ops::Range;

use typst_syntax::ast::{Arg, AstNode, Expr, MathAccess, MathAttach, MathCall, MathTextKind};
use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::{Document, Patch};

/// Groups deeper than this are cut off, so that a file made to nest without
/// end cannot exhaust the stack.
const DEEPEST: usize = 40;
/// Nobody listens to more than this.
const LONGEST: usize = 4_000;

/// What stands for a thing: a letter, a number, a set.
const THINGS: &[(&str, &str)] = &[
    ("∞ infinity oo", "infinity"),
    ("∂ partial diff", "partial"),
    ("dif", "d"),
    ("Dif", "capital d"),
    ("∇ nabla gradient", "del"),
    ("∅ emptyset nothing emptyset.rev", "the empty set"),
    ("ℝ RR", "the real numbers"),
    ("ℕ NN", "the natural numbers"),
    ("ℤ ZZ", "the integers"),
    ("ℚ QQ", "the rational numbers"),
    ("ℂ CC", "the complex numbers"),
    ("ℏ planck planck.reduce hbar", "h bar"),
    ("ℓ ell", "l"),
    ("… ⋯ dots dots.h dots.c dots.h.c", "and so on"),
    ("⋮ ⋱ dots.v dots.down", "and so on"),
    ("⊤ top", "top"),
    ("⊥ bot", "bottom"),
    ("° degree", "degrees"),
    ("% percent", "percent"),
    ("£ pound", "pounds"),
    ("€ euro", "euros"),
    ("$ dollar", "dollars"),
    ("ε ϵ epsilon epsilon.alt", "epsilon"),
    ("ϕ φ phi phi.alt", "phi"),
    ("ϑ theta.alt", "theta"),
    ("ϱ rho.alt", "rho"),
    ("ς sigma.alt", "sigma"),
    ("ϖ pi.alt", "pi"),
    ("α alpha", "alpha"),
    ("β beta", "beta"),
    ("γ gamma", "gamma"),
    ("δ delta", "delta"),
    ("ζ zeta", "zeta"),
    ("η eta", "eta"),
    ("θ theta", "theta"),
    ("ι iota", "iota"),
    ("κ kappa", "kappa"),
    ("λ lambda", "lambda"),
    ("μ µ mu", "mu"),
    ("ν nu", "nu"),
    ("ξ xi", "xi"),
    ("π pi", "pi"),
    ("ρ rho", "rho"),
    ("σ sigma", "sigma"),
    ("τ tau", "tau"),
    ("υ upsilon", "upsilon"),
    ("χ chi", "chi"),
    ("ψ psi", "psi"),
    ("ω omega", "omega"),
    ("Γ Gamma", "capital gamma"),
    ("Δ ∆ Delta laplace", "delta"),
    ("Θ Theta", "capital theta"),
    ("Λ Lambda", "capital lambda"),
    ("Ξ Xi", "capital xi"),
    ("Π Pi", "capital pi"),
    ("Σ Sigma", "capital sigma"),
    ("Φ Phi", "capital phi"),
    ("Ψ Psi", "capital psi"),
    ("Ω Omega", "capital omega"),
];

/// What stands between two things, or before one.
const SIGNS: &[(&str, &str)] = &[
    ("+ plus", "plus"),
    ("- − – minus", "minus"),
    ("± plus.minus", "plus or minus"),
    ("∓ minus.plus", "minus or plus"),
    ("× times", "times"),
    ("⋅ · * ∗ ∙ dot.op dot.c ast ast.op", "times"),
    ("÷ div", "divided by"),
    ("/ \\/ slash", "over"),
    ("∘ compose circle.small ring.op", "composed with"),
    ("⊗ times.o times.circle", "tensor"),
    ("⊕ plus.o plus.circle", "direct sum"),
    ("= eq", "equals"),
    ("≠ != eq.not", "is not equal to"),
    ("≈ approx", "is about"),
    ("≡ equiv", "is equivalent to"),
    ("≅ tilde.equiv", "is congruent to"),
    ("∼ ~ tilde.op", "is distributed as"),
    ("≃ tilde.eq", "is similar to"),
    ("∝ prop", "is proportional to"),
    ("≔ := colon.eq", "is defined as"),
    ("< lt", "is less than"),
    ("> gt", "is greater than"),
    ("≤ ⩽ <= lt.eq lt.eq.slant", "is at most"),
    ("≥ ⩾ >= gt.eq gt.eq.slant", "is at least"),
    ("≪ << lt.double", "is much less than"),
    ("≫ >> gt.double", "is much greater than"),
    ("∈ in", "in"),
    ("∉ in.not", "not in"),
    ("∋ in.rev", "contains"),
    ("⊂ subset", "is a subset of"),
    ("⊆ subset.eq", "is a subset of or equal to"),
    ("⊃ supset", "is a superset of"),
    ("⊇ supset.eq", "is a superset of or equal to"),
    ("∪ union", "union"),
    ("∩ sect inter", "intersection"),
    ("∖ without backslash \\\\ setminus", "without"),
    ("∧ and", "and"),
    ("∨ or", "or"),
    ("¬ not", "not"),
    ("∀ forall", "for all"),
    ("∃ exists", "there is"),
    ("∄ exists.not", "there is no"),
    ("∣ divides bar.v bar | mid", "given"),
    ("∥ parallel", "is parallel to"),
    ("→ ⟶ -> --> arrow.r arrow.r.long arrow", "goes to"),
    ("← ⟵ <- <-- arrow.l arrow.l.long", "comes from"),
    ("↦ ⟼ |-> arrow.r.bar", "maps to"),
    ("⇒ ⟹ => ==> arrow.r.double arrow.r.double.long", "implies"),
    ("⇐ ⟸ arrow.l.double arrow.l.double.long", "follows from"),
    (
        "⇔ ⟺ <=> <==> arrow.l.r.double arrow.l.r.double.long",
        "if and only if",
    ),
    ("↔ <-> arrow.l.r", "goes both ways with"),
    ("↑ arrow.t", "up"),
    ("↓ arrow.b", "down"),
    ("∴ therefore", "therefore"),
    ("∵ because", "because"),
    (": colon", ":"),
    ("! excl", "factorial"),
    ("† dagger", "dagger"),
    (", comma", ","),
    ("; semi", ";"),
    (". dot.basic", "."),
];

/// What goes over all that comes after it, from one end to another.
const LARGE: &[(&str, &str)] = &[
    ("∑ sum", "the sum"),
    ("∏ product", "the product"),
    ("∐ product.co", "the coproduct"),
    ("∫ integral", "the integral"),
    ("∬ integral.double", "the double integral"),
    ("∭ integral.triple", "the triple integral"),
    ("∮ integral.cont", "the contour integral"),
    ("⋃ union.big", "the union"),
    ("⋂ sect.big inter.big", "the intersection"),
    ("lim", "the limit"),
    ("limsup", "the upper limit"),
    ("liminf", "the lower limit"),
    ("max", "the maximum"),
    ("min", "the minimum"),
    ("sup", "the supremum"),
    ("inf", "the infimum"),
    ("argmax", "the arg max"),
    ("argmin", "the arg min"),
];

const FUNCTIONS: &[(&str, &str)] = &[
    ("sin", "sine"),
    ("cos", "cosine"),
    ("tan tg", "tangent"),
    ("cot ctg", "cotangent"),
    ("sec", "secant"),
    ("csc", "cosecant"),
    ("arcsin", "arc sine"),
    ("arccos", "arc cosine"),
    ("arctan", "arc tangent"),
    ("sinh", "hyperbolic sine"),
    ("cosh", "hyperbolic cosine"),
    ("tanh", "hyperbolic tangent"),
    ("log lg", "log"),
    ("ln", "natural log"),
    ("exp", "exponential"),
    ("det", "determinant"),
    ("dim", "dimension"),
    ("ker", "kernel"),
    ("gcd", "greatest common divisor"),
    ("deg", "degree"),
    ("Pr", "probability"),
    ("tr", "trace"),
    ("mod", "mod"),
];

/// Spaces, and signs that only say how something is set.
const SILENT: &str = "thin med thick quad wide space zws space.nobreak";

/// Letters that people give to functions.
const CALLED: &str = "f g h F G H P p E phi psi sigma Gamma zeta Phi Psi";

/// What a part of an equation is, by which those beside it are read.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// One letter, number or word, with what is set above and below it.
    Thing,
    /// The name of a function, or a letter that is often one.
    Called,
    /// In brackets of its own.
    Bracketed,
    Sign,
    Large,
    /// Several of these, or one that is long to say.
    Long,
}

#[derive(Debug, Clone)]
struct Said {
    words: String,
    kind: Kind,
}

impl Said {
    fn new(words: impl Into<String>, kind: Kind) -> Self {
        let words = words.into();
        Self { words, kind }
    }

    /// Short enough to need no word for where it ends.
    fn is_short(&self) -> bool {
        matches!(self.kind, Kind::Thing | Kind::Called | Kind::Sign)
    }
}

/// `math`, all of an equation with its dollar signs, in words. `None` where
/// there is code in it, or something that has no words.
pub fn spoken(math: &str) -> Option<String> {
    let inside = math.strip_prefix('$')?.strip_suffix('$')?;
    let root = typst_syntax::parse_math(inside);
    if crate::count_errors(&root) > 0 || crate::holds_code(&root) {
        return None;
    }
    let said = all(root.cast::<typst_syntax::ast::Math>()?.exprs().collect(), 0)?;
    let words = tidied(&said.words);
    (!words.is_empty() && words.len() <= LONGEST).then_some(words)
}

/// Where the equations under `node` are that nobody has put in words.
fn unsaid(node: &SyntaxNode, offset: usize, out: &mut Vec<Range<usize>>) {
    if node.kind() == SyntaxKind::Equation {
        out.push(offset..offset + node.len());
        return;
    }
    // One in a call says what it is there, or has code round it.
    let call = matches!(node.kind(), SyntaxKind::FuncCall)
        && node
            .children()
            .next()
            .and_then(crate::callee_name)
            .as_deref()
            == Some("math.equation");
    if call {
        return;
    }
    let mut at = offset;
    for kid in node.children() {
        unsaid(kid, at, out);
        at += kid.len();
    }
}

impl Document {
    /// Patch that puts in words each equation that has none, but for those
    /// that can't be. Nothing where that is all of them.
    pub fn equations_in_words(&self) -> Option<Patch> {
        let mut found = Vec::new();
        unsaid(self.src.root(), 0, &mut found);
        let source = self.source();
        let made: Vec<Patch> = found
            .into_iter()
            .filter_map(|range| {
                let math = &source[range.clone()];
                let words = spoken(math)?;
                self.replace_math(range, math, Some(&words)).ok()
            })
            .collect();
        let range = made.first()?.range.start..made.last()?.range.end;
        let mut text = String::new();
        let mut at = range.start;
        for one in made {
            text += &source[at..one.range.start];
            text += &one.text;
            at = one.range.end;
        }
        Some(Patch { range, text })
    }
}

/// The words without what is said of an end where nothing follows it.
fn tidied(words: &str) -> String {
    let mut words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    for (from, to) in [
        (" :", ","),
        (" ,", ","),
        (" ;", ";"),
        (" .", "."),
        (",,", ","),
        (",;", ";"),
        (",.", "."),
    ] {
        words = words.replace(from, to);
    }
    loop {
        let shorter = [
            ", end fraction",
            ", end root",
            ", end power",
            ", end sub",
            ";",
            ",",
        ]
        .iter()
        .find_map(|end| words.strip_suffix(end));
        match shorter {
            Some(shorter) => words = shorter.to_owned(),
            None => return words,
        }
    }
}

fn named(table: &[(&'static str, &'static str)], name: &str) -> Option<&'static str> {
    let is = |names: &str| names.split(' ').any(|n| n == name);
    table.iter().find(|(names, _)| is(names)).map(|(_, w)| *w)
}

/// What `name` is, a sign or the name of one.
fn sign(name: &str) -> Option<Said> {
    let called = || CALLED.split(' ').any(|n| n == name);
    let thing = |w| Said::new(w, if called() { Kind::Called } else { Kind::Thing });
    None.or_else(|| named(LARGE, name).map(|w| Said::new(w, Kind::Large)))
        .or_else(|| named(FUNCTIONS, name).map(|w| Said::new(w, Kind::Called)))
        .or_else(|| named(SIGNS, name).map(|w| Said::new(w, Kind::Sign)))
        .or_else(|| named(THINGS, name).map(thing))
        .or_else(|| {
            let silent = SILENT.split(' ').any(|n| n == name);
            silent.then(|| Said::new("", Kind::Sign))
        })
}

/// All of `parts`, one after another.
fn all(parts: Vec<Expr>, deep: usize) -> Option<Said> {
    if deep > DEEPEST {
        return None;
    }
    let mut out: Vec<Said> = Vec::new();
    let line = |e: Expr| {
        let text = e.to_untyped().full_text();
        matches!(text.as_str(), "|" | "∣" | "‖" | "∥").then_some(text)
    };
    let mut at = 0;
    while let Some(part) = parts.get(at) {
        at += 1;
        // Lines on both sides, as in |x|, though each is a sign by itself. The
        // second may have a power.
        let closes = line(*part).and_then(|open| {
            let same = |e: &Expr| match e {
                Expr::MathAttach(a) => line(a.base()).is_some_and(|close| close == open),
                e => line(*e).is_some_and(|close| close == open),
            };
            Some((parts[at..].iter().position(same)?, open))
        });
        let said = match closes.filter(|(length, _)| *length > 0) {
            Some((length, open)) => {
                let inside = all(parts[at..at + length].to_vec(), deep + 1)?;
                let end = parts[at + length];
                at += length + 1;
                let said = bracketed(&open, &open, &inside);
                Some(match end {
                    Expr::MathAttach(a) => with_scripts(said, a, deep)?,
                    _ => said,
                })
            }
            None => one(*part, deep)?,
        };
        let Some(mut said) = said else { continue };
        if said.words == ":" && out.iter().any(|s| s.words == "there is") {
            said.words = "such that".to_owned();
        }
        if said.words.is_empty() && said.kind == Kind::Sign {
            continue;
        }
        let joins = match (out.last().map(|s| s.kind), said.kind) {
            (Some(Kind::Large), k) if k != Kind::Sign || said.words == "minus" => "of",
            (Some(Kind::Called), Kind::Bracketed) => "of",
            (Some(Kind::Thing | Kind::Bracketed), Kind::Bracketed) => "times",
            _ => "",
        };
        if !joins.is_empty() {
            out.push(Said::new(joins, Kind::Sign));
        }
        out.push(said);
    }
    Some(match out.len() {
        1 => out.remove(0),
        // "minus 1" is as short as a number.
        2 if out[0].words == "minus" && out[1].is_short() => {
            Said::new(format!("minus {}", out[1].words), Kind::Thing)
        }
        _ => {
            let words: Vec<&str> = out.iter().map(|s| s.words.as_str()).collect();
            Said::new(words.join(" "), Kind::Long)
        }
    })
}

/// One part. Nothing for what only says how the others are set.
fn one(part: Expr, deep: usize) -> Option<Option<Said>> {
    let deep = deep + 1;
    if deep > DEEPEST {
        return None;
    }
    let text = |e: Expr| e.to_untyped().full_text();
    Some(Some(match part {
        Expr::Space(_) | Expr::Parbreak(_) | Expr::MathAlignPoint(_) => return Some(None),
        Expr::Linebreak(_) => Said::new(";", Kind::Sign),
        Expr::Math(m) => all(m.exprs().collect(), deep)?,
        Expr::Str(s) => Said::new(s.get().trim(), Kind::Thing),
        Expr::MathText(t) => match t.get() {
            MathTextKind::Number(n) => Said::new(n.as_str(), Kind::Thing),
            MathTextKind::Grapheme(g) => letter(g)?,
        },
        Expr::Escape(e) => letter(&e.get().to_string())?,
        Expr::MathShorthand(s) => letter(&s.get().to_string())?,
        Expr::MathIdent(_) | Expr::MathFieldAccess(_) => {
            let name = text(part);
            sign(&name).or_else(|| name_of(&name))?
        }
        Expr::MathPrimes(p) => Said::new(primes(p.count()), Kind::Sign),
        Expr::MathRoot(r) => {
            let index = r.index().map(|i| i.to_string());
            root(index.as_deref(), &one(r.radicand(), deep)??)
        }
        Expr::MathFrac(f) => fraction(&one(f.num(), deep)??, &one(f.denom(), deep)??),
        Expr::MathDelimited(d) => {
            let (open, close) = (text(d.open()), text(d.close()));
            let inside = all(d.body().exprs().collect(), deep)?;
            bracketed(&open, &close, &inside)
        }
        Expr::MathAttach(a) => {
            let base = one(a.base(), deep)?.unwrap_or(Said::new("", Kind::Thing));
            with_scripts(base, a, deep)?
        }
        Expr::MathCall(c) => call(c, deep)?,
        _ => return None,
    }))
}

fn letter(sign_or_letter: &str) -> Option<Said> {
    if let Some(said) = sign(sign_or_letter) {
        return Some(said);
    }
    let is_word = sign_or_letter.chars().all(char::is_alphanumeric);
    let kind = match CALLED.split(' ').any(|n| n == sign_or_letter) {
        true => Kind::Called,
        false => Kind::Thing,
    };
    is_word.then(|| Said::new(sign_or_letter, kind))
}

/// The name of a sign that is not in the lists, such as "bullet".
fn name_of(name: &str) -> Option<Said> {
    let plain = name.chars().all(|c| c.is_ascii_alphabetic() || c == '.');
    plain.then(|| Said::new(name.replace('.', " "), Kind::Thing))
}

fn primes(count: usize) -> String {
    match count {
        1 => "prime".into(),
        2 => "double prime".into(),
        n => vec!["prime"; n].join(" "),
    }
}

fn root(index: Option<&str>, of: &Said) -> Said {
    let which = match index {
        None | Some("2") => "the square root".to_owned(),
        Some("3") => "the cube root".to_owned(),
        Some("4") => "the fourth root".to_owned(),
        Some(n) => format!("the root of order {n}"),
    };
    match of.is_short() {
        true => Said::new(format!("{which} of {}", of.words), Kind::Thing),
        false => Said::new(format!("{which} of {}, end root,", of.words), Kind::Long),
    }
}

fn fraction(above: &Said, below: &Said) -> Said {
    let usual = match (above.words.as_str(), below.words.as_str()) {
        ("1", "2") => Some("one half"),
        ("1", "3") => Some("one third"),
        ("2", "3") => Some("two thirds"),
        ("1", "4") => Some("one quarter"),
        ("3", "4") => Some("three quarters"),
        _ => None,
    };
    if let Some(usual) = usual {
        return Said::new(usual, Kind::Thing);
    }
    let words = format!("{} over {}", above.words, below.words);
    match above.is_short() && below.is_short() {
        true => Said::new(words, Kind::Long),
        false => Said::new(format!("the fraction {words}, end fraction,"), Kind::Long),
    }
}

fn bracketed(open: &str, close: &str, inside: &Said) -> Said {
    let words = &inside.words;
    let said = match (open, close) {
        ("|", "|") | ("∣", "∣") => format!("the absolute value of {words},"),
        ("‖", "‖") | ("∥", "∥") => format!("the norm of {words},"),
        ("{", "}") => format!("the set of {},", words.replace(" : ", " such that ")),
        ("⌊", "⌋") => format!("{words} rounded down"),
        ("⌈", "⌉") => format!("{words} rounded up"),
        ("(", ")") if inside.is_short() || words.is_empty() => {
            return Said::new(words.clone(), Kind::Bracketed);
        }
        // What it is said of is known by the words.
        ("(", ")") if words.contains(" given ") && !words.contains("bracket") => {
            return Said::new(format!("{words},"), Kind::Bracketed);
        }
        // An interval, or a list of what a function takes.
        _ if !words.contains(['+', '(']) && words.contains(", ") && inside.kind == Kind::Long => {
            return Said::new(
                format!("open bracket {words}, close bracket"),
                Kind::Bracketed,
            );
        }
        _ => {
            return Said::new(
                format!("open bracket {words} close bracket"),
                Kind::Bracketed,
            );
        }
    };
    Said::new(said, Kind::Long)
}

fn with_scripts(base: Said, scripts: MathAttach, deep: usize) -> Option<Said> {
    let set = |part: Option<Expr>| part.map_or(Some(None), |p| one(p, deep));
    let (below, above) = (set(scripts.bottom())?, set(scripts.top())?);
    let marks = scripts.primes().map(|p| primes(p.count()));
    Some(attached(base, marks, below, above))
}

fn attached(base: Said, marks: Option<String>, below: Option<Said>, above: Option<Said>) -> Said {
    let mut words = base.words.clone();
    if base.kind == Kind::Large {
        let limit = words.starts_with("the limit") || words.contains(" limit");
        if let Some(below) = &below {
            let how = match (above.is_some(), limit) {
                (true, _) => "from",
                (_, true) => "as",
                _ => "over",
            };
            words += &format!(" {how} {}", below.words);
        }
        if let Some(above) = &above {
            words += &format!(" to {}", above.words);
        }
        return Said::new(words, Kind::Large);
    }
    if base.kind == Kind::Sign && words != "factorial" {
        // What stands over an arrow says what it does.
        let marks: Vec<String> = [above, below]
            .into_iter()
            .flatten()
            .map(|s| s.words)
            .collect();
        return Said::new(
            format!("{words}, marked {},", marks.join(" and ")),
            Kind::Sign,
        );
    }
    let mut kind = base.kind;
    if let Some(marks) = marks {
        words += &format!(" {marks}");
    }
    if let Some(below) = below {
        let is_log = matches!(words.as_str(), "log");
        let how = if is_log { "base" } else { "sub" };
        words += &format!(" {how} {}", below.words);
        if !below.is_short() {
            words += ", end sub,";
            kind = if kind == Kind::Called {
                kind
            } else {
                Kind::Long
            };
        }
    }
    if let Some(above) = above {
        words += &match above.words.as_str() {
            "2" => " squared".to_owned(),
            "3" => " cubed".to_owned(),
            "top" | "T" | "tack b" => " transpose".to_owned(),
            "bottom" => " perpendicular".to_owned(),
            "times" => " star".to_owned(),
            "degrees" | "composed with" => " degrees".to_owned(),
            "dagger" | "prime" => format!(" {}", above.words),
            "plus" | "minus" => format!(" {}", above.words),
            power if above.is_short() => format!(" to the power {power}"),
            power => format!(" to the power {power}, end power,"),
        };
        if !above.is_short() {
            kind = Kind::Long;
        }
    }
    let kind = match kind {
        Kind::Bracketed | Kind::Sign => Kind::Thing,
        kind => kind,
    };
    Said::new(words, kind)
}

fn call(call: MathCall, deep: usize) -> Option<Said> {
    let name = match call.callee() {
        MathAccess::MathIdent(i) => i.to_string(),
        MathAccess::MathFieldAccess(f) => f.to_untyped().full_text().to_string(),
    };
    let mut rows: Vec<Vec<Said>> = vec![Vec::new()];
    for item in call.args().arg_items() {
        match item.arg {
            Arg::Pos(e) => {
                let said = one(e, deep)?.unwrap_or(Said::new("", Kind::Thing));
                rows.last_mut()?.push(said);
            }
            // How it is drawn, such as the brackets of a matrix.
            Arg::Named(_) => {}
            Arg::Spread(_) => return None,
        }
        if item.ends_in_semicolon {
            rows.push(Vec::new());
        }
    }
    rows.retain(|r| !r.is_empty());
    let parts: Vec<Said> = rows.iter().flatten().cloned().collect();
    let first = parts.first().cloned().unwrap_or(Said::new("", Kind::Thing));
    let second = parts.get(1);
    let over = |mark: &str| match first.is_short() {
        true => Said::new(format!("{} {mark}", first.words), Kind::Thing),
        false => Said::new(format!("{}, all with a {mark},", first.words), Kind::Long),
    };
    let listed = |parts: &[Said]| {
        let words: Vec<&str> = parts.iter().map(|p| p.words.as_str()).collect();
        words.join(", ")
    };
    Some(match name.as_str() {
        "frac" => fraction(&first, second?),
        "binom" => Said::new(
            format!("{} choose {}", first.words, second?.words),
            Kind::Long,
        ),
        "sqrt" => root(None, &first),
        "root" => match second {
            Some(of) => root(Some(&first.words), of),
            None => root(None, &first),
        },
        "abs" => bracketed("|", "|", &first),
        "norm" => bracketed("‖", "‖", &first),
        "floor" => bracketed("⌊", "⌋", &first),
        "ceil" => bracketed("⌈", "⌉", &first),
        "hat" => over("hat"),
        "tilde" => over("tilde"),
        "macron" => over("bar"),
        "overline" => over("bar"),
        "dot" => over("dot"),
        "dot.double" | "diaer" => over("double dot"),
        "arrow" => match first.is_short() {
            true => Said::new(format!("vector {}", first.words), Kind::Thing),
            false => over("arrow"),
        },
        "breve" | "caron" | "acute" | "grave" => over(&name),
        "underline" => over("line under it"),
        "underbrace" | "overbrace" | "underbracket" | "overbracket" => match second {
            Some(note) => Said::new(
                format!("{}, which is {},", first.words, note.words),
                Kind::Long,
            ),
            None => first,
        },
        "cancel" => Said::new(format!("{}, crossed out,", first.words), Kind::Long),
        "bb" => match first.words.as_str() {
            "R" => sign("RR")?,
            "N" => sign("NN")?,
            "Z" => sign("ZZ")?,
            "Q" => sign("QQ")?,
            "C" => sign("CC")?,
            _ => first,
        },
        "op" => {
            let name = first.words.replace(' ', "");
            sign(&name).unwrap_or(Said::new(first.words, Kind::Called))
        }
        "upright" | "italic" | "bold" | "cal" | "scr" | "frak" | "sans" | "mono" | "serif"
        | "limits" | "scripts" | "stretch" | "display" | "inline" | "script" | "sscript"
        | "class" | "lr" | "mid" => first,
        "vec" => Said::new(format!("the vector {},", listed(&parts)), Kind::Long),
        "cases" => {
            let cases: Vec<&str> = parts.iter().map(|p| p.words.as_str()).collect();
            Said::new(format!("one of: {};", cases.join("; or ")), Kind::Long)
        }
        "mat" => {
            let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
            let each: Vec<String> = rows
                .iter()
                .enumerate()
                .map(|(n, row)| format!("row {}: {}", n + 1, listed(row)))
                .collect();
            let size = format!("the {} by {wide} matrix", rows.len());
            Said::new(format!("{size}, {};", each.join("; ")), Kind::Long)
        }
        // A letter or a function with what it is of in brackets.
        _ => {
            let of = sign(&name)?;
            Said::new(format!("{} of {}", of.words, listed(&parts)), Kind::Long)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_a_teacher_reads_it_out() {
        for (math, words) in [
            ("E = m c^2", "E equals m c squared"),
            (
                "x = frac(- b plus.minus sqrt(b^2 - 4 a c), 2 a)",
                "x equals the fraction minus b plus or minus the square root of b squared minus 4 a c, end root, over 2 a",
            ),
            (
                "sum_(i = 1)^n i = frac(n (n + 1), 2)",
                "the sum from i equals 1 to n of i equals the fraction n times open bracket n plus 1 close bracket over 2",
            ),
            (
                "integral_0^infinity e^(- x^2) dif x",
                "the integral from 0 to infinity of e to the power minus x squared d x",
            ),
            (
                "lim_(x -> 0) frac(sin x, x) = 1",
                "the limit as x goes to 0 of the fraction sine x over x, end fraction, equals 1",
            ),
            ("f' (x) = 1/2", "f prime of x equals one half"),
            (
                "bb(E) [X] = mu",
                "E of open bracket X close bracket equals mu",
            ),
            ("x_i^2 + x_(i + 1)", "x sub i squared plus x sub i plus 1"),
            (
                "lr(| x |) <= norm(v)",
                "the absolute value of x, is at most the norm of v",
            ),
            (
                "mat(1, 0; 0, 1)",
                "the 2 by 2 matrix, row 1: 1, 0; row 2: 0, 1",
            ),
            (
                "cases(x & \"if \" x > 0, 0 & \"otherwise\")",
                "one of: x if x is greater than 0; or 0 otherwise",
            ),
            (
                "hat(beta) = (X^top X)^(- 1) X^top y",
                "beta hat equals open bracket X transpose X close bracket to the power minus 1 X transpose y",
            ),
            (
                "A in RR^(n times m)",
                "A in the real numbers to the power n times m",
            ),
            ("binom(n, k) = 3!", "n choose k equals 3 factorial"),
            ("log_2 (x)", "log base 2 of x"),
            ("a & = b + c \\ & = d", "a equals b plus c; equals d"),
            ("P (A divides B)", "P of A given B"),
            ("x ∈ ℝ, α ≤ 3", "x in the real numbers, alpha is at most 3"),
        ] {
            let got = spoken(&format!("${math}$"));
            assert_eq!(got.as_deref(), Some(words), "{math}");
        }
    }

    #[test]
    fn all_of_them_at_once() {
        let source = "= On $x$\n\nSo $a^2$ and $#b$, #math.equation(alt: \"c\", $c$).\n\n$ d = 1 $ <d>\n\n#table(columns: 2, [$e$], $f$)\n\n`$g$`\n";
        let mut doc = Document::open(source, crate::Config::default());
        let patch = doc.equations_in_words().unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(
            doc.source(),
            "= On #math.equation(alt: \"x\", $x$)\n\nSo #math.equation(alt: \"a squared\", $a^2$) and $#b$, #math.equation(alt: \"c\", $c$).\n\n#math.equation(block: true, alt: \"d equals 1\", $ d = 1 $) <d>\n\n#table(columns: 2, [#math.equation(alt: \"e\", $e$)], math.equation(alt: \"f\", $f$))\n\n`$g$`\n"
        );
        assert_eq!(doc.error_count(), 0);
        assert!(doc.equations_in_words().is_none());
    }

    #[test]
    fn what_has_no_words() {
        for math in ["#x", "", "#read(\"x\")", "a #h(1em) b"] {
            assert_eq!(spoken(&format!("${math}$")), None, "{math}");
        }
        let deep = format!("${}x{}$", "sqrt(".repeat(200), ")".repeat(200));
        assert_eq!(spoken(&deep), None);
    }
}
