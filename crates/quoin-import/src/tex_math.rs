// SPDX-License-Identifier: AGPL-3.0-or-later
//! TeX maths, as Markdown and LaTeX documents write it, turned into
//! Typst's. Only maths: macros a document defines are expanded before
//! this sees them.
//!
//! A command that is not known becomes its own name in quotes, so nothing
//! goes missing silently, and is reported to the caller.

use std::collections::BTreeSet;

/// One equation in Typst, and the commands in it that were not known.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Converted {
    pub typst: String,
    pub unknown: BTreeSet<String>,
}

/// Converts what stands between the dollar signs. When the result would
/// not parse, the TeX itself comes back in quotes.
pub fn convert(tex: &str) -> Converted {
    let mut p = Parser {
        tokens: tokens(tex),
        at: 0,
        depth: 0,
        unknown: BTreeSet::new(),
    };
    let items = p.items(&Stop::End);
    let typst = join(&items, false);
    if crate::typst::broken(&typst_syntax::parse_math(&typst)) || holds_code(&typst) {
        let mut unknown = p.unknown;
        unknown.insert(tex.trim().to_string());
        return Converted {
            typst: quoted(tex.trim()),
            unknown,
        };
    }
    Converted {
        typst,
        unknown: p.unknown,
    }
}

/// A `#` that is neither escaped nor the `#none` this module writes.
fn holds_code(typst: &str) -> bool {
    typst
        .replace("\\#", "")
        .replace("#none", "")
        .split('"')
        .step_by(2)
        .any(|outside| outside.contains('#'))
}

fn quoted(text: &str) -> String {
    crate::typst::string(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Command(String),
    Char(char),
    Number(String),
    Open,
    Close,
    Sup,
    Sub,
    Amp,
    /// `\\`
    Row,
    Space,
}

fn tokens(tex: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = tex.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.peek().copied() {
                Some(n) if n.is_ascii_alphabetic() => {
                    let mut name = String::new();
                    while let Some(n) = chars.next_if(char::is_ascii_alphabetic) {
                        name.push(n);
                    }
                    // `\operatorname*` and the like mean the same here.
                    chars.next_if_eq(&'*');
                    Token::Command(name)
                }
                Some('\\') => {
                    chars.next();
                    // `\\[2pt]` asks for space between rows.
                    if chars.peek() == Some(&'[') {
                        for c in chars.by_ref() {
                            if c == ']' {
                                break;
                            }
                        }
                    }
                    Token::Row
                }
                Some(n) => {
                    chars.next();
                    Token::Command(n.to_string())
                }
                None => Token::Char('\\'),
            },
            '{' => Token::Open,
            '}' => Token::Close,
            '^' => Token::Sup,
            '_' => Token::Sub,
            '&' => Token::Amp,
            '%' => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
                Token::Space
            }
            '0'..='9' => {
                let mut n = c.to_string();
                loop {
                    let mut ahead = chars.clone();
                    // `1{,}000`: braces keep the space off a thousands comma.
                    if ahead.by_ref().take(3).eq(['{', ',', '}'])
                        && ahead.next().is_some_and(|d| d.is_ascii_digit())
                    {
                        chars.nth(2);
                        n.push(',');
                        continue;
                    }
                    let mut ahead = chars.clone();
                    match ahead.next() {
                        Some(d) if d.is_ascii_digit() => {
                            n.push(d);
                            chars.next();
                        }
                        Some('.')
                            if !n.contains('.')
                                && ahead.next().is_some_and(|d| d.is_ascii_digit()) =>
                        {
                            n.push('.');
                            chars.next();
                        }
                        _ => break,
                    }
                }
                Token::Number(n)
            }
            c if c.is_whitespace() => Token::Space,
            c => Token::Char(c),
        });
    }
    out
}

/// A piece of the result. Delimiters and separators are kept apart until
/// it is known whether they stand inside a call's brackets.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    Plain(String),
    Opening(String),
    Closing(String),
    Comma,
    Semicolon,
    Amp,
    Row,
    /// `^` or `_` and what it raises or lowers.
    Script(char, Vec<Item>),
    Prime(usize),
}

enum Stop {
    End,
    Brace,
    Bracket,
    /// `\right`
    Right,
    /// `\end{...}`
    Environment,
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    unknown: BTreeSet<String>,
}

/// Groups nested deeper than this are not maths anyone wrote by hand.
const MAX_DEPTH: usize = 60;

impl Parser {
    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.at).cloned();
        self.at += 1;
        t
    }

    fn skip_space(&mut self) {
        while self.tokens.get(self.at) == Some(&Token::Space) {
            self.at += 1;
        }
    }

    fn items(&mut self, stop: &Stop) -> Vec<Item> {
        let mut out = Vec::new();
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.at = self.tokens.len();
        }
        while let Some(token) = self.next() {
            match token {
                Token::Space => {}
                Token::Close => {
                    if matches!(stop, Stop::Brace) {
                        break;
                    }
                }
                Token::Char(']') if matches!(stop, Stop::Bracket) => break,
                Token::Command(c) if c == "right" && matches!(stop, Stop::Right) => break,
                Token::Command(c) if c == "end" && matches!(stop, Stop::Environment) => {
                    self.name();
                    break;
                }
                Token::Sup | Token::Sub => {
                    let sign = if token == Token::Sup { '^' } else { '_' };
                    let body = self.argument();
                    if out.is_empty() {
                        out.push(Item::Plain("\"\"".into()));
                    }
                    out.push(Item::Script(sign, body));
                }
                Token::Char('\'') => {
                    if let Some(Item::Prime(n)) = out.last_mut() {
                        *n += 1;
                    } else {
                        out.push(Item::Prime(1));
                    }
                }
                other => self.one(other, &mut out),
            }
        }
        self.depth -= 1;
        out
    }

    /// The items of the next group, or the next single thing.
    fn argument(&mut self) -> Vec<Item> {
        self.skip_space();
        let mut out = Vec::new();
        match self.next() {
            Some(Token::Open) => return self.items(&Stop::Brace),
            // TeX takes one digit, not the number.
            Some(Token::Number(n)) if n.len() > 1 => {
                self.at -= 1;
                let rest = n[1..].trim_start_matches('.').to_string();
                self.tokens[self.at] = Token::Number(rest);
                out.push(Item::Plain(n[..1].to_string()));
            }
            Some(token) => self.one(token, &mut out),
            None => {}
        }
        out
    }

    /// `[...]` straight after a command.
    fn option(&mut self) -> Option<Vec<Item>> {
        self.skip_space();
        if self.tokens.get(self.at) != Some(&Token::Char('[')) {
            return None;
        }
        self.at += 1;
        Some(self.items(&Stop::Bracket))
    }

    /// The next group as the letters in it, such as `\begin{cases}`.
    fn name(&mut self) -> String {
        self.raw_group().trim().trim_end_matches('*').to_string()
    }

    /// The next group's text, for `\text{...}`.
    fn raw_group(&mut self) -> String {
        self.skip_space();
        let mut out = String::new();
        let mut depth = 0;
        while let Some(token) = self.next() {
            match token {
                Token::Open => depth += 1,
                Token::Close => {
                    depth -= 1;
                    if depth <= 0 {
                        break;
                    }
                }
                Token::Command(c) => match c.as_str() {
                    "," | ";" | ":" | "!" | " " | "quad" | "qquad" => out.push(' '),
                    c if c.len() == 1 && !c.starts_with(char::is_alphabetic) => out.push_str(c),
                    _ => {}
                },
                Token::Char('~') | Token::Space => out.push(' '),
                Token::Char(c) => out.push(c),
                Token::Number(n) => out.push_str(&n),
                Token::Sup => out.push('^'),
                Token::Sub => out.push('_'),
                Token::Amp => out.push('&'),
                Token::Row => out.push(' '),
            }
            if depth == 0 {
                break;
            }
        }
        out
    }

    fn call(&mut self, name: &str, out: &mut Vec<Item>) {
        let body = self.argument();
        out.push(Item::Plain(format!("{name}({})", join(&body, true))));
    }

    fn one(&mut self, token: Token, out: &mut Vec<Item>) {
        match token {
            Token::Space | Token::Close => {}
            Token::Sup | Token::Sub => {}
            Token::Amp => out.push(Item::Amp),
            Token::Row => out.push(Item::Row),
            Token::Number(n) if n.contains(',') => {
                out.push(Item::Plain(crate::typst::string(&n)));
            }
            Token::Number(n) => out.push(Item::Plain(n)),
            Token::Open => {
                let group = self.items(&Stop::Brace);
                out.extend(group);
            }
            Token::Char(c) => out.push(character(c)),
            Token::Command(name) => self.command(&name, out),
        }
    }

    fn command(&mut self, name: &str, out: &mut Vec<Item>) {
        if let Some(call) = lookup(CALLS, name) {
            return self.call(call, out);
        }
        if let Some(symbol) = lookup(SYMBOLS, name) {
            out.push(Item::Plain(symbol.into()));
            return;
        }
        if FUNCTIONS.contains(&name) {
            out.push(Item::Plain(name.into()));
            return;
        }
        match name {
            // How it is set, which Typst decides for itself.
            "limits" | "nolimits" | "displaystyle" | "textstyle" | "scriptstyle"
            | "scriptscriptstyle" | "nonumber" | "notag" | "!" | "big" | "Big" | "bigg"
            | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" | "biggl" | "biggr" | "Biggl"
            | "Biggr" | "bigm" | "Bigm" | "middle" | "allowbreak" | "protect" | "mathstrut"
            | "strut" | "right" | "/" | "relax" => {}
            "{" => out.push(Item::Opening("{".into())),
            "}" => out.push(Item::Closing("}".into())),
            "langle" => out.push(Item::Opening("⟨".into())),
            "rangle" => out.push(Item::Closing("⟩".into())),
            "lfloor" => out.push(Item::Opening("⌊".into())),
            "rfloor" => out.push(Item::Closing("⌋".into())),
            "lceil" => out.push(Item::Opening("⌈".into())),
            "rceil" => out.push(Item::Closing("⌉".into())),
            "lbrace" => out.push(Item::Opening("{".into())),
            "rbrace" => out.push(Item::Closing("}".into())),
            "lbrack" => out.push(Item::Opening("[".into())),
            "rbrack" => out.push(Item::Closing("]".into())),
            "$" | "#" | "&" | "_" => out.push(Item::Plain(format!("\\{name}"))),
            "label" | "tag" | "hspace" | "vspace" | "phantom" | "color" | "textcolor" => {
                self.raw_group();
            }
            "frac" | "dfrac" | "tfrac" | "cfrac" | "binom" | "dbinom" | "tbinom" => {
                let call = if name.ends_with("binom") {
                    "binom"
                } else {
                    "frac"
                };
                let (a, b) = (self.argument(), self.argument());
                out.push(Item::Plain(format!(
                    "{call}({}, {})",
                    join(&a, true),
                    join(&b, true)
                )));
            }
            "stackrel" | "overset" | "underset" => {
                let (script, base) = (self.argument(), self.argument());
                let sign = if name == "underset" { '_' } else { '^' };
                out.push(Item::Plain(format!("limits({})", join(&base, true))));
                out.push(Item::Script(sign, script));
            }
            "xrightarrow" | "xleftarrow" | "xRightarrow" | "xLeftarrow" | "xleftrightarrow"
            | "xLeftrightarrow" | "xmapsto" | "xhookrightarrow" | "xhookleftarrow" => {
                let arrow = match name {
                    "xrightarrow" => "->",
                    "xleftarrow" => "<-",
                    "xRightarrow" => "=>",
                    "xLeftarrow" => "arrow.l.double",
                    "xleftrightarrow" => "<->",
                    "xLeftrightarrow" => "<=>",
                    "xmapsto" => "|->",
                    "xhookrightarrow" => "arrow.r.hook",
                    _ => "arrow.l.hook",
                };
                // As long as the words over it and under it.
                let below = self.option();
                let above = self.argument();
                out.push(Item::Plain(format!("stretch({arrow})")));
                let scripts = [('_', below.unwrap_or_default()), ('^', above)];
                for (sign, script) in scripts.into_iter().filter(|(_, s)| !s.is_empty()) {
                    out.push(Item::Script(sign, script));
                }
            }
            "sqrt" => {
                let index = self.option();
                let body = self.argument();
                out.push(Item::Plain(match index {
                    Some(n) => format!("root({}, {})", join(&n, true), join(&body, true)),
                    None => format!("sqrt({})", join(&body, true)),
                }));
            }
            "overbrace" | "underbrace" => {
                let body = self.argument();
                self.skip_space();
                let sign = if name == "overbrace" {
                    Token::Sup
                } else {
                    Token::Sub
                };
                let note = if self.tokens.get(self.at) == Some(&sign) {
                    self.at += 1;
                    format!(", {}", join(&self.argument(), true))
                } else {
                    String::new()
                };
                out.push(Item::Plain(format!("{name}({}{note})", join(&body, true))));
            }
            "text" | "textrm" | "textnormal" | "mbox" | "hbox" | "textsf" | "texttt" | "textup" => {
                let text = self.raw_group();
                out.push(Item::Plain(crate::typst::string(&text)));
            }
            "textbf" | "textit" | "emph" => {
                let call = if name == "textbf" { "bold" } else { "italic" };
                let text = crate::typst::string(&self.raw_group());
                out.push(Item::Plain(format!("{call}({text})")));
            }
            "mathrm" | "operatorname" | "mathop" | "DeclareMathOperator" => {
                // Letters are a name, such as `\mathrm{Var}`; anything else is maths.
                let start = self.at;
                let text = self.raw_group();
                let word = text.trim();
                if word.is_empty() {
                } else if word
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
                {
                    let text = crate::typst::string(word);
                    out.push(Item::Plain(if name == "mathrm" {
                        if word.chars().count() == 1 {
                            format!("upright({word})")
                        } else {
                            text
                        }
                    } else {
                        format!("op({text})")
                    }));
                } else {
                    self.at = start;
                    self.call("upright", out);
                }
            }
            "mathbf" => {
                let body = self.argument();
                out.push(Item::Plain(format!("upright(bold({}))", join(&body, true))));
            }
            "mathbb" => {
                let body = join(&self.argument(), true);
                out.push(Item::Plain(match body.as_str() {
                    "N" | "Z" | "Q" | "R" | "C" => body.repeat(2),
                    _ => format!("bb({body})"),
                }));
            }
            "pmod" => {
                let body = self.argument();
                out.push(Item::Plain(format!(
                    "quad (mod thin {})",
                    join(&body, true)
                )));
            }
            "not" => {
                let mut next = Vec::new();
                self.skip_space();
                if let Some(t) = self.next() {
                    self.one(t, &mut next);
                }
                let negated = match next.as_slice() {
                    [Item::Plain(s)] => lookup(NEGATED, s),
                    _ => None,
                };
                match negated {
                    Some(n) => out.push(Item::Plain(n.into())),
                    None => out.push(Item::Plain(format!("cancel({})", join(&next, true)))),
                }
            }
            "left" => self.fenced(out),
            "begin" => self.environment(out),
            "end" => {
                self.raw_group();
            }
            other => {
                self.unknown.insert(format!("\\{other}"));
                out.push(Item::Plain(quoted(&format!("\\{other}"))));
            }
        }
    }

    /// `\left( ... \right)`. Typst grows ordinary pairs of brackets by
    /// itself; bars and one-sided brackets have to be asked for.
    fn fenced(&mut self, out: &mut Vec<Item>) {
        let left = self.delimiter();
        let body = self.items(&Stop::Right);
        let right = self.delimiter();
        if let (Some(l @ Item::Opening(_)), Some(r @ Item::Closing(_))) = (&left, &right) {
            out.push(l.clone());
            out.extend(body);
            out.push(r.clone());
            return;
        }
        let side = |d: Option<Item>| d.map(|d| join(&[d], true)).unwrap_or_default();
        let parts = [side(left), join(&body, true), side(right)];
        let inside: Vec<&str> = parts
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect();
        out.push(Item::Plain(format!("lr({})", inside.join(" "))));
    }

    /// The bracket after `\left` or `\right`; a full stop means none.
    fn delimiter(&mut self) -> Option<Item> {
        self.skip_space();
        match self.next()? {
            Token::Char('.') => None,
            Token::Char('<') => Some(Item::Opening("⟨".into())),
            Token::Char('>') => Some(Item::Closing("⟩".into())),
            token => {
                let mut one = Vec::new();
                self.one(token, &mut one);
                one.into_iter().next()
            }
        }
    }

    fn environment(&mut self, out: &mut Vec<Item>) {
        let name = self.name();
        if matches!(name.as_str(), "array" | "alignat" | "alignedat" | "tabular") {
            // How the columns line up.
            self.option();
            self.raw_group();
        }
        let body = self.items(&Stop::Environment);
        let delimiter = match name.as_str() {
            "pmatrix" => "\"(\"",
            "bmatrix" => "\"[\"",
            "Bmatrix" => "\"{\"",
            "vmatrix" => "\"|\"",
            "Vmatrix" => "\"‖\"",
            "matrix" | "smallmatrix" | "array" | "tabular" | "substack" => "#none",
            "cases" | "dcases" | "rcases" => {
                let rows: Vec<String> = body
                    .split(|i| *i == Item::Row)
                    .filter(|r| !r.is_empty())
                    .map(|r| join(r, true))
                    .collect();
                let side = if name == "rcases" {
                    "reverse: #true, "
                } else {
                    ""
                };
                let rows = if rows.is_empty() {
                    "\"\"".into()
                } else {
                    rows.join(", ")
                };
                out.push(Item::Plain(format!("cases({side}{rows})")));
                return;
            }
            // Lines that line up, which Typst writes the same way.
            _ => {
                let end = body
                    .iter()
                    .rposition(|i| *i != Item::Row)
                    .map_or(0, |i| i + 1);
                out.extend_from_slice(&body[..end]);
                return;
            }
        };
        let rows: Vec<String> = body
            .split(|i| *i == Item::Row)
            .filter(|r| !r.is_empty())
            .map(|r| {
                let cells: Vec<String> = r
                    .split(|i| *i == Item::Amp)
                    .map(|c| join(c, true))
                    .collect();
                cells.join(", ")
            })
            .collect();
        out.push(Item::Plain(format!(
            "mat(delim: {delimiter}, {})",
            rows.join("; ")
        )));
    }
}

/// One character of an equation.
pub(crate) fn character(c: char) -> Item {
    let plain = |s: &str| Item::Plain(s.to_string());
    match c {
        '(' | '[' | '{' | '⟨' | '⌊' | '⌈' => Item::Opening(c.to_string()),
        ')' | ']' | '}' | '⟩' | '⌋' | '⌉' => Item::Closing(c.to_string()),
        ',' => Item::Comma,
        ';' => Item::Semicolon,
        '&' => Item::Amp,
        '~' => plain("space"),
        '/' => plain("\\/"),
        '#' | '$' | '@' | '`' | '\\' | '^' | '_' => Item::Plain(format!("\\{c}")),
        '"' => plain("quote.double"),
        '\'' => Item::Prime(1),
        c => Item::Plain(c.to_string()),
    }
}

/// Items as Typst, one space between them. Inside a call's brackets a
/// comma or a bracket without its partner has to be escaped, or it would
/// end the argument.
pub(crate) fn join(items: &[Item], in_call: bool) -> String {
    // A line break at the end would escape whatever closes the group.
    let end = items.iter().rposition(|i| *i != Item::Row);
    let items = &items[..end.map_or(0, |e| e + 1)];
    if in_call && items.is_empty() {
        // Typst refuses a call without its argument.
        return "\"\"".into();
    }
    let partners = partners(items);
    let mut out = String::new();
    for (i, item) in items.iter().enumerate() {
        let (text, close_up) = match item {
            Item::Plain(s) => (s.clone(), false),
            Item::Opening(s) | Item::Closing(s) => {
                let closing = matches!(item, Item::Closing(_)) && !out.ends_with('\\');
                if partners[i] {
                    (s.clone(), closing)
                } else {
                    (format!("\\{s}"), closing)
                }
            }
            Item::Comma => ((if in_call { "\\," } else { "," }).to_string(), true),
            Item::Semicolon => ((if in_call { "\\;" } else { ";" }).to_string(), true),
            Item::Amp => ("&".into(), false),
            Item::Row => ("\\".into(), false),
            Item::Prime(n) => ("'".repeat(*n), true),
            Item::Script(sign, body) => {
                let body_text = join(body, false);
                let simple =
                    matches!(body.as_slice(), [Item::Plain(_)]) && !body_text.starts_with('"');
                (
                    if simple {
                        format!("{sign}{body_text}")
                    } else {
                        format!("{sign}({body_text})")
                    },
                    true,
                )
            }
        };
        let after_open = i > 0 && matches!(items[i - 1], Item::Opening(_)) && partners[i - 1];
        let after_row = i > 0 && items[i - 1] == Item::Row;
        if after_row || !(out.is_empty() || close_up || after_open) {
            out.push(' ');
        }
        out.push_str(&text);
    }
    out
}

/// Which brackets have a partner, going by nesting alone: `[0, 1)` counts,
/// as it does for Typst.
fn partners(items: &[Item]) -> Vec<bool> {
    let mut paired = vec![false; items.len()];
    let mut open = Vec::new();
    for (i, item) in items.iter().enumerate() {
        match item {
            Item::Opening(_) => open.push(i),
            Item::Closing(_) => {
                if let Some(o) = open.pop() {
                    paired[o] = true;
                    paired[i] = true;
                }
            }
            // A pair does not reach over a cell or a line.
            Item::Amp | Item::Row => open.clear(),
            _ => {}
        }
    }
    paired
}

fn lookup<'a>(table: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
    table.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

/// Commands that take one argument, as Typst functions do.
const CALLS: &[(&str, &str)] = &[
    ("hat", "hat"),
    ("widehat", "hat"),
    ("bar", "macron"),
    ("overline", "overline"),
    ("underline", "underline"),
    ("vec", "arrow"),
    ("overrightarrow", "arrow"),
    ("tilde", "tilde"),
    ("widetilde", "tilde"),
    ("dot", "dot"),
    ("ddot", "dot.double"),
    ("acute", "acute"),
    ("grave", "grave"),
    ("breve", "breve"),
    ("check", "caron"),
    ("mathring", "circle"),
    ("mathcal", "cal"),
    ("mathscr", "scr"),
    ("mathfrak", "frak"),
    ("mathsf", "sans"),
    ("mathtt", "mono"),
    ("mathit", "italic"),
    ("boldsymbol", "bold"),
    ("bm", "bold"),
    ("cancel", "cancel"),
    ("boxed", "display"),
];

/// Names that are the same in both.
pub(crate) const FUNCTIONS: &[&str] = &[
    "alpha", "beta", "gamma", "delta", "zeta", "eta", "iota", "kappa", "lambda", "mu", "nu", "xi",
    "pi", "rho", "sigma", "tau", "upsilon", "chi", "psi", "omega", "Gamma", "Delta", "Theta",
    "Lambda", "Xi", "Pi", "Sigma", "Upsilon", "Phi", "Psi", "Omega", "sin", "cos", "tan", "cot",
    "sec", "csc", "sinh", "cosh", "tanh", "coth", "arcsin", "arccos", "arctan", "exp", "log", "ln",
    "lg", "det", "dim", "ker", "hom", "deg", "gcd", "min", "max", "sup", "inf", "lim", "liminf",
    "limsup", "arg", "Pr", "sum", "forall", "exists", "approx", "equiv", "prop", "in", "quad",
    "tilde", "dagger",
];

const SYMBOLS: &[(&str, &str)] = &[
    ("epsilon", "epsilon.alt"),
    ("varepsilon", "epsilon"),
    ("theta", "theta"),
    ("vartheta", "theta.alt"),
    ("phi", "phi.alt"),
    ("varphi", "phi"),
    ("varrho", "rho.alt"),
    ("varsigma", "sigma.alt"),
    ("varpi", "pi.alt"),
    ("omicron", "omicron"),
    ("ell", "ell"),
    ("hbar", "planck"),
    ("imath", "dotless.i"),
    ("jmath", "dotless.j"),
    ("Re", "Re"),
    ("Im", "Im"),
    ("aleph", "aleph"),
    ("infty", "infinity"),
    ("partial", "partial"),
    ("nabla", "nabla"),
    ("emptyset", "emptyset"),
    ("varnothing", "emptyset"),
    ("prime", "prime"),
    ("degree", "degree"),
    ("circ", "compose"),
    ("angle", "angle"),
    ("triangle", "triangle.stroked.t"),
    ("square", "square.stroked"),
    ("Box", "square.stroked"),
    ("blacksquare", "square.filled"),
    ("qed", "qed"),
    ("top", "top"),
    ("bot", "bot"),
    ("prod", "product"),
    ("coprod", "product.co"),
    ("int", "integral"),
    ("iint", "integral.double"),
    ("iiint", "integral.triple"),
    ("oint", "integral.cont"),
    ("bigcup", "union.big"),
    ("bigcap", "inter.big"),
    ("bigoplus", "plus.o.big"),
    ("bigotimes", "times.o.big"),
    ("bigvee", "or.big"),
    ("bigwedge", "and.big"),
    ("cup", "union"),
    ("cap", "inter"),
    ("sqcup", "union.sq"),
    ("sqcap", "inter.sq"),
    ("setminus", "without"),
    ("subset", "subset"),
    ("supset", "supset"),
    ("subseteq", "subset.eq"),
    ("supseteq", "supset.eq"),
    ("subsetneq", "subset.neq"),
    ("supsetneq", "supset.neq"),
    ("ni", "in.rev"),
    ("notin", "in.not"),
    ("nexists", "exists.not"),
    ("neg", "not"),
    ("lnot", "not"),
    ("land", "and"),
    ("wedge", "and"),
    ("lor", "or"),
    ("vee", "or"),
    ("implies", "==>"),
    ("impliedby", "<=="),
    ("iff", "<==>"),
    ("to", "->"),
    ("rightarrow", "->"),
    ("longrightarrow", "-->"),
    ("gets", "<-"),
    ("leftarrow", "<-"),
    ("longleftarrow", "<--"),
    ("leftrightarrow", "<->"),
    ("longleftrightarrow", "<-->"),
    ("Rightarrow", "=>"),
    ("Longrightarrow", "==>"),
    ("Leftarrow", "arrow.l.double"),
    ("Leftrightarrow", "<=>"),
    ("Longleftrightarrow", "<==>"),
    ("mapsto", "|->"),
    ("longmapsto", "arrow.r.long.bar"),
    ("hookrightarrow", "arrow.r.hook"),
    ("hookleftarrow", "arrow.l.hook"),
    ("rightharpoonup", "harpoon.rt"),
    ("leftharpoonup", "harpoon.lt"),
    ("rightleftharpoons", "harpoons.rtlb"),
    ("twoheadrightarrow", "arrow.r.twohead"),
    ("rightsquigarrow", "arrow.r.squiggly"),
    ("leadsto", "arrow.r.squiggly"),
    ("uparrow", "arrow.t"),
    ("downarrow", "arrow.b"),
    ("updownarrow", "arrow.t.b"),
    ("Uparrow", "arrow.t.double"),
    ("Downarrow", "arrow.b.double"),
    ("nearrow", "arrow.tr"),
    ("searrow", "arrow.br"),
    ("swarrow", "arrow.bl"),
    ("nwarrow", "arrow.tl"),
    ("le", "<="),
    ("leq", "<="),
    ("leqslant", "lt.eq.slant"),
    ("ge", ">="),
    ("geq", ">="),
    ("geqslant", "gt.eq.slant"),
    ("lt", "<"),
    ("gt", ">"),
    ("ll", "<<"),
    ("gg", ">>"),
    ("ne", "!="),
    ("neq", "!="),
    ("sim", "tilde.op"),
    ("simeq", "tilde.eq"),
    ("cong", "tilde.equiv"),
    ("approxeq", "approx.eq"),
    ("asymp", "asymp"),
    ("propto", "prop"),
    ("doteq", "eq.dots"),
    ("triangleq", "eq.delta"),
    ("coloneqq", ":="),
    ("prec", "prec"),
    ("succ", "succ"),
    ("preceq", "prec.eq"),
    ("succeq", "succ.eq"),
    ("lesssim", "lt.tilde"),
    ("gtrsim", "gt.tilde"),
    ("perp", "perp"),
    ("parallel", "parallel"),
    ("mid", "divides"),
    ("nmid", "divides.not"),
    ("models", "models"),
    ("vdash", "tack.r"),
    ("dashv", "tack.l"),
    ("vDash", "tack.r.double"),
    ("bowtie", "join"),
    ("pm", "plus.minus"),
    ("mp", "minus.plus"),
    ("times", "times"),
    ("div", "div"),
    ("cdot", "dot.op"),
    ("bullet", "bullet"),
    ("ast", "ast.op"),
    ("star", "star.op"),
    ("oplus", "plus.o"),
    ("ominus", "minus.o"),
    ("otimes", "times.o"),
    ("odot", "dot.o"),
    ("dots", "dots.h"),
    ("ldots", "dots.h"),
    ("cdots", "dots.h.c"),
    ("dotsc", "dots.h"),
    ("dotsb", "dots.h.c"),
    ("vdots", "dots.v"),
    ("ddots", "dots.down"),
    ("therefore", "therefore"),
    ("because", "because"),
    ("lvert", "|"),
    ("rvert", "|"),
    ("vert", "|"),
    ("lVert", "‖"),
    ("rVert", "‖"),
    ("Vert", "‖"),
    ("|", "‖"),
    ("backslash", "backslash"),
    ("%", "%"),
    ("ddagger", "dagger.double"),
    ("S", "section"),
    ("P", "pilcrow"),
    ("pounds", "pound"),
    ("checkmark", "checkmark"),
    ("clubsuit", "suit.club.filled"),
    ("diamondsuit", "suit.diamond.stroked"),
    ("heartsuit", "suit.heart.stroked"),
    ("spadesuit", "suit.spade.filled"),
    ("bmod", "mod"),
    ("mod", "mod"),
    (",", "thin"),
    ("thinspace", "thin"),
    (":", "med"),
    (">", "med"),
    (";", "thick"),
    ("qquad", "wide"),
    (" ", "space"),
    ("enspace", "space.en"),
];

/// What `\not` makes of a symbol already in Typst.
const NEGATED: &[(&str, &str)] = &[
    ("=", "!="),
    ("in", "in.not"),
    ("subset", "subset.not"),
    ("subset.eq", "subset.eq.not"),
    ("supset", "supset.not"),
    ("supset.eq", "supset.eq.not"),
    ("equiv", "equiv.not"),
    ("approx", "approx.not"),
    ("tilde.op", "tilde.not"),
    ("tilde.eq", "tilde.eq.not"),
    ("divides", "divides.not"),
    ("parallel", "parallel.not"),
    ("exists", "exists.not"),
    ("<", "lt.not"),
    (">", "gt.not"),
    ("<=", "lt.eq.not"),
    (">=", "gt.eq.not"),
];

/// Every piece of Typst the tables above can write, for the test that
/// compiles them all.
#[doc(hidden)]
pub fn vocabulary() -> Vec<String> {
    CALLS
        .iter()
        .map(|(_, t)| format!("{t}(x)"))
        .chain(FUNCTIONS.iter().map(|t| t.to_string()))
        .chain(SYMBOLS.iter().map(|(_, t)| t.to_string()))
        .chain(NEGATED.iter().map(|(_, t)| t.to_string()))
        .collect()
}
