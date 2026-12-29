// SPDX-License-Identifier: AGPL-3.0-or-later
//! Web pages (issue #573).

mod common;

use common::{Folder, check};
use quoin_import::{Imported, import};

fn page(html: &str) -> Imported {
    let folder = Folder::new();
    folder.write("page.html", html.as_bytes());
    folder.write("page_files/map.png", &png());
    let imported = import(&folder.path("page.html")).unwrap();
    check(&imported);
    imported
}

/// What is under the settings.
fn body(html: &str) -> String {
    let main = page(html).main;
    let from = main.rfind("\n#show ").or(main.rfind("\n#set ")).unwrap();
    let after = main[from + 1..].split_once('\n').unwrap().1;
    after.trim().to_string()
}

fn png() -> Vec<u8> {
    use base64::Engine;
    let dot = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    base64::engine::general_purpose::STANDARD
        .decode(dot)
        .unwrap()
}

#[test]
fn a_saved_page() {
    let imported = page(include_str!("web/harbour.html"));
    let golden = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/web/harbour.typ");
    if std::env::var_os("QUOIN_WRITE_SAMPLE").is_some() {
        std::fs::write(golden, &imported.main).unwrap();
    }
    assert_eq!(imported.main, include_str!("web/harbour.typ"));
    let files: Vec<&str> = imported.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(files, ["assets/map.png", "assets/drawing.svg"]);
    assert_eq!(
        imported.notes,
        [
            "Only the page’s own words came across, not its menus or what else stands around them.",
            "What only a web page can have was left out: buttons and boxes to fill in and a video.",
        ]
    );
}

/// As Google Docs and Notion save a document, and as Wikipedia has one.
#[test]
fn what_other_programs_write() {
    let pages = [
        (
            "google",
            include_str!("web/google.html"),
            include_str!("web/google.typ"),
        ),
        (
            "notion",
            include_str!("web/notion.html"),
            include_str!("web/notion.typ"),
        ),
        (
            "wikipedia",
            include_str!("web/wikipedia.html"),
            include_str!("web/wikipedia.typ"),
        ),
    ];
    for (name, html, golden) in pages {
        let imported = page(html);
        if std::env::var_os("QUOIN_WRITE_SAMPLE").is_some() {
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/web");
            std::fs::write(format!("{folder}/{name}.typ"), &imported.main).unwrap();
        }
        assert_eq!(imported.main, golden, "{name}");
        assert_eq!(imported.notes.is_empty(), name != "wikipedia", "{name}");
    }
}

#[test]
fn equations_however_they_are_drawn() {
    let html = r#"<script src="https://cdn.example.org/mathjax/tex-chtml.js"></script>
<p>One <span class="katex"><span class="katex-mathml"><math><semantics><mi>x</mi><annotation encoding="application/x-tex">x^2</annotation></semantics></math></span><span class="katex-html" aria-hidden="true">x2</span></span>,
two <span class="mwe-math-element"><span style="display: none"><math alttext="{\displaystyle a+b}"><mi>a</mi></math></span><img src="https://example.org/a.svg" aria-hidden="true" alt="{\displaystyle a+b}"></span>,
three <span class="math inline">\(c\)</span>, four <script type="math/tex">d_1</script>, five \(e^2\) and <code>\(not\)</code>.</p>
<p>$$ f = g $$</p>"#;
    assert_eq!(
        body(html),
        "One $x^2$, two $a + b$, three $c$, four $d_1$, five $e^2$ and `\\(not\\)`.\n\n$ f = g $"
    );
    // Without a script for them these are only signs.
    assert_eq!(
        body("<p>It costs $$5 or $$6.</p>"),
        "It costs \\$\\$5 or \\$\\$6."
    );
}

#[test]
fn a_note_marked_twice() {
    let html = r##"<p>Tide<sup id="r1" class="reference"><a href="#n1">[1]</a></sup> and wind<sup class="reference"><a href="#n1">[1]</a></sup>.</p>
<h2>References</h2><ol><li id="n1"><span class="mw-cite-backlink"><a href="#r1">^</a></span> <span>Ada, <i>Tides</i></span></li></ol>
<h2>See also</h2><p>Piers</p>"##;
    assert_eq!(
        body(html),
        "Tide#footnote[Ada, _Tides_]<note-1> and wind#footnote(<note-1>).\n\n= See also\n\nPiers"
    );
}

/// Word names places in a page for itself (issue #584).
#[test]
fn a_link_to_a_place_that_word_named_is_not_told_of() {
    let folder = Folder::new();
    let html = r##"<p><a href="#_Toc249436395">Tides</a> and <a href="#piers">piers</a></p>"##;
    folder.write("page.htm", html.as_bytes());
    let notes = import(&folder.path("page.htm")).unwrap().notes.join(" ");
    assert!(
        notes.contains("#piers") && !notes.to_lowercase().contains("_toc"),
        "{notes}"
    );
}

#[test]
fn pages_in_older_letters_and_damaged_ones() {
    let folder = Folder::new();
    folder.write("old.htm", b"<p>Caf\xe9 \x93quay\x94 \x80 5");
    let imported = import(&folder.path("old.htm")).unwrap();
    assert!(
        imported.main.contains("Café “quay” € 5"),
        "{}",
        imported.main
    );

    // A drawing that Typst cannot read would stop the whole document.
    let cut = body("<p>Before</p><svg width=300><path<b d=1></svg><p>After</p>");
    assert_eq!(cut, "Before\n\nAfter");
    let deep = format!("{}x{}", "<div>".repeat(400), "<ul><li>".repeat(400));
    assert_eq!(body(&deep), "x");
}

#[test]
fn a_table_that_lays_out_and_one_that_does_not() {
    let html =
        "<table><tr><td><h2>Left</h2><td><table><tr><th>A<td>1<tr><th>B<td>2</table></table>";
    assert_eq!(
        body(html),
        "= Left\n\n#table(\n  columns: 2,\n  [*A*], [1],\n  [*B*], [2],\n)"
    );
}

#[test]
fn terms_and_what_stands_beside_them() {
    let html = "<dl><dt><b>-gui</b></dt> (by default) shows windows.<dt>-text<dd>Does not.<div><dt>-all<dd><p>Both</p></div></dl>";
    assert_eq!(
        body(html),
        "/ \\-gui: (by default) shows windows.\n/ \\-text: Does not.\n/ \\-all: Both"
    );
}

/// As Jupyter saves a notebook.
#[test]
fn a_notebook() {
    let html = r##"<main><div class="jp-Cell"><div class="jp-InputPrompt">In [1]:</div><div class="highlight hl-ipython3"><pre><span></span><span class="n">x</span> <span class="o">=</span> <span class="mi">1</span>
</pre></div></div><div class="jp-OutputArea-output"><div><style scoped>.dataframe tbody tr th { vertical-align: top; }</style>
<table border="1" class="dataframe"><thead><tr style="text-align: right;"><th></th><th>boats</th></tr></thead><tbody><tr><th>0</th><td>4</td></tr><tr bgcolor="#ffcc00"><th>1</th><td>5</td></tr></tbody></table><p>2 rows × 1 columns</p></div></div></main>"##;
    assert_eq!(
        body(html),
        "```\nx = 1\n```\n\n#table(\n  columns: 2,\n  table.header(table.cell(align: right)[], table.cell(align: right)[boats]),\n  [*0*], [4],\n  table.cell(fill: rgb(\"#ffcc00\"))[*1*], table.cell(fill: rgb(\"#ffcc00\"))[5],\n)\n\n2 rows × 1 columns"
    );
}
