// SPDX-License-Identifier: AGPL-3.0-or-later
//! The language of a document, for Word to check the spelling in.

use crate::dom::escape;

/// Where the languages are that Settings has without a country. Word has
/// none without one.
const COUNTRIES: [(&str, &str); 46] = [
    ("ar", "SA"),
    ("bg", "BG"),
    ("ca", "ES"),
    ("cs", "CZ"),
    ("cy", "GB"),
    ("da", "DK"),
    ("de", "DE"),
    ("el", "GR"),
    ("es", "ES"),
    ("et", "EE"),
    ("eu", "ES"),
    ("fa", "IR"),
    ("fi", "FI"),
    ("fr", "FR"),
    ("ga", "IE"),
    ("gd", "GB"),
    ("gl", "ES"),
    ("he", "IL"),
    ("hi", "IN"),
    ("hr", "HR"),
    ("hu", "HU"),
    ("id", "ID"),
    ("is", "IS"),
    ("it", "IT"),
    ("ja", "JP"),
    ("ko", "KR"),
    // Of no country, and Word says so.
    ("la", "Latn"),
    ("lt", "LT"),
    ("lv", "LV"),
    ("nb", "NO"),
    ("nl", "NL"),
    ("nn", "NO"),
    ("pl", "PL"),
    ("pt", "PT"),
    ("ro", "RO"),
    ("ru", "RU"),
    ("sk", "SK"),
    ("sl", "SI"),
    ("sq", "AL"),
    ("sr", "RS"),
    ("sv", "SE"),
    ("tr", "TR"),
    ("uk", "UA"),
    ("ur", "PK"),
    ("vi", "VN"),
    ("zh", "CN"),
];

/// The tag for some words in the language `code` in a document in another.
pub(crate) fn tag(code: &str) -> Option<String> {
    let countries = COUNTRIES.iter().chain(&[("en", "GB")]);
    let (language, country) = countries.into_iter().find(|(l, _)| *l == code)?;
    Some(format!("{language}-{country}"))
}

/// The run settings for text in `language`, such as `fr` or `en-GB`.
pub(crate) fn set(language: &str) -> String {
    let short = language.split('-').next().unwrap_or(language);
    let tag = match COUNTRIES.iter().find(|(l, _)| *l == language) {
        Some((l, country)) => format!("{l}-{country}"),
        // It has no plain "en".
        None if short.len() == language.len() => return String::new(),
        None => language.to_owned(),
    };
    // Word keeps three apart, by what the letters are.
    let kind = match short {
        "ar" | "fa" | "he" | "ur" => "bidi",
        "ja" | "ko" | "zh" => "eastAsia",
        _ => "val",
    };
    format!("<w:lang w:{kind}=\"{}\"/>", escape(&tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_has_a_country_and_is_kept_with_its_letters() {
        assert_eq!(set("en-GB"), "<w:lang w:val=\"en-GB\"/>");
        assert_eq!(set("en"), "");
        assert_eq!(set("fr"), "<w:lang w:val=\"fr-FR\"/>");
        assert_eq!(set("fr-CA"), "<w:lang w:val=\"fr-CA\"/>");
        assert_eq!(set("ar"), "<w:lang w:bidi=\"ar-SA\"/>");
        assert_eq!(set("zh-TW"), "<w:lang w:eastAsia=\"zh-TW\"/>");
    }
}
