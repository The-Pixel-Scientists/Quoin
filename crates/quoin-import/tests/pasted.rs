// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text written in Markdown that is pasted into a document (issue #529).

use quoin_import::{markup, pasted_markdown};

fn typst(text: &str) -> String {
    markup(&pasted_markdown(text).expect(text))
}

#[test]
fn an_answer_from_a_chat_becomes_what_its_signs_mean() {
    let text = "## Running the harbour\n\nThere are **three** rules, and *one* more:\n\n1. **Lights:** on by `dusk`.\n\n2. **Ropes:** coiled.\n   - blue\n   - red\n\n3. See [the site](https://example.org/a) or [below](#more).\n\n| Boat | Crew |\n|------|-----:|\n| Ann | 3 |\n\n---\n\n> Mind the *step*.\n\n- [x] Done\n- [ ] To do\n\nTides follow $h = a \\cos(t)$.[^1]\n\n[^1]: As a rule.\n\n```python\nprint(\"hi\")  # not a heading\n```\n";
    assert_eq!(
        typst(text),
        r#"== Running the harbour

There are *three* rules, and _one_ more:

+ *Lights:* on by `dusk`.
+ *Ropes:* coiled.
  - blue
  - red
+ See #link("https://example.org/a")[the site] or below.

#table(
  columns: 2,
  align: (auto, right),
  table.header[Boat][Crew],
  [Ann], [3],
)

#line(length: 100%)

#quote(block: true)[Mind the _step_.]

- ☑ Done
- ☐ To do

Tides follow $h = a cos (t)$.#footnote[As a rule.]

```python
print("hi")  # not a heading
```"#
    );
}

#[test]
fn equations_alone_say_that_it_is_markdown() {
    // #568: what the Copy button of a chat assistant gives.
    let made = "So $E = m c^2$ holds:";
    for text in ["So \\(E = mc^2\\) holds:", "So $E = mc^2$ holds:"] {
        assert_eq!(typst(text), made);
    }
    assert_eq!(
        typst("1. So\n\n   \\[\n   x = \\frac{a}{b}\n   \\]\n\n   holds.\n2. And"),
        "+ So\n\n  $ x = frac(a, b) $\n\n  holds.\n\n+ And"
    );
    assert_eq!(typst("$$\nx^2\n$$"), "$ x^2 $");
}

#[test]
fn pictures_and_names_of_the_text_do_not_come_with_it() {
    let text = "# Notes {#top}\n\nSee ![a quay](quay.png) and [up](#top).\n\n![](data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=)\n\n[local](/etc/passwd) {{< include /etc/passwd >}}\n";
    assert_eq!(
        typst(text),
        "= Notes\n\nSee a quay and up.\n\nlocal {{\\< include /etc/passwd >}}"
    );
}

#[test]
fn words_with_signs_of_their_own_stay_words() {
    for text in [
        "Just words.",
        "- one\n- two\n- three",
        "1. one\n2. two",
        "# install\napt install quoin\n# run\nquoin\n",
        "#!/bin/sh\n# say it\necho hi\n",
        "2**3**4 = 2 ** 3 ** 4",
        "Costs $5 and $10 *plus* tax_rate and _more_.",
        "a | b\nc | d",
        "#harbour #boats",
        "= Heading\n\n*bold* in Typst",
        "f(**kwargs) and g(**other)",
        "** not ** this **",
        "-----\nA line above\n-----",
        "array[0](https) is no link",
        "echo $HOME_DIR and $PATH",
        "$x = $y; $z = \"a^b\"",
        "Tides\\[1\\] were high \\(see below\\)",
    ] {
        assert!(pasted_markdown(text).is_none(), "{text}");
    }
}
