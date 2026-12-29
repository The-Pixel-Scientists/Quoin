// SPDX-License-Identifier: AGPL-3.0-or-later
//! The LaTeX commands the reader knows by name alone.

pub fn lookup(table: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    table.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

/// Commands that stand for a character or a few.
#[rustfmt::skip]
pub const SYMBOLS: &[(&str, &str)] = &[
    ("ldots", "…"), ("dots", "…"), ("textellipsis", "…"), ("LaTeX", "LaTeX"), ("LaTeXe", "LaTeX2e"),
    ("TeX", "TeX"), ("XeTeX", "XeTeX"), ("LuaTeX", "LuaTeX"), ("BibTeX", "BibTeX"), ("S", "§"),
    ("P", "¶"), ("textsection", "§"), ("textparagraph", "¶"), ("copyright", "©"),
    ("textcopyright", "©"), ("textregistered", "®"), ("texttrademark", "™"), ("pounds", "£"),
    ("textsterling", "£"), ("euro", "€"), ("texteuro", "€"), ("EUR", "€"), ("textyen", "¥"),
    ("textcent", "¢"), ("textdegree", "°"), ("degree", "°"), ("textmu", "µ"), ("textpm", "±"),
    ("texttimes", "×"), ("textonehalf", "½"), ("textonequarter", "¼"), ("textthreequarters", "¾"),
    ("textbackslash", "\\"), ("textasciigrave", "`"), ("textasciitilde", "~"), ("textasciicircum", "^"), ("textbar", "|"),
    ("textless", "<"), ("textgreater", ">"), ("textquotesingle", "'"), ("textquotedbl", "\""),
    ("textquoteleft", "‘"), ("textquoteright", "’"), ("textquotedblleft", "“"),
    ("textquotedblright", "”"), ("lq", "‘"), ("rq", "’"), ("guillemotleft", "«"),
    ("guillemotright", "»"), ("og", "« "), ("fg", " »"), ("ss", "ß"), ("SS", "ẞ"), ("o", "ø"),
    ("O", "Ø"), ("l", "ł"), ("L", "Ł"), ("ae", "æ"), ("AE", "Æ"), ("oe", "œ"), ("OE", "Œ"),
    ("aa", "å"), ("AA", "Å"), ("i", "ı"), ("j", "ȷ"), ("dh", "ð"), ("DH", "Ð"), ("th", "þ"),
    ("TH", "Þ"), ("dag", "†"), ("textdagger", "†"), ("ddag", "‡"), ("textdaggerdbl", "‡"),
    ("textbullet", "•"), ("textperiodcentered", "·"), ("textendash", "–"), ("textemdash", "—"),
    ("textunderscore", "_"), ("textdollar", "$"), ("textvisiblespace", "␣"), ("textrightarrow", "→"),
    ("textleftarrow", "←"), ("textuparrow", "↑"), ("textdownarrow", "↓"), ("checkmark", "✓"),
    ("quad", "\u{2003}"), ("qquad", "\u{2003}\u{2003}"), ("enspace", "\u{2002}"), ("enskip", "\u{2002}"),
    ("thinspace", "\u{2009}"), ("space", " "), ("nobreakspace", "\u{a0}"), ("slash", "/"),
    ("ie", "i.e."), ("eg", "e.g."), ("%", "%"), ("&", "&"), ("#", "#"), ("$", "$"), ("_", "_"),
    ("{", "{"), ("}", "}"), (" ", " "), ("\n", " "), (",", "\u{2009}"), (":", "\u{2009}"),
    (";", "\u{2009}"), ("-", "\u{ad}"), ("lbrack", "["), ("rbrack", "]"),
];

/// Accents, by the character that puts one on the letter before it.
pub const ACCENTS: &[(&str, &str)] = &[
    ("'", "\u{301}"),
    ("`", "\u{300}"),
    ("^", "\u{302}"),
    ("\"", "\u{308}"),
    ("~", "\u{303}"),
    ("=", "\u{304}"),
    (".", "\u{307}"),
    ("u", "\u{306}"),
    ("v", "\u{30c}"),
    ("H", "\u{30b}"),
    ("c", "\u{327}"),
    ("k", "\u{328}"),
    ("r", "\u{30a}"),
    ("d", "\u{323}"),
    ("b", "\u{331}"),
];

/// Commands about how the page is set, which Typst decides for itself, by
/// how many groups each takes along.
pub fn ignored(name: &str) -> Option<usize> {
    const NONE: &str = "noindent indent smallskip medskip bigskip hss vss \
        frenchspacing nonfrenchspacing sloppy fussy raggedbottom flushbottom singlespacing \
        onehalfspacing doublespacing leavevmode protect relax bgroup egroup begingroup endgroup \
        phantomsection samepage null \
        strut nolinebreak nopagebreak goodbreak filbreak break allowbreak unskip \
        ignorespaces ignorespacesafterend selectfont rmfamily sffamily mdseries upshape \
        normalfont rm sf listoftheorems \
        onecolumn landscape balance clubpenalty widowpenalty hline \
        toprule midrule bottomrule endhead endfirsthead endfoot endlastfoot arraybackslash \
        makeindex printglossaries makeglossaries boldmath unboldmath \
        maketitlesupplementary IEEEpeerreviewmaketitle ! / @ fill tightlist pandocbounded passthrough \
        globalcolor nobreak startcolumn";
    const ONE: &str = "hspace hypersetup linespread \
        selectlanguage enlargethispage hyphenation markright glossary stepcounter \
        refstepcounter usetikzlibrary captionsetup sisetup lstset setstretch pgfplotsset \
        RequirePackage ProvidesPackage \
        includeonly DeclareGraphicsExtensions setmainfont setsansfont setmonofont setmathfont \
        newcounter newlength newsavebox theoremstyle \
        phantom hphantom vphantom inputencoding setdefaultlanguage setmainlanguage \
        setotherlanguage tikzset tikzstyle \
        urlstyle fontfamily fontseries fontshape cline cmidrule \
        journal correspondingauthor facilities software shorttitle shortauthors setheadsepline \
        newdimen newskip sethlcolor typeout message NeedsTeXFormat ProvidesFile hyphenchar";
    const TWO: &str = "setlength addtolength addtocounter rule markboth \
        numberwithin settowidth settoheight newunicodechar DeclareSIUnit titlespacing \
        PassOptionsToPackage fancypagestyle pdfbookmark setkomafont addtokomafont definecolorset \
        counterwithin counterwithout crefname Crefname";
    const THREE: &str = "addcontentsline DeclareFontFamily";
    for (names, takes) in [(NONE, 0), (ONE, 1), (TWO, 2), (THREE, 3)] {
        if names.split_whitespace().any(|n| n == name) {
            return Some(takes);
        }
    }
    None
}

/// How large the words after a command such as `\\Large` are, in hundredths of
/// the text's, by the step nearest to it in Quoin's own menu where one is.
pub fn size(name: &str) -> Option<u16> {
    Some(match name {
        "tiny" => 50,
        "scriptsize" => 65,
        "footnotesize" => 80,
        "small" => 90,
        "large" => 125,
        "Large" => 150,
        "LARGE" => 175,
        "huge" => 200,
        "Huge" => 250,
        _ => return None,
    })
}

/// Units as siunitx names them.
#[rustfmt::skip]
pub const UNITS: &[(&str, &str)] = &[
    ("metre", "m"), ("meter", "m"), ("second", "s"), ("gram", "g"), ("kilogram", "kg"),
    ("ampere", "A"), ("kelvin", "K"), ("mole", "mol"), ("candela", "cd"), ("hertz", "Hz"),
    ("newton", "N"), ("pascal", "Pa"), ("joule", "J"), ("watt", "W"), ("coulomb", "C"),
    ("volt", "V"), ("farad", "F"), ("ohm", "Ω"), ("siemens", "S"), ("weber", "Wb"), ("tesla", "T"),
    ("henry", "H"), ("lumen", "lm"), ("lux", "lx"), ("becquerel", "Bq"), ("gray", "Gy"),
    ("sievert", "Sv"), ("degreeCelsius", "°C"), ("celsius", "°C"), ("degree", "°"), ("radian", "rad"),
    ("litre", "L"), ("liter", "L"), ("minute", "min"), ("hour", "h"), ("day", "d"), ("tonne", "t"),
    ("hectare", "ha"), ("electronvolt", "eV"), ("dalton", "Da"), ("bar", "bar"), ("decibel", "dB"),
    ("bit", "bit"), ("byte", "B"), ("percent", "%"), ("arcsecond", "″"), ("arcminute", "′"),
    ("angstrom", "Å"), ("astronomicalunit", "au"), ("parsec", "pc"),
    ("m", "m"), ("mm", "mm"), ("cm", "cm"), ("km", "km"), ("um", "µm"), ("nm", "nm"), ("kg", "kg"),
    ("g", "g"), ("mg", "mg"), ("ug", "µg"), ("s", "s"), ("ms", "ms"), ("us", "µs"), ("ns", "ns"),
    ("Hz", "Hz"), ("kHz", "kHz"), ("MHz", "MHz"), ("GHz", "GHz"), ("N", "N"), ("kN", "kN"),
    ("Pa", "Pa"), ("kPa", "kPa"), ("MPa", "MPa"), ("GPa", "GPa"), ("J", "J"), ("kJ", "kJ"),
    ("W", "W"), ("kW", "kW"), ("MW", "MW"), ("kWh", "kWh"), ("V", "V"), ("mV", "mV"), ("kV", "kV"),
    ("A", "A"), ("mA", "mA"), ("K", "K"), ("mol", "mol"), ("l", "L"), ("ml", "mL"),
    // Before a unit.
    ("pico", "p"), ("nano", "n"), ("micro", "µ"), ("milli", "m"), ("centi", "c"), ("deci", "d"),
    ("hecto", "h"), ("kilo", "k"), ("mega", "M"), ("giga", "G"), ("tera", "T"), ("peta", "P"),
    ("kibi", "Ki"), ("mebi", "Mi"), ("gibi", "Gi"),
];

/// Languages as babel and polyglossia name them.
#[rustfmt::skip]
pub const LANGUAGES: &[(&str, &str)] = &[
    ("british", "en-GB"), ("UKenglish", "en-GB"), ("ukenglish", "en-GB"), ("english", "en"),
    ("american", "en-US"), ("USenglish", "en-US"), ("usenglish", "en-US"), ("canadian", "en-CA"),
    ("australian", "en-AU"), ("welsh", "cy"), ("irish", "ga"), ("scottish", "gd"), ("french", "fr"),
    ("francais", "fr"), ("german", "de"), ("ngerman", "de"), ("austrian", "de-AT"),
    ("naustrian", "de-AT"), ("dutch", "nl"), ("spanish", "es"), ("catalan", "ca"), ("galician", "gl"),
    ("portuguese", "pt"), ("portuges", "pt"), ("brazil", "pt-BR"), ("brazilian", "pt-BR"),
    ("italian", "it"), ("latin", "la"), ("romanian", "ro"), ("polish", "pl"), ("czech", "cs"), ("slovak", "sk"),
    ("slovene", "sl"), ("croatian", "hr"), ("hungarian", "hu"), ("magyar", "hu"), ("danish", "da"),
    ("norsk", "nb"), ("nynorsk", "nn"), ("swedish", "sv"), ("finnish", "fi"), ("estonian", "et"),
    ("icelandic", "is"), ("greek", "el"), ("russian", "ru"), ("ukrainian", "uk"), ("bulgarian", "bg"),
    ("turkish", "tr"), ("basque", "eu"), ("albanian", "sq"), ("indonesian", "id"), ("bahasai", "id"),
    ("latvian", "lv"), ("lithuanian", "lt"), ("serbian", "sr"), ("serbianc", "sr"), ("vietnamese", "vi"),
    ("arabic", "ar"), ("farsi", "fa"), ("persian", "fa"), ("urdu", "ur"), ("hebrew", "he"),
    ("hindi", "hi"), ("marathi", "mr"), ("bengali", "bn"), ("tamil", "ta"), ("thai", "th"),
    ("japanese", "ja"), ("korean", "ko"), ("chinese", "zh"), ("chinese-simplified", "zh-CN"),
    ("chinese-hans", "zh-CN"), ("chinese-traditional", "zh-TW"), ("chinese-hant", "zh-TW"),
    ("armenian", "hy"), ("georgian", "ka"), ("macedonian", "mk"), ("belarusian", "be"),
];

/// Bibliography styles, by the nearest one Typst has.
#[rustfmt::skip]
const STYLES: &[(&str, &str)] = &[
    ("ieeetr", "ieee"), ("IEEEtran", "ieee"), ("IEEEtranN", "ieee"), ("ieee", "ieee"),
    ("apa", "apa"), ("apalike", "apa"), ("apacite", "apa"), ("chicago", "chicago-author-date"),
    ("chicago-authordate", "chicago-author-date"), ("mla", "mla"), ("nature", "nature"),
    ("naturemag", "nature"), ("science", "american-association-for-the-advancement-of-science"),
    ("vancouver", "vancouver"), ("agsm", "harvard-cite-them-right"), ("dcu", "harvard-cite-them-right"),
    ("acm", "association-for-computing-machinery"), ("ACM-Reference-Format", "association-for-computing-machinery"),
    ("plainnat", "apa"), ("abbrvnat", "apa"), ("unsrtnat", "ieee"), ("authoryear", "apa"),
    ("elsarticle-harv", "apa"), ("aasjournal", "apa"), ("mnras", "apa"),
    // BibLaTeX's.
    ("authoryear-comp", "apa"), ("authoryear-ibid", "apa"), ("authoryear-icomp", "apa"),
    ("numeric", "ieee"), ("numeric-comp", "ieee"), ("ieee-alphabetic", "ieee"),
    ("mla-new", "mla"), ("chem-acs", "american-chemical-society"),
    ("chem-angew", "angewandte-chemie"), ("chem-rsc", "royal-society-of-chemistry"),
    ("phys", "american-physics-society"), ("iso-authoryear", "iso-690-author-date"),
    ("iso-numeric", "iso-690-numeric"), ("authortitle", "chicago-notes"),
    ("verbose", "chicago-notes"),
];

/// Typst's name for a bibliography style. Without a match, one that puts
/// authors in the text when the document does.
pub fn style(name: Option<&str>, authors: bool) -> &'static str {
    let name = name.and_then(|n| n.rsplit('/').next());
    match name.and_then(|n| lookup(STYLES, n)) {
        Some(style) => style,
        None if authors => "apa",
        None => "ieee",
    }
}

/// LaTeX's counters for headings, the highest first.
pub const HEADINGS: [&str; 5] = ["part", "chapter", "section", "subsection", "subsubsection"];

/// The colours LaTeX has names for.
#[rustfmt::skip]
pub const COLOURS: &[(&str, &str)] = &[
    ("red", "ff0000"), ("green", "00ff00"), ("blue", "0000ff"), ("cyan", "00ffff"),
    ("magenta", "ff00ff"), ("yellow", "ffff00"), ("orange", "ff8000"), ("purple", "bf0040"),
    ("violet", "800080"), ("brown", "bf8040"), ("olive", "808000"), ("teal", "008080"),
    ("lime", "bfff00"), ("pink", "ffbfbf"), ("gray", "808080"), ("grey", "808080"),
    ("darkgray", "404040"), ("lightgray", "bfbfbf"),
];

/// Words that a reference may follow, by what it then points at.
pub const BEFORE_REFERENCE: &[&str] = &[
    "Figure", "figure", "Fig.", "fig.", "Fig", "Table", "table", "Tab.", "tab.", "Section",
    "section", "Sec.", "sec.", "Sect.", "Chapter", "chapter", "Ch.", "Equation", "equation", "Eq.",
    "eq.", "Eqn.", "Listing", "listing", "§", "page", "p.",
];
