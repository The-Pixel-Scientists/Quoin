//! Round-trip and coverage checks over the corpus in `tests/corpus`.

use std::path::PathBuf;

use quoin_source::{BlockKind, Config, Document, TableChange};

fn corpus() -> Vec<(String, String)> {
    // Template starters in tests/corpus, real documents in its documents/.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let mut files: Vec<_> = [root.clone(), root.join("documents")]
        .iter()
        .flat_map(|dir| std::fs::read_dir(dir).expect("corpus folder"))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "typ"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&p).expect("utf-8 source"))
        })
        .collect()
}

#[test]
fn corpus_is_present() {
    assert!(
        corpus().len() >= 100,
        "expected the starters and the real documents"
    );
}

#[test]
fn every_file_round_trips_byte_for_byte() {
    for (name, src) in corpus() {
        let doc = Document::open(src.clone(), Config::default());
        assert_eq!(doc.to_source(), src, "{name} changed on save");
    }
}

#[test]
fn blocks_cover_the_source_exactly() {
    for (name, src) in corpus() {
        let doc = Document::open(src.clone(), Config::default());
        let mut pos = 0;
        for b in doc.blocks() {
            assert_eq!(b.range.start, pos, "{name}: gap or overlap at byte {pos}");
            assert!(b.range.end >= b.range.start, "{name}: backwards block");
            for chip in &b.locked {
                assert!(
                    b.range.start <= chip.start && chip.end <= b.range.end,
                    "{name}: chip outside block"
                );
            }
            pos = b.range.end;
        }
        assert_eq!(pos, src.len(), "{name}: blocks stop short");
    }
}

#[test]
fn coverage_report() {
    // Not a pass mark: prints how much of each file the editor owns, for
    // the spike report.
    let mut total = quoin_source::Coverage::default();
    let mut rows = Vec::new();
    for (name, src) in corpus() {
        let c = Document::open(src, Config::default()).coverage();
        total.owned += c.owned;
        total.locked += c.locked;
        rows.push((c.owned_share(), name));
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (share, name) in &rows {
        println!("{:5.1}%  {name}", share * 100.0);
    }
    println!("overall owned: {:.1}%", total.owned_share() * 100.0);
}

#[test]
fn an_edit_in_every_file_touches_only_its_range() {
    for (name, src) in corpus() {
        let mut doc = Document::open(src.clone(), Config::default());
        let Some(at) = doc
            .blocks()
            .iter()
            .find(|b| b.kind == BlockKind::Paragraph && !b.range.is_empty())
            .map(|b| b.range.start)
        else {
            continue;
        };
        let Ok(patch) = doc.insert_text(at, "Quoin ") else {
            continue;
        };
        let undo = doc
            .apply(&patch)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let out = doc.source();
        assert_eq!(
            &out[..at],
            &src[..at],
            "{name}: bytes before the edit changed"
        );
        assert_eq!(
            &out[at + patch.text.len()..],
            &src[at..],
            "{name}: bytes after the edit changed"
        );
        doc.apply(&undo)
            .unwrap_or_else(|e| panic!("{name}: undo failed: {e:?}"));
        assert_eq!(doc.source(), src, "{name}: undo did not restore the file");
    }
}

#[test]
fn text_can_be_inserted_into_every_owned_block() {
    let mut tried = 0;
    for (name, src) in corpus() {
        let doc = Document::open(src.clone(), Config::default());
        let owned: Vec<_> = doc
            .blocks()
            .iter()
            .filter(|b| {
                matches!(
                    b.kind,
                    BlockKind::Paragraph
                        | BlockKind::Heading(_)
                        | BlockKind::ListItem
                        | BlockKind::EnumItem
                )
            })
            .collect();
        // Each check reads the whole file afresh, so sample long documents
        // evenly rather than trying every block.
        let step = owned.len().div_ceil(60).max(1);
        for b in owned.into_iter().step_by(step) {
            // Insert at the end of the block, the usual place to type.
            let at = b.range.end;
            let Ok(patch) = doc.insert_text(at, " and *more* text") else {
                continue;
            };
            let mut copy = doc.clone();
            copy.apply(&patch).unwrap_or_else(|e| {
                panic!(
                    "{name} at {at}: {e:?} near {:?}",
                    &src[b.range.start..b.range.end.min(b.range.start + 80)]
                )
            });
            // The incremental reparse must agree with reading the file afresh.
            let fresh = Document::open(copy.source(), Config::default());
            let shape = |d: &Document| -> Vec<_> {
                d.blocks()
                    .iter()
                    .map(|b| (b.kind.clone(), b.range.clone(), b.locked.clone()))
                    .collect()
            };
            assert_eq!(
                shape(&copy),
                shape(&fresh),
                "{name} at {at}: reparse differs"
            );
            assert_eq!(copy.view(), fresh.view(), "{name} at {at}: view differs");
            tried += 1;
        }
    }
    assert!(tried > 200, "only {tried} insertions tried");
}

#[test]
fn the_view_of_every_file_maps_back_to_its_source() {
    use quoin_source::Inline;
    fn check(src: &str, name: &str, inlines: &[Inline]) {
        for i in inlines {
            match i {
                Inline::Text {
                    text,
                    range,
                    exact: true,
                    ..
                } => {
                    assert_eq!(
                        &src[range.clone()],
                        text,
                        "{name}: text run does not match source"
                    );
                }
                Inline::Call { args, range, .. } => {
                    assert!(range.end <= src.len());
                    for a in args {
                        if let quoin_source::Arg::Content { inlines, .. } = a {
                            check(src, name, inlines);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    for (name, src) in corpus() {
        let doc = Document::open(src.clone(), Config::default());
        let view = doc.view();
        assert_eq!(view.len(), doc.blocks().len(), "{name}");
        for b in &view {
            check(&src, &name, &b.inlines);
        }
    }
}

#[test]
fn table_shape_edits_apply_cleanly_in_every_file() {
    fn calls(inlines: &[quoin_source::Inline], out: &mut Vec<std::ops::Range<usize>>) {
        for i in inlines {
            if let quoin_source::Inline::Call {
                name, args, range, ..
            } = i
            {
                if name == "table" || name == "grid" {
                    out.push(range.clone());
                }
                for a in args {
                    if let quoin_source::Arg::Content { inlines, .. } = a {
                        calls(inlines, out);
                    }
                }
            }
        }
    }
    let mut tried = 0;
    for (name, src) in corpus() {
        let doc = Document::open(src.clone(), Config::default());
        let mut tables = Vec::new();
        for b in doc.view() {
            calls(&b.inlines, &mut tables);
        }
        for call in tables {
            let changes = [
                TableChange::RowAbove,
                TableChange::RowBelow,
                TableChange::CopyRow,
                TableChange::DeleteRow,
                TableChange::RowDown,
                TableChange::ColumnAfter,
                TableChange::DeleteColumn,
                TableChange::ColumnRight,
                TableChange::MergeRight,
                TableChange::MergeDown,
                TableChange::AlignRight,
                TableChange::SortDown,
                TableChange::Wide,
                TableChange::Fit,
            ];
            for change in changes {
                let made = doc.change_table(call.clone(), 0, 0, change);
                let Ok((patch, _)) = made else { continue };
                let mut copy = doc.clone();
                copy.apply(&patch)
                    .unwrap_or_else(|e| panic!("{name} table at {call:?}: {e:?} for {patch:?}"));
                tried += 1;
            }
        }
    }
    assert!(tried > 0, "no table edits tried");
    println!("{tried} table edits applied");
}
