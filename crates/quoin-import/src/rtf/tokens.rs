// SPDX-License-Identifier: AGPL-3.0-or-later
//! The signs, commands and letters that a rich text file is made of.

/// One of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Token<'a> {
    Open,
    Close,
    /// `\name` or `\name12`.
    Word(&'a str, Option<i32>),
    /// `\` and a sign, such as `\~`.
    Sign(u8),
    /// `\'e9`, or a byte that is not a sign. What letter it is depends on the
    /// font.
    Byte(u8),
    /// What comes after `\bin`.
    Data(&'a [u8]),
}

pub(super) struct Tokens<'a> {
    bytes: &'a [u8],
    at: usize,
}

fn digit(b: u8) -> Option<u8> {
    char::from(b).to_digit(16).and_then(|d| d.try_into().ok())
}

impl<'a> Tokens<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// The bytes from here that `is` says yes to.
    fn take(&mut self, is: fn(&u8) -> bool) -> &'a [u8] {
        let rest = &self.bytes[self.at..];
        let end = rest.iter().position(|b| !is(b)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    /// The digits of a picture up to its next sign, as bytes.
    pub(super) fn picture(&mut self, out: &mut Vec<u8>, half: &mut Option<u8>) {
        let digits = self.take(|b| !matches!(b, b'{' | b'}' | b'\\'));
        for d in digits.iter().filter_map(|b| digit(*b)) {
            match half.take() {
                Some(high) => out.push(high << 4 | d),
                None => *half = Some(d),
            }
        }
    }

    /// What comes after a `\`.
    fn command(&mut self) -> Option<Token<'a>> {
        let name = self.take(u8::is_ascii_alphabetic);
        if name.is_empty() {
            let sign = self.peek()?;
            self.at += 1;
            if sign != b'\'' {
                return Some(Token::Sign(sign));
            }
            let two = self.bytes.get(self.at..self.at + 2);
            let byte = two.and_then(|t| Some(digit(t[0])? << 4 | digit(t[1])?));
            return Some(match byte {
                Some(byte) => {
                    self.at += 2;
                    Token::Byte(byte)
                }
                None => Token::Sign(sign),
            });
        }
        let name = std::str::from_utf8(name).unwrap_or_default();
        let before = self.at;
        let minus = self.peek() == Some(b'-');
        self.at += usize::from(minus);
        let digits = self.take(u8::is_ascii_digit);
        let number = if digits.is_empty() {
            self.at = before;
            None
        } else {
            let read = |n: i64, d: &u8| (n * 10 + i64::from(d - b'0')).min(i64::from(i32::MAX));
            let n = digits.iter().fold(0, read);
            i32::try_from(if minus { -n } else { n }).ok()
        };
        if self.peek() == Some(b' ') {
            self.at += 1;
        }
        if name == "bin" {
            let rest = &self.bytes[self.at..];
            let long = usize::try_from(number.unwrap_or(0)).unwrap_or(0);
            let data = &rest[..long.min(rest.len())];
            self.at += data.len();
            return Some(Token::Data(data));
        }
        Some(Token::Word(name, number))
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        loop {
            let b = self.peek()?;
            self.at += 1;
            return Some(match b {
                b'{' => Token::Open,
                b'}' => Token::Close,
                b'\\' => return self.command(),
                b'\r' | b'\n' | 0 => continue,
                _ => Token::Byte(b),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_commands_and_letters() {
        let all: Vec<Token> = Tokens::new(b"{\\b0 a\r\n\\'e9\\~\\li-360\\bin2 }{x}").collect();
        assert_eq!(
            all,
            [
                Token::Open,
                Token::Word("b", Some(0)),
                Token::Byte(b'a'),
                Token::Byte(0xe9),
                Token::Sign(b'~'),
                Token::Word("li", Some(-360)),
                Token::Data(b"}{"),
                Token::Byte(b'x'),
                Token::Close,
            ]
        );
        // What stops short of its end.
        for cut in [&b"\\"[..], b"\\'", b"\\'e", b"\\bin99 a", b"\\b-"] {
            assert!(Tokens::new(cut).count() < 4);
        }
    }
}
