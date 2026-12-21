//! Layout calls that wrap prose (#58): owned, so the prose stays editable.

use quoin_source::{Config, Document};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

#[test]
fn prose_inside_layout_calls_takes_typing() {
    let cases = [
        "#block(fill: luma(230), inset: 8pt)[Note]\n",
        "#grid(columns: 2, gutter: 1em, [Left], grid.cell[Note])\n",
        "#place(top + right, dx: 1cm)[Note]\n",
        "#pad(x: 1em)[Note]\n",
        "#align(center + horizon)[Note]\n",
    ];
    for source in cases {
        let mut doc = open(source);
        assert!(
            doc.locked_texts().is_empty(),
            "{source}: {:?}",
            doc.locked_texts()
        );
        let at = source.find("Note").unwrap();
        let patch = doc
            .insert_text(at, "A ")
            .unwrap_or_else(|e| panic!("{source}: {e:?}"));
        doc.apply(&patch).unwrap();
        assert!(doc.source().contains("[A Note]"), "{}", doc.source());
        assert_eq!(doc.error_count(), 0);
    }
}

#[test]
fn a_frame_setting_changes_in_its_call() {
    let mut doc = open("#block(fill: luma(230), inset: 8pt)[Note]\n");
    let call = 0..doc.source().len() - 1;
    let patch = doc.set_named_arg(call.clone(), "inset", "1em").unwrap();
    doc.apply(&patch).unwrap();
    let patch = doc
        .set_named_arg(call.start..doc.source().len() - 1, "radius", "4pt")
        .unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "#block(fill: luma(230), inset: 1em, radius: 4pt)[Note]\n"
    );
}

#[test]
fn an_unknown_value_in_an_alignment_stays_locked() {
    let doc = open("#place(top + mystery, dx: 1cm)[Note]\n");
    assert_eq!(doc.locked_texts(), ["top + mystery"]);
}
