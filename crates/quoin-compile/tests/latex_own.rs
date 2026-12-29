// SPDX-License-Identifier: AGPL-3.0-or-later
//! What LaTeX does itself in a LaTeX file: numbers, lists of contents,
//! references, citations and maths, as someone would write them by hand.

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const SOURCES: &str = r#"@book{vale,
  author = {Vale, Rosa and Okoro, Ngozi},
  title = {Tides and {Bars}},
  publisher = {Quay Press},
  year = 2019,
  abstract = {Nobody needs this.},
}
@article{love:43,
  author = {Lovelace, Ada},
  title = {Sketch},
  journal = {Memoirs},
  pages = {666--731},
  year = 1843,
}
@book{greek,
  title = {Λέξη},
  year = 2001,
}
@book{unread,
  title = {Never cited},
  year = 2000,
}
"#;
const PICTURE: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><rect width=\"40\" height=\"20\"/></svg>";

/// `main.tex` for a document, and the works it cites.
fn made(text: &str) -> (String, Option<String>) {
    let folder = tempfile::tempdir().unwrap();
    let files = [
        ("main.typ", text),
        ("works.bib", SOURCES),
        ("sea.svg", PICTURE),
        (
            "works.yml",
            "vale:\n  type: Book\n  title: Tides\n  author: Vale, Rosa\n  date: 2019\n",
        ),
    ];
    for (name, text) in files {
        std::fs::write(folder.path().join(name), text).unwrap();
    }
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let file = compiler.export(&ExportFormat::Latex).unwrap().remove(0);
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut part = |name: &str| {
        let mut text = String::new();
        zip.by_name(name).ok()?.read_to_string(&mut text).unwrap();
        Some(text)
    };
    (part("main.tex").unwrap(), part("references.bib"))
}

fn has(tex: &str, parts: &[&str]) {
    for part in parts {
        assert!(tex.contains(part), "{part} is not in\n{tex}");
    }
}

fn has_no(tex: &str, parts: &[&str]) {
    for part in parts {
        assert!(!tex.contains(part), "{part} is in\n{tex}");
    }
}

#[test]
fn headings_and_what_points_to_them_are_latex_s_own() {
    let (tex, _) = made(
        "#set heading(numbering: \"1.1\")\n#outline(depth: 2)\n= One <sec:one>\n== Two\n=== Three\n#heading(numbering: none)[Aside]\n#heading(numbering: none, outlined: false)[Hidden]\nSee @sec:one, @annex and #link(<sec:one>)[there].\n#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)\n= More <annex>\n",
    );
    has(
        &tex,
        &[
            "\\setcounter{tocdepth}{2}\n\\tableofcontents\n",
            "\\section{One}\\label{sec:one}\n",
            "\\subsection{Two}\n",
            "\\section*{Aside}\n\\addcontentsline{toc}{section}{Aside}\n",
            "\\section*{Hidden}\n\nSee",
            "See Section~\\ref{sec:one}, Appendix~\\ref{annex} and \\hyperref[sec:one]{there}.",
            "\\appendix\n\\section{More}\\label{annex}",
        ],
    );
    has_no(
        &tex,
        &["secnumdepth", "\\setcounter{section}", "\\thesection"],
    );
}

#[test]
fn other_ways_of_counting_are_said_in_latex() {
    let (tex, _) = made("#set heading(numbering: \"I.a)\")\n= One\n== Two\n==== Four\n");
    // A level is passed over, which LaTeX would show as a nought.
    has(&tex, &["\\section{I) One}", "\\setcounter{secnumdepth}{0}"]);
    let (tex, _) = made(
        "#set heading(numbering: \"I.a)\")\n= One\n== Two\n=== Three\n==== Four <four>\n@four\n",
    );
    has(
        &tex,
        &[
            "\\renewcommand{\\thesection}{\\Roman{section}}\n",
            "\\renewcommand{\\thesubsection}{\\thesection.\\alph{subsection}}\n",
            "\\renewcommand{\\thesubsubsection}{\\thesubsection.\\alph{subsubsection}}\n",
            "\\setcounter{secnumdepth}{5}\n",
            "\\section{One}",
            "\\paragraph{Four}\\label{four}",
            "Section~\\ref{four}",
        ],
    );
}

#[test]
fn numbers_latex_would_not_come_to_stay_words() {
    for text in [
        // It starts at three.
        "#set heading(numbering: \"1.\")\n#counter(heading).update(2)\n= One <one>\n@one\n",
        // It goes back to a way it had.
        "#set heading(numbering: \"1.\")\n= Zero\n#set heading(numbering: \"A.\")\n= B\n#set heading(numbering: \"1.\")\n= One <one>\n@one\n",
        // LaTeX has no name for these numbers.
        "#set heading(numbering: \"\u{4e00}.\")\n= Zero\n= Zero\n= One <one>\n@one\n",
    ] {
        let (tex, _) = made(text);
        has(&tex, &["\\setcounter{secnumdepth}{0}", " One}\\label{one}"]);
        has_no(&tex, &["\\ref{one}", "\\appendix"]);
    }
}

#[test]
fn figures_tables_and_listings_have_captions_and_lists() {
    let (tex, _) = made(
        "#outline(title: [Pictures], target: figure.where(kind: image))\n#outline(title: none, target: figure.where(kind: table))\n#outline(title: [Code], target: figure.where(kind: raw))\nSee @fig:sea, #ref(<fig:sea>, supplement: none), @t and @code.\n#figure(image(\"sea.svg\", alt: \"Sea\"), caption: [The _sea_]) <fig:sea>\n#figure(table(columns: 1, [a]), caption: [Tab]) <t>\n#figure(```py\nx\n```, caption: [Some code]) <code>\n#figure(image(\"sea.svg\", alt: \"Sea\"))\n",
    );
    has(
        &tex,
        &[
            "\\renewcommand{\\listfigurename}{Pictures}\n\\listoffigures\n",
            "\\makeatletter\\@starttoc{lot}\\makeatother\n",
            "\\DeclareCaptionType[fileext=lolistingfloat]{listingfloat}[Listing]\n",
            "\\renewcommand{\\listlistingfloatname}{Code}\n\\listoflistingfloats\n",
            "See Figure~\\ref{fig:sea}, \\ref{fig:sea}, Table~\\ref{t} and Listing~\\ref{code}.",
            "alt={Sea}]{pictures/picture1.png}%\n\\caption{The \\emph{sea}}\\label{fig:sea}\n\\end{figure}",
            "\\caption{Tab}\\label{t}\n\\end{table}",
            "\\caption{Some code}\\label{code}\n\\end{listingfloat}",
        ],
    );
    assert_eq!(tex.matches("\\caption{").count(), 3, "{tex}");
}

#[test]
fn a_figure_with_no_caption_counts_as_it_does_on_the_pages() {
    let (tex, _) = made(
        "#figure(image(\"sea.svg\", alt: \"Sea\"), caption: [One])\n#figure(image(\"sea.svg\", alt: \"Sea\"))\n#figure(image(\"sea.svg\", alt: \"Sea\"), caption: [Three]) <three>\n@three\n",
    );
    assert_eq!(tex.matches("\\addtocounter").count(), 1, "{tex}");
    has(
        &tex,
        &[
            "\\centering\n\\addtocounter{figure}{1}\n",
            "\\caption{Three}\\label{three}",
            "Figure~\\ref{three}",
        ],
    );
}

#[test]
fn a_figure_in_a_figure_or_a_table_is_no_float() {
    let (tex, _) = made(
        "#figure(figure(image(\"sea.svg\", alt: \"Sea\"), kind: \"sub\", supplement: [], numbering: \"(a)\", caption: [Left]), caption: [Whole])\n#table(columns: 1, figure(image(\"sea.svg\", alt: \"Sea\"), caption: [Inside]))\n",
    );
    assert_eq!(tex.matches("\\begin{figure}").count(), 1, "{tex}");
    has(
        &tex,
        &[
            "\\captionof*{figure}{(a): Left}",
            "\\caption{Whole}",
            "\\captionof{figure}{Inside}",
        ],
    );
}

#[test]
fn captions_in_another_language_keep_their_names() {
    let (tex, _) = made(
        "#set text(lang: \"de\")\n#outline()\n= Eins\n@a\n#figure(image(\"sea.svg\", alt: \"Sea\"), caption: [Meer]) <a>\n",
    );
    has(
        &tex,
        &[
            "\\usepackage[ngerman]{babel}",
            "\\renewcommand{\\figurename}{Abbildung}",
            "\\renewcommand{\\contentsname}{Inhaltsverzeichnis}\n\\tableofcontents",
            "Abbildung~\\ref{a}",
            "\\caption{Meer}\\label{a}",
        ],
    );
}

#[test]
fn citations_are_latex_s_own_with_the_works_in_a_file() {
    let (tex, works) = made(
        "One @vale, two @vale[p. 3] @love:43, a page @vale[p. 14]. #cite(<vale>, form: \"prose\") say. #cite(<vale>, form: \"author\") in #cite(<vale>, form: \"year\").\n#bibliography(\"works.bib\", style: \"apa\")\n",
    );
    has(
        &tex,
        &[
            "\\usepackage[backend=biber,style=apa,natbib=true]{biblatex}\n\\addbibresource{references.bib}\n",
            "One \\citep{vale}, two \\parencites[p. 3]{vale}{love:43}\\relax{}, a page \\citep[p. 14]{vale}.",
            "\\citet{vale} say. \\citeauthor{vale} in \\citeyear{vale}.",
            "\\section{Bibliography}\n\n\\printbibliography[heading=none]\n",
        ],
    );
    let works = works.expect("a file of works");
    has(&works, &["@book{vale,", "{Bars}", "pages = {666--731}"]);
    has_no(&works, &["unread", "abstract"]);

    let (tex, works) =
        made("One @vale @love:43.\n#bibliography(\"works.bib\", style: \"ieee\", full: true)\n");
    has(
        &tex,
        &["One \\cite{vale,love:43}.", "\\nocite{*}\n", "style=ieee"],
    );
    has(&works.unwrap(), &["unread"]);

    let (tex, works) = made("One @vale.\n#bibliography(\"works.yml\", style: \"nature\")\n");
    has(&tex, &["One \\supercite{vale}.", "style=nature"]);
    has(&works.unwrap(), &["@book{vale,", "title = {Tides}"]);
}

#[test]
fn citations_in_notes_stay_as_they_are() {
    let (tex, works) = made("One @vale.\n#bibliography(\"works.bib\", style: \"chicago-notes\")\n");
    assert!(works.is_none());
    has(&tex, &["\\footnote{", "Quay Press"]);
    has_no(&tex, &["biblatex", "\\printbibliography"]);
}

#[test]
fn maths_is_written_as_people_write_it() {
    let (tex, _) = made(
        "$ a &= b \\ &= c $\n$ x = cases(1 \"if\" y > 0, 0) $\n$ mat(1, 2; 3, 4) binom(n, k) (a/b)^2 $\n$ overline(x) hat(y) f' underbrace(a, \"n\") $\n$ integral_0^oo e^(-x^2) dif x $\nInline $alpha <= RR, bold(v), cal(L)$, $frac(a, b, style: \"skewed\")$.\n",
    );
    has(
        &tex,
        &[
            "\\[ \\begin{aligned} a & = b \\\\  & = c \\end{aligned} \\]",
            "x = \\begin{cases} 1 \\: \\text{if} \\: y > 0 \\\\ 0 \\end{cases}",
            "\\begin{pmatrix} 1 & 2 \\\\ 3 & 4 \\end{pmatrix} \\binom{n}{k} \\left( \\frac{a}{b} \\right)^2",
            "\\overline{x} \\hat{y} f' \\underbrace{a}_{\\text{n}}",
            "\\int_0^\\infty e^{- x^2} \\, \\mathrm{d} x",
            "$\\alpha \\leq \\mathbb{R} , \\boldsymbol{v} , \\mathcal{L}$",
            "$a / b$",
        ],
    );
}

#[test]
fn what_latex_would_take_as_its_own_stays_text() {
    let (tex, _) = made(
        "- [x] done\n- \\*star\n#table(columns: 1, [a], [\\[b\\]], [\\*c])\n#smallcaps[Small] caps.\n",
    );
    has(
        &tex,
        &[
            "\\item {[}x] done",
            "\\item {*}star",
            "a \\\\\n{[}b] \\\\\n{*}c \\\\",
            "\\textsc{Small} caps",
        ],
    );
}

#[test]
fn signs_are_named_so_that_any_latex_builds_it() {
    let (tex, _) = made("\u{3b1} \u{2264} 5 \u{3bc}m \u{2192} x\u{2082}, a non\u{2011}break.\n");
    has(
        &tex,
        &[
            "% Written by Quoin. Any LaTeX can build it.",
            "\\ensuremath{\\alpha} \\ensuremath{\\leq} 5 \\textmu{}m \\ensuremath{\\rightarrow} x\\textsubscript{2}, a non\\mbox{-}break.",
        ],
    );
    let (tex, _) = made("\u{39b}\u{3ad}\u{3be}\u{3b7}\n");
    has(&tex, &["need LuaLaTeX", "\u{39b}\u{3ad}\u{3be}\u{3b7}"]);
}

#[test]
fn the_authors_are_named_once() {
    let about = "#set document(title: \"Tides\", author: (\"Ada Vale\", \"B & C\"), keywords: \"sea\")\n#title[Tides]\n";
    let (tex, _) = made(&format!("{about}= One\nWords.\n"));
    has(
        &tex,
        &[
            "\\author{Ada Vale \\and B \\& C}",
            "\\hypersetup{pdfauthor={Ada Vale, B \\& C}}",
            "\\hypersetup{pdfkeywords={sea}}",
        ],
    );
    let (tex, _) = made(&format!("{about}Ada Vale, Hull\n= One\nWords.\n"));
    has(&tex, &["\\author{}", "Ada Vale, Hull"]);
}

#[test]
fn pages_on_their_side_and_cells_that_reach_down() {
    let (tex, _) = made(
        "Up.\n#set page(flipped: true)\n#table(columns: (1fr, 1fr), table.cell(rowspan: 2)[a], [b], [c], table.cell(rowspan: 3)[d], [e], [f], [g])\n",
    );
    has(
        &tex,
        &[
            "\\usepackage{multirow}\n\\usepackage{pdflscape}",
            "Up.\n\n\\begin{landscape}",
            "\\multirow{2}{=}{a} & b \\\\\n & c \\\\",
            "\\end{landscape}\n\n\\end{document}",
        ],
    );
    let (tex, _) = made("Up.\n#table(columns: 2, [a], [b])\n");
    assert!(!tex.contains("multirow") && !tex.contains("lscape"));
}

#[test]
fn maths_that_starts_with_a_square_bracket_keeps_it() {
    let (tex, _) =
        made("$ [A, B] &= A B - B A \\ [C] &= D $\n\n$ mat(delim: \"(\", [a], 1; [b], 2) $\n");
    has(
        &tex,
        &[
            "\\begin{aligned} {}[ A , B ] & = A B - B A \\\\ {}[ C ] & = D \\end{aligned}",
            "\\begin{pmatrix} {}[ a ] & 1 \\\\ {}[ b ] & 2 \\end{pmatrix}",
        ],
    );
}

#[test]
fn labels_in_any_letters_are_told_apart() {
    let (tex, _) = made(
        "#set heading(numbering: \"1.\")\n= A <\u{432}\u{432}\u{435}\u{434}>\n= B <gr\u{f6}\u{df}e>\n= C <gr\u{fc}\u{df}e>\n@\u{432}\u{432}\u{435}\u{434}, @gr\u{f6}\u{df}e and @gr\u{fc}\u{df}e\n",
    );
    has(
        &tex,
        &[
            "{A}\\label{label}",
            "{B}\\label{gre}",
            "{C}\\label{gre-2}",
            "\\ref{label}",
            "\\ref{gre}",
            "\\ref{gre-2}",
        ],
    );
}

#[test]
fn a_work_or_an_author_in_other_letters_needs_a_newer_latex() {
    let cited = "One @love:43.\n#bibliography(\"works.bib\")\n";
    has(&made(cited).0, &["Any LaTeX can build it."]);
    let greek = "#set document(author: \"\u{39b}\u{3ad}\u{3be}\u{3b7}\")\nWords.\n";
    has(&made(greek).0, &["need LuaLaTeX"]);
    let work = "One @greek.\n#bibliography(\"works.bib\")\n";
    has(&made(work).0, &["need LuaLaTeX"]);
}

#[test]
fn a_bare_first_page_leaves_code_as_it_is() {
    let page = "#set page(numbering: \"1\", footer: context if here().page() > 1 { align(center, context counter(page).display()) })\n";
    let code = "```tex\n\\maketitle\n```\n";
    let (untitled, _) = made(&format!("{page}\n{code}"));
    assert!(
        untitled.contains("\\begin{document}\n\n\\thispagestyle{empty}\n"),
        "{untitled}"
    );
    assert_eq!(untitled.matches("\\thispagestyle").count(), 1);
    let (titled, _) = made(&format!("{page}\n#title[Tides]\n\n{code}"));
    assert!(titled.contains("\\maketitle\n\\thispagestyle{empty}\n"));
    assert_eq!(titled.matches("\\thispagestyle").count(), 1, "{titled}");
}

#[test]
fn a_heading_that_starts_a_page_is_still_what_the_contents_list() {
    let text = "#show heading.where(level: 1): it => pagebreak(weak: true) + it\n#set heading(numbering: \"1.1\")\n#outline()\n\n= One <one>\n\nWords.\n\n= Two\n\nSee @one.\n";
    let (tex, _) = made(text);
    has(
        &tex,
        &[
            "\\tableofcontents",
            "\\clearpage\n\n\\section{One}\\label{one}\n",
            "\\clearpage\n\n\\section{Two}",
            "\\ref{one}",
        ],
    );
}

/// Issue #547.
#[test]
fn a_smaller_heading_before_the_first_main_one_is_in_the_contents() {
    let (tex, _) = made(
        "#set heading(numbering: \"1.1\")\n#heading(level: 2, numbering: none)[Versions]\n\n#outline()\n\n= One\n\n== Two\n\nWords.\n",
    );
    has(&tex, &["\\tableofcontents"]);
    has_no(&tex, &["\\item"]);
}
