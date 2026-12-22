// SPDX-License-Identifier: AGPL-3.0-or-later
//! The little HTML that turns up inside Markdown, cut into tags and text.
//! It is not a browser's parser: what it does not follow it skips.

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    Open {
        name: String,
        attributes: Vec<(String, String)>,
    },
    Close(String),
}

/// Cuts `html` into pieces. Comments, declarations and the insides of
/// scripts and styles are left out.
pub fn pieces(html: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        let Some(at) = rest.find('<') else {
            out.push(Piece::Text(decode(rest)));
            break;
        };
        if at > 0 {
            out.push(Piece::Text(decode(&rest[..at])));
            rest = &rest[at..];
        }
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |e| &comment[e + 3..]);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').map_or("", |e| &rest[e + 1..]);
            continue;
        }
        let Some(end) = tag_end(rest) else {
            // A bare "<" is only a character.
            out.push(Piece::Text(decode(rest)));
            break;
        };
        let inside = &rest[1..end];
        rest = &rest[end + 1..];
        match tag(inside) {
            Some(Piece::Open { name, .. }) if name == "script" || name == "style" => {
                let close = format!("</{name}");
                let lower = rest.to_ascii_lowercase();
                rest = lower
                    .find(&close)
                    .and_then(|c| rest[c..].find('>').map(|e| &rest[c + e + 1..]))
                    .unwrap_or("");
            }
            Some(piece) => out.push(piece),
            None => out.push(Piece::Text(format!("<{}>", decode(inside)))),
        }
    }
    out
}

/// Where the tag at the start of `text` ends, skipping quoted attributes.
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

fn tag(inside: &str) -> Option<Piece> {
    let (closing, inside) = match inside.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, inside),
    };
    let end = inside
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(inside.len());
    let name = inside[..end].to_ascii_lowercase();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    if closing {
        return Some(Piece::Close(name));
    }
    let mut attributes = Vec::new();
    let mut rest = inside[end..].trim_start();
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(rest.len());
        let key = rest[..end].trim_matches('/').to_ascii_lowercase();
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            match after.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let end = after[1..].find(q).map_or(after.len(), |e| e + 1);
                    value = &after[1..end];
                    rest = after.get(end + 1..).unwrap_or("");
                }
                _ => {
                    let end = after.find(char::is_whitespace).unwrap_or(after.len());
                    value = after[..end].trim_end_matches('/');
                    rest = &after[end..];
                }
            }
        }
        if !key.is_empty() {
            attributes.push((key, decode(value)));
        }
        rest = rest.trim_start();
        if end == 0 && value.is_empty() {
            // Nothing was read, such as a stray "=": step over it.
            rest = rest.get(1..).unwrap_or("");
        }
    }
    Some(Piece::Open { name, attributes })
}

/// Decodes the character references people write by hand.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let decoded = end.and_then(|e| {
            let name = &rest[1..e];
            match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                "hellip" => Some('…'),
                "copy" => Some('©'),
                "middot" => Some('·'),
                "times" => Some('×'),
                _ => {
                    let digits = name.strip_prefix('#')?;
                    let code = match digits.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => digits.parse().ok()?,
                    };
                    char::from_u32(code)
                }
            }
        });
        match (decoded, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_text_and_references() {
        let got = pieces(
            "a &amp; b<!-- no --><IMG src='x>y.png' alt=\"A &quot;b&quot;\" hidden/>&#x2013;</p><script>1<2</script>z < 3",
        );
        assert_eq!(
            got,
            vec![
                Piece::Text("a & b".into()),
                Piece::Open {
                    name: "img".into(),
                    attributes: vec![
                        ("src".into(), "x>y.png".into()),
                        ("alt".into(), "A \"b\"".into()),
                        ("hidden".into(), "".into()),
                    ],
                },
                Piece::Text("–".into()),
                Piece::Close("p".into()),
                Piece::Text("z ".into()),
                Piece::Text("< 3".into()),
            ]
        );
    }

    #[test]
    fn broken_tags_end() {
        for html in [
            "<",
            "<a =",
            "<a = =>",
            "<a b='",
            "<>",
            "</>",
            "&",
            "&#xffffffff;",
            "<a ==\">",
            "<é>",
        ] {
            pieces(html);
        }
    }
}
