//! Somebody who presses keys at random. Every document they start from comes
//! back when all of it is undone, no words are lost that they did not delete,
//! and typing is never refused.

use std::collections::HashSet;
use std::ops::Range;

use quoin_compile::{Compiler, ExportFormat, Level, Location};
use quoin_source::{
    APPENDIX, Arg, COLUMNS, CellBlock, CellWords, CellsChange, Config, Document, Inline, Lines,
    NextPage, Place, Restart, Room, RowChange, Shades, TOGETHER, TableChange as Table,
};

use crate::editor::{Edit, EditorDoc, Kind, MarkKind, SideName, View};

const DOCUMENTS: &[&str] = &[
    "",
    "One two.",
    "Intro words:\n- a b\n- c\nAfter it.\n= Head\nText\n+ one\n+ two\n",
    "A *bold* and _it_ #underline[un der] x#footnote[A note.] end \\ more.\n\nTwo *words*\n\n\
     #quote(block: true)[Said by.]\n\n#align(center)[Mid _dle_]\n\nLast [1] of\nit\n",
    "Start.\n\n- One *b*\n- Two\n  - Three\n\n  - Loose\n- Four\n\n+ A\n+ B\n\n= Head <h>\n\nSee @h.\n",
    "Before.\n\n#figure(table(columns: 2, table.header[Name][Age], [Ann *b*], [32], table.cell(colspan: 2)[Both]), caption: [Who])\n\nAfter.\n",
    "Before.\n\n#align(right, image(\"a.png\", width: 50%))\n\n#table(columns: 2, [a], [b]) <t>\n\nAfter.\n",
    "Before.\n\n#figure(\n  grid(\n    columns: (1fr, 1fr),\n    [#image(\"a.png\")],\n    [#image(\"b.png\")],\n  ),\n  caption: [(a) Low, (b) High],\n) <both>\n\nAfter.\n",
    "= A\r\n\r\nOne two.\r\n\r\n- x\r\n- y\r\n",
    "#set heading(numbering: \"1.\")\n#show <unnumbered>: set heading(numbering: none)\n\n= Thanks *all* <unnumbered>\n\nOne two.\nThree.\n\n= Head\n\n- An item\n\n== Notes <unnumbered>\n\nLast @h.\n\n= More <h>\n",
    "Before.\n\n#grid(\n  columns: (1fr, 1fr),\n  gutter: 1em,\n  [#figure(\n    image(\"a.png\"),\n    caption: [Low *w*],\n  ) <low>],\n  [#figure(image(\"b.png\"), caption: [High])],\n)\n\n#figure(image(\"c.png\"), caption: [Slack])\n\n#image(\"d.png\")\n\nSee @low.\n",
    "#figure(\n  table(\n    columns: (1fr, 40%, auto),\n    align: (left, right, auto),\n    table.header([Boat], [Trips], [Port]),\n    [Ada], [4], [Whitby],\n    table.cell(rowspan: 2)[Bea], [2], [Hull],\n    table.cell(colspan: 2)[Shut],\n    table.footer([Total], [6], []),\n  ),\n  numbering: none,\n)\n\nAfter.\n",
    "To do:\n\n- ☐ Tea *and* milk\n- ☑ Bread\n  - ☐ Brown\n- ☐ \n\nAfter.\n\n- Plain\n- ☐ Mixed\n",
    "Steps:\n\n+ One *b*\n\n  #figure(\n    image(\"a.png\"),\n    numbering: none,\n  )\n+ Two #image(\"b.png\")\n  - Deep\n\n    #figure(image(\"c.png\"), caption: [Low])\n+ #image(\"d.png\")\n+ Three\n\n  More of it\n\nAfter.\n\n#table(columns: 2, [A #image(\"a.png\")], [])\n",
    "Before\n\n#table(\n  columns: 2,\n  [\n    - one\n    - two *bold*\n      + in it\n  ], [Need:\n    + first\n    + second\n\n    After],\n  [- a], [x \\ y],\n)\n\nAfter\n",
    "Before\n\n#table(\n  columns: 2,\n  [\n    = Skills\n\n    Rope *work*\n\n    == Boats\n    - one\n  ], [A\n\n    = Two],\n  [= x], [],\n)\n\nAfter\n",
];

/// A template's prompts (#363). They have no letters, which a key may take.
const PROMPTS: &[&str] = &[
    "#prompt[12 34.]",
    "#slot(\"body\")\n\n= Head\n\n#prompt[12 34.]\n\n= Next\n\nWords.\n\n#prompt[56 *78*]\n\n#prompt[90]\n",
    "#prompt(level: 1)[12]\n\n#prompt[34.]\n\nWords.\n\n#prompt(level: 2)[56 78]\n",
    "- One\n\n#prompt[12.]\n- Two\n#prompt[34.]\nThree\n",
];

/// Paragraphs with a style (#435).
const STYLED: &[&str] = &[
    "#let note(body) = block(body)\n#let said(body) = block(body)\n\nOne *two*.\n\n#note[Three _four_ five.]\n\n#note[Six.]\n\nSeven.\n",
    "#let note(body) = block(body)\n#let said(body) = block(body)\n\nOne.\n\n#note[\n\n== Two *b*\n\nThree.\n\n- Four\n  - Five\n\n#note[Six.]\n\n]\n\nSeven.\n\n#note[\n\n+ Eight\n\n]\n",
    "#let note(body) = block(body)\n#let said(body) = block(body)\n\n#note[\n\nOne.\n\n#table(columns: 2, [a], [b])\n\n]\n\n= Two\n\n#note[\nThree.\n]\n",
    "#let note(body) = block(body)\n#let said(body) = block(body)\n\n#note[One.]\n\n= Head\n\n#note[Two *three*]\n\n- Four\n- Five\n\n#note[Six \\ seven.]\n",
];

const TYPED: &[&str] = &[
    "a",
    "two words",
    "é",
    "*",
    "_",
    "#let x",
    "$5",
    "@you",
    "<b>",
    "=",
    "- x",
    "/",
    "//",
    "\\",
    "[",
    "]",
    "(",
    ";",
    "\"",
    "--",
    "漢字",
    "1.",
    "1. ",
    " ",
    "x ",
    " x",
    ".",
    "- ",
    "= ",
];

const PASTED: &[&str] = &[
    "one",
    "one\ntwo",
    "a\n\nb\n\nc",
    "- x\n- y",
    "a **b** c",
    "## d\n\n1. **e**\n   - f\n\n| g | h |\n|---|---|\n| i | $j$ |\n\n> k",
];

const MARKS: [MarkKind; 4] = [
    MarkKind::Strong,
    MarkKind::Emph,
    MarkKind::Highlight,
    MarkKind::Super,
];

/// The same numbers each time for the same seed.
struct Dice(u64);

impl Dice {
    fn upto(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn of<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.upto(from.len())]
    }
}

/// The runs of words in `inlines` and in the calls that dress them.
fn runs<'a>(inlines: &'a [Inline], out: &mut Vec<(&'a str, Range<usize>, bool)>) {
    for i in inlines {
        match i {
            Inline::Text {
                text, range, exact, ..
            } => out.push((text, range.clone(), *exact)),
            Inline::Call { args, .. } => given(args, out),
            // An item of a list in a cell, with words or none.
            Inline::Item { range, .. } => out.push(("", range.end..range.end, true)),
            _ => {}
        }
    }
}

/// The runs of words in what a call is given, such as the cells of a table.
fn given<'a>(args: &'a [Arg], out: &mut Vec<(&'a str, Range<usize>, bool)>) {
    for a in args {
        match a {
            // One can be written in with nothing in it, too.
            Arg::Content { inlines, range, .. } if inlines.is_empty() => {
                out.push(("", range.start + 1..range.start + 1, true));
            }
            Arg::Content { inlines, .. } => runs(inlines, out),
            Arg::Call { args, .. } => given(args, out),
            _ => {}
        }
    }
}

/// Everywhere the cursor can go in the words of a line, for each line.
fn places(view: &View) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    for b in &view.blocks {
        let mut words = Vec::new();
        runs(&b.inlines, &mut words);
        let mut at = Vec::new();
        for (text, range, exact) in words {
            at.push(range.start);
            if exact {
                at.extend(text.char_indices().map(|(i, _)| range.start + i));
            }
            at.push(range.end);
        }
        at.dedup();
        if !at.is_empty() {
            out.push(at);
        }
    }
    out
}

/// Where the pictures and tables are, each as its call without the `#`.
fn calls(source: &str) -> Vec<(usize, usize)> {
    let starts = ["image(", "table("].map(|name| source.match_indices(name));
    let mut out = Vec::new();
    for (at, _) in starts.into_iter().flatten() {
        let mut deep = 0;
        let end = source[at..].find(|c| {
            deep += i32::from(c == '(') - i32::from(c == ')');
            c == ')' && deep == 0
        });
        out.extend(end.map(|end| (at, at + end + 1)));
    }
    out
}

/// The letters of the document, without spaces, signs and numbers: a number
/// may turn into that of an item.
fn letters(doc: &EditorDoc) -> String {
    // What an appendix is called is no word of the writer's.
    let source = doc.source().replace(", supplement: [Appendix]", "");
    let all = Document::open(&source, Config::default()).plain_text(0..source.len());
    all.chars().filter(|c| c.is_alphabetic()).collect()
}

/// One key press, or a few that belong together, at `at` or from there to
/// `to`. The second answer is whether the letters stay as they are.
fn press(dice: &mut Dice, block: usize, at: usize, to: usize) -> (Vec<Edit>, bool) {
    let cut = Edit::DeleteRange {
        from: at,
        to,
        then: true,
        pressed: false,
    };
    let selected = to > at;
    let over = |edit: Edit| match selected {
        true => vec![cut.clone(), edit],
        false => vec![edit],
    };
    match dice.upto(13) {
        0..=3 => {
            let text = (*dice.of(TYPED)).to_string();
            (over(Edit::InsertText { at, text }), false)
        }
        4 if dice.upto(4) == 0 => (
            over(match dice.upto(3) {
                0 => Edit::InsertColumnBreak { at },
                n => Edit::InsertLine { at, stars: n == 1 },
            }),
            !selected,
        ),
        4 if dice.upto(4) == 0 => {
            let high = (*dice.of(&["3em", "2cm", "1fr"])).to_string();
            (over(Edit::InsertSpace { at, high }), !selected)
        }
        4 if dice.upto(4) == 0 => {
            let look = dice.of(&[None, Some("\"1\""), Some("\"i\"")]);
            let restart = Restart {
                from: dice.upto(30),
                look: look.map(str::to_owned),
            };
            let restart = (dice.upto(3) > 0).then_some(restart);
            let next = *dice.of(&[NextPage::Any, NextPage::Odd, NextPage::Even]);
            (over(Edit::InsertPageBreak { at, next, restart }), !selected)
        }
        4 if dice.upto(5) == 0 => {
            let text = (*dice.of(&["ls -l", "a `b`", "x = 1\n\n  y = 2\n"])).to_string();
            let code = Edit::InsertCode {
                at,
                text,
                language: (dice.upto(2) == 0).then(|| "python".into()),
                lines: dice.upto(2) == 0,
            };
            // Its letters are new ones.
            (over(code), false)
        }
        4 => (over(Edit::SplitBlock { at }), !selected),
        5 if dice.upto(4) == 0 => (vec![Edit::LeaveList { at }], true),
        5 if dice.upto(3) == 0 => {
            let kind = match dice.upto(4) {
                0 => Kind::Paragraph,
                1 => Kind::ListItem,
                2 => Kind::Heading { level: 2 },
                _ => Kind::EnumItem,
            };
            (vec![Edit::ListInCell { from: at, to, kind }], true)
        }
        5 if dice.upto(2) == 0 => (over(Edit::ReturnInCell { at }), !selected),
        5 => (over(Edit::BreakLine { at }), !selected),
        6 => {
            let text = (*dice.of(PASTED)).to_string();
            (
                over(Edit::PasteText {
                    at,
                    text,
                    plain: false,
                }),
                false,
            )
        }
        7 if selected && dice.upto(4) == 0 => (
            vec![Edit::MakePlain {
                from: at,
                to,
                word: None,
            }],
            true,
        ),
        7 if selected && dice.upto(4) == 0 => {
            let on = |dice: &mut Dice| dice.upto(2) == 0;
            let marks = MARKS.into_iter().filter(|_| on(dice)).collect();
            let alike = Edit::MakeAlike {
                from: at,
                to,
                marks,
                colour: on(dice).then_some([176, 0, 32]),
                size: on(dice).then_some(150),
                style: None,
                word: None,
            };
            (vec![alike], true)
        }
        7 if selected && dice.upto(5) == 0 => {
            let language = dice.of(&[None, Some("cy"), Some("fr")]).map(str::to_owned);
            (
                vec![Edit::SayLanguage {
                    from: at,
                    to,
                    language,
                }],
                true,
            )
        }
        7 if selected && dice.upto(3) == 0 => {
            let size = *dice.of(&[None, Some(65), Some(150)]);
            (vec![Edit::Resize { from: at, to, size }], true)
        }
        7 if selected => (
            vec![Edit::MakeMarked {
                from: at,
                to,
                mark: *dice.of(&MARKS),
            }],
            true,
        ),
        7 | 8 => (vec![Edit::JoinWithNext { block }], true),
        9 => {
            let kind = match dice.upto(4) {
                0 => Kind::Paragraph,
                1 => Kind::Heading { level: 2 },
                2 => *dice.of(&[Kind::ListItem, Kind::TickItem]),
                _ => Kind::EnumItem,
            };
            if selected && dice.upto(2) == 0 {
                let last = block + dice.upto(5);
                let kinds = Edit::SetBlockKinds {
                    first: block,
                    last,
                    kind,
                    from: at,
                    to,
                };
                return (vec![kinds], true);
            }
            let at = Some(at);
            (vec![Edit::SetBlockKind { block, kind, at }], true)
        }
        10 if selected && dice.upto(2) == 0 => {
            let last = block + dice.upto(5);
            let selected = Some([at, to]);
            let edit = match dice.upto(4) {
                0 => Edit::SetSide {
                    first: block,
                    last,
                    side: Some(SideName::Center),
                    at,
                    selected,
                },
                1 => Edit::SetQuotation {
                    first: block,
                    last,
                    on: true,
                    at,
                    selected,
                },
                n => Edit::ShiftItems {
                    first: block,
                    last,
                    inwards: n == 2,
                    from: at,
                    to,
                },
            };
            (vec![edit], true)
        }
        10 => {
            let number = dice.upto(12);
            (vec![Edit::SetNumber { block, number, at }], true)
        }
        _ => (
            vec![Edit::DeleteRange {
                from: at,
                to,
                then: false,
                pressed: false,
            }],
            !selected,
        ),
    }
}

/// The paste of what is from `at` to `to`, as the interface asks for it.
fn copied(view: &View, at: usize, to: usize, place: usize) -> Edit {
    let on = |b: &&quoin_source::BlockView| b.range.start < to && at < b.range.end;
    let mut blocks = view.blocks.iter().filter(on);
    let first = blocks.next().map_or(at, |b| b.range.start.min(at));
    let last = blocks.next_back().map_or(to, |b| b.range.end.max(to));
    let last = last.max(view.blocks.iter().find(on).map_or(to, |b| b.range.end));
    let source = &view.source[first..last];
    let known = Document::open(view.source.as_str(), Config::default()).labels();
    let mut edit: Edit = serde_json::from_value(serde_json::json!({
        "op": "pasteHeld", "at": place,
        "held": {"file": "main.typ", "source": source, "from": at - first, "to": to - first},
    }))
    .unwrap();
    if let Edit::PasteHeld { held, .. } = &mut edit {
        held.known = known.into_iter().collect();
    }
    edit
}

/// Something done to the table at `from..to`, or to a block of its cells, and
/// whether its letters stay, in whatever order.
fn table_edit(dice: &mut Dice, (from, to): (usize, usize)) -> (Edit, bool) {
    let (row, column) = (dice.upto(4), dice.upto(3));
    if dice.upto(4) == 0 {
        let block = CellBlock {
            rows: [row, row + dice.upto(3)],
            columns: [column, column + dice.upto(2)],
        };
        let change = *dice.of(&[
            CellsChange::Merge,
            CellsChange::AlignCentre,
            CellsChange::TurnUp,
            CellsChange::TurnDown,
            CellsChange::Upright,
            CellsChange::Clear,
            CellsChange::DeleteRows,
            CellsChange::DeleteColumns,
            CellsChange::RowsAbove,
            CellsChange::RowsBelow,
            CellsChange::ColumnsBefore,
            CellsChange::ColumnsAfter,
        ]);
        let keeps = !matches!(
            change,
            CellsChange::Clear | CellsChange::DeleteRows | CellsChange::DeleteColumns
        );
        let edit = Edit::ChangeCells {
            from,
            to,
            block,
            change,
        };
        return (edit, keeps);
    }
    if dice.upto(8) == 0 {
        let words = |row| CellWords {
            row,
            column,
            text: dice.of(&["£37.50", "#1_000*", "[2]"]).to_string(),
        };
        let cells = [row, row + 1].map(words).to_vec();
        return (Edit::WriteCells { from, to, cells }, false);
    }
    if dice.upto(6) == 0 {
        let lines = Some(*dice.of(&[Lines::All, Lines::Across, Lines::Document]));
        let shades = Some(*dice.of(&[Shades::Rows, Shades::Both, Shades::Document]));
        let edit = Edit::SetTableLook {
            from,
            to,
            lines,
            shades,
            colour: *dice.of(&[None, Some([0x1f, 0x38, 0x64]), Some([0xf2, 0xc1, 0x4e])]),
            room: Some(*dice.of(&[Room::More, Room::Write, Room::Document])),
        };
        return (edit, true);
    }
    let change = *dice.of(&[
        Table::RowAbove,
        Table::RowBelow,
        Table::CopyRow,
        Table::DeleteRow,
        Table::RowUp,
        Table::RowDown,
        Table::ColumnBefore,
        Table::ColumnAfter,
        Table::DeleteColumn,
        Table::ColumnLeft,
        Table::ColumnRight,
        Table::Header,
        Table::MergeRight,
        Table::MergeDown,
        Table::Split,
        Table::AlignRight,
        Table::SortUp,
        Table::Wide,
        Table::Fit,
        Table::Suit,
        Table::Even,
    ]);
    let edit = Edit::ChangeTable {
        from,
        to,
        row,
        column,
        change,
    };
    let keeps = !matches!(
        change,
        Table::DeleteRow | Table::DeleteColumn | Table::CopyRow
    );
    (edit, keeps)
}

fn styled() -> Config {
    Config {
        paragraph_styles: vec!["note".into(), "said".into()],
        template_functions: vec!["note".into(), "said".into()],
        next_styles: vec![
            ("note".into(), "said".into()),
            ("said".into(), "none".into()),
        ],
        ..Config::default()
    }
}

/// Edits `source` as `seed` has it, then undoes it all. `made` is told of
/// each edit that was made, with the text before it and after it.
fn write(source: &str, seed: u64, config: Config, made: &mut dyn FnMut(&str, &str) -> Vec<String>) {
    let mut dice = Dice(seed * 0x9E37_79B9 + 1);
    let styles = !config.paragraph_styles.is_empty();
    let mut doc = EditorDoc::with(source, config);
    let mut done = Vec::new();
    for _ in 0..12 {
        let view = doc.view(None);
        let mut lines = places(&view);
        if lines.is_empty() {
            // Below the settings, where there are any.
            lines.push(vec![view.source.len()]);
        }
        // The cursor, or a selection in the line or up to another one.
        let line = dice.of(&lines);
        let one = *dice.of(line);
        let other = match dice.upto(3) {
            0 => dice.of(&lines).clone(),
            1 => line.clone(),
            _ => vec![one],
        };
        let other = *dice.of(&other);
        let (at, to) = (one.min(other), one.max(other));
        let block = view.blocks.iter().rfind(|b| b.range.start <= at);
        let (mut edits, mut keeps) = press(&mut dice, block.map_or(0, |b| b.index), at, to);
        if to > at && dice.upto(6) == 0 {
            // Copies what is selected, and pastes it anywhere.
            let line = dice.of(&lines);
            let place = *dice.of(line);
            edits = vec![copied(&view, at, to, place)];
            keeps = false;
        }
        if !view.sections.is_empty() && dice.upto(8) == 0 {
            let block = dice.of(&view.sections).block;
            let before = Place::Before(dice.of(&view.sections).block);
            let place = *dice.of(&[
                Place::Up,
                Place::Down,
                Place::In,
                Place::Out,
                Place::End,
                before,
            ]);
            edits = vec![Edit::MoveSection { block, place }];
            keeps = true;
        }
        if dice.upto(10) == 0 {
            let first = block.map_or(0, |b| b.index);
            let last = view.blocks.iter().rfind(|b| b.range.start <= to);
            let last = last.map_or(first, |b| b.index.max(first));
            let up = dice.upto(2) == 0;
            edits = vec![Edit::MoveBlocks {
                first,
                last,
                up,
                from: at,
                to,
            }];
            keeps = true;
        }
        let calls = calls(doc.source());
        if !calls.is_empty() && dice.upto(10) == 0 {
            let (from, to) = *dice.of(&calls);
            let across = dice.upto(2) == 0;
            edits = vec![Edit::SetAcross { from, to, across }];
            keeps = true;
        }
        if !calls.is_empty() && dice.upto(8) == 0 {
            let (from, to) = *dice.of(&calls);
            let beside = view.blocks.iter().rfind(|b| b.range.start <= from);
            let change = *dice.of(&[RowChange::Left, RowChange::Right, RowChange::Out]);
            let on = dice.upto(2) == 0;
            edits = vec![match beside {
                Some(b) if dice.upto(2) == 0 => Edit::PutBeside { block: b.index },
                Some(b) if dice.upto(3) == 0 => Edit::OneCaption { block: b.index, on },
                _ => Edit::ChangeRow { from, to, change },
            }];
            // The letters of its parts come and go with one.
            keeps = !matches!(edits[0], Edit::OneCaption { .. });
        }
        if !calls.is_empty() && dice.upto(8) == 0 {
            let (from, to) = *dice.of(&calls);
            keeps = dice.upto(3) > 0;
            edits = vec![match keeps {
                true => Edit::AddCaption { from, to },
                false if dice.upto(2) == 0 => Edit::TakeCaption { from, to },
                false => Edit::SetCaption {
                    from,
                    to,
                    text: "- What it] shows".into(),
                },
            }];
        }
        let tables: Vec<_> = calls
            .iter()
            .filter(|(from, _)| view.source[*from..].starts_with("table("))
            .collect();
        if !tables.is_empty() && dice.upto(3) == 0 {
            let table = **dice.of(&tables);
            let (edit, stay) = table_edit(&mut dice, table);
            (edits, keeps) = (vec![edit], stay);
        }
        if !tables.is_empty() && dice.upto(12) == 0 {
            let (from, to) = **dice.of(&tables);
            (edits, keeps) = match dice.upto(2) {
                0 => (vec![Edit::TableToLines { from, to }], true),
                _ => {
                    let (row, column) = (dice.upto(3), dice.upto(3));
                    let turn = || Edit::TurnTable {
                        from,
                        to,
                        row,
                        column,
                    };
                    (vec![turn()], true)
                }
            };
        }
        if dice.upto(12) == 0 {
            let first = block.map_or(0, |b| b.index);
            let last = first + dice.upto(6);
            let down = dice.upto(2) == 0;
            edits = vec![match dice.upto(2) {
                0 => Edit::LinesToTable { first, last },
                _ => Edit::PutInOrder {
                    first,
                    last,
                    down,
                    at,
                },
            }];
            keeps = true;
        }
        if dice.upto(12) == 0 {
            edits = vec![Edit::InsertPicture {
                at,
                path: "a.png".into(),
                alt: String::new(),
                alt_from: None,
                caption: String::new(),
            }];
            keeps = true;
        }
        if dice.upto(20) == 0 {
            let lines = 1 + dice.upto(3);
            edits = vec![Edit::InsertBlanks { at, lines }];
            keeps = true;
        }
        if dice.upto(20) == 0 {
            edits = vec![Edit::InsertEmptyBox { at, high: 4.0 }];
            keeps = true;
        }
        if dice.upto(40) == 0 {
            let one = |path: &str| quoin_source::NewPicture {
                path: path.into(),
                alt: "7 \"8\"".into(),
            };
            edits = vec![Edit::InsertPictures {
                at,
                pictures: ["a.png"; 3].map(one).into(),
                across: 1 + dice.upto(4),
            }];
            keeps = true;
        }
        if dice.upto(40) == 0 {
            edits = vec![Edit::InsertPapers {
                at,
                papers: quoin_source::Papers {
                    path: "a.pdf".into(),
                    pages: (1..=1 + dice.upto(4)).collect(),
                    wide: vec![2],
                    said: "7 \"8\" ".into(),
                    own: dice.upto(2) == 0,
                    name: (dice.upto(2) == 0).then(|| "p1".into()),
                },
            }];
            keeps = true;
        }
        if dice.upto(40) == 0 {
            edits = vec![Edit::InsertMonth {
                at,
                // No letters, as those are counted.
                title: "5 *27*".into(),
                days: ["1", "2", "3", "4", "5", "6", "7"].map(String::from).into(),
                before: dice.upto(7),
                count: 28 + dice.upto(4),
            }];
            keeps = true;
        }
        if dice.upto(20) == 0 {
            edits = vec![Edit::InsertToRight { at }];
            keeps = true;
        }
        if dice.upto(20) == 0 {
            edits = vec![Edit::Dots { from: at, to: at }];
            keeps = true;
        }
        if dice.upto(20) == 0 {
            edits = vec![Edit::InsertTab { at }];
            keeps = true;
        }
        if dice.upto(40) == 0 {
            // No letters, as those there are what is compared.
            let title = "1".into();
            edits = vec![Edit::StartAppendices { at, title }];
            if doc.source().contains(APPENDIX) {
                edits = vec![Edit::StopAppendices];
            }
            keeps = true;
        }
        if dice.upto(20) == 0 {
            edits = vec![Edit::PageMiddle { at }];
            keeps = true;
        }
        let aside = block.filter(|b| view.source[b.range.clone()].starts_with("#align("));
        if let Some(b) = aside.filter(|_| dice.upto(3) == 0) {
            edits = vec![Edit::GoOnSide { block: b.index }];
            keeps = true;
        }
        if !view.sections.is_empty() && dice.upto(10) == 0 {
            let block = dice.of(&view.sections).block;
            let on = dice.upto(2) == 0;
            edits = vec![Edit::SetNumbered { block, on }];
            keeps = true;
        }
        if styles && dice.upto(5) == 0 {
            let block = block.map_or(0, |b| b.index);
            // Kept on one page or in columns, which only go round them.
            let style = match dice.upto(8) {
                0 | 1 => TOGETHER,
                2 | 3 => COLUMNS[dice.upto(2)],
                _ => "note",
            };
            let kept = style != "note";
            edits = vec![Edit::SetParagraphStyle {
                block,
                last: Some(block + dice.upto(4)),
                selected: (to > at).then_some([at, to]),
                style: (dice.upto(3) > 0).then(|| style.into()),
                around: kept || dice.upto(2) == 0,
            }];
            keeps = true;
        }
        let mut caret = at;
        for mut edit in edits {
            // What goes in place of a selection goes where the cursor is.
            if let Edit::InsertText { at, .. }
            | Edit::PasteText { at, .. }
            | Edit::SplitBlock { at }
            | Edit::BreakLine { at }
            | Edit::ReturnInCell { at } = &mut edit
            {
                *at = caret;
            }
            done.push(format!("{edit:?} on {:?}", doc.source()));
            let before = (doc.source().to_string(), letters(&doc));
            doc.measures_for(&edit, &|path| Some(path.len() as f64 / 6.0));
            match doc.edit(&edit) {
                Ok(view) => {
                    let why = made(&before.0, &view.source);
                    let last = &done[done.len().saturating_sub(5)..];
                    assert!(
                        why.is_empty(),
                        "{why:?} after {last:#?}, now {:?}",
                        view.source
                    );
                    if let Some(at) = view.caret {
                        assert!(view.source.is_char_boundary(at), "{done:#?}");
                        caret = at;
                    }
                    // What takes a heading's number off is at its end only.
                    let all = view.source.matches("<unnumbered>").count();
                    let rules = view.source.matches("#show <unnumbered>").count();
                    let ends = |r: &Range<usize>| {
                        view.source[r.clone()].trim_end().ends_with("<unnumbered>")
                    };
                    let right = view
                        .blocks
                        .iter()
                        .filter(|b| b.unnumbered && ends(&b.range));
                    assert_eq!(all, rules + right.count(), "{done:#?}");
                    if keeps {
                        let mut all =
                            [letters(&doc), before.1].map(|l| l.chars().collect::<Vec<_>>());
                        if matches!(
                            edit,
                            Edit::MoveSection { .. }
                                | Edit::MoveBlocks { .. }
                                | Edit::PutInOrder { .. }
                                | Edit::TableToLines { .. }
                                | Edit::TurnTable { .. }
                                | Edit::ChangeRow { .. }
                                | Edit::ChangeTable { .. }
                                | Edit::ChangeCells { .. }
                        ) {
                            all.iter_mut().for_each(|l| l.sort_unstable());
                        }
                        assert_eq!(all[0], all[1], "{done:#?}");
                    }
                }
                Err(why) => {
                    assert_eq!(doc.source(), before.0, "{done:#?}");
                    let typed = matches!(edit, Edit::InsertText { .. });
                    assert!(!typed, "{why} {done:#?}");
                    break;
                }
            }
        }
    }
    for _ in 0..done.len() * 2 {
        let back = doc.edit(&Edit::Undo);
        assert!(
            back.is_ok(),
            "{:?} on {:?} {done:#?}",
            back.err(),
            doc.source()
        );
    }
    assert_eq!(doc.source(), source, "{done:#?}");
}

#[test]
fn random_keys_lose_no_words() {
    for seed in 1..=100 {
        for source in DOCUMENTS {
            write(source, seed, Config::default(), &mut |_, _| Vec::new());
        }
        for source in PROMPTS {
            let config = Config {
                prompts: vec!["prompt".into()],
                template_functions: vec!["prompt".into(), "slot".into()],
                ..Config::default()
            };
            write(source, seed, config, &mut |_, _| Vec::new());
        }
        for source in STYLED {
            write(source, seed, styled(), &mut |_, _| Vec::new());
        }
    }
}

#[test]
fn random_keys_never_stop_the_pages() {
    const DOT: &[u8] = include_bytes!("../icons/32x32.png");
    let folder = tempfile::tempdir().unwrap();
    for name in ["a.png", "b.png", "c.png", "d.png"] {
        std::fs::write(folder.path().join(name), DOT).unwrap();
    }
    std::fs::write(folder.path().join("main.typ"), "").unwrap();
    let place = Location::find(folder.path()).unwrap();
    let mut pages = Compiler::open(&place).unwrap();
    // As many pages as are ever asked for.
    pages
        .set_source("main.typ", "#for n in range(4) { page[] }")
        .unwrap();
    let plain = ExportFormat::Pdf { standard: None };
    let paper = pages.export(&plain).unwrap().remove(0);
    std::fs::write(folder.path().join("a.pdf"), paper).unwrap();
    let mut stops = |text: &str| -> Vec<String> {
        pages.set_source("main.typ", text).unwrap();
        let said = pages.compile(&HashSet::new()).diagnostics;
        let errors = said.into_iter().filter(|d| d.severity == Level::Error);
        errors.map(|d| d.message).collect()
    };
    for seed in 1..=6 {
        let plain = DOCUMENTS.iter().map(|d| (d, Config::default()));
        for (source, config) in plain.chain(STYLED.iter().map(|d| (d, styled()))) {
            write(source, seed, config, &mut |was, now| {
                let why = stops(now);
                match why.is_empty() || stops(was).is_empty() {
                    true => why,
                    false => Vec::new(),
                }
            });
        }
    }
}
