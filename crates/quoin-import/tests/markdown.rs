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
const LOOKS: &str = "#show link: it => if type(it.dest) == str { underline(it) } else { it }\n#show table.cell: set align(start)\n#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }\n";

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
    let main = body(&got.main);
    let (first, rest) = main.split_once("\n\n").unwrap_or_default();
    let main = if first.starts_with("#import ") {
        rest
    } else {
        main
    };
    assert_eq!(main, format!("{typst}\n"), "from {markdown:?}");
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
        "#quote(block: true)[One]\n\n#line(length: 100%)\n\n#note[\n\n*Note*\n\nTwo\n\n]",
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
        "One#footnote[First _note_.]<note-1> two#footnote[Second.] three#footnote(<note-1>);(x).",
    );
    // The title may have a note, and be the place a link goes to.
    converts(
        "# Report[^1]\n\n## One\n\n[^1]: A *draft*.",
        "#title[Report#footnote[A _draft_.]]\n\n= One",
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
        "#figure(\n  image(\"assets/my-chart.png\", alt: \"A chart\"),\n  caption: [Sales],\n)\n\nIn a #box(image(\"assets/my-chart.png\", alt: \"dot\")) line. Lost Bad\n\n#link(\"https://a.org/b.png\")[Web]\n\n#align(center, image(\"assets/my-chart.png\", alt: \"Again\"))\n"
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
        got.main
            .replace(LOOKS, "")
            .replace(quoin_source::LONG_TABLES, ""),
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
        "H#sub[2]O x a \\ b #underline[c d]\n\n*More*\n\nInside\n\n== Head",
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

/// Reads `text` as the file `name`, beside a picture and works to cite.
#[track_caller]
fn reads(name: &str, text: &str) -> (String, Vec<String>) {
    let folder = Folder::new();
    folder.write(name, text.as_bytes());
    folder.write("quay.png", PNG);
    folder.write("assets/tide.png", PNG);
    folder.write("part.qmd", b"From *another* file.\n");
    folder.write("refs.bib", WORKS.as_bytes());
    let got = quoin_import::import(&folder.path(name)).unwrap();
    check(&got);
    (body(&got.main).trim_end().to_string(), got.notes)
}

const WORKS: &str = "@article{smith2010, author={Smith, Ann}, title={Walls}, journal={Tides}, year={2010}}\n@book{lee2012, author={Lee, Chris}, title={Harbours}, publisher={Quay Press}, year={2012}}\n";

#[test]
fn citations_of_pandoc() {
    let (text, notes) = reads(
        "a.md",
        "---\nbibliography: refs.bib\ncsl: styles/apa.csl\n---\nAs @smith2010 [p. 3] says [see @smith2010, p. 4; @lee2012], in [-@lee2012]. Write to a@smith2010 or [@gone].\n\n# References",
    );
    assert_eq!(
        text,
        "As #cite(<smith2010>, form: \"prose\", supplement: [p. 3]) says see #cite(<smith2010>, supplement: [p. 4])#cite(<lee2012>), in (#cite(<lee2012>, form: \"year\")). Write to a\\@smith2010 or \\[\\@gone\\].\n\n= References\n\n#bibliography(\"references.bib\", title: none, style: \"apa\")"
    );
    let [note] = &notes[..] else {
        panic!("{notes:?}");
    };
    assert!(note.contains("“gone”"), "{note}");
    // Without works they are only words.
    converts("Ask @smith2010.", "Ask \\@smith2010.");
}

#[test]
fn captions_and_references_of_quarto() {
    let (text, notes) = reads(
        "a.qmd",
        "# Walls {#sec-walls}\n\n# More\n\n![The *quay*](quay.png){#fig-quay width=50%}\n\nSee @fig-quay, [@tbl-one], @eq-one and @sec-walls.\n\n| A |\n|---|\n| 1 |\n\n: A table {#tbl-one}\n\n$$\nx = 1\n$$ {#eq-one}\n\n::: {#fig-two}\n![](quay.png)\n\nIn a box.\n:::\n\nThen @fig-two.",
    );
    assert_eq!(
        text,
        "= Walls <sec-walls>\n\n= More\n\n#figure(\n  image(\"assets/quay.png\", alt: \"The quay\", width: 50%),\n  caption: [The _quay_],\n) <fig-quay>\n\nSee #ref(<fig-quay>), #ref(<tbl-one>), #ref(<eq-one>) and #link(<sec-walls>)[Walls].\n\n#figure(\n  table(\n    columns: 1,\n    table.header[A],\n    [1],\n  ),\n  caption: [A table],\n) <tbl-one>\n\n$ x = 1 $ <eq-one>\n\n#figure(\n  image(\"assets/quay.png\"),\n  caption: [In a box.],\n) <fig-two>\n\nThen #ref(<fig-two>)."
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn settings_and_boxes_of_quarto() {
    let (text, _) = reads(
        "a.qmd",
        "---\ntitle: The *sea*\nsubtitle: a look\nabstract: |\n  We looked.\n\n  It held.\nformat:\n  html:\n    toc: true\n---\n::: {.callout-warning}\n## Mind the step\n\nWet.\n:::\n\nH~2~O and x^2^ -- [low]{.smallcaps}^[Not *high*.]\n\n{{< pagebreak >}}\n\n{{< include part.qmd >}}\n\n::: {.landscape}\nWide.\n:::",
    );
    assert_eq!(
        text,
        "#import \"/quoin-styles.typ\": warning\n\n#title[The _sea_: a look]\n\n*Abstract*\n\nWe looked.\n\nIt held.\n\n#outline()\n\n#warning[\n\n*Mind the step*\n\nWet.\n\n]\n\nH#sub[2]O and x#super[2] – #smallcaps[low]#footnote[Not _high_.]\n\n#pagebreak()\n\nFrom _another_ file.\n\n#set page(flipped: true)\n\nWide."
    );
}

#[test]
fn contents_go_as_deep_as_they_went() {
    let first = |settings: &str| {
        let text = format!(
            "---\ntitle: Sea\ntoc: true\n{settings}---\n# One\n\n## Two\n\n### Three\n\n#### Four\n"
        );
        let (text, _) = reads("a.qmd", &text);
        text.split("\n\n").nth(1).unwrap().to_string()
    };
    assert_eq!(first(""), "#outline(depth: 3)");
    assert_eq!(first("toc-depth: 2\n"), "#outline(depth: 2)");
    assert_eq!(first("toc-depth: 5\n"), "#outline()");
}

#[test]
fn code_that_would_run_is_words() {
    let (text, notes) = reads(
        "a.Rmd",
        "\\begin{equation}\n  y = x\n  (\\#eq:line)\n\\end{equation}\n\nSee \\@ref(eq:line) and Figure \\@ref(fig:p).\n\n```{r p, fig.cap=\"Boats\"}\n#| echo: true\nplot(1)\n```\n\n```{r setup, include=FALSE}\nlibrary(x)\n```\n\n```{.python}\nprint(1)\n```",
    );
    assert_eq!(
        text,
        "$ y = x $ <eq:line>\n\nSee #ref(<eq:line>, supplement: none) and ??.\n\n```r\nplot(1)\n```\n\n```python\nprint(1)\n```"
    );
    assert_eq!(notes.len(), 2, "{notes:?}");
}

#[test]
fn notes_of_obsidian() {
    let (text, notes) = reads(
        "a.md",
        "See [[Harbours|the harbours]], [[Walls]] and [[#Low tide]].\n\n![[tide.png|200]]\n\n> [!info]- Bring boots\n> It is **wet**.\n\n==Mind== the gap. %%hidden%%\n\n# Low tide",
    );
    assert_eq!(
        text,
        "#import \"/quoin-styles.typ\": note\n\nSee the harbours, Walls and #link(<low-tide>)[Low tide].\n\n#image(\"assets/tide.png\", width: 5.29cm)\n\n#note[\n\n*Bring boots*\n\nIt is *wet*.\n\n]\n\n#highlight[Mind] the gap.\n\n= Low tide <low-tide>"
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn tables_as_pandoc_writes_them() {
    let (text, _) = reads(
        "a.md",
        "+-------+--------+\n| Month | Boats  |\n+=======+=======:+\n| May   | **12** |\n|       |        |\n|       | -   a  |\n+-------+--------+\n\n: By month {#tbl-boats}\n\n  Month    Boats\n  ------- ------\n  June        14\n\n  : Later",
    );
    assert_eq!(
        text,
        "#figure(\n  table(\n    columns: 2,\n    align: (auto, right),\n    table.header[Month][Boats],\n    [May], [*12* \\ \\ - a],\n  ),\n  caption: [By month],\n) <tbl-boats>\n\n#figure(\n  table(\n    columns: 2,\n    align: (left, right),\n    table.header[Month][Boats],\n    [June], [14],\n  ),\n  caption: [Later],\n)"
    );
}

#[test]
fn citations_in_notes_and_highlights() {
    let (text, _) = reads(
        "a.md",
        "---\nbibliography: refs.bib\n---\nA^[See @smith2010, p. 4 and H~2~O.] ==by [@lee2012]==.",
    );
    assert_eq!(
        text,
        "A#footnote[See #cite(<smith2010>, form: \"prose\"), p. 4 and H#sub[2]O.] #highlight[by #cite(<lee2012>)].\n\n#bibliography(\"references.bib\", style: \"chicago-author-date\")"
    );
}

#[test]
fn names_and_code_of_plain_markdown_stay() {
    converts(
        "Ask @sec-ops or [@tab-team]. Run `[[ -f x ]]` and `%%time` first.\n\nThen \\@ref(b).",
        "Ask \\@sec-ops or \\[\\@tab-team\\]. Run `[[ -f x ]]` and `%%time` first.\n\nThen \\@ref(b).",
    );
    // One name in the file does not make references of the others.
    converts(
        "$$ x $$ {#eq-one}\n\nAsk @sec-ops of @eq-one.",
        "$ x $ <eq-one>\n\nAsk \\@sec-ops of #ref(<eq-one>).",
    );
}

#[test]
fn a_file_that_names_itself_ends() {
    let folder = Folder::new();
    let line = "{{< include a.qmd >}}\n";
    folder.write("a.qmd", line.repeat(1000).as_bytes());
    let start = std::time::Instant::now();
    quoin_import::import(&folder.path("a.qmd")).unwrap();
    assert!(start.elapsed().as_secs() < 20);
}

#[test]
fn callouts_are_boxes_in_their_own_colours() {
    let (text, notes) = reads(
        "a.md",
        "> [!TIP]\n> Go early.\n\n> [!CAUTION]\n> **Mind** the step:\n> - wet\n>\n> > Old words\n\n- Pack\n\n  > [!NOTE]\n  > Boots",
    );
    assert_eq!(
        text,
        "#import \"/quoin-styles.typ\": tip, caution\n\n#tip[\n\n*Tip*\n\nGo early.\n\n]\n\n#caution[\n\n*Caution*\n\n*Mind* the step:\n\n- wet\n\n#quote(block: true)[Old words]\n\n]\n\n- Pack\n\n  #quote(block: true)[\n    *Note*\n\n    Boots\n  ]"
    );
    assert_eq!(notes, Vec::<String>::new());
    // Obsidian has more kinds, and words somebody said are no box.
    let (text, _) = reads(
        "b.md",
        "See [[a]].\n\n> [!bug]+ Holes\n> In the hull.\n\n> [!quote] Pepys\n> And so to bed.",
    );
    assert!(
        text.contains(
            "#caution[\n\n*Holes*\n\nIn the hull.\n\n]\n\n#quote(block: true)[\n  *Pepys*"
        ),
        "{text}"
    );
}
