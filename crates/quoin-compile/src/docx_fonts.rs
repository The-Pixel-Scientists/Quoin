// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fonts that a Word document brings with it (issue #356): the ones the
//! templates are set in, which few computers have. Their licence, the SIL
//! Open Font License, lets a document carry them. Any other font is named
//! and no more, since Quoin cannot know who may pass it on.

use std::fmt::Write as _;

/// A family, and its regular, italic, bold and bold italic faces.
type Family = (&'static str, &'static str, [&'static [u8]; 4]);

/// The parts of a document that carry its fonts.
#[derive(Default)]
pub(crate) struct Fonts {
    /// `fontTable.xml`, after its opening.
    pub(crate) table: String,
    pub(crate) rels: String,
    /// The name of each in `word/fonts`, and what is in it.
    pub(crate) files: Vec<(String, Vec<u8>)>,
}

/// The fonts called `names`, of those that Quoin brings. Each name says
/// whether its italics are wanted too.
pub(crate) fn carried(names: &[(String, bool)]) -> Fonts {
    let mut out = Fonts::default();
    for (n, (name, class, faces)) in FAMILIES.iter().enumerate() {
        let wanted = names.iter().filter(|(known, _)| known == name);
        let Some(italics) = wanted.map(|(_, italics)| *italics).max() else {
            continue;
        };
        let _ = write!(
            out.table,
            "<w:font w:name=\"{name}\"><w:charset w:val=\"00\"/><w:family w:val=\"{class}\"/><w:pitch w:val=\"variable\"/>"
        );
        // The order that Word has them in.
        let faces = [
            ("Regular", faces[0], true),
            ("Bold", faces[2], true),
            ("Italic", faces[1], italics),
            ("BoldItalic", faces[3], italics),
        ];
        for (i, (face, bytes, wanted)) in faces.into_iter().enumerate() {
            if !wanted {
                continue;
            }
            let at = (n * 4 + i + 1) as u8;
            let (key, bytes) = veiled(bytes, at);
            let _ = write!(
                out.table,
                "<w:embed{face} r:id=\"rFont{at}\" w:fontKey=\"{key}\"/>"
            );
            let _ = write!(
                out.rels,
                "<Relationship Id=\"rFont{at}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/font\" Target=\"fonts/font{at}.odttf\"/>"
            );
            out.files.push((format!("font{at}.odttf"), bytes));
        }
        out.table.push_str("</w:font>");
    }
    out
}

const FAMILIES: [Family; 2] = {
    let [a, b, c, d, e, f, g, h] = crate::TEMPLATE_FONTS;
    [
        ("Source Serif 4", "roman", [a, b, c, d]),
        ("Source Sans 3", "swiss", [e, f, g, h]),
    ]
};

/// `font` with its first 32 bytes changed by a key, which goes with it. Word
/// reads no other kind.
fn veiled(font: &[u8], n: u8) -> (String, Vec<u8>) {
    let mut key = *b"Quoin\0\x40\0\x80\0\0\0\0\0\0\0";
    key[15] = n;
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02X}")).collect() };
    let parts = [&key[..4], &key[4..6], &key[6..8], &key[8..10], &key[10..]].map(hex);
    let mut out = font.to_vec();
    let backwards = key.iter().rev().cycle();
    for (byte, key) in out.iter_mut().take(32).zip(backwards) {
        *byte ^= key;
    }
    (format!("{{{}}}", parts.join("-")), out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_quoin_brings_is_carried() {
        let names = [("Georgia".to_owned(), true)];
        assert!(carried(&names).files.is_empty());
        let names = [("Source Sans 3".to_owned(), false)];
        let fonts = carried(&names);
        assert_eq!(fonts.files.len(), 2);
        assert!(fonts.table.contains("<w:embedBold r:id=\"rFont6\""));
        assert!(!fonts.table.contains("Italic"));
    }

    #[test]
    fn the_key_opens_the_font_again() {
        let (key, veiled) = veiled(FAMILIES[0].2[0], 1);
        assert_eq!(key, "{51756F69-6E00-4000-8000-000000000001}");
        assert_ne!(veiled[..32], FAMILIES[0].2[0][..32]);
        assert_eq!(veiled[32..], FAMILIES[0].2[0][32..]);
        // The last byte of the key is for the first of the font.
        assert_eq!(veiled[0] ^ 1, FAMILIES[0].2[0][0]);
        assert_eq!(veiled[31] ^ 0x51, FAMILIES[0].2[0][31]);
    }
}
