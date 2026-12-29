// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formulas in MathML, as Word has them (issue #565).

use roxmltree::Node;

use super::write::escaped;
use crate::xml::{attr, elements, words};

const DEEPEST: usize = 60;

/// The formula in `math`, whole, or `None` where that is something else.
pub(crate) fn formula(math: Node) -> Option<String> {
    if math.tag_name().name() != "math" {
        return None;
    }
    let inside = all(math, 0);
    (!inside.is_empty()).then(|| format!("<m:oMath>{inside}</m:oMath>"))
}

fn all(node: Node, deep: usize) -> String {
    let parts: Vec<Node> = elements(node).collect();
    let mut out = String::new();
    let mut at = 0;
    while let Some(n) = parts.get(at) {
        at += 1;
        // Signs that open and close go round what is between them.
        let same = |open: &String| {
            let line = |p: &Node| p.tag_name().name() == "mo" && words(*p).trim() == open;
            let is_line = attr(*n, "fence") == Some("true") && upright_line(open).is_some();
            parts[at..].iter().position(line).filter(|_| is_line)
        };
        let opens = || (n.tag_name().name() == "mo").then(|| words(*n).trim().to_owned());
        if let Some((open, length)) = fence(*n)
            .and_then(|open| Some((open, closing(&parts[at..])?)))
            .or_else(|| opens().and_then(|open| Some((open.clone(), same(&open)?))))
        {
            let inside: String = parts[at..at + length]
                .iter()
                .map(|n| one(*n, deep + 1))
                .collect();
            let close = words(parts[at + length]);
            let line = |sign: &str| upright_line(sign).unwrap_or(sign).to_owned();
            out += &fenced(&line(&open), &line(close.trim()), &[inside]);
            at += length + 1;
            continue;
        }
        // One brace before lines is of the cases that they are.
        if fence(*n).is_some_and(|sign| sign == "{")
            && let Some(lines) = parts.get(at).filter(|p| is_lines(**p))
        {
            out += &fenced("{", "", &[one(*lines, deep + 1)]);
            at += 1;
            continue;
        }
        out += &one(*n, deep + 1);
    }
    out
}

/// Whether `n` is a table, or nothing but one.
fn is_lines(n: Node) -> bool {
    let mut inside = elements(n);
    match n.tag_name().name() {
        "mtable" => true,
        "mrow" | "mstyle" => inside.next().is_some_and(is_lines) && inside.next().is_none(),
        _ => false,
    }
}

/// The sign that `n` is, where it opens something.
fn fence(n: Node) -> Option<String> {
    let sign = words(n).trim().to_owned();
    let is = n.tag_name().name() == "mo";
    let opens = matches!(sign.as_str(), "(" | "[" | "{" | "⟨" | "⌈" | "⌊");
    // LibreOffice says so of the lines too, which look the same at both ends.
    let said = attr(n, "form") == Some("prefix") && matches!(sign.as_str(), "|" | "∥" | "‖" | "");
    (is && (opens || said)).then_some(sign)
}

/// How many of `parts` come before the sign that closes what opened there.
fn closing(parts: &[Node]) -> Option<usize> {
    let mut open = 0usize;
    for (at, n) in parts.iter().enumerate() {
        if fence(*n).is_some() {
            open += 1;
        } else if n.tag_name().name() == "mo" {
            let sign = words(*n);
            let closes = matches!(sign.trim(), ")" | "]" | "}" | "⟩" | "⌉" | "⌋");
            if closes || attr(*n, "form") == Some("postfix") && attr(*n, "fence") == Some("true") {
                if open == 0 {
                    return Some(at);
                }
                open -= 1;
            }
        }
    }
    None
}

fn fenced(open: &str, close: &str, inside: &[String]) -> String {
    let each: String = inside.iter().map(|i| format!("<m:e>{i}</m:e>")).collect();
    format!(
        "<m:d><m:dPr><m:begChr m:val=\"{}\"/><m:sepChr m:val=\",\"/><m:endChr m:val=\"{}\"/></m:dPr>{each}</m:d>",
        escaped(open),
        escaped(close)
    )
}

/// Words in a formula, in the look that `settings` has.
fn run(settings: &str, said: &str) -> String {
    match said.is_empty() {
        true => String::new(),
        false => format!(
            "<m:r><m:rPr>{settings}</m:rPr><m:t>{}</m:t></m:r>",
            escaped(said)
        ),
    }
}

fn one(n: Node, deep: usize) -> String {
    if deep > DEEPEST {
        return String::new();
    }
    let parts: Vec<Node> = elements(n).collect();
    let part = |at: usize| parts.get(at).map(|p| one(*p, deep + 1)).unwrap_or_default();
    let said = || words(n).split_whitespace().collect::<Vec<_>>().join(" ");
    match n.tag_name().name() {
        "mi" => {
            let said = said();
            if let Some(line) = upright_line(&said) {
                return run("", line);
            }
            let latin = |c: char| c.is_ascii() || ('α'..='ω').contains(&c);
            let settings = match attr(n, "mathvariant") {
                Some("bold") => "<m:sty m:val=\"b\"/>",
                Some("bold-italic") => "<m:sty m:val=\"bi\"/>",
                Some("double-struck") => "<m:scr m:val=\"double-struck\"/>",
                Some("script") => "<m:scr m:val=\"script\"/>",
                Some("fraktur") => "<m:scr m:val=\"fraktur\"/>",
                // The others stand upright anyway.
                Some("normal") if !said.contains(latin) => "",
                // A name such as sin is upright, and so is one that says so.
                Some("normal") => "<m:sty m:val=\"p\"/>",
                Some("italic") => "",
                _ if said.chars().count() > 1 => "<m:sty m:val=\"p\"/>",
                _ => "",
            };
            run(settings, &said)
        }
        "mn" => run("", &said()),
        // The name of a function, which some have as a sign.
        "mo" => {
            let said = said();
            if attr(n, "fence") == Some("true")
                && let Some(line) = upright_line(&said)
            {
                return run("", line);
            }
            let is_name = said.chars().count() > 1 && said.chars().all(char::is_alphabetic);
            let settings = if is_name { "<m:sty m:val=\"p\"/>" } else { "" };
            run(settings, &said)
        }
        "mtext" | "ms" => run("<m:nor/>", &words(n)),
        "mspace" => {
            let width = attr(n, "width").and_then(|w| w.strip_suffix("em"));
            let wide = width.is_some_and(|w| w.parse().is_ok_and(|w: f64| w >= 0.9));
            run("", if wide { "\u{2003}" } else { " " })
        }
        "mfrac" => {
            let bare = attr(n, "linethickness").is_some_and(|t| t.starts_with('0'));
            let kind = match (attr(n, "bevelled"), bare) {
                (Some("true"), _) => "<m:fPr><m:type m:val=\"lin\"/></m:fPr>",
                (_, true) => "<m:fPr><m:type m:val=\"noBar\"/></m:fPr>",
                _ => "",
            };
            format!(
                "<m:f>{kind}<m:num>{}</m:num><m:den>{}</m:den></m:f>",
                part(0),
                part(1)
            )
        }
        "msup" => format!(
            "<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup>",
            part(0),
            part(1)
        ),
        "msub" => format!(
            "<m:sSub><m:e>{}</m:e><m:sub>{}</m:sub></m:sSub>",
            part(0),
            part(1)
        ),
        "msubsup" => match large(&parts) {
            Some(sign) => nary(&sign, &part(1), &part(2)),
            None => format!(
                "<m:sSubSup><m:e>{}</m:e><m:sub>{}</m:sub><m:sup>{}</m:sup></m:sSubSup>",
                part(0),
                part(1),
                part(2)
            ),
        },
        "msqrt" => format!(
            "<m:rad><m:radPr><m:degHide/></m:radPr><m:deg/><m:e>{}</m:e></m:rad>",
            all(n, deep)
        ),
        "mroot" => format!(
            "<m:rad><m:deg>{}</m:deg><m:e>{}</m:e></m:rad>",
            part(1),
            part(0)
        ),
        "munderover" => match large(&parts) {
            Some(sign) => nary(&sign, &part(1), &part(2)),
            None => over(&under(&part(0), &part(1)), &part(2)),
        },
        "munder" => match large(&parts) {
            Some(sign) => nary(&sign, &part(1), ""),
            None => under(&part(0), &part(1)),
        },
        "mover" => {
            let sign = parts.get(1).filter(|p| p.tag_name().name() == "mo");
            let sign = sign.map(|p| words(*p).trim().to_owned());
            // One sign over a letter is part of it.
            let marks = [
                "^", "ˆ", "~", "˜", "¯", "ˉ", "‾", "→", "⃗", "˙", "¨", "´", "`", "˘", "ˇ",
                "\u{300}", "\u{301}", "\u{302}", "\u{303}", "\u{304}", "\u{305}", "\u{306}",
                "\u{307}", "\u{308}", "\u{30c}",
            ];
            match sign.filter(|s| marks.contains(&s.as_str())) {
                Some(sign) => format!(
                    "<m:acc><m:accPr><m:chr m:val=\"{sign}\"/></m:accPr><m:e>{}</m:e></m:acc>",
                    part(0)
                ),
                None if parts.get(1).is_some_and(|p| words(*p).trim() == "\u{23de}") => {
                    let settings = "<m:groupChrPr><m:chr m:val=\"⏞\"/></m:groupChrPr>";
                    format!("<m:groupChr>{settings}<m:e>{}</m:e></m:groupChr>", part(0))
                }
                None => over(&part(0), &part(1)),
            }
        }
        "mfenced" => {
            let inside: Vec<String> = parts.iter().map(|p| one(*p, deep + 1)).collect();
            let (open, close) = (attr(n, "open"), attr(n, "close"));
            fenced(open.unwrap_or("("), close.unwrap_or(")"), &inside)
        }
        "mtable" => {
            let rows = parts
                .iter()
                .filter(|r| matches!(r.tag_name().name(), "mtr" | "mlabeledtr"));
            let rows: Vec<String> = rows
                .map(|row| {
                    let cells = elements(*row).filter(|c| c.tag_name().name() == "mtd");
                    cells
                        .map(|c| format!("<m:e>{}</m:e>", all(c, deep + 1)))
                        .collect()
                })
                .collect();
            // One column is lines, one under the other.
            let single = rows.iter().all(|r| r.matches("</m:e>").count() < 2);
            if single && parts.iter().all(|r| elements(*r).count() == 1) {
                return format!("<m:eqArr>{}</m:eqArr>", rows.concat());
            }
            let rows: String = rows.iter().map(|r| format!("<m:mr>{r}</m:mr>")).collect();
            format!("<m:m>{}{rows}</m:m>", columns(n, &parts))
        }
        // What it was typed as, beside what it is.
        "annotation" | "annotation-xml" | "mphantom" | "maligngroup" | "malignmark" => {
            String::new()
        }
        _ => all(n, deep),
    }
}

/// The sides that the columns of a table are set to, by which equations that
/// line up are known from a matrix.
fn columns(table: Node, rows: &[Node]) -> String {
    let own = attr(table, "columnalign").map(|a| a.split_whitespace().collect());
    let said = || -> Vec<&str> {
        let cells = rows.first().into_iter().flat_map(|r| elements(*r));
        cells
            .map(|c| attr(c, "columnalign").unwrap_or("center"))
            .collect()
    };
    let side = |s: &str| {
        format!(
            "<m:mc><m:mcPr><m:mcJc m:val=\"{}\"/></m:mcPr></m:mc>",
            escaped(s)
        )
    };
    let sides: String = own.unwrap_or_else(said).into_iter().map(side).collect();
    format!("<m:mPr><m:mcs>{sides}</m:mcs></m:mPr>")
}

/// The line that goes round something, such as |x|, for the sign that web pages
/// have there, which stands between two things by itself.
fn upright_line(said: &str) -> Option<&'static str> {
    match said {
        "∣" => Some("|"),
        "∥" => Some("‖"),
        _ => None,
    }
}

fn under(base: &str, below: &str) -> String {
    format!("<m:limLow><m:e>{base}</m:e><m:lim>{below}</m:lim></m:limLow>")
}

fn over(base: &str, above: &str) -> String {
    format!("<m:limUpp><m:e>{base}</m:e><m:lim>{above}</m:lim></m:limUpp>")
}

/// The sign that a sum or an integral begins with, where one does.
fn large(parts: &[Node]) -> Option<String> {
    let sign = words(*parts.first()?).trim().to_owned();
    let mut signs = sign.chars();
    let one = signs.next().filter(|_| signs.next().is_none())?;
    ('∫'..='∳')
        .contains(&one)
        .then_some(())
        .or("∑∏∐⋃⋂⨁⨂".contains(one).then_some(()))?;
    Some(sign)
}

fn nary(sign: &str, below: &str, above: &str) -> String {
    let hidden = |name: &str, part: &str| match part.is_empty() {
        true => format!("<m:{name}Hide/>"),
        false => String::new(),
    };
    format!(
        "<m:nary><m:naryPr><m:chr m:val=\"{sign}\"/>{}{}</m:naryPr><m:sub>{below}</m:sub><m:sup>{above}</m:sup><m:e/></m:nary>",
        hidden("sub", below),
        hidden("sup", above)
    )
}

#[cfg(test)]
mod tests {
    /// A formula in MathML, as Typst has it.
    fn typst(inside: &str) -> String {
        let text = format!("<math>{inside}</math>");
        let tree = roxmltree::Document::parse(&text).unwrap();
        let word = super::formula(tree.root_element()).unwrap();
        let word = super::super::write::whole("p", &word);
        let tree = roxmltree::Document::parse(&word).unwrap();
        let formula = tree.root_element().first_element_child().unwrap();
        crate::omml::convert(formula).unwrap()
    }

    #[test]
    fn formulas_come_through_word() {
        let half = "<mfrac><mrow><mi>a</mi><mo>+</mo><mi>b</mi></mrow><mn>2</mn></mfrac>";
        let whole = format!(
            "<semantics><mrow><mi>x</mi><mo>=</mo>{half}</mrow><annotation>x= {{a+b}} over 2</annotation></semantics>"
        );
        assert_eq!(typst(&whole), "x = frac(a + b, 2)");
        assert_eq!(
            typst("<msqrt><msup><mi>x</mi><mn>2</mn></msup></msqrt>"),
            "sqrt(x^2)"
        );
        let sum = "<munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><msub><mi>x</mi><mi>i</mi></msub>";
        assert_eq!(typst(sum), "sum_(i = 1)^n x_i");
        assert_eq!(typst("<mover><mi>x</mi><mo>¯</mo></mover>"), "macron(x)");
        let row =
            |a: &str, b: &str| format!("<mtr><mtd><mi>{a}</mi></mtd><mtd><mi>{b}</mi></mtd></mtr>");
        let rows = row("a", "b") + &row("c", "d");
        let square = format!("<mrow><mo>[</mo><mtable>{rows}</mtable><mo>]</mo></mrow>");
        assert_eq!(typst(&square), "mat(delim: \"[\", a, b; c, d)");
        assert_eq!(
            typst("<mi>sin</mi><mrow><mo>(</mo><mi>x</mi><mo>)</mo></mrow>"),
            "sin (x)"
        );
    }

    #[test]
    fn as_web_pages_have_them() {
        // #568.
        let cell = |said: &str| format!("<mtd>{said}</mtd>");
        let row = |a: &str, b: &str| format!("<mtr>{}{}</mtr>", cell(a), cell(b));
        let rows = row("<mi>x</mi>", "<mtext>if so</mtext>") + &row("<mn>0</mn>", "<mi>y</mi>");
        let table = format!("<mrow><mo>{{</mo><mtable>{rows}</mtable></mrow>");
        assert_eq!(typst(&table), "cases(x & \"if so\", 0 & y)");
        let rows = row("<mi>a</mi>", "<mo>=</mo><mi>b</mi>") + &row("", "<mo>=</mo><mi>c</mi>");
        let table = format!("<mtable columnalign=\"right left\">{rows}</mtable>");
        assert_eq!(typst(&table), "a & = b \\ & = c");
        let hat = "<mover accent=\"true\"><mi>H</mi><mo>\u{302}</mo></mover>";
        assert_eq!(typst(hat), "hat(H)");
        assert_eq!(typst("<mo>Var</mo><mi>X</mi>"), "op(\"Var\") X");
        let line = "<mi mathvariant=\"normal\">∣</mi>";
        assert_eq!(typst(&format!("{line}<mi>x</mi>{line}")), "| x |");
        assert_eq!(typst("<mi>A</mi><mo>∣</mo><mi>B</mi>"), "A ∣ B");
        let tall = "<mo fence=\"true\">∣</mo>";
        let half = "<mfrac><mn>1</mn><mn>2</mn></mfrac>";
        let tall = format!("{tall}{half}{tall}<mi>x</mi>");
        assert_eq!(typst(&tall), "lr(| frac(1, 2) |) x");
        let prime = "<msup><mi>f</mi><mo mathvariant=\"normal\">′</mo></msup>";
        assert_eq!(typst(prime), "f'");
        assert_eq!(
            typst("<mover accent=\"true\"><mi>x</mi><mo>ˉ</mo></mover>"),
            "macron(x)"
        );
        assert_eq!(
            typst("<mi mathvariant=\"normal\">Ψ</mi><mspace width=\"1em\"/><mi>x</mi>"),
            "Ψ quad x"
        );
    }
}
