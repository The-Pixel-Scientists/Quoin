// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures an import brings along, renamed plainly into `assets/`.

/// Pictures larger than this are left out rather than read into memory.
pub const MAX_PICTURE_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct Pictures {
    pub files: Vec<(String, Vec<u8>)>,
}

impl Pictures {
    /// Keeps a picture and answers its path in the document folder, or
    /// `None` when it is not a kind Typst can show. The bytes decide what
    /// it is, not its name. The same picture twice is one file.
    pub fn add(&mut self, name: &str, bytes: Vec<u8>) -> Option<String> {
        let ext = kind(&bytes)?;
        if let Some((path, _)) = self.files.iter().find(|(_, b)| *b == bytes) {
            return Some(path.clone());
        }
        Some(self.keep(&format!("assets/{}", slug(name)), ext, bytes))
    }

    /// Keeps the numbers of a chart, and answers their path.
    pub fn add_numbers(&mut self, name: &str, csv: String) -> String {
        self.keep(&format!("data/{}", slug(name)), "csv", csv.into_bytes())
    }

    pub fn has_numbers(&self) -> bool {
        self.files.iter().any(|(path, _)| path.starts_with("data/"))
    }

    fn keep(&mut self, stem: &str, ext: &str, bytes: Vec<u8>) -> String {
        let mut path = format!("{stem}.{ext}");
        let mut n = 2;
        while self.files.iter().any(|(p, _)| *p == path) {
            path = format!("{stem}-{n}.{ext}");
            n += 1;
        }
        self.files.push((path.clone(), bytes));
        path
    }
}

/// The extension for a picture's bytes.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else if bytes.starts_with(b"%PDF-") {
        Some("pdf")
    } else {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]);
        head.contains("<svg").then_some("svg")
    }
}

/// A file name of lower case letters, digits and dashes from the last part
/// of `name`.
fn slug(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    let mut out = String::new();
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.truncate(48);
    let out = out.trim_end_matches('-');
    // Windows keeps these names for devices, whatever the extension.
    let device = matches!(out, "con" | "prn" | "aux" | "nul")
        || (out.len() == 4 && (out.starts_with("com") || out.starts_with("lpt")));
    if out.is_empty() {
        "picture".into()
    } else if device {
        format!("picture-{out}")
    } else {
        out.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_get_plain_names_and_their_true_kind() {
        let mut p = Pictures::default();
        let png = |n: u8| [b"\x89PNG\r\n\x1a\n".as_slice(), &[n]].concat();
        assert_eq!(
            p.add("../My Chart (1).JPG", png(1)).unwrap(),
            "assets/my-chart-1.png"
        );
        assert_eq!(
            p.add("elsewhere.png", png(1)).unwrap(),
            "assets/my-chart-1.png"
        );
        assert_eq!(
            p.add("my-chart-1.png", png(2)).unwrap(),
            "assets/my-chart-1-2.png"
        );
        assert_eq!(
            p.add("CON:é.svg", b"<?xml?><svg/>".to_vec()).unwrap(),
            "assets/picture-con.svg"
        );
        assert_eq!(p.add("a.png", b"hello".to_vec()), None);
        assert_eq!(p.files.len(), 3);
    }
}
