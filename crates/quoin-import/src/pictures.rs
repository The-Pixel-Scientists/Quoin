// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures an import brings along, renamed plainly into `assets/`.

use std::path::Path;

use base64::Engine;
use quoin_compile::crop::{self, Area};

use crate::model::{Align, Inline, Picture};
use crate::notes::{Kind, Notes};

/// Pictures larger than this are left out rather than read into memory.
pub const MAX_PICTURE_BYTES: u64 = 100 * 1024 * 1024;

/// How a document shows a picture that it keeps whole (issue #567).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PictureShown {
    /// The part of it that shows, before it is turned.
    pub area: Option<Area>,
    /// By how many quarters it is turned to the right.
    pub quarters: u8,
    /// Only the circle in it shows.
    pub round: bool,
}

impl PictureShown {
    /// What is left when so much of each side is cut away, as shares of the
    /// picture's width and height. Next to nothing is nothing.
    pub fn cut([left, top, right, bottom]: [f64; 4]) -> Option<Area> {
        let some = |cut: f64| if cut > 0.004 { cut } else { 0.0 };
        let area = Area {
            left: some(left),
            top: some(top),
            right: 1.0 - some(right),
            bottom: 1.0 - some(bottom),
        };
        let any = [left, top, right, bottom].iter().any(|c| *c > 0.004);
        let left = area.right - area.left > 0.01 && area.bottom - area.top > 0.01;
        (any && left).then_some(area)
    }
}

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

    /// Keeps a picture as the document shows it, and the whole one beside it by
    /// the names that the app gives those, so that it can be put back. Answers
    /// the path of what shows, and how many times as wide as high that is
    /// where it lies on another side now.
    pub fn add_shown(
        &mut self,
        name: &str,
        bytes: Vec<u8>,
        shown: PictureShown,
    ) -> Option<(String, Option<f64>)> {
        let mut path = self.add(name, bytes.clone())?;
        let itself = crop::turns_itself(&bytes);
        if shown == PictureShown::default() && itself == 0 {
            return Some((path, None));
        }
        let mut now = bytes;
        let all = Area {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        };
        let area = shown.area.map(|a| a.turned(itself));
        let part = match (shown.round, area) {
            (true, area) => crop::round(&now, area.unwrap_or(all))
                .map(|made| (made, "png", "-cropped-round"))
                .ok(),
            (false, Some(area)) => crop::crop(&now, area)
                .map(|(made, kind)| (made, kind, "-cropped"))
                .ok(),
            (false, None) => None,
        };
        if let Some((made, kind, ending)) = part {
            path = self.beside(&path, ending, kind, &made);
            now = made;
        }
        // One that nobody turned stands as its camera was held, and only the
        // files that say so are read for that.
        let quarters = match shown.quarters % 4 {
            0 => 0,
            asked => (4 + asked - itself) % 4,
        };
        let ending = ["", "-turned-right", "-upside-down", "-turned-left"][usize::from(quarters)];
        if quarters > 0
            && let Ok((made, kind, _)) = crop::turn(&now, quarters)
        {
            path = self.beside(&path, ending, kind, &made);
            now = made;
        }
        let sideways = (itself + quarters) % 2 == 1;
        let shape = crop::shape(&now).filter(|_| sideways);
        Some((path, shape))
    }

    /// Keeps what was made of the picture at `path`.
    fn beside(&mut self, path: &str, ending: &str, kind: &str, bytes: &[u8]) -> String {
        if let Some((path, _)) = self.files.iter().find(|(_, b)| b == bytes) {
            return path.clone();
        }
        let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
        self.keep(&format!("{stem}{ending}"), kind, bytes.to_vec())
    }

    /// The picture that a document has at `url`, in `folder` beside it or in the
    /// address itself. Its words, or a link, stand for one that isn't there.
    pub fn at_address(
        &mut self,
        notes: &mut Notes,
        folder: Option<&Path>,
        url: &str,
        alt: &str,
    ) -> Inline {
        let bytes = if let Some(data) = url.strip_prefix("data:") {
            in_address(data)
        } else if url.contains("://") || url.starts_with("//") {
            notes.add(Kind::PictureOnline, url);
            let words = if alt.trim().is_empty() { url } else { alt };
            return Inline::Link {
                url: url.to_string(),
                body: vec![Inline::Text(words.to_string())],
            };
        } else {
            // Obsidian keeps them in a folder of their own, and says only
            // what they are called.
            let folders = ["", "attachments/", "assets/", "images/", "media/"];
            let read = |f: &&str| read_beside(folder?, &format!("{f}{url}"));
            folders.iter().find_map(read)
        };
        let name = if url.starts_with("data:") { alt } else { url };
        let Some(bytes) = bytes else {
            notes.add(Kind::PictureMissing, name);
            let words = if alt.trim().is_empty() { name } else { alt };
            return Inline::Text(words.to_string());
        };
        // An address inside the document has no extension to take off.
        if url.starts_with("data:") {
            self.shown(notes, "picture", bytes, alt)
        } else {
            self.shown(notes, &percent_decode(url), bytes, alt)
        }
    }

    /// Keeps a picture and shows it, or its words where it is none.
    pub fn shown(&mut self, notes: &mut Notes, name: &str, bytes: Vec<u8>, alt: &str) -> Inline {
        match self.add(name, bytes) {
            Some(path) => Inline::Picture(Picture {
                path,
                alt: alt.to_string(),
                width: None,
                side: Align::Auto,
                chart: None,
            }),
            None => {
                notes.add(Kind::PictureUnreadable, name);
                Inline::Text(alt.to_string())
            }
        }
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
        (head.contains("<svg") && is_drawing(bytes)).then_some("svg")
    }
}

/// Whether a drawing can be read. Typst stops at one that can't, and with it
/// the whole document.
fn is_drawing(bytes: &[u8]) -> bool {
    let Ok(text) = crate::text(bytes.to_vec()) else {
        // Packed ones and older letters are for Typst to say.
        return true;
    };
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let read = roxmltree::Document::parse_with_options(&text, options);
    let name = ("http://www.w3.org/2000/svg", "svg");
    read.is_ok_and(|d| d.root_element().has_tag_name(name))
}

/// A file name of lower case letters, digits and dashes from the last part
/// of `name`.
/// What an address such as `image/png;base64,iVBO...` holds. Drawings are
/// often written out in one as they are.
fn in_address(data: &str) -> Option<Vec<u8>> {
    let (kind, data) = data.split_once(',')?;
    if !kind.ends_with(";base64") {
        return Some(percent_decode(data).into_bytes());
    }
    let data: String = percent_decode(data).split_whitespace().collect();
    let standard = base64::engine::general_purpose::STANDARD;
    standard.decode(data).ok()
}

/// Reads a picture named relative to the document's folder. Names from the
/// root of the disk are not followed: a document has no business there.
pub(crate) fn read_beside(folder: &Path, url: &str) -> Option<Vec<u8>> {
    let name = percent_decode(url);
    let relative = Path::new(&name);
    let plain = relative.components().all(|c| {
        matches!(
            c,
            std::path::Component::Normal(_)
                | std::path::Component::CurDir
                | std::path::Component::ParentDir
        )
    });
    if name.is_empty() || !plain {
        return None;
    }
    let path = folder.join(relative);
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_PICTURE_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

pub(crate) fn percent_decode(url: &str) -> String {
    let mut out = Vec::with_capacity(url.len());
    let bytes = url.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(bytes.get(i + 1)), hex(bytes.get(i + 2))) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn slug(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    // LibreOffice names pictures with 32 or more letters and numbers.
    if stem.len() >= 32 && stem.bytes().all(|b| b.is_ascii_hexdigit()) {
        return "picture".into();
    }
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
            p.add(
                "CON:é.svg",
                b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec()
            )
            .unwrap(),
            "assets/picture-con.svg"
        );
        assert_eq!(p.add("a.png", b"hello".to_vec()), None);
        assert_eq!(p.files.len(), 3);
    }
}
