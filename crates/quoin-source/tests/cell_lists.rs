// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lists in the cells of a table (issue #441).

use quoin_source::{Arg, BlockKind, Config, Document, Inline, Patch};

fn open(source: &str) -> Document {
    Document::open(source, Config::default())
}

fn table(cell: &str) -> String {
    format!("#table(\n  columns: 2,\n  {cell}, [B],\n)\n")
}

/// The first cell of a table once `edit` is made at the `|` in `cell`, with a
/// `|` where the writing goes on.
fn made(cell: &str, edit: impl Fn(&Document, usize) -> (Patch, usize)) -> String {
    let source = table(cell);
    let at = source.find('|').unwrap();
    let mut doc = open(&source.replacen('|', "", 1));
    let (patch, caret) = edit(&doc, at);
    doc.apply(&patch).unwrap();
    let mut out = doc.source().to_string();
    out.insert(caret, '|');
    let end = out.find(", [B]").unwrap();
    out["#table(\n  columns: 2,\n  ".len()..end].to_string()
}

fn enter(cell: &str) -> String {
    made(cell, |doc, at| doc.return_in_cell(at).unwrap())
}

fn leave(cell: &str) -> String {
    made(cell, |doc, at| doc.leave_list(at).unwrap())
}

fn typed(cell: &str, text: &str) -> String {
    made(cell, |doc, at| {
        let patch = doc.insert_text(at, text).unwrap();
        let own = doc.own_line(at).map_or(0, |line| line.len());
        let caret = patch.range.start + patch.text.len() - own;
        (patch, caret)
    })
}

/// The same for a space typed at the `|`, with what it makes of signs.
fn space(cell: &str) -> String {
    made(cell, |doc, at| match doc.signs(at, " ") {
        Some(patch) => {
            let caret = patch.range.start + patch.text.len();
            (patch, caret)
        }
        None => (doc.insert_text(at, " ").unwrap(), at + 1),
    })
}

fn gone(cell: &str) -> String {
    let source = table(cell);
    let from = source.find('|').unwrap();
    let to = source.rfind('|').unwrap() - 1;
    let mut doc = open(&source.replace('|', ""));
    let patch = doc.delete_range(from..to).unwrap();
    doc.apply(&patch).unwrap();
    let out = doc.source();
    out["#table(\n  columns: 2,\n  ".len()..out.find(", [B]").unwrap()].to_string()
}

/// What the first cell shows: each item on a line of its own, `¶` for the
/// start of a paragraph.
fn shown(cell: &str) -> String {
    let doc = open(&table(cell));
    let view = doc.view();
    let Inline::Call { args, .. } = &view[0].inlines[0] else {
        panic!("{view:?}")
    };
    let inlines = args.iter().find_map(|a| match a {
        Arg::Content { inlines, .. } => Some(inlines),
        _ => None,
    });
    let mut out = String::new();
    for i in inlines.unwrap() {
        match i {
            Inline::Item {
                number,
                depth,
                range,
                end,
                ..
            } => {
                let sign = number.map_or("-".to_string(), |n| n.to_string());
                out += &format!("\n{}{sign} ", ">".repeat(*depth));
                assert!(range.end <= *end);
            }
            Inline::Text { text, .. } if text == "\n\n" => out.push('¶'),
            Inline::Text {
                text, range, exact, ..
            } => {
                assert!(!exact || doc.source()[range.clone()] == *text);
                out += text;
            }
            Inline::Linebreak { .. } => out.push('/'),
            other => panic!("{other:?}"),
        }
    }
    out
}

#[test]
fn a_list_in_a_cell_is_shown_as_one() {
    let two = "[\n    - one\n    - two *b*\n  ]";
    assert_eq!(shown(two), "\n- one\n- two b");
    assert_eq!(
        shown("[Need:\n    + one\n    + two\n\n    Then.]"),
        "Need:\n1 one\n2 two¶Then."
    );
    assert_eq!(
        shown("[- a\n    + b\n    + c\n- d]"),
        "\n- a\n>1 b\n>2 c\n- d"
    );
    assert_eq!(shown("[4. a\n+ b]"), "\n4 a\n5 b");
    // What somebody typed at the end of a line, and an empty line to write on.
    assert_eq!(shown("[\n    - one \n    - \n  ]"), "\n- one \n- ");
    assert_eq!(
        shown("[\n    - one\n\n    \n    - two\n  ]"),
        "\n- one¶\n- two"
    );
    assert_eq!(shown("[\n    - one\n\n    - two\n  ]"), "\n- one\n- two");
}

#[test]
fn return_makes_the_next_item() {
    assert_eq!(
        enter("[\n    - one|\n    - two\n  ]"),
        "[\n    - one\n    - |\n    - two\n  ]"
    );
    assert_eq!(enter("[\n    + on|e\n  ]"), "[\n    + on\n    + |e\n  ]");
    assert_eq!(enter("[- one|]"), "[- one\n   - |]");
    assert_eq!(enter("[- one two|, a]"), "[- one two\n   - |, a]");
    assert_eq!(enter("[- one *b|c*]"), "[- one *b*\n   - *|c*]");
    assert_eq!(enter("[- |one]"), "[- \n   - |one]");
    assert_eq!(enter("[- one |two]"), "[- one\n   - |two]");
    assert_eq!(enter("[- one |1. two]"), "[- one\n   - |1\\. two]");
    // Elsewhere it is a new line.
    assert_eq!(enter("[one|]"), "[one \\ |]");
    assert_eq!(enter("[- one\n\n  two|]"), "[- one\n\n  two \\ |]");
}

#[test]
fn an_empty_item_ends_the_list() {
    assert_eq!(
        enter("[\n    - one\n    - |\n  ]"),
        "[\n    - one\n\n    |\n  ]"
    );
    assert_eq!(enter("[\n    - |\n  ]"), "[\n    |\n  ]");
    assert_eq!(enter("[- a\n    - |]"), "[- a\n   - |]");
    assert_eq!(
        enter("[\n    - one\n    - |\n    - two\n  ]"),
        "[\n    - one\n\n    |\n    - two\n  ]"
    );
    assert_eq!(
        leave("[\n    - one\n    - |two\n    - c\n  ]"),
        "[\n    - one\n\n    |two\n    - c\n  ]"
    );
    assert_eq!(leave("[- |one]"), "[|one]");
    assert_eq!(
        shown(&leave("[\n    - one\n    - |\n  ]").replace('|', "")),
        "\n- one¶"
    );
}

#[test]
fn a_sign_starts_a_list() {
    assert_eq!(space("[\\-|]"), "[- |]");
    assert_eq!(space("[1.|]"), "[+ |]");
    assert_eq!(space("[3.|]"), "[3. |]");
    assert_eq!(space("[One \\ \\-|]"), "[One\n    - |]");
    assert_eq!(space("[- One\n\n  \\-|]"), "[- One\n\n  - |]");
    // Not among words, and no heading.
    assert_eq!(space("[One \\-|]"), "[One \\- |]");
    assert_eq!(space("[\\=|]"), "[\\= |]");
    assert_eq!(space("[\\-| \\ two]"), "[\\- | \\ two]");
}

#[test]
fn words_go_beside_a_sign() {
    assert_eq!(typed("[- |]", "-x"), "[- \\-x|]");
    assert_eq!(typed("[- 1|]", ". x"), "[- 1\\. x|]");
    assert_eq!(typed("[|- one]", "Need:"), "[Need:|\n   - one]");
    assert_eq!(typed("[\n    -|\n  ]", "x"), "[\n    - x|\n  ]");
}

#[test]
fn deleting_joins_items() {
    assert_eq!(
        gone("[\n    - one|\n    - |two\n  ]"),
        "[\n    - onetwo\n  ]"
    );
    assert_eq!(gone("[\n    - o|ne\n    - tw|o\n  ]"), "[\n    - oo\n  ]");
    assert_eq!(gone("[\n    |- one\n    - two|\n  ]"), "[\n    \n  ]");
    // The empty line between two.
    assert_eq!(
        gone("[\n    - one|\n\n    \n    |- two\n  ]"),
        "[\n    - one\n    - two\n  ]"
    );
}

/// The first cell once the lines from one `|` to the other are of `kind`,
/// with what is selected then.
fn listed(cell: &str, kind: Option<BlockKind>) -> String {
    let source = table(cell);
    let from = source.find('|').unwrap();
    let to = source.rfind('|').unwrap();
    let to = if to == from { from } else { to - 1 };
    let mut doc = open(&source.replace('|', ""));
    let (patch, now) = doc.list_in_cell(from..to, kind.as_ref()).unwrap();
    doc.apply(&patch).unwrap();
    let mut out = doc.source().to_string();
    if to > from {
        out.insert(now.end, '|');
    }
    out.insert(now.start, '|');
    let end = out.find(", [B]").unwrap();
    out["#table(\n  columns: 2,\n  ".len()..end].to_string()
}

#[test]
fn the_lines_of_a_cell_become_a_list_and_back() {
    let bullets = |cell| listed(cell, Some(BlockKind::ListItem));
    let numbers = |cell| listed(cell, Some(BlockKind::EnumItem));
    let plain = |cell| listed(cell, None);
    assert_eq!(bullets("[o|ne]"), "[- o|ne]");
    assert_eq!(bullets("[|]"), "[- |]");
    assert_eq!(bullets("[|one \\ two|]"), "[- |one\n   - two|]");
    assert_eq!(
        bullets("[one \\ tw|o \\ three]"),
        "[one\n    - tw|o\n\n    three]"
    );
    assert_eq!(
        bullets("[\n    - a\n\n    b|\n  ]"),
        "[\n    - a\n    - b|\n  ]"
    );
    assert_eq!(
        numbers("[\n    - o|ne\n    - tw|o\n  ]"),
        "[\n    + o|ne\n    + tw|o\n  ]"
    );
    assert_eq!(
        plain("[\n    - |one\n    - two|\n  ]"),
        "[\n    |one \\ two|\n  ]"
    );
    assert_eq!(plain("[- a\n   - |b\n   - c]"), "[- a\n\n   |b\n   - c]");
    assert_eq!(plain("[\n    - |\n  ]"), "[\n    |\n  ]");
    assert_eq!(
        numbers("[\n    - a\n      - i|n\n  ]"),
        "[\n    - a\n      + i|n\n  ]"
    );
    let nested = "[\n    - |a\n      + in\n    - b|\n  ]";
    assert_eq!(plain(nested), "[\n    |a\n      + in\n\n    b|\n  ]");
}

#[test]
fn headings_in_a_cell_are_written_in() {
    let doc = open(&table("[\n    = Work\n\n    Boats.\n  ]"));
    let shown = format!("{:?}", doc.view());
    assert!(shown.contains("sign: Heading"), "{shown}");
    assert!(shown.contains("level: 1"), "{shown}");
    assert!(!shown.contains("Chip"), "{shown}");

    assert_eq!(
        enter("[\n    == Work|\n\n    Boats.\n  ]"),
        "[\n    == Work\n\n    |\\ Boats.\n  ]"
    );
    assert_eq!(
        enter("[\n    = Work|\n    - Boats\n  ]"),
        "[\n    = Work\n\n    |\n    - Boats\n  ]"
    );
    assert_eq!(enter("[= Work|]"), "[= Work\n\n   |]");
    assert_eq!(enter("[= Wo|rk]"), "[= Wo\n\n   |rk]");
    assert_eq!(leave("[= |Work]"), "[|Work]");
    assert_eq!(
        leave("[\n    A.\n    = |Work\n    Boats.\n  ]"),
        "[\n    A.\n\n    |Work\n\n    Boats.\n  ]"
    );
    assert_eq!(typed("[= |]", "W"), "[= W|]");
    assert_eq!(typed("[= Wo|k]", "r"), "[= Wor|k]");
}

#[test]
fn a_line_in_a_cell_becomes_a_heading_and_back() {
    let made = |cell: &str, kind: Option<BlockKind>| {
        made(cell, |doc, at| {
            let (patch, now) = doc.list_in_cell(at..at, kind.as_ref()).unwrap();
            (patch, now.start)
        })
    };
    let two = Some(BlockKind::Heading(2));
    let done = "[== Wo|rk\n\n   Boats]";
    assert_eq!(made("[Wo|rk \\ Boats]", two.clone()), done);
    assert_eq!(made("[= Wo|rk\n\nBoats]", two.clone()), done);
    assert_eq!(made("[- Wo|rk\n- Boats]", two), "[== Wo|rk\n   - Boats]");
    assert_eq!(made("[== Wo|rk\n\nBoats]", None), "[Wo|rk \\ Boats]");
    let item = Some(BlockKind::ListItem);
    assert_eq!(made("[== Wo|rk\n\nBoats]", item), "[- Wo|rk\n\n   Boats]");
}
