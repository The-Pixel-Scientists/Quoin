// SPDX-License-Identifier: AGPL-3.0-or-later
//! Markdown in, a document that compiles and that the visual editor can
//! edit out.

mod common;

use common::{Folder, check};

/// One pixel.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0d, 0x49, 0x44, 0x41, 0x54,
    0x78, 0xda, 0x63, 0xfc, 0xcf, 0xc0, 0x50, 0x0f, 0, 4, 0x85, 1, 0x80, 0x84, 0xa9, 0x8c, 0x21, 0,
    0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// How links and heading rows look, which every import says.
const LOOKS: &str = "#show link: it => if type(it.dest) == str { underline(it) } else { it }\n#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }\n";

fn body(main: &str) -> &str {
    let (_, rest) = main
        .split_once("#show table: ")
        .expect("how links and tables look");
    rest.split_once("\n\n").expect("the settings").1
}

#[track_caller]
fn converts(markdown: &str, typst: &str) {
    let folder = Folder::new();
    folder.write("a.md", markdown.as_bytes());
    let got = quoin_import::import(&folder.path("a.md")).unwrap();
    assert_eq!(body(&got.main), format!("{typst}\n"), "from {markdown:?}");
    check(&got);
}

#[test]
fn headings_and_runs() {
    converts(
        "# A *title*\n\nSome **bold**, _soft_ and `code`,\nand un**frigg**ing.\nHard  \nbreak\\\nhere ~~gone~~.",
        "#title[A _title_]\n\nSome *bold*, _soft_ and `code`, and un#strong[frigg]ing. Hard \\ break \\ here #strike[gone].",
    );
}

#[test]
fn text_stays_text() {
    converts(
        "Pay $5 to a@b.org #now, [x] \\* 2 ~ 3 // x -- y... <b>z</b>",
        "Pay \\$5 to a\\@b.org \\#now, \\[x\\] \\* 2 \\~ 3 \\/\\/ x \\-- y\\... *z*",
    );
    converts(
        "\\- a\n\n1\\. b\n\n\\= c\n\n\\+ d\n\n/ e: f",
        "\\- a\n\n1\\. b\n\n\\= c\n\n\\+ d\n\n\\/ e: f",
    );
}

#[test]
fn lists() {
    converts(
        "- a\n- b\n  1. c\n  2. d\n     - e\n- [x] f\n- [ ] g",
        "- a\n- b\n  + c\n  + d\n    - e\n- ☑ f\n- ☐ g",
    );
    converts("3. a\n4. b\n\n<!-- -->\n\n1. c", "3. a\n+ b\n\n1. c");
    converts(
        "- a\n\n  more\n\n  ```sh\n  ls\n\n  pwd\n  ```\n\n- b",
        "- a\n\n  more\n\n  ```sh\n  ls\n\n  pwd\n  ```\n\n- b",
    );
    converts(
        "Tea\n: A drink\n\nA: b\n: Two *words*",
        "/ Tea: A drink\n/ A\\: b: Two _words_",
    );
}

#[test]
fn quotes_code_and_rules() {
    converts(
        "> One\n\n---\n\n> [!NOTE]\n> Two",
        "#quote(block: true)[One]\n\n#line(length: 100%)\n\n#quote(block: true)[\n  *Note*\n\n  Two\n]",
    );
    converts(
        "```C++ title=x\na `b` ```\n```",
        "```cpp\na `b` ```\n```"
            .replace("```cpp", "````cpp")
            .replace("\n```", "\n````")
            .as_str(),
    );
    converts("`` a`b ``", "``` a`b```");
}

#[test]
fn tables() {
    converts(
        "| A | B |\n|:--|--:|\n| **1** | a \\| b |\n| 2 |\n",
        "#table(\n  columns: 2,\n  align: (left, right),\n  table.header[A][B],\n  [*1*], [a | b],\n  [2], [],\n)",
    );
    converts(
        "| A |\n|:-:|\n| 1 |\n",
        "#table(\n  columns: 1,\n  align: (center,),\n  table.header[A],\n  [1],\n)",
    );
}

#[test]
fn links_and_footnotes() {
    converts(
        "# Top\n\n## Next step\n\nSee [this](#next-step), [that](https://a.org \"t\"), <https://b.org>, https://c.org. and <d@e.org>.",
        "#title[Top]\n\n= Next step <next-step>\n\nSee #link(<next-step>)[this], #link(\"https://a.org\")[that], #link(\"https://b.org\"), #link(\"https://c.org\"). and #link(\"mailto:d@e.org\")[d\\@e.org].",
    );
    converts(
        "One[^a] two[^b] three[^a]\\(x).\n\n[^a]: First *note*.\n[^b]: Second.",
        "One#footnote[First _note_.]<note-1> two#footnote[Second.]<note-2> three#footnote(<note-1>);(x).",
    );
    // The title may have a note, and be the place a link goes to.
    converts(
        "# Report[^1]\n\n## One\n\n[^1]: A *draft*.",
        "#title[Report#footnote[A _draft_.]<note-1>]\n\n= One",
    );
    converts(
        "# Report\n\n## One\n\n[Top](#report)",
        "#title[Report] <report>\n\n= One\n\n#link(<report>)[Top]",
    );
}

#[test]
fn maths() {
    converts(
        "Let $x_i \\in \\mathbb{R}$ and\n\n$$\\frac{a, b}{2} \\le \\sum_{i=1}^{10} f(x)$$\n\n```math\n\\begin{cases} 1 & \\text{if } x>0 \\\\ 0 \\end{cases}\n```",
        "Let $x_i in RR$ and\n\n$ frac(a\\, b, 2) <= sum_(i = 1)^10 f (x) $\n\n$ cases(1 & \"if \" x > 0, 0) $",
    );
}

#[test]
fn pictures_come_along() {
    let folder = Folder::new();
    folder.write("img/My chart.png", PNG);
    folder.write("img/bad.png", b"not a picture");
    folder.write(
        "a.md",
        b"![A chart](<img/My chart.png> \"Sales\")\n\nIn a ![dot](img/My%20chart.png) line. ![Lost](lost.png) ![Bad](img/bad.png)\n\n![Web](https://a.org/b.png)\n\n<p align=\"center\"><img src=\"img/My chart.png\" alt=\"Again\"></p>",
    );
    let got = quoin_import::import(&folder.path("a.md")).unwrap();
    assert_eq!(
        body(&got.main),
        "#figure(\n  image(\"assets/my-chart.png\", alt: \"A chart\"),\n  caption: [Sales],\n)\n\nIn a #box(image(\"assets/my-chart.png\", alt: \"dot\")) line. Lost Bad\n\n#link(\"https://a.org/b.png\")[Web]\n\n#image(\"assets/my-chart.png\", alt: \"Again\")\n"
    );
    assert_eq!(got.files.len(), 1);
    assert_eq!(got.notes.len(), 3, "{:?}", got.notes);
    check(&got);
}

#[test]
fn front_matter_gives_one_title() {
    let folder = Folder::new();
    folder.write("a.md", b"---\ntitle: My report\nauthor: [Ann, Bo]\ndate: May 2027\nlang: en-US\n---\n\n# One\n\n## Two\n");
    let got = quoin_import::import(&folder.path("a.md")).unwrap();
    assert_eq!(
        got.main.replace(LOOKS, ""),
        "#set document(title: \"My report\", author: (\"Ann\", \"Bo\"))\n#set page(paper: \"a4\", numbering: \"1\")\n#set text(lang: \"en\", region: \"us\")\n\n#title[My report]\n\nAnn, Bo, May 2027\n\n= One\n\n== Two\n"
    );
    check(&got);
    folder.write(
        "b.md",
        b"---\ntitle: My report\nauthor: Ann\n---\n# My report\n\n## Two\n",
    );
    let got = quoin_import::import(&folder.path("b.md")).unwrap();
    assert!(
        got.main
            .ends_with("\n\n#title[My report]\n\nAnn\n\n= Two\n"),
        "{}",
        got.main
    );
}

#[test]
fn html_is_read_for_its_words() {
    converts(
        "H<sub>2</sub>O <kbd>x</kbd> a<br>b <u>c <i>d</u>\n\n<details><summary>More</summary>\n\nInside\n\n</details>\n\n<h2>Head</h2>",
        "H#sub[2]O x a \\ b #underline[c d]\n\nMore\n\nInside\n\n== Head",
    );
}

#[test]
fn odd_files_are_read_or_refused_plainly() {
    let folder = Folder::new();
    folder.write("a.md", b"");
    check(&quoin_import::import(&folder.path("a.md")).unwrap());
    folder.write("b.md", b"\xff\xfe#\0 \0h\0i\0");
    assert!(
        quoin_import::import(&folder.path("b.md"))
            .unwrap()
            .main
            .contains("#title[hi]")
    );
    folder.write("c.md", b"\x93quoted\x94");
    assert!(
        quoin_import::import(&folder.path("c.md"))
            .unwrap_err()
            .contains("UTF-8")
    );
    folder.write("d.docm", b"");
    assert!(quoin_import::import(&folder.path("d.docm")).is_err());
    // Nested far past anything real.
    for deep in [
        ">".repeat(5000) + " x",
        "- ".repeat(5000) + "x",
        "*a ".repeat(5000),
        "[".repeat(5000),
        "$".to_string() + &"{".repeat(5000) + "$",
    ] {
        folder.write("e.md", deep.as_bytes());
        check(&quoin_import::import(&folder.path("e.md")).unwrap());
    }
}

#[test]
fn a_badge_that_is_a_link_is_one_link() {
    converts(
        "[![Build](https://a.org/badge.svg)](https://a.org/build) passes",
        "#link(\"https://a.org/build\")[Build] passes",
    );
    // One with no words of its own shows its address.
    converts(
        "[![](https://a.org/badge.svg)](https://a.org/build)",
        "#link(\"https://a.org/build\")[https:\\/\\/a.org/badge.svg]",
    );
    // Bold up against the words of the inner link still ends.
    converts(
        "[**Build**![status](https://a.org/b.svg)](https://a.org)",
        "#link(\"https://a.org\")[#strong[Build]status]",
    );
}
