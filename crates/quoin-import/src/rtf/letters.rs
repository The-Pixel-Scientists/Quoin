// SPDX-License-Identifier: AGPL-3.0-or-later
//! The letters, languages and fonts that numbers in a rich text file name.

use encoding_rs as e;
use encoding_rs::Encoding;

/// Fonts whose letters are pictures.
pub(super) const PICTURES: i32 = 2;

/// The letters of a Windows code page.
pub(super) fn of_page(page: i32) -> &'static Encoding {
    match page {
        874 => e::WINDOWS_874,
        932 => e::SHIFT_JIS,
        936 => e::GBK,
        949 => e::EUC_KR,
        950 => e::BIG5,
        1250 => e::WINDOWS_1250,
        1251 => e::WINDOWS_1251,
        1253 => e::WINDOWS_1253,
        1254 => e::WINDOWS_1254,
        1255 => e::WINDOWS_1255,
        1256 => e::WINDOWS_1256,
        1257 => e::WINDOWS_1257,
        1258 => e::WINDOWS_1258,
        10_000 => e::MACINTOSH,
        65_001 => e::UTF_8,
        _ => e::WINDOWS_1252,
    }
}

/// The code page of a font, by its `\fcharset`. `None` is that of the file.
pub(super) fn page_of(charset: i32) -> Option<i32> {
    Some(match charset {
        77 => 10_000,
        128 => 932,
        129 | 130 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => return None,
    })
}

/// The language that Windows has this number for.
pub(super) fn language(number: i32) -> Option<&'static str> {
    // One number for each country, whose low part is the language.
    Some(match number {
        1033 => "en-US",
        3081 => "en-AU",
        4105 => "en-CA",
        5129 => "en-NZ",
        6153 => "en-IE",
        1046 => "pt-BR",
        1028 | 3076 | 5124 => "zh-TW",
        2068 => "nn-NO",
        2074 | 3098 | 9242 | 10266 => "sr",
        2108 => "ga-IE",
        n if n <= 1024 => return None,
        n => match n & 0x3ff {
            0x01 => "ar",
            0x02 => "bg",
            0x03 => "ca",
            0x04 => "zh-CN",
            0x05 => "cs",
            0x06 => "da",
            0x07 => "de",
            0x08 => "el",
            0x09 => "en-GB",
            0x0a => "es",
            0x0b => "fi",
            0x0c => "fr",
            0x0d => "he",
            0x0e => "hu",
            0x0f => "is",
            0x10 => "it",
            0x11 => "ja",
            0x12 => "ko",
            0x13 => "nl",
            0x14 => "nb",
            0x15 => "pl",
            0x16 => "pt",
            0x18 => "ro",
            0x19 => "ru",
            0x1a => "hr",
            0x1b => "sk",
            0x1c => "sq",
            0x1d => "sv",
            0x1e => "th",
            0x1f => "tr",
            0x20 => "ur",
            0x21 => "id",
            0x22 => "uk",
            0x23 => "be",
            0x24 => "sl",
            0x25 => "et",
            0x26 => "lv",
            0x27 => "lt",
            0x29 => "fa",
            0x2a => "vi",
            0x2d => "eu",
            0x2f => "mk",
            0x36 => "af",
            0x39 => "hi",
            0x52 => "cy",
            0x56 => "gl",
            _ => return None,
        },
    })
}

/// The name of a family of fonts, from that of one of its fonts. Files from a
/// Mac name those, such as `HelveticaNeue-Bold`.
pub(super) fn family(name: &str) -> String {
    const LOOKS: [&str; 9] = [
        "Regular", "Roman", "Bold", "Italic", "Oblique", "Light", "Medium", "Semi", "Demi",
    ];
    let name = name.trim();
    let (family, look) = name.split_once('-').unwrap_or((name, ""));
    let of_font = LOOKS.iter().any(|l| look.starts_with(l));
    let short = if of_font { family } else { name };
    let bare = ["PSMT", "PS", "MT"]
        .iter()
        .find_map(|end| short.strip_suffix(end));
    if !of_font && bare.is_none() || short.contains(' ') {
        return name.to_owned();
    }
    let mut out = String::new();
    let mut before = ' ';
    for c in bare.unwrap_or(short).chars() {
        if c.is_uppercase() && before.is_lowercase() {
            out.push(' ');
        }
        out.push(c);
        before = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_go_by_their_family() {
        for (font, name) in [
            ("Helvetica", "Helvetica"),
            ("Helvetica-BoldOblique", "Helvetica"),
            ("HelveticaNeue-Light", "Helvetica Neue"),
            ("TimesNewRomanPS-BoldMT", "Times New Roman"),
            ("TimesNewRomanPSMT", "Times New Roman"),
            ("ArialMT", "Arial"),
            ("Gill Sans MT", "Gill Sans MT"),
            ("MS Mincho", "MS Mincho"),
            ("Noto-Thing", "Noto-Thing"),
        ] {
            assert_eq!(family(font), name, "{font}");
        }
        assert_eq!(language(2057), Some("en-GB"));
        assert_eq!(language(2055), Some("de"));
        assert_eq!(language(1024), None);
    }
}
