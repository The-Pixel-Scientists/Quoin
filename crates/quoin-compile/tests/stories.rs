//! Text that runs on through linked frames (#39): however the frames cut
//! it, every word is there once and in order, and lists carry on properly.

use std::fs;

use quoin_compile::{Compiler, Location};

const HELPER: &str = include_str!("../../quoin-source/typst/quoin-frames.typ");

/// The words of every page of `text`, as drawn.
fn drawn(name: &str, text: &str) -> Vec<String> {
    let dir = std::env::temp_dir().join(format!("quoin-stories-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("quoin-frames.typ"), HELPER).unwrap();
    fs::write(dir.join("main.typ"), text).unwrap();
    let mut compiler = Compiler::open(&Location::find(&dir).unwrap()).unwrap();
    let out = compiler.compile(&Default::default());
    fs::remove_dir_all(&dir).unwrap();
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let pages = out.pages.unwrap().len();
    (0..pages)
        .flat_map(|p| {
            let page = compiler.page_text(p).unwrap();
            page.split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

const STORY: &str = r#"= Opening
One plain paragraph with *some bold words in it* and _a stretch of emphasis
that goes on_ for a while, then "a quotation that is long enough to be cut
somewhere" and #link("https://example.org")[a link of four words] to end.

- First bullet
- Second bullet, which has a good many more words so that it is cut
  - A nested one with *bold words* and more
  - Another nested one
- Third bullet

== A heading under way
+ First step
+ Second step with enough words to run over the end of a small frame, twice
+ Third step

#rect(width: 20mm, height: 5mm)

#text(fill: blue)[A call moves whole.] #strike[Struck words can be cut too.] $x + y$

/ Term: described here.

The last paragraph closes the story with a few words more."#;

/// `STORY` in frames of `height`, enough of them to hold it all.
fn framed(height: u32) -> String {
    let frame = |i: u32, words: &str| {
        let y = 10 + i * (height + 5);
        format!(
            "#frame(x: 10mm, y: {y}mm, width: 50mm, height: {height}mm, link: \"s\")[{words}]\n\n"
        )
    };
    let mut text = "#import \"quoin-frames.typ\": frame\n#set page(width: 80mm, height: 2000mm)\n#set text(hyphenate: false)\n\n".to_string();
    for i in 0..24 {
        text += &frame(i, if i == 0 { STORY } else { "" });
    }
    text
}

#[test]
fn every_word_comes_once_and_in_order() {
    let plain = drawn(
        "plain",
        &format!("#set page(width: 80mm, height: 2000mm)\n#set text(hyphenate: false)\n{STORY}"),
    );
    assert!(plain.len() > 120);
    // A quotation that is cut opens again with a mark of no size, which
    // nobody sees and a screen reader skips.
    let seen = |words: Vec<String>| -> Vec<String> {
        words.into_iter().filter(|w| w != "\u{201c}").collect()
    };
    for height in [12, 16, 21, 27, 40, 80] {
        assert_eq!(
            seen(drawn(&format!("h{height}"), &framed(height))),
            plain,
            "{height} mm"
        );
    }
}

#[test]
fn words_with_no_room_run_past_the_last_frame() {
    let one = "#import \"quoin-frames.typ\": frame\n#frame(height: 5mm, link: \"s\")[Alpha beta.\n\nGamma.\n\nDelta @there.]\n\n#frame(y: 90mm, height: 5mm, link: \"s\")[]\n\n#set heading(numbering: \"1\")\n= There <there>\n";
    let words = drawn("over", one);
    assert_eq!(&words[..3], ["Alpha", "beta.", "Gamma."]);
    assert!(words.iter().any(|w| w == "Delta"), "{words:?}");
}
