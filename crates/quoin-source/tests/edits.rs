//! Edits become minimal patches that parse back as intended.

use quoin_source::{
    Arg, BlockKind, BlockKindView, Config, Document, Dressing, EditError, Inline, Patch,
};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

#[test]
fn inserted_text_reads_back_exactly() {
    let nasty = [
        "plain words",
        "*bold?* _no_",
        "#let x = 1",
        "$x^2$",
        "a [b] c",
        "<label> @ref",
        "// not a comment",
        "/* nor this */",
        "https://example.com",
        "= not a heading",
        "- not a list",
        "+ not a list",
        "1. not numbered",
        "/ term: no",
        "-- and --- and -?",
        "wait...",
        "~ tilde",
        "back\\slash",
        "`code`",
        "it's \"quoted\"",
        "£5 and 10%",
        "über café ✓",
    ];
    for s in nasty {
        let mut doc = open("AB");
        let patch = doc.insert_text(1, s).unwrap();
        doc.apply(&patch).unwrap_or_else(|e| panic!("{s:?}: {e:?}"));
        assert_eq!(doc.error_count(), 0, "{s:?} left an error");
        let len = doc.source().len();
        assert_eq!(
            doc.plain_text(0..len),
            format!("A{s}B"),
            "{s:?} did not read back"
        );
        assert_eq!(doc.blocks().len(), 1, "{s:?} made new blocks");
        assert_eq!(
            doc.blocks()[0].kind,
            BlockKind::Paragraph,
            "{s:?} changed the block kind"
        );
    }
}

#[test]
fn inserting_at_line_start_stays_text() {
    for s in ["= x", "- x", "+ x", "1. x", "/ t: d"] {
        let mut doc = open("first\n\nsecond");
        let at = "first\n\n".len();
        let patch = doc.insert_text(at, s).unwrap();
        doc.apply(&patch).unwrap();
        assert!(
            doc.blocks()
                .iter()
                .all(|b| matches!(b.kind, BlockKind::Paragraph | BlockKind::Break)),
            "{s:?}"
        );
    }
}

#[test]
fn line_breaks_are_refused() {
    assert_eq!(open("AB").insert_text(1, "a\nb"), Err(EditError::LineBreak));
}

#[test]
fn locked_source_is_refused() {
    let src = "#set text(size: 12pt)\n\nHello #unknown(1) world";
    let doc = open(src);
    assert_eq!(doc.insert_text(3, "x"), Err(EditError::Locked));
    let chip = src.find("#unknown").unwrap();
    assert_eq!(doc.insert_text(chip + 2, "x"), Err(EditError::Locked));
    // Next to the chip is fine.
    assert!(doc.insert_text(chip, "x").is_ok());
}

#[test]
fn heading_level_changes_only_the_marker() {
    let mut doc = open("== Title *here*\n\nText");
    let idx = doc
        .blocks()
        .iter()
        .position(|b| b.kind == BlockKind::Heading(2))
        .unwrap();
    let patch = doc.set_heading_level(idx, 4).unwrap();
    assert_eq!(patch.range, 0..2);
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "==== Title *here*\n\nText");
    assert_eq!(doc.blocks()[0].kind, BlockKind::Heading(4));
}

#[test]
fn make_strong_picks_safe_syntax() {
    let mut doc = open("one two three");
    let p = doc.make_strong(4..7).unwrap();
    assert_eq!(p.text, "*two*");
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "one *two* three");

    let mut doc = open("unbreakable");
    let p = doc.make_strong(2..5).unwrap();
    assert_eq!(p.text, "#strong[bre]");
    doc.apply(&p).unwrap();
    assert_eq!(doc.error_count(), 0);
    assert_eq!(doc.plain_text(0..doc.source().len()), "unbreakable");
}

#[test]
fn deleting_half_a_delimiter_is_refused() {
    let doc = open("one *two* three");
    assert_eq!(doc.delete_range(4..5), Err(EditError::BreaksSyntax));
    assert_eq!(doc.source(), "one *two* three");
}

#[test]
fn house_calls_are_owned_and_others_are_chips() {
    let doc = open("See #footnote[a note] and #cite(<k>) but #mystery(x).");
    assert_eq!(doc.blocks().len(), 1);
    let b = &doc.blocks()[0];
    assert_eq!(b.kind, BlockKind::Paragraph);
    assert_eq!(b.locked.len(), 1);
    assert_eq!(&doc.source()[b.locked[0].clone()], "#mystery(x)");
}

#[test]
fn template_functions_can_be_owned() {
    let cfg = Config {
        template_functions: vec!["slot".into()],
        ..Config::default()
    };
    let doc = Document::open("#slot(\"abstract\")[Text here]", cfg);
    assert_eq!(doc.blocks()[0].kind, BlockKind::Paragraph);
    assert!(doc.blocks()[0].locked.is_empty());
    let doc = open("#slot(\"abstract\")[Text here]");
    assert_eq!(doc.blocks()[0].kind, BlockKind::Locked);
}

#[test]
fn code_lines_are_locked_blocks() {
    let doc = open("#import \"x.typ\": *\n#set page(margin: 1cm)\n\nBody");
    let kinds: Vec<_> = doc.blocks().iter().map(|b| b.kind.clone()).collect();
    assert_eq!(kinds.first(), Some(&BlockKind::Locked));
    assert_eq!(kinds.last(), Some(&BlockKind::Paragraph));
}

#[test]
fn names_the_document_defines_are_owned() {
    let src = "#let note(body) = block(body)\n#let pmg = [pymatgen]\n\nUse #pmg here. #note[Some *text*.]";
    let doc = open(src);
    let last = doc.blocks().last().unwrap();
    assert_eq!(last.kind, BlockKind::Paragraph);
    assert!(last.locked.is_empty(), "{:?}", last.locked);
    let off = Config {
        infer_local: false,
        ..Config::default()
    };
    let doc = Document::open(src, off);
    assert_eq!(doc.blocks().last().unwrap().locked.len(), 2);
}

#[test]
fn names_imported_from_local_files_are_owned_but_not_from_packages() {
    let local = "#import \"lib.typ\": theorem, proof as pf\n\n#theorem[A] #pf[B]";
    let b = open(local).blocks().last().unwrap().clone();
    assert!(b.locked.is_empty());
    let pkg = "#import \"@preview/thm:1.0.0\": theorem\n\n#theorem[A]";
    let doc = open(pkg);
    assert_eq!(doc.blocks().last().unwrap().kind, BlockKind::Locked);
}

#[test]
fn declarations_come_from_quoin_toml_or_typst_toml() {
    let mut cfg = Config::default();
    cfg.add_declarations("[editor]\nfunctions = [\"definition\"]\nvalues = [\"pmg\"]\n")
        .unwrap();
    cfg.add_declarations("[package]\nname = \"x\"\n[tool.quoin]\nfunctions = [\"theorem\"]\n")
        .unwrap();
    assert_eq!(cfg.template_functions, ["definition", "pmg", "theorem"]);
    let doc = Document::open("#definition[A] #theorem[B] #pmg", cfg.clone());
    assert!(doc.blocks()[0].locked.is_empty());
    assert!(
        cfg.add_declarations("[editor]\nfunctions = \"definition\"\n")
            .is_err()
    );
    assert!(cfg.add_declarations("not toml [").is_err());
}

#[test]
fn names_from_a_wildcard_import_come_from_the_module() {
    let chapter = "#import \"../template.typ\": *\n\n#definition[A term] is defined.";
    assert_eq!(open(chapter).blocks().last().unwrap().locked.len(), 1);
    let mut cfg = Config::default();
    cfg.add_module_names("#let definition(body) = block(body)\n#let theorem(body) = body");
    let doc = Document::open(chapter, cfg);
    let last = doc.blocks().last().unwrap();
    assert_eq!(last.kind, BlockKind::Paragraph);
    assert!(last.locked.is_empty());
}

#[test]
fn a_figure_keeps_its_caption_editable_around_a_locked_drawing() {
    let src = "#figure(rect(width: 4cm, stroke: 0.4pt + red), caption: [A *box*.]) <fig>";
    let doc = open(src);
    let b = &doc.blocks()[0];
    assert_eq!(b.kind, BlockKind::Paragraph);
    assert_eq!(b.locked.len(), 1);
    assert_eq!(
        &src[b.locked[0].clone()],
        "rect(width: 4cm, stroke: 0.4pt + red)"
    );
    let in_caption = src.find("A *box*").unwrap() + 1;
    let mut edited = doc.clone();
    let p = edited.insert_text(in_caption, " red").unwrap();
    edited.apply(&p).unwrap();
    assert!(edited.source().contains("[A red *box*.]"));
    let in_rect = src.find("4cm").unwrap();
    assert_eq!(doc.insert_text(in_rect, "x"), Err(EditError::Locked));
}

#[test]
fn table_cells_are_editable() {
    let src =
        "#table(columns: (1fr, 2fr), [Name], [Value], table.cell(colspan: 2)[Total #mystery()])";
    let doc = open(src);
    let b = &doc.blocks()[0];
    assert_eq!(b.kind, BlockKind::Paragraph);
    assert_eq!(b.locked.len(), 1);
    assert_eq!(&src[b.locked[0].clone()], "#mystery()");
    let mut d = doc.clone();
    let p = d.insert_text(src.find("Value").unwrap(), "Net ").unwrap();
    d.apply(&p).unwrap();
    assert!(d.source().contains("[Net Value]"));
}

#[test]
fn simple_layout_calls_keep_their_prose_editable() {
    let src =
        "#block(fill: luma(240), inset: 8pt)[Boxed *text*] #grid(columns: 2, [Left], [Right])";
    let doc = open(src);
    assert_eq!(doc.blocks().len(), 1);
    assert!(
        doc.blocks()[0].locked.is_empty(),
        "{:?}",
        doc.blocks()[0].locked
    );
}

#[test]
fn enter_splits_paragraphs_and_list_items() {
    let mut doc = open("One two three");
    let p = doc.split_block(4).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "One\n\ntwo three");
    let mut doc = open("- first second");
    let p = doc.split_block(8).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "- first\n- second");
    let kinds: Vec<_> = doc
        .blocks()
        .iter()
        .map(|b| b.kind.clone())
        .filter(|k| *k != BlockKind::Break)
        .collect();
    assert_eq!(kinds, [BlockKind::ListItem, BlockKind::ListItem]);
}

#[test]
fn delete_at_the_end_joins_paragraphs() {
    let mut doc = open("First.\n\nSecond.");
    let p = doc.join_with_next(0).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "First. Second.");
}

#[test]
fn delete_takes_in_a_heading_an_item_or_a_quotation() {
    for (source, made) in [
        ("First.\n\n= Heading\n", "First. Heading\n"),
        ("First.\n\n- one\n- two\n", "First. one\n- two\n"),
        ("First.\n\n Two.\n", "First. Two.\n"),
        ("First.\n\n-\tone two\n", "First. one two\n"),
        ("First.\n\n1.\tone two\n", "First. one two\n"),
        ("First.\n\n=\tTitle words\n", "First. Title words\n"),
        ("= Title\n\nTwo\nlines\n", "= Title Two lines\n"),
        ("One\n\n#quote(block: true)[Two.]\n", "One Two.\n"),
        ("One\n\n#align(center)[ Two. ]\n", "One Two.\n"),
        (
            "#quote(block: true)[One.]\n\nTwo\n",
            "#quote(block: true)[One. Two]\n",
        ),
        (
            "#quote(block: true)[One.]\n\n#align(right)[Two]\n",
            "#quote(block: true)[One. Two]\n",
        ),
        (
            "#quote(block: true)[One.] <said>\n\nTwo\n",
            "#quote(block: true)[One. Two] <said>\n",
        ),
        // The paragraph goes on after this one.
        (
            "#quote(block: true)[One.]\nmore\n\nTwo\n",
            "#quote(block: true)[One.]\nmore Two\n",
        ),
    ] {
        let mut doc = open(source);
        doc.apply(&doc.join_with_next(0).unwrap()).unwrap();
        assert_eq!(doc.source(), made);
    }
    for source in [
        // Whose words they are would be lost.
        "One\n\n#quote(block: true, attribution: [Ann])[Two.]\n",
        // What comes after them would be, too.
        "One\n\n#quote(block: true)[Two.]\nMore text.\n",
        "One\n\n#quote(block: true)[Two.] <said>\n",
        "One\n\n#figure(image(\"a.png\"))\n",
        "One\n",
    ] {
        let doc = open(source);
        assert_eq!(doc.join_with_next(0), Err(EditError::NoNeighbour));
    }
}

/// `source` with `[[` and `]]` around the words to delete, and what is left.
#[track_caller]
fn deleted(source: &str, left: &str) {
    let from = source.find("[[").unwrap();
    let to = source.find("]]").unwrap() - 2;
    let mut doc = open(&source.replacen("[[", "", 1).replacen("]]", "", 1));
    let patch = doc.delete_range(from..to).unwrap();
    doc.apply(&patch).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(doc.source(), left);
}

#[test]
fn what_a_selection_cuts_through_keeps_the_rest_of_its_words() {
    deleted("One [[two *bo]]ld* x\n", "One *ld* x\n");
    deleted("*bo[[ld* two]] x\n", "*bo* x\n");
    deleted(
        "One [[two\n\n#quote(block: true)[Said]] by.]\n",
        "One \n\n#quote(block: true)[ by.]\n",
    );
    deleted(
        "#quote(block: true)[Said[[ by.]\n\n]]Last\n",
        "#quote(block: true)[Said]\n\nLast\n",
    );
    deleted(
        "= A[[\n\n#quote(block: true)[One]] two]\n",
        "= A\n\n#quote(block: true)[ two]\n",
    );
    deleted(
        "#table(columns: 2, [A[[b], [c]]d])\n",
        "#table(columns: 2, [A], [d])\n",
    );
    // Else the brackets would be the call's.
    deleted("#sub[a][[ b]][c]\n", "#sub[a];[c]\n");
    // Centred words that lose all they hold go too.
    deleted("One[[\n\n#align(center)[Two]]]\n", "One\n");
}

#[test]
fn a_selection_that_starts_at_a_bare_heading_goes() {
    deleted("a\n\n=[[\n\n- x]]\n", "a\n\n\n");
    deleted("a\n\n=[[\n\n\\*]]b\n", "a\n\nb\n");
}

#[test]
fn signs_beside_an_edit_are_written_as_calls() {
    let doc = open("a *b* [1] _c_\n");
    let made = |range| {
        let mut doc = open(doc.source());
        doc.apply(&doc.signs_apart(range).unwrap().0).unwrap();
        doc.source().to_string()
    };
    assert_eq!(made(1..2), "a #strong[b] [1] _c_\n");
    assert_eq!(made(12..12), "a *b* [1] #emph[c]\n");
    // Only a bracket that loses the other one.
    assert_eq!(made(6..7), "a *b* \\[1\\] _c_\n");
    assert_eq!(doc.signs_apart(6..9), None);
}

#[test]
fn a_new_file_takes_words() {
    for source in ["", " ", "\n"] {
        let mut doc = open(source);
        doc.apply(&doc.insert_text(0, "One").unwrap()).unwrap();
        assert_eq!(doc.source().trim(), "One", "{source:?}");
    }
}

#[test]
fn typing_over_the_first_word_stays_in_its_paragraph() {
    for (source, at) in [
        ("First.\n\nOne two.\n", 8),
        ("One two.\n", 0),
        ("- One two\n", 2),
    ] {
        let mut doc = open(source);
        doc.apply(&doc.delete_range(at..at + 3).unwrap()).unwrap();
        doc.apply(&doc.insert_text(at, "Three").unwrap()).unwrap();
        assert_eq!(doc.source(), source.replacen("One", "Three", 1));
    }
}

#[test]
fn a_paragraph_after_a_list_does_not_start_with_a_space() {
    // Typst would take it into the item.
    let mut doc = open("- a\n\nOne two.\n");
    let patch = doc.apart_from_item(doc.delete_range(5..8).unwrap());
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- a\n\ntwo.\n");
    let patch = doc.apart_from_item(doc.insert_text(5, " ").unwrap());
    assert!(patch.text.is_empty() && patch.range.is_empty());
}

#[test]
fn typed_words_stay_apart_from_the_signs_before_them() {
    for (source, at, text, made) in [
        ("= A\n\n=\n", 6, "x", "= A\n\n= x\n"),
        // The space typed after a number is the one it needs.
        ("A\n\n1.\n", 5, " ", "A\n\n1. \n"),
        ("a \\\nb\n", 3, "x", "a \\ x\nb\n"),
        (
            "#quote(block: true)[ ]\n",
            21,
            "1. ",
            "#quote(block: true)[ 1\\. ]\n",
        ),
    ] {
        let mut doc = open(source);
        doc.apply(&doc.insert_text(at, text).unwrap()).unwrap();
        assert_eq!(doc.source(), made);
    }
}

#[test]
fn items_apart_from_each_other_are_lines_of_their_own() {
    let doc = open("- One\n\n  - In\n\n  - In too\n- \n\n  - Under none\n");
    let items: Vec<usize> = doc
        .blocks()
        .iter()
        .filter(|b| b.kind == BlockKind::ListItem)
        .map(|b| b.depth)
        .collect();
    assert_eq!(items, [0, 1, 1, 0, 1]);
}

#[test]
fn paragraphs_pasted_into_bold_words_are_bold_each() {
    for (pasted, made) in [
        ("x\n\ny", "a *bo x*\n\n*yld* c\n"),
        ("- x\n- y", "a *bo*\n\n- x\n- y\n\n*ld* c\n"),
    ] {
        let mut doc = open("a *bo ld* c\n");
        let at = if pasted.starts_with('-') { 5 } else { 6 };
        doc.apply(&doc.paste_text(at, pasted).unwrap()).unwrap();
        assert_eq!(doc.source(), made);
    }
}

#[test]
fn backspace_after_a_heading_or_item_joins_a_one_line_paragraph() {
    for (text, joined) in [
        ("= Title\n\nStart here.\n", "= Title Start here.\n"),
        ("- Item\n\nMore.", "- Item More."),
        ("+ Step\nNext.", "+ Step Next."),
    ] {
        let mut doc = open(text);
        doc.apply(&doc.join_with_next(0).unwrap()).unwrap();
        assert_eq!(doc.source(), joined);
    }
    // Two lines go on the heading's one.
    let mut doc = open("= Title\n\nTwo\nlines.");
    doc.apply(&doc.join_with_next(0).unwrap()).unwrap();
    assert_eq!(doc.source(), "= Title Two lines.");
}

#[test]
fn block_kinds_change_by_their_markers() {
    let mut doc = open("Title");
    doc.apply(&doc.set_block_kind(0, BlockKind::Heading(2)).unwrap())
        .unwrap();
    assert_eq!(doc.source(), "== Title");
    doc.apply(&doc.set_block_kind(0, BlockKind::ListItem).unwrap())
        .unwrap();
    assert_eq!(doc.source(), "- Title");
    doc.apply(&doc.set_block_kind(0, BlockKind::Paragraph).unwrap())
        .unwrap();
    assert_eq!(doc.source(), "Title");
    assert_eq!(doc.blocks()[0].kind, BlockKind::Paragraph);
}

#[test]
fn words_over_several_lines_change_kind_on_one() {
    let heading = BlockKind::Heading(1);
    for (source, kind, made) in [
        ("Two\nlines\n", heading.clone(), "= Two lines\n"),
        (
            "See #link(\"a\")[b\nc] and\nso on.\n",
            heading.clone(),
            "= See #link(\"a\")[b\nc] and so on.\n",
        ),
        ("- a\n  b\n  - c\n", heading.clone(), "= a b\n  - c\n"),
        // One kind of item is written over as many lines as another.
        (
            "- a\n  b\n\n  c\n",
            BlockKind::EnumItem,
            "+ a\n  b\n\n  c\n",
        ),
    ] {
        let mut doc = open(source);
        doc.apply(&doc.set_block_kind(0, kind).unwrap()).unwrap();
        assert_eq!(doc.source(), made);
    }
    for source in ["#figure(\n[x])\n", "a $\nb$\n"] {
        let doc = open(source);
        let made = doc.set_block_kind(0, heading.clone());
        assert_eq!(made, Err(EditError::MultiLine), "{source:?}");
    }
}

#[test]
fn an_item_that_holds_a_list_does_not_become_one_line() {
    let doc = open("- Two\n  - Three\n\n  More of three.\n");
    for kind in [BlockKind::Heading(1), BlockKind::Paragraph] {
        assert_eq!(doc.set_block_kind(0, kind), Err(EditError::MultiLine));
    }
}

#[test]
fn a_nested_item_leaves_its_list_as_a_heading() {
    let mut doc = open("- Two\n  - Three\n  - Four\n");
    let made = doc.set_block_kind(2, BlockKind::Heading(3)).unwrap();
    doc.apply(&made).unwrap();
    assert_eq!(doc.source(), "- Two\n=== Three\n  - Four\n");
}

#[test]
fn removing_a_marker_keeps_marker_like_text_as_text() {
    let mut doc = open("- - not a list");
    doc.apply(&doc.set_block_kind(0, BlockKind::Paragraph).unwrap())
        .unwrap();
    assert_eq!(doc.blocks()[0].kind, BlockKind::Paragraph);
    assert_eq!(doc.plain_text(0..doc.source().len()), "- not a list");
}

#[test]
fn every_patch_comes_with_its_undo() {
    let src = "Some text here\n\n== Head";
    let mut doc = open(src);
    let edits = [doc.insert_text(4, " more").unwrap()];
    for p in edits {
        let undo = doc.apply(&p).unwrap();
        assert_ne!(doc.source(), src);
        doc.apply(&undo).unwrap();
        assert_eq!(doc.source(), src);
    }
    let undo = doc.apply(&doc.make_emph(5..9).unwrap()).unwrap();
    assert_eq!(doc.source(), "Some _text_ here\n\n== Head");
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), src);
    let h = doc
        .blocks()
        .iter()
        .position(|b| b.kind == BlockKind::Heading(2))
        .unwrap();
    let undo = doc.apply(&doc.set_heading_level(h, 1).unwrap()).unwrap();
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), src);
}

#[test]
fn maths_is_replaced_whole_and_checked() {
    let mut doc = open("Area is $pi r^2$ here.\n");
    let at = doc.source().find('$').unwrap();
    let range = at..at + "$pi r^2$".len();
    let patch = doc
        .replace_math(range.clone(), "$pi r^2 / 2$", None)
        .unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "Area is $pi r^2 / 2$ here.\n");

    let range = at..at + "$pi r^2 / 2$".len();
    assert_eq!(
        doc.replace_math(range.clone(), "pi", None).unwrap_err(),
        EditError::WrongKind
    );
    // Maths that does not parse is refused when applied.
    let bad = doc.replace_math(range.clone(), "$frac(1$", None).unwrap();
    assert!(doc.apply(&bad).is_err());
    assert_eq!(doc.source(), "Area is $pi r^2 / 2$ here.\n");
    // Not maths at all.
    assert!(doc.replace_math(0..4, "$x$", None).is_err());
}

#[test]
fn named_arguments_are_set_added_and_kept_safe() {
    let src = "See #figure(image(\"a.png\"), placement: top)[A cat] now.\n";
    let mut doc = open(src);
    let at = doc.source().find("#figure").unwrap();
    let end = doc.source().find(" now").unwrap();
    let patch = doc.set_named_arg(at..end, "placement", "bottom").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "See #figure(image(\"a.png\"), placement: bottom)[A cat] now.\n"
    );

    let end = doc.source().find(" now").unwrap();
    let patch = doc.set_named_arg(at..end, "gap", "1em").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "See #figure(image(\"a.png\"), placement: bottom, gap: 1em)[A cat] now.\n"
    );

    // Code is refused as a value.
    let end = doc.source().find(" now").unwrap();
    assert_eq!(
        doc.set_named_arg(at..end, "gap", "calc.pow(2, 3) * 1em")
            .unwrap_err(),
        EditError::Locked
    );

    // A call with only content gets parentheses.
    let mut doc = open("#align[Middle]\n");
    let patch = doc.set_named_arg(0..14, "alignment", "center").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "#align(alignment: center)[Middle]\n");

    // Empty parentheses get no comma.
    let mut doc = open("#outline()\n");
    let patch = doc.set_named_arg(0..10, "depth", "2").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "#outline(depth: 2)\n");
}

#[test]
fn typing_and_deleting_keep_the_tree_in_step_with_the_text() {
    let start = "= Title\n\nA paragraph with *bold* and $x$ in it.\n\n- one\n- two\n\n#figure(image(\"a.png\"))[Cap]\n";
    let mut doc = open(start);
    let mut at = doc.source().find(" in it").unwrap();
    let mut undos = Vec::new();
    for ch in "hello *world* [x] #y $z".chars() {
        let patch = doc.insert_text(at, &ch.to_string()).unwrap();
        at += patch.text.len();
        undos.push(doc.apply(&patch).unwrap());
        let fresh = open(doc.source());
        assert_eq!(doc.view(), fresh.view(), "after typing {ch:?}");
    }
    let typed = doc.source().to_string();
    // Backspace, one typed character (with its escape) at a time.
    while let Some(undo) = undos.pop() {
        doc.apply(&undo).unwrap();
        assert_eq!(doc.view(), open(doc.source()).view());
    }
    assert_eq!(doc.source(), start);
    assert_ne!(typed, start);
}

#[test]
fn pasted_text_becomes_paragraphs_or_items() {
    let mut doc = open("Start here.\n");
    let at = doc.source().find(" here").unwrap();
    let pasted = " and on for a while\r\nwith *care*\r\n\r\n= not a heading\r\n\r\n1. not a number";
    let p = doc.paste_text(at, pasted).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.error_count(), 0);
    let paras: Vec<_> = doc
        .blocks()
        .iter()
        .filter(|b| b.kind == BlockKind::Paragraph)
        .map(|b| doc.plain_text(b.range.clone()).trim_end().to_string())
        .collect();
    assert_eq!(
        paras,
        vec![
            "Start and on for a while with *care*",
            "= not a heading",
            "1. not a number here."
        ]
    );

    let mut doc = open("- one\n  - two\n");
    let at = doc.source().find("two").unwrap() + 3;
    let p = doc.paste_text(at, "\n\nthree\n\nfour").unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "- one\n  - two\n  - three\n  - four\n");

    // Lines with no blank line between them keep apart (#115).
    let doc = open("AB");
    assert_eq!(doc.paste_text(1, "x\ny").unwrap().text, "\n\nx\n\ny\n\n");
}

#[test]
fn pasted_plain_text_keeps_its_lists_and_the_lines_that_were_meant() {
    let pasted = |text: &str| {
        let mut doc = open("Before\n");
        let p = doc.paste_text(6, text).unwrap();
        doc.apply(&p).unwrap();
        doc.source().to_string()
    };
    let mail = "Dear Ann,\n\nPlease bring:\n- tea, and enough of it for everyone who said they\n  would come\n- cake\n\nJo Smith\n12 High Street\nHull\n\nI look forward to seeing you there, and please say if you\nneed a lift from the station, or if you would like to\n- well, stay.\n";
    assert_eq!(
        pasted(mail),
        "Before\n\nDear Ann,\n\nPlease bring:\n\n- tea, and enough of it for everyone who said they would come\n- cake\n\nJo Smith \\ 12 High Street \\ Hull\n\nI look forward to seeing you there, and please say if you need a lift from the station, or if you would like to\n\n- well, stay.\n"
    );
    // Word copies each paragraph as one line, however long (issue #555).
    let long = "This is a paragraph that somebody wrote in Word, where nothing breaks its lines, so that it goes on for a good deal longer than anybody would wrap one by hand.";
    assert_eq!(
        pasted(&format!(
            "The harbour\r\n{long}\r\n{long}\r\n\r\nA short one\r\nand another"
        )),
        format!("Before\n\nThe harbour\n\n{long}\n\n{long}\n\nA short one\n\nand another\n")
    );
    // A web address too long for the lines it was wrapped with.
    assert_eq!(
        pasted(
            "All the times and the way to the hall are here, on\nexample.org.about-the-hall-and-how-to-get-to-it-by-train\nand on the door.\n\nJo"
        ),
        "BeforeAll the times and the way to the hall are here, on example.org.about\\-the\\-hall\\-and\\-how\\-to\\-get\\-to\\-it\\-by\\-train and on the door.\n\nJo\n"
    );
    // A list under words that fill their line, or end with a colon.
    assert_eq!(
        pasted(
            "Please bring these things with you on the day\n- tea\n- cake\n\nAnd what we talked about the last time you came:\n- fish\n\nJo"
        ),
        "Before\n\nPlease bring these things with you on the day\n\n- tea\n- cake\n\nAnd what we talked about the last time you came:\n\n- fish\n\nJo\n"
    );
    // A greeting over words that were wrapped.
    assert_eq!(
        pasted(
            "Dear Ann,\nI look forward to seeing you there, and please say if\nyou need a lift from the station, or if you would like\nto stay.\n\nJo"
        ),
        "Before\n\nDear Ann, \\ I look forward to seeing you there, and please say if you need a lift from the station, or if you would like to stay.\n\nJo\n"
    );
    // Numbers that carry on after some words, and ones that skip.
    assert_eq!(
        pasted("1. A\n2. B\n\nA note.\n\n3. C\n4. D\n7. E"),
        "Before\n\n+ A\n+ B\n\nA note.\n\n3. C\n+ D\n7. E\n"
    );
    // Marks with tabs round them, as a word processor copies them.
    assert_eq!(
        pasted("Please bring:\n\n•\tTea\n•\tCake\n\n1.\tPay\n2.\tGo\n\n\t- Rest\n\t- Sleep"),
        "Before\n\nPlease bring:\n\n- Tea\n- Cake\n\n+ Pay\n+ Go\n\n- Rest\n- Sleep\n"
    );
    // Rows with tabs, and a line of words after a list.
    assert_eq!(
        pasted(
            "Costs of the whole day, in pounds, for both of us\n\nTea\t2\nCake\t3\n\n1. Pay\n2. Go\nThen rest"
        ),
        "Before\n\nCosts of the whole day, in pounds, for both of us\n\n#table(\n  columns: 2,\n  [Tea], [2],\n  [Cake], [3],\n)\n\n+ Pay\n+ Go\n\nThen rest\n"
    );
}

#[test]
fn an_address_as_it_is_typed_becomes_a_bare_link() {
    let url = "https://a-b.org/c_d?e=1";
    let mut doc = open("See \n");
    let typed = doc.insert_text(4, url).unwrap();
    doc.apply(&typed).unwrap();
    let p = doc.make_link(4..4 + typed.text.len(), url).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), format!("See #link(\"{url}\")\n"));
}

#[test]
fn links_footnotes_and_references() {
    let mut doc = open("See the site for more.\n\n#figure([x], caption: [A])<fig:a>\n");
    let at = doc.source().find("the site").unwrap();
    let p = doc
        .make_link(at..at + 8, "https://example.com/a\"b")
        .unwrap();
    doc.apply(&p).unwrap();
    assert!(
        doc.source()
            .starts_with("See #link(\"https://example.com/a\\\"b\")[the site] for")
    );
    assert_eq!(
        doc.make_link(0..3, "javascript:alert(1)").unwrap_err(),
        EditError::WrongKind
    );

    let at = doc.source().find(" for more").unwrap();
    let p = doc
        .insert_footnote(at, "A note with *stars* and [brackets]")
        .unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.error_count(), 0);
    let fstart = doc.source().find("#footnote[").unwrap() + "#footnote[".len();
    let fend = doc.source()[fstart..].find("] for").unwrap() + fstart;
    assert_eq!(
        doc.plain_text(fstart..fend),
        "A note with *stars* and [brackets]"
    );

    assert_eq!(doc.labels(), vec!["fig:a"]);
    let at = doc.source().find(" for more").unwrap();
    let p = doc.insert_reference(at, "fig:a", "").unwrap();
    assert_eq!(p.text, " @fig:a");
    doc.clone().apply(&p).unwrap();
    let at = doc.source().find("more.").unwrap();
    let p = doc.insert_reference(at, "fig:a", "").unwrap();
    assert_eq!(p.text, "@fig:a ");
    let p = doc.insert_reference(at + 2, "fig:a", "").unwrap();
    assert_eq!(p.text, "#ref(<fig:a>)");
    let at = doc.source().find(" more.").unwrap() + 1;
    let mut with_space = doc.clone();
    let p = with_space.insert_text(at, " ").unwrap();
    with_space.apply(&p).unwrap();
    let p = with_space.insert_reference(at, "fig:a", "").unwrap();
    assert_eq!(p.text, "@fig:a");
    with_space.apply(&p).unwrap();
    assert_eq!(with_space.error_count(), 0);
    assert!(doc.insert_reference(0, "bad label", "").is_err());
}

/// A call the view shows by its name opens in the drawer too, whole.
#[test]
fn a_call_among_the_words_changes_in_the_drawer() {
    let src = "Left #h(1em) right, #v(2em, weak: true) and *#h(3em)* done.\n";
    let mut doc = Document::open(src, Config::default());
    let call = |s: &str| src.find(s).unwrap()..src.find(s).unwrap() + s.len();
    for part in ["h(1em)", "1em", "#h(1em", "#h(1em) ", " right", "*#h(3em)*"] {
        assert_eq!(
            doc.replace_locked(call(part), "x"),
            Err(EditError::WrongKind),
            "{part}"
        );
    }
    for whole in ["#h(3em)", "#v(2em, weak: true)", "#h(1em)"] {
        let p = doc.replace_locked(call(whole), "#h(9mm)").unwrap();
        doc.apply_locked(&p).unwrap();
    }
    assert_eq!(
        doc.source(),
        "Left #h(9mm) right, #h(9mm) and *#h(9mm)* done.\n"
    );
}

/// Issue #15: the locked-block drawer changes locked Typst on purpose, one
/// piece at a time, and its undo goes back the same way.
#[test]
fn locked_pieces_change_only_whole_and_only_in_the_drawer() {
    let src = "#set page(margin: 1cm)\n\nSee #mystery(1) here.\n";
    let mut doc = Document::open(src, Config::default());
    let block = 0..src.find('\n').unwrap();
    let chip = src.find("#mystery").unwrap()..src.find(" here").unwrap();

    // Ordinary edits refuse to change locked source.
    let p = doc.insert_text(chip.start + 3, "x");
    assert!(p.is_err() || doc.clone().apply(&p.unwrap()).is_err());
    // The drawer's edit needs the exact piece.
    assert_eq!(
        doc.replace_locked(chip.start..chip.end - 1, "x"),
        Err(EditError::WrongKind)
    );

    let p = doc.replace_locked(block, "#set page(margin: 2cm)").unwrap();
    let undo = doc.apply_locked(&p).unwrap();
    assert!(doc.source().starts_with("#set page(margin: 2cm)\n"));
    let p = doc.replace_locked(chip.clone(), "#mystery(2)").unwrap();
    let undo2 = doc.apply_locked(&p).unwrap();
    assert!(doc.source().contains("See #mystery(2) here."));

    // Broken Typst is refused and leaves the document alone.
    let p = doc.replace_locked(chip.clone(), "#mystery(").unwrap();
    assert_eq!(doc.apply_locked(&p), Err(EditError::BreaksSyntax));

    doc.apply_locked(&undo2).unwrap();
    doc.apply_locked(&undo).unwrap();
    assert_eq!(doc.source(), src);
}

#[test]
fn source_is_coloured_by_kind() {
    let src = "= Title\n#set text(size: 11pt) // note\n";
    let tokens = quoin_source::highlight(src);
    let class_of = |piece: &str| {
        let at = src.find(piece).unwrap();
        tokens
            .iter()
            .find(|t| t.range.start <= at && at < t.range.end)
            .map(|t| t.class)
    };
    assert_eq!(class_of("Title"), Some("typ-heading"));
    assert_eq!(class_of("set"), Some("typ-key"));
    assert_eq!(class_of("text"), Some("typ-func"));
    assert_eq!(class_of("11pt"), Some("typ-num"));
    assert_eq!(class_of("// note"), Some("typ-comment"));
    assert!(
        tokens
            .windows(2)
            .all(|w| w[0].range.end <= w[1].range.start)
    );
}

#[test]
fn a_word_is_replaced_in_one_edit() {
    let mut doc = open("A mispelt word and *bold*.\n");
    let at = doc.source().find("mispelt").unwrap();
    let patch = doc.replace_text(at..at + 7, "misspelt").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "A misspelt word and *bold*.\n");
    // Markup is never part of a word to replace: only its letters go.
    let star = doc.source().find('*').unwrap();
    let patch = doc.replace_text(star..star + 5, "x").unwrap();
    assert_eq!(
        (patch.range, patch.text.as_str()),
        (star + 1..star + 5, "x")
    );
    // The replacement is escaped like typed text.
    let at = doc.source().find("word").unwrap();
    let patch = doc.replace_text(at..at + 4, "#word").unwrap();
    assert_eq!(patch.text, "\\#word");
}

#[test]
fn maths_is_inserted_whole_and_must_parse() {
    let mut doc = open("Area is .\n");
    let at = doc.source().find('.').unwrap();
    let patch = doc.insert_math(at, "$pi r^2$", "").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "Area is $pi r^2$.\n");
    assert_eq!(doc.insert_math(at, "pi", ""), Err(EditError::WrongKind));
    let broken = doc.insert_math(0, "$frac($", "").unwrap();
    assert_eq!(doc.apply(&broken), Err(EditError::BreaksSyntax));
}

#[test]
fn a_selection_over_several_blocks_deletes_and_joins() {
    // #114: select from the middle of one paragraph to the middle of the next.
    let text = "= Title\n\nAlpha one.\n\nBravo two.\n";
    let mut doc = open(text);
    let from = text.find("one").unwrap();
    let to = text.find("two").unwrap();
    doc.apply(&doc.delete_range(from..to).unwrap()).unwrap();
    assert_eq!(doc.source(), "= Title\n\nAlpha two.\n");

    // Select all and Delete keeps the settings, drops the writing.
    let text = "#set page(paper: \"a4\")\n#set text(lang: \"en\")\n\n= Title\n\nAlpha #mystery[one].\n\n#outline()\n\n- Item\n";
    let mut doc = open(text);
    let p = doc.delete_range(0..text.len()).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(
        doc.source(),
        "#set page(paper: \"a4\")\n\n#set text(lang: \"en\")\n\n\n"
    );
    assert!(doc.blocks().iter().all(|b| b.kind != BlockKind::Paragraph));

    // From the title to the end, as the editor sends after select all.
    let mut doc = open(text);
    let from = text.find("= Title").unwrap();
    doc.apply(&doc.delete_range(from..text.len()).unwrap())
        .unwrap();
    // A blank line is left to type on.
    assert_eq!(doc.source(), format!("{}\n", &text[..from]));

    // Partway into a locked call is refused.
    let doc = open(text);
    let mid = text.find("mystery[").unwrap() + 2;
    assert_eq!(
        doc.delete_range(text.find("Title").unwrap()..mid),
        Err(EditError::Locked)
    );
}

#[test]
fn pasted_lines_keep_apart_as_lists_tables_and_paragraphs() {
    // #115, pasted into the blank line Return leaves at the end.
    let text = "= Title\n\nAlpha one.\n\n\n";
    let at = text.len() - 1;
    let cases = [
        ("- one\n- two\n", "- one\n- two"),
        ("1. first\n2) second", "+ first\n+ second"),
        ("Line one\nLine two", "Line one\n\nLine two"),
        (
            "Name\tAge\nAnn\t31\nBob\t40",
            "#table(\n  columns: 2,\n  [Name], [Age],\n  [Ann], [31],\n  [Bob], [40],\n)",
        ),
        ("Intro:\n- a *b*\n- c", "Intro:\n\n- a \\*b\\*\n- c"),
    ];
    for (pasted, expect) in cases {
        let mut doc = open(text);
        doc.apply(&doc.paste_text(at, pasted).unwrap()).unwrap();
        assert_eq!(
            doc.source(),
            format!("= Title\n\nAlpha one.\n\n{expect}\n"),
            "{pasted:?}"
        );
    }
    // In the middle of a paragraph the list splits it.
    let mut doc = open("Alpha one.");
    let p = doc.paste_text(5, "- x\n- y").unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "Alpha\n\n- x\n- y\n\none.");
    // Prose with blank lines still reads single breaks as wrapping.
    let mut doc = open("Alpha.");
    doc.apply(&doc.paste_text(6, " A wrapped\nline.\n\nNext.").unwrap())
        .unwrap();
    assert_eq!(doc.source(), "Alpha. A wrapped line.\n\nNext.");
}

#[test]
fn pasted_verses_keep_their_lines() {
    // #503. The lines are all about as long, as if they had been wrapped.
    let pasted = |text: &str| {
        let mut doc = open("Sing:\n\n\n");
        doc.apply(&doc.paste_text(7, text).unwrap()).unwrap();
        let (_, made) = doc.source().split_once("Sing:\n\n").unwrap();
        made.trim_end().to_string()
    };
    let first = [
        "In the bleak midwinter, frosty wind made moan,",
        "Earth stood hard as iron, water like a stone;",
        "Snow had fallen, snow on snow, snow on snow,",
        "In the bleak midwinter, long ago.",
    ];
    let second = [
        "2. Our God, heaven cannot hold him, nor earth sustain;",
        "Heaven and earth shall flee away when he comes to reign.",
    ];
    let (one, two) = (first.join(" \\ "), second.join(" \\ "));
    let two = two.replace("2.", "2\\.");
    let both = format!("{}\n\n{}\n", first.join("\n"), second.join("\n"));
    assert_eq!(pasted(&both), format!("{one}\n\n{two}"));
    assert_eq!(pasted(&first.join("\n")), one);

    // Numbered verses, with lines that no wrapping would leave so short.
    let away =
        "1. Away in a manger,\nno crib for a bed,\nthe little Lord Jesus\nlaid down his sweet head";
    let made = pasted(&format!("{away}.\n\n{away}."));
    assert_eq!(made.matches(" \\ ").count(), 6, "{made}");
    assert!(made.starts_with("1\\. Away"), "{made}");

    // Prose that was wrapped, with a name at the start of a line.
    let prose = "The tide turned at four and the boats went out past the point to\n\
        Anglesey, where the wind was, and nobody on the quay said anything of\n\
        it. The harbour master wrote it in the book, as they always did, and\n\
        went home.\n\nNext day was worse.";
    assert!(!pasted(prose).contains('\\'), "{}", pasted(prose));
    // A number over words that were wrapped is no verse.
    let heading = "1. Introduction\nThe tide turned at four and the boats went out\n\
        past the point, where the wind was.\n\nNext.";
    assert!(!pasted(heading).contains(" \\ "), "{}", pasted(heading));
}

#[test]
fn bold_and_italic_twice_turn_off_again() {
    // #119.
    for (src, word, once) in [
        ("One two three four.", "four", "One two three *four*."),
        ("One two fourth.", "four", "One two #strong[four]th."),
    ] {
        let mut doc = open(src);
        let at = doc.source().find(word).unwrap();
        doc.apply(&doc.make_strong(at..at + word.len()).unwrap())
            .unwrap();
        assert_eq!(doc.source(), once);
        let at = doc.source().find(word).unwrap();
        doc.apply(&doc.make_strong(at..at + word.len()).unwrap())
            .unwrap();
        assert_eq!(doc.source(), src);
    }
    // Bold inside italic stays italic.
    let mut doc = open("A _big *cat*_ here.");
    let at = doc.source().find("cat").unwrap();
    doc.apply(&doc.make_strong(at..at + 3).unwrap()).unwrap();
    assert_eq!(doc.source(), "A _big cat_ here.");
}

#[test]
fn enter_in_or_after_bold_text_splits_cleanly() {
    // #120.
    let cases = [
        ("One two *four*", "four", 4, "One two *four*\n\n\n"),
        (
            "One two *four* more",
            "four",
            2,
            "One two *fo*\n\n*ur* more",
        ),
        (
            "A *bold _and em_ text*.",
            "and",
            1,
            "A *bold _a_*\n\n*_nd em_ text*.",
        ),
        ("A #strong[big] one", "big", 3, "A #strong[big]\n\none"),
        ("A #emph[big one]", "big", 3, "A #emph[big]\n\n#emph[one]"),
        ("Go *now*", "now", 0, "Go\n\n*now*"),
    ];
    for (src, word, k, expect) in cases {
        let mut doc = open(src);
        let at = doc.source().find(word).unwrap() + k;
        doc.apply(&doc.split_block(at).unwrap()).unwrap();
        assert_eq!(doc.source(), expect, "{src}");
        assert_eq!(doc.error_count(), 0, "{src}");
    }
}

#[test]
fn enter_in_a_heading_leaves_its_words_a_heading() {
    for (source, then) in [
        (
            "One.\n\n== |The harbour\n\nTwo.",
            "One.\n\n\n\n== The harbour\n\nTwo.",
        ),
        ("== The |harbour\n\nTwo.", "== The\n\n== harbour\n\nTwo."),
        (
            "== The *old| port* <port>\n",
            "== The *old*\n\n== *port* <port>\n",
        ),
        ("== *|The harbour*\n", "\n\n== *The harbour*\n"),
        // At its end a paragraph comes next.
        ("== *The harbour|*\n\nTwo.", "== *The harbour*\n\n\n\nTwo."),
        ("== The harbour|\n\nTwo.", "== The harbour\n\n\n\nTwo."),
        ("== The harbour <port>|\n", "== The harbour <port>\n\n\n"),
    ] {
        let at = source.find('|').unwrap();
        let mut doc = open(&source.replace('|', ""));
        doc.apply(&doc.split_block(at).unwrap()).unwrap();
        assert_eq!(doc.source(), then);
    }
}

#[test]
fn lists_start_on_an_empty_line_and_end_on_an_empty_item() {
    // #122: the empty line Return leaves becomes an item or heading.
    let mut doc = open("Intro.\n\n\n");
    let at = "Intro.\n\n".len();
    doc.apply(&doc.start_block(at, BlockKind::ListItem).unwrap())
        .unwrap();
    assert_eq!(doc.source(), "Intro.\n\n- \n");
    let mut doc = open("Intro.\n\n\nMore.");
    doc.apply(&doc.start_block(at, BlockKind::Heading(2)).unwrap())
        .unwrap();
    assert_eq!(doc.source(), "Intro.\n\n== \n\nMore.");
    // Return on an empty item ends the list.
    let mut doc = open("- one\n- ");
    let at = doc.source().len();
    doc.apply(&doc.split_block(at).unwrap()).unwrap();
    assert_eq!(doc.source(), "- one\n\n\n");
    let mut doc = open("- one\n- \n- two");
    let at = "- one\n- ".len();
    doc.apply(&doc.split_block(at).unwrap()).unwrap();
    assert_eq!(doc.source(), "- one\n\n\n\n- two");
    for (source, then) in [
        ("- one\n- \n\nTwo", "- one\n\n\n\nTwo"),
        ("- one\n- \n", "- one\n\n\n"),
    ] {
        let mut doc = open(source);
        doc.apply(&doc.split_block(at).unwrap()).unwrap();
        assert_eq!(doc.source(), then);
    }
    // What a space after signs makes of them, at the start of a paragraph
    // (#122, #269) and within one.
    for (source, then) in [
        ("One.\n\n\\-", Some("One.\n\n- ")),
        ("One.\n\n\\*|Two", Some("One.\n\n- Two")),
        ("1\\.", Some("+ ")),
        ("3\\.|Two", Some("3. Two")),
        ("(a)", Some("+ ")),
        ("(b)", None),
        ("\\+", Some("+ ")),
        ("\\#|Ports\n\nTwo", Some("= Ports\n\nTwo")),
        ("\\#\\#", Some("== ")),
        ("Tea \\-\\-", Some("Tea \u{2013} ")),
        ("- Tea --", Some("- Tea \u{2013} ")),
        ("Tea.\\.\\.", Some("Tea\u{2026} ")),
        ("Tea...|cups", Some("Tea\u{2026} cups")),
        ("- 1\\/2|tsp", Some("- \u{bd} tsp")),
        ("Bake 1 1/2", Some("Bake 1 \u{bd} ")),
        ("Tea (3\\/4", Some("Tea (\u{be} ")),
        // Elsewhere they stay as they are.
        ("Tea 1/3", None),
        ("On 11/2", None),
        ("On 1/2/4", None),
        ("a1/2", None),
        ("Tea -", None),
        ("Tea--", None),
        ("Tea -\\-\\-", None),
        ("Tea.\\.\\.\\.", None),
        ("Tea..", None),
        ("1990\\.", None),
        ("Tea \\#", None),
        ("- \\#", None),
        ("\\#|Ports\nand ships", None),
        ("v1.", None),
    ] {
        let at = source.find('|').unwrap_or(source.len());
        let mut doc = open(&source.replace('|', ""));
        let made = doc.signs(at, " ").map(|patch| {
            doc.apply(&patch).unwrap();
            doc.source().to_string()
        });
        assert_eq!(made.as_deref(), then, "{source}");
    }
}

#[test]
fn two_hyphens_between_words_are_a_dash_once_the_next_word_starts() {
    for (source, typed, then) in [
        ("One\\-\\-", "t", Some("One\u{2014}t")),
        (
            "One (two)\\-\\-",
            "three is",
            Some("One (two)\u{2014}three is"),
        ),
        ("1990\\-\\-", "5", Some("1990\u{2013}5")),
        ("One \\-\\-", "help", None),
        // One that was there before, and an address.
        ("London--", "P", None),
        ("One https:\\/\\/a.org\\/b\\-\\-", "c", None),
        ("www.a\\-\\-", "c", None),
        ("One\\-\\-\\-", "two", None),
        ("One\\-", "two", None),
        ("One\\-\\-", "*", None),
    ] {
        let mut doc = open(source);
        let made = doc.signs(source.len(), typed).map(|patch| {
            doc.apply(&patch).unwrap();
            doc.source().to_string()
        });
        assert_eq!(made.as_deref(), then, "{source}");
    }
}

#[test]
fn a_year_at_the_start_of_a_line_is_not_a_list() {
    for (source, then) in [
        ("One.\n\n1990", "One.\n\n1990\\."),
        ("- 1990", "- 1990\\."),
        ("One.\n\n3", "One.\n\n3."),
        ("In 1990", "In 1990."),
        ("#quote(block: true)[1990]", "#quote(block: true)[1990\\.]"),
    ] {
        let mut doc = open(source);
        let at = source.trim_end_matches(']').len();
        doc.apply(&doc.insert_text(at, ".").unwrap()).unwrap();
        assert_eq!(doc.source(), then);
    }
}

#[test]
fn bold_turned_on_or_off_before_typing() {
    // #123.
    let mut doc = open("One two.");
    let (p, caret) = doc.insert_marked(4, "big", Dressing::Strong).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "One #strong[big]two.");
    assert_eq!(caret, "One #strong[big".len());
    let mut doc = open("One  two.");
    let (p, caret) = doc.insert_marked(4, "b", Dressing::Strong).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "One *b* two.");
    // Typing on at the cursor stays bold.
    doc.apply(&doc.insert_text(caret, "ig").unwrap()).unwrap();
    assert_eq!(doc.source(), "One *big* two.");
    // Off at the end of bold text: the text goes after it.
    let at = "One *big".len();
    let (p, caret) = doc.insert_unmarked(at, "s", Dressing::Strong).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "One #strong[big]s two.");
    assert_eq!(caret, "One #strong[big]s".len());
    let mut doc = open("One *big* two.");
    let (p, _) = doc
        .insert_unmarked("One *big*".len(), " and", Dressing::Strong)
        .unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "One *big* and two.");
    // Off in the middle: closed and opened again around it.
    let mut doc = open("A *bold word* here.");
    let at = "A *bold".len();
    let (p, _) = doc.insert_unmarked(at, " plain", Dressing::Strong).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "A *bold* plain* word* here.");
}

#[test]
fn words_left_at_the_start_of_a_line_stay_words() {
    let edited = |text: &str, patch: Patch| {
        let mut doc = Document::open(text, Config::default());
        let blocks = |d: &Document| {
            let own = |k: &BlockKindView| !matches!(k, BlockKindView::Break);
            d.view().iter().filter(|b| own(&b.kind)).count()
        };
        let before = blocks(&doc);
        doc.apply(&patch).unwrap();
        (
            doc.source().to_string(),
            blocks(&doc).saturating_sub(before),
        )
    };
    let delete = |text: &str, what: &str| {
        let at = text.find(what).unwrap();
        let doc = Document::open(text, Config::default());
        edited(text, doc.delete_range(at..at + what.len()).unwrap()).0
    };
    assert_eq!(
        delete("Founded 1999. Then closed", "Founded "),
        "1999\\. Then closed"
    );
    assert_eq!(delete("Total = 5\n", "Total"), " \\= 5\n");
    assert_eq!(delete("One\nTwo - three\n", "Two "), "One\n\\- three\n");
    assert_eq!(delete("- Say + this\n", "Say "), "- \\+ this\n");
    // Over more than one paragraph too.
    assert_eq!(
        delete("First.\n\nTotal = 5\n", "First.\n\nTotal "),
        "\\= 5\n"
    );
    assert_eq!(
        delete("One\n\nFirst.\n\nIn 1999. Then", "First.\n\nIn "),
        "One\n\n1999\\. Then"
    );
    assert_eq!(
        delete("One\n\nTwo\n\n= Three\n", "One\n\nTwo\n\n"),
        "= Three\n"
    );
    // Nothing else is touched.
    assert_eq!(delete("Say 1999, then", "Say "), "1999, then");
    assert_eq!(delete("Say -- this", "Say "), "-- this");
    assert_eq!(delete("We say 1. this", "say "), "We 1. this");
    assert_eq!(delete("= Say 1. this", "Say "), "= 1. this");

    let split = |text: &str, before: &str| {
        let doc = Document::open(text, Config::default());
        edited(text, doc.split_block(text.find(before).unwrap()).unwrap())
    };
    assert_eq!(split("Set a = b\n", "= b"), ("Set a\n\n\\= b\n".into(), 1));
    assert_eq!(
        split("In 1999. Then\n", "1999"),
        ("In\n\n1999\\. Then\n".into(), 1)
    );
    assert_eq!(split("Set a b\n", "b\n"), ("Set a\n\nb\n".into(), 1));

    let text = "In 1999. Then\n";
    let doc = Document::open(text, Config::default());
    let patch = doc.insert_block(3, "#image(\"a.png\")").unwrap();
    assert_eq!(
        edited(text, patch).0,
        "In\n\n#image(\"a.png\")\n\n1999\\. Then\n"
    );
}

#[test]
fn an_item_that_becomes_a_paragraph_stays_one_of_its_own() {
    let paragraph = |text: &str, find: &str| {
        let mut doc = open(text);
        let at = text.find(find).unwrap();
        let block = doc
            .view()
            .iter()
            .position(|b| b.range.start <= at && at < b.range.end)
            .unwrap();
        doc.apply(&doc.set_block_kind(block, BlockKind::Paragraph).unwrap())
            .unwrap();
        doc.source().to_string()
    };
    assert_eq!(
        paragraph("- One\n- Two\n- Three\n", "Two"),
        "- One\nTwo\n- Three\n"
    );
    assert_eq!(
        paragraph("- One\nTwo\n- Three\n", "Three"),
        "- One\nTwo\n\nThree\n"
    );
    assert_eq!(
        paragraph("Intro:\n- One\n- Two\n", "One"),
        "Intro:\n\nOne\n- Two\n"
    );
    assert_eq!(
        paragraph("- *One* $x$\nAfter.\n", "One"),
        "*One* $x$\n\nAfter.\n"
    );
    assert_eq!(
        paragraph("Up.\n= One\nDown.\n", "One"),
        "Up.\n\nOne\n\nDown.\n"
    );
    // A comment does not part them, and a call may be words.
    assert_eq!(
        paragraph("Up.\n// note\n- One\n", "One"),
        "Up.\n// note\n\nOne\n"
    );
    assert_eq!(
        paragraph("- One\n// note\nDown.\n", "One"),
        "One\n\n// note\nDown.\n"
    );
    assert_eq!(
        paragraph("#lorem(20)\n- One\n#lorem(3)\n", "One"),
        "#lorem(20)\n\nOne\n\n#lorem(3)\n"
    );
    // An empty line is there already.
    assert_eq!(
        paragraph("Up.\n\n- One\n\nDown.\n", "One"),
        "Up.\n\nOne\n\nDown.\n"
    );
}

#[test]
fn an_equation_can_say_what_it_is_in_words() {
    let mut doc = open("Area $pi r^2$. Next.\n");
    let at = |doc: &Document| match &doc.view()[0].inlines[1] {
        Inline::Math { range, alt, .. } => (range.clone(), alt.clone()),
        other => panic!("{other:?}"),
    };
    let patch = doc
        .replace_math(at(&doc).0, "$pi r^2$", Some("Pi times \"r\" squared"))
        .unwrap();
    doc.apply(&patch).unwrap();
    let described = "Area #math.equation(alt: \"Pi times \\\"r\\\" squared\", $pi r^2$). Next.\n";
    assert_eq!(doc.source(), described);
    let (range, alt) = at(&doc);
    assert_eq!(alt.as_deref(), Some("Pi times \"r\" squared"));
    // New maths keeps the words, and takes a line of its own with them.
    let patch = doc.replace_math(range, "$ r^2 $", None).unwrap();
    doc.apply(&patch).unwrap();
    assert!(
        doc.source()
            .starts_with("Area #math.equation(block: true, alt: ")
    );
    let patch = doc.replace_math(at(&doc).0, "$r$", Some("")).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "Area $r$. Next.\n");
    // What follows is never read as part of the call.
    let mut doc = open("A(b) c\n");
    let patch = doc.insert_math(1, "$x$", "x").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "A#math.equation(alt: \"x\", $x$);(b) c\n");
    assert_eq!(at(&doc).0, 1..doc.source().find("(b)").unwrap());
}

#[test]
fn a_semicolon_after_an_equation_stays_on_the_page() {
    let mut doc = open("If $x$; then\n");
    let patch = doc.replace_math(3..6, "$x$", Some("x")).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "If #math.equation(alt: \"x\", $x$);; then\n");
    let Inline::Math { range, .. } = doc.view()[0].inlines[1].clone() else {
        panic!("{:?}", doc.view()[0].inlines);
    };
    let patch = doc.replace_math(range, "$x$", Some("")).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "If $x$; then\n");
    let patch = doc.insert_math(6, "$y$", "y").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "If $x$#math.equation(alt: \"y\", $y$);; then\n"
    );
}

#[test]
fn an_equation_written_as_an_argument_can_have_words() {
    for (source, maths, described) in [
        (
            "#table(columns: 2, $x$, $y$)\n",
            "$y$",
            "#table(columns: 2, $x$, math.equation(alt: \"why\", $y$))\n",
        ),
        (
            "#figure($ x $, caption: [Sum])\n",
            "$ x $",
            "#figure(math.equation(block: true, alt: \"why\", $ x $), caption: [Sum])\n",
        ),
        (
            "#table(columns: 2, [$x$], [b])\n",
            "$x$",
            "#table(columns: 2, [#math.equation(alt: \"why\", $x$)], [b])\n",
        ),
    ] {
        let mut doc = open(source);
        let start = source.find(maths).unwrap();
        let patch = doc
            .replace_math(start..start + maths.len(), maths, Some("why"))
            .unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), described);
        // The words are read back, and can go again.
        let Inline::Call { args, .. } = doc.view()[0].inlines[0].clone() else {
            panic!("{:?}", doc.view()[0].inlines);
        };
        let range = args
            .iter()
            .find_map(|a| match a {
                Arg::Content { inlines, .. } => inlines.iter().find_map(|i| match i {
                    Inline::Math { range, alt, .. } if alt.as_deref() == Some("why") => {
                        Some(range.clone())
                    }
                    _ => None,
                }),
                _ => None,
            })
            .unwrap();
        let patch = doc.replace_math(range, maths, Some("")).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), source);
    }
}

#[test]
fn an_equation_with_more_to_it_is_left_alone() {
    for call in [
        "#math.equation(numbering: \"(1)\", $x$)",
        "#math.equation(block: true, $x$)",
        "#math.equation($#x$)",
    ] {
        let doc = open(&format!("A {call} b\n"));
        assert!(
            matches!(doc.view()[0].inlines[1], Inline::Chip { .. }),
            "{call}"
        );
        assert!(doc.replace_math(2..2 + call.len(), "$y$", None).is_err());
    }
}

/// What each thing that goes in a line of words comes to at `at`.
fn put_in(source: &str, at: usize) -> Vec<String> {
    let doc = Document::open(source, Config::default());
    [
        doc.insert_link(at, "the *site*", "https://a.org"),
        doc.insert_link(at, "", "https://a.org"),
        doc.insert_footnote(at, "hi"),
        doc.insert_reference(at, "x", ""),
        doc.insert_math(at, "$x$", ""),
    ]
    .into_iter()
    .map(|patch| {
        let mut doc = doc.clone();
        doc.apply(&patch.unwrap()).unwrap();
        doc.source().to_string()
    })
    .collect()
}

#[test]
fn a_new_paragraph_can_start_with_a_link_a_note_or_a_citation() {
    // Return leaves an empty line, which is no paragraph yet (issue #221).
    assert_eq!(
        put_in("A\n\n\nB\n", 3),
        [
            "A\n\n#link(\"https://a.org\")[the \\*site\\*]\n\nB\n",
            "A\n\n#link(\"https://a.org\")\n\nB\n",
            "A\n\n#footnote[hi]\n\nB\n",
            "A\n\n@x\n\nB\n",
            "A\n\n$x$\n\nB\n",
        ]
    );
}

#[test]
fn brackets_after_a_link_or_a_note_stay_words() {
    assert_eq!(
        put_in("Go (here).\n", 3)[..3],
        [
            "Go #link(\"https://a.org\")[the \\*site\\*];(here).\n",
            "Go #link(\"https://a.org\");(here).\n",
            "Go #footnote[hi];(here).\n",
        ]
    );
    let doc = Document::open("Go.\n", Config::default());
    let refused = doc.insert_link(2, "x", "javascript:alert(1)");
    assert_eq!(refused.unwrap_err(), EditError::WrongKind);
}

#[test]
fn a_number_at_the_start_of_a_link_or_a_note_starts_no_list() {
    let doc = Document::open("See 1. Tides now.\n", Config::default());
    let text = |patch: Result<Patch, EditError>| patch.unwrap().text;
    assert_eq!(
        text(doc.insert_footnote(4, "1. Tides")),
        "#footnote[1\\. Tides]"
    );
    let link = "#link(\"https://a.org\")[1\\. Tides]";
    assert_eq!(text(doc.insert_link(4, "1. Tides", "https://a.org")), link);
    assert_eq!(text(doc.make_link(4..12, "https://a.org")), link);
}

/// Deletes from `from` to the end of `to`, both of which `text` holds once.
fn without(text: &str, from: &str, to: &str) -> String {
    let mut doc = open(text);
    let range = text.find(from).unwrap()..text.find(to).unwrap() + to.len();
    doc.apply(&doc.delete_range(range).unwrap()).unwrap();
    doc.source().to_string()
}

#[test]
fn words_shown_after_the_selection_stay() {
    let text = "One\n\n#quote(block: true, attribution: [Ann])[Said by.]\n";
    assert_eq!(
        without(text, "ne\n", "[Said "),
        "O\n\n#quote(block: true, attribution: [Ann])[by.]\n"
    );
    let text = "One\n\n#figure(caption: [Levels], table(columns: 2, [A], [B]))\n";
    let made = without(text, "ne\n", "[A");
    assert!(made.contains("caption: [Levels]"), "{made}");
}

#[test]
fn a_kind_changes_after_a_tab_too() {
    let mut doc = open("-\tone two\n");
    doc.apply(&doc.set_block_kind(0, BlockKind::Paragraph).unwrap())
        .unwrap();
    assert_eq!(doc.source(), "one two\n");
}

#[test]
fn a_heading_deleted_with_what_follows_leaves_no_empty_heading() {
    let text = "Before.\n\n= Tides\n\nHigh and low.\n\n== Neap tides\n\nAfter.\n";
    assert_eq!(
        without(text, "Tides", "High and low."),
        "Before.\n\n\n\n== Neap tides\n\nAfter.\n"
    );
    // The rest of a paragraph stays one, and of a heading.
    assert_eq!(
        without(text, "Tides", "High and "),
        "Before.\n\nlow.\n\n== Neap tides\n\nAfter.\n"
    );
    assert_eq!(
        without(text, "Tides", "Neap "),
        "Before.\n\n== tides\n\nAfter.\n"
    );
    // From partway into it, what is left is still a heading.
    assert_eq!(
        without(text, "des\n", "High and "),
        "Before.\n\n= Tilow.\n\n== Neap tides\n\nAfter.\n"
    );
}

/// Of a paragraph that goes with all its words, nothing is left for the next
/// block to join, which stays what it was.
#[test]
fn a_whole_paragraph_goes_and_the_next_block_stays_as_it_is() {
    let cut = |source: &str| {
        let from = source.find('[').unwrap();
        let source = source.replacen('[', "", 1);
        let to = source.find(']').unwrap();
        let mut doc = Document::open(source.replacen(']', "", 1), Config::default());
        let patch = doc.delete_range(from..to).unwrap();
        let caret = patch.range.start + patch.text.len();
        doc.apply(&patch).unwrap();
        let mut made = doc.source().to_string();
        made.insert(caret, '|');
        made
    };
    for (source, made) in [
        ("One.\n\n[Two.\n\n= ]Head\n", "One.\n\n= |Head\n"),
        ("One.\n\n[Two.\n\n= He]ad\n", "One.\n\n= |ad\n"),
        (
            "One.\n\n[Two.\n\n- ]An item\n- More\n",
            "One.\n\n- |An item\n- More\n",
        ),
        ("One.\n\n[Two.\n\n]Three.\n", "One.\n\n|Three.\n"),
        ("- One\n- [Two\n\n]Three.\n", "- One\n|Three.\n"),
        ("- One\n- [Two\n- ]Three\n", "- One\n- |Three\n"),
        ("+ [One\n\n== ]Head\n", "== |Head\n"),
        // Part of it stays, and the rest of the next joins that.
        ("One [two.\n\n= ]Head\n", "One |Head\n"),
    ] {
        assert_eq!(cut(source), made, "{source:?}");
    }
}

#[test]
fn what_is_deleted_after_a_call_leaves_no_more_of_it() {
    let deleted = |source: &str, words: &str| {
        let mut doc = Document::open(source, Config::default());
        let at = source.find(words).unwrap();
        let patch = doc.delete_range(at..at + words.len()).unwrap();
        doc.apply(&patch).unwrap();
        doc.source().to_string()
    };
    // `].b` would ask the call for its field b.
    assert_eq!(deleted("#highlight[o]. b\n", " "), "#highlight[o];.b\n");
    assert_eq!(deleted("A word. b\n", " b"), "A word.\n");
    // The name of a picture goes with it.
    let row = "#grid(\n  [a #figure(image(\"a.png\")) <low>],\n)\n";
    let picture = "#figure(image(\"a.png\"))";
    assert_eq!(deleted(row, picture), "#grid(\n  [a ],\n)\n");
    assert_eq!(deleted(row, "a "), row.replace("[a ", "["));
}

#[test]
fn words_typed_right_after_typst_start_a_paragraph() {
    for (source, made) in [
        ("#f[a]\n\n", "#f[a]\n\nWords\n\n"),
        ("#f[a]\n\nNext", "#f[a]\n\nWords\n\nNext"),
        (
            "#set par()\n#f[a]\n\nNext",
            "#set par()\n\nWords\n\n#f[a]\n\nNext",
        ),
    ] {
        let mut doc = Document::open(source, Config::default());
        let patch = doc
            .insert_text(source.find('\n').unwrap(), "Words")
            .unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), made);
    }
}

#[test]
fn any_sign_goes_right_after_typst_in_the_words() {
    for source in ["One #f(1)", "One #f(1)b c", "One #f[a]\\- c", "#f(1) b"] {
        for sign in [".", ";", "(", "[", "-", "a", " "] {
            let mut doc = Document::open(source, Config::default());
            let at = source.find([')', ']']).unwrap() + 1;
            let patch = doc.insert_text(at, sign).unwrap();
            doc.apply(&patch)
                .unwrap_or_else(|why| panic!("{sign} in {source}: {why:?}"));
            let locked = doc.locked_texts();
            assert_eq!(
                locked[0].trim_end_matches(';'),
                &source[source.find('#').unwrap()..at]
            );
        }
    }
}

#[test]
fn what_has_lines_of_its_own_keeps_them_when_all_before_it_goes() {
    for next in [
        "#figure(image(\"a.png\"), caption: [x])",
        "#table(columns: 1, [a])",
        "#quote(block: true)[a]",
        "```c\na\n```",
        "$ a $",
        "#f[a]",
    ] {
        let source = format!("= Head gone\n\nWords\n\n{next}\n\nEnd");
        let mut doc = Document::open(source.as_str(), Config::default());
        let patch = doc.delete_range(6..source.find(next).unwrap()).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), format!("= Head\n\n{next}\n\nEnd"));
    }
}

/// A full stop and a letter right after a table would be Typst for a part of it.
#[test]
fn words_up_to_a_full_stop_after_a_table_go_and_it_stays_a_table() {
    let source = "- #figure(table(columns: 2, [Name], [Age]), caption: [Who]) After.a\n";
    let mut doc = open(source);
    let from = source.find("Age").unwrap();
    let patch = doc.delete_range(from..source.find(".a").unwrap());
    doc.apply(&patch.unwrap()).unwrap();
    assert_eq!(
        doc.source(),
        "- #figure(table(columns: 2, [Name], []), caption: [Who]);.a\n"
    );
    assert!(doc.insert_text(from, "x").is_ok());
}

/// Typst reads `#super[1].a` as something that `#super[1]` has.
#[test]
fn paragraphs_pasted_after_a_call_and_a_full_stop_stay_words() {
    for (text, now) in [
        ("+ #super[1].\n", "+ #super[1];.a\n+ b\n"),
        ("Two #super[1].\n", "Two #super[1];.a\n\nb\n"),
    ] {
        let mut doc = open(text);
        let patch = doc.paste_text(text.len() - 1, "a\n\nb").unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), now);
    }
}
