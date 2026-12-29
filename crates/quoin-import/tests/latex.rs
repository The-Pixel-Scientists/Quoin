// SPDX-License-Identifier: AGPL-3.0-or-later
//! LaTeX documents become Typst that compiles and the visual editor can
//! edit (#26). `latex/harbour.tex` is a whole report in three files.

mod common;

use std::path::Path;

use common::{Folder, check};
use quoin_import::{Imported, import};

/// Reads `body` as the inside of a document, with `setup` before it.
fn with(setup: &str, body: &str) -> Imported {
    let folder = Folder::new();
    let text = format!(
        "\\documentclass{{article}}\n{setup}\n\\begin{{document}}\n{body}\n\\end{{document}}\n"
    );
    folder.write("paper.tex", text.as_bytes());
    let imported = import(&folder.path("paper.tex")).unwrap();
    check(&imported);
    imported
}

/// What `body` becomes, past the settings at the top.
fn body(setup: &str, body: &str) -> (String, Vec<String>) {
    let imported = with(setup, body);
    let text = imported
        .main
        .lines()
        .skip_while(|l| l.starts_with("#set ") || l.starts_with("#show "))
        .collect::<Vec<_>>()
        .join("\n");
    (text.trim().to_string(), imported.notes)
}

#[test]
fn a_report_in_three_files() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/latex/harbour.tex");
    let imported = import(&path).unwrap();
    check(&imported);
    if std::env::var_os("QUOIN_WRITE_SAMPLE").is_some() {
        std::fs::write(path.with_extension("typ"), &imported.main).unwrap();
    }
    assert_eq!(imported.main, include_str!("latex/harbour.typ"));
    let files: Vec<&str> = imported.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(files, ["assets/quay.png", "references.bib"]);
    assert_eq!(
        imported.notes,
        [
            "Quoin does not know \\unknowncmd, so only the words in it came across.",
            "Nothing in the document is labelled “nope”, so references there show as ??.",
            "Theorems and the like are numbered as written, so their numbers do not change when you add one.",
        ]
    );
}

#[test]
fn macros_unfold() {
    let (text, notes) = body(
        "\\newcommand{\\port}{Port Ann}\n\\newcommand{\\by}[2][noon]{by #1 on #2}\n\\def\\pair#1#2{#2 then #1}\n\\newenvironment{note}{\\textbf{Note:} }{ (end)}\n\\usepackage{xspace}\\newcommand{\\mma}{MMA\\xspace}",
        "At \\port{} \\by{Monday} or \\by[dusk]{Friday}; \\pair{two}{one}. \\mma data, \\mma.\n\n\\begin{note}Wear a hat.\\end{note}",
    );
    assert_eq!(
        text,
        "At Port Ann by noon on Monday or by dusk on Friday; one then two. MMA data, MMA.\n\n*Note:* Wear a hat. (end)"
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn lists_count_as_latex_counts_them() {
    let inner = r"\begin{enumerate}\item two\label{two}\begin{enumerate}\item three\label{three}\end{enumerate}\end{enumerate}";
    let (text, _) = body(
        r"\usepackage{enumitem}",
        &format!(
            r"\begin{{enumerate}}\item one {inner}\end{{enumerate}}
See \ref{{two}}, \ref{{three}} and \ref{{four}}.
\begin{{enumerate}}[label=(\roman*), nosep]\item\label{{four}} four\end{{enumerate}}
\begin{{enumerate}}[a)]\item five\end{{enumerate}}"
        ),
    );
    assert_eq!(
        text,
        "#set enum(numbering: \"1.a.i.\")\n\n+ one\n  + two <two>\n    + three <three>\n\nSee #ref(<two>), #ref(<three>) and #ref(<four>).\n\n#set enum(numbering: \"(i)\")\n\n+ four <four>\n\n#set enum(numbering: \"a)\")\n\n1. five"
    );
    // The way without a package, for one list and for all.
    let (text, _) = body(
        r"\renewcommand{\labelenumi}{(\Alph{enumi})}",
        r"\begin{enumerate}\item one\end{enumerate}
\begin{enumerate}\renewcommand\labelenumi{\roman{enumi}.}\item two\end{enumerate}",
    );
    assert_eq!(
        text,
        "#set enum(numbering: \"(A)\")\n\n+ one\n\n#set enum(numbering: \"i.\")\n\n1. two"
    );
}

#[test]
fn an_index_is_made_again_from_the_words_marked_for_it() {
    let imported = with(
        "\\usepackage{makeidx}\n\\makeindex",
        r#"The wall\index{harbour!walls} of \emph{Elan}\index{elan@\'Elan|textbf}, \index{ships|(}ships\index{ships|)} and quays\index{quay|see{harbour}}\index{what"!}.

\printindex"#,
    );
    check(&imported);
    assert!(
        imported.main.ends_with(
            "#import \"/quoin-index.typ\": index-mark, index-list\n\n\
             The wall#index-mark(\"walls\", under: \"harbour\") of _Elan_#index-mark(\"\u{c9}lan\"), \
             #index-mark(\"ships\")ships and quays#index-mark(\"what!\").\n\n\
             #index-list(title: none, columns: 2)\n"
        ),
        "{}",
        imported.main
    );
    assert_eq!(body("", "None. \\printindex").0, "None.");
}

#[test]
fn endless_macros_stop() {
    for setup in [
        "\\newcommand{\\a}{\\a}",
        "\\newcommand{\\a}{x\\a\\a}",
        "\\newcommand{\\a}{\\b\\b}\\newcommand{\\b}{\\a\\a}",
        "\\newcommand{\\a}{\\textbf{\\a}}",
        "\\newcommand{\\a}{\\footnote{\\a}}",
        "\\newenvironment{e}{\\begin{e}}{\\end{e}}\\newcommand{\\a}{\\begin{e}x\\end{e}}",
    ] {
        with(setup, "Before.\n\n\\a after.");
    }
}

#[test]
fn deep_nesting_and_broken_files_are_safe() {
    let deep = |open: &str, close: &str| {
        let text = format!("{}x{}", open.repeat(5000), close.repeat(5000));
        with("", &text);
    };
    deep("{", "}");
    deep("\\textbf{", "}");
    deep("\\footnote{", "}");
    deep("\\begin{quote}", "\\end{quote}");
    deep("\\begin{itemize}\\item ", "\\end{itemize}");
    deep("$", "$");

    // A file cut off anywhere still opens.
    let whole = include_str!("latex/harbour.tex");
    let folder = Folder::new();
    for cut in (0..whole.len()).step_by(97) {
        folder.write("paper.tex", &whole.as_bytes()[..cut]);
        check(&import(&folder.path("paper.tex")).unwrap());
    }
}

#[test]
fn files_outside_latex_are_not_read() {
    let folder = Folder::new();
    folder.write("paper/secret.txt", b"private words");
    folder.write("shared.tex", b"Shared words.");
    folder.write("paper/loop.tex", b"Round. \\input{loop}");
    folder.write("elsewhere/secret.tex", b"private words");
    // TeX names files with forward slashes on every system.
    let secret = folder.path("elsewhere/secret.tex");
    let secret = secret.display().to_string().replace('\\', "/");
    let text = format!(
        "\\begin{{document}}\n\\input{{secret.txt}}\\input{{{secret}}}\\input{{../shared}}\\input{{loop}}\n\\end{{document}}"
    );
    folder.write("paper/paper.tex", text.as_bytes());
    let imported = import(&folder.path("paper/paper.tex")).unwrap();
    check(&imported);
    assert!(!imported.main.contains("private"), "{}", imported.main);
    assert!(imported.main.contains("Shared words."), "{}", imported.main);
    assert!(imported.main.contains("Round."), "{}", imported.main);
    assert_eq!(imported.notes.len(), 1, "{:?}", imported.notes);
    assert!(imported.notes[0].contains("secret.txt"));
}

#[test]
fn words_that_look_like_typst_stay_words() {
    let (text, _) = body(
        "",
        "Pay \\$5 \\#1 at a@b.org, \\_so\\_ *this* and = that <x> [y] \\texttt{let x = \"a\"}.",
    );
    assert_eq!(
        text,
        "Pay \\$5 \\#1 at a\\@b.org, \\_so\\_ \\*this\\* and = that \\<x> \\[y\\] `let x = \"a\"`."
    );
}

#[test]
fn citations_keep_their_shape() {
    let folder = Folder::new();
    folder.write("own.bib", include_bytes!("latex/refs.bib"));
    folder.write(
        "paper.tex",
        br"\documentclass{article}\begin{document}
\textcite{lee2020} and \parencite[p.~4]{reyes}, \cite{gone}.
\bibliographystyle{ieeetr}\bibliography{own}
\end{document}",
    );
    let imported = import(&folder.path("paper.tex")).unwrap();
    check(&imported);
    assert!(
        imported.main.contains(
            "#cite(<lee2020>, form: \"prose\") and #cite(<reyes>, supplement: [p.~4]), \\[gone\\]."
        ),
        "{}",
        imported.main
    );
    assert_eq!(
        imported.notes,
        ["No bibliography has “gone”, so its key is in square brackets."]
    );
}

#[test]
fn headers_and_footers_come_from_what_the_packages_are_told() {
    let page = |setup: &str| {
        let imported = with(setup, "Words.");
        let page = imported.main.lines().find(|l| l.starts_with("#set page("));
        let page = page.unwrap().trim_start_matches("#set page(paper: \"a4\"");
        (page.to_string(), imported.notes)
    };
    let none: [String; 0] = [];
    let is = |setup: &str, page_set: &str| {
        assert_eq!(
            page(setup),
            (page_set.to_string(), none.to_vec()),
            "{setup}"
        );
    };
    is("", ", numbering: \"1\")");
    is("\\pagestyle{empty}", ")");
    is("\\pagenumbering{gobble}", ")");
    is("\\pagenumbering{roman}", ", numbering: \"i\")");
    // Set, but never asked for.
    is("\\lhead{Draft}", ", numbering: \"1\")");
    is(
        "\\pagestyle{fancy}\\lhead{Harbour \\& \\textbf{quay}}",
        ", numbering: \"1\", header: [Harbour & quay])",
    );
    is(
        "\\pagestyle{fancy}\\fancyhf{}\\fancyhead[RO]{Tides}\\fancyfoot[LE,RO]{Page \\thepage\\ of \\pageref{LastPage}}",
        ", numbering: \"1 of 1\", number-align: right, header: [Tides], footer: align(right, [Page #context counter(page).display(both: true)]))",
    );
    // The heading that a page is under is what Quoin puts there too (#445).
    let (line, notes) = page(
        "\\fancyhf{}\\fancyhead[C]{\\nouppercase{\\leftmark}}\\fancyhead[R]{\\thepage}\\pagestyle{fancy}",
    );
    assert!(
        line.starts_with(", numbering: \"1\", number-align: top"),
        "{line}"
    );
    assert!(line.contains("query(heading.where(level: 1))"), "{line}");
    assert_eq!(notes, none);
    is("\\ihead{Trust}\\ohead{}\\cfoot{}", ", header: [Trust])");
    assert_eq!(
        page("\\pagestyle{fancy}\\fancyhead[L]{\\includegraphics{logo}}\\fancyhead[LE]{Ann}\\fancyfoot[L]{One}\\fancyfoot[R]{Two}"),
        (
            ", numbering: \"1\", footer: grid(columns: (1fr, auto, 1fr), [One · Two], context counter(page).display()))".into(),
            vec![
                "The header and footer in Quoin are words, the same on every page. Left out: “Ann” and a picture.".into(),
                "The words of the header or footer are now one after another: “One · Two”. You can change them in Settings.".into(),
            ]
        )
    );
    // A logo is left out, and the words beside it are not.
    assert_eq!(
        page("\\pagestyle{fancy}\\fancyhead[L]{\\includegraphics*[height=1cm]{logo} Trust}\\fancyhead[LE]{\\includegraphics{old} Ann}\\fancyfoot{}"),
        (
            ", header: [Trust])".into(),
            vec!["The header and footer in Quoin are words, the same on every page. Left out: “Ann” and a picture.".into()]
        )
    );
}

#[test]
fn a_twocolumn_article_keeps_what_is_across_both() {
    let across =
        "\\twocolumn[\\maketitle\\begin{abstract}Boats at night.\\end{abstract}]\nThe tide turns.";
    let imported = with("\\title{Tides}", across);
    assert_eq!(imported.main.matches("Boats at night.").count(), 1);
    assert!(imported.main.contains("\n\nThe tide turns."));
    assert!(imported.main.contains("columns: 2"), "{}", imported.main);
}

#[test]
fn line_numbers_leave_no_words() {
    for command in ["\\linenumbers", "\\linenumbers[1]", "\\linenumbers*"] {
        let (text, notes) = body("\\usepackage{lineno}", &format!("{command}\n\nWords."));
        assert_eq!((text.trim(), notes), ("Words.", vec![]), "{command}");
    }
}

#[test]
fn only_the_first_page_can_be_bare() {
    let bare = |body: &str| {
        let imported = with("\\usepackage{pdflscape}", body);
        imported.main.contains("here().page() > 1")
    };
    let page = "\\begin{landscape}\\thispagestyle{empty}Wide.\\end{landscape}";
    assert!(bare("\\thispagestyle{empty}Words."));
    assert!(bare(page));
    // Past the first page, in something or not.
    let words = "Words.\n\n".repeat(8);
    assert!(!bare(&format!("{words}{page}")));
    assert!(!bare(&format!("{words}\\thispagestyle{{empty}}More.")));
}

#[test]
fn words_across_the_pages_come_as_they_print() {
    let marked = |setup: &str| {
        let imported = with(setup, "Words.");
        let page = imported.main.lines().find(|l| l.starts_with("#set page"));
        let page = page.unwrap_or_default();
        let words = page.split_once("20%), \"").map(|(_, w)| w);
        let words = words.and_then(|w| w.split('"').next()).unwrap_or_default();
        (words.to_string(), imported.notes)
    };
    let is = |setup: &str, words: &str| {
        assert_eq!(marked(setup), (words.to_string(), vec![]), "{setup}");
    };
    is("\\usepackage{draftwatermark}", "DRAFT");
    is("\\usepackage[text=Sample]{draftwatermark}", "Sample");
    is(
        "\\usepackage{draftwatermark}\\SetWatermarkText{Not yet}",
        "Not yet",
    );
    // Turned off, whatever it would say.
    is("\\usepackage[final]{draftwatermark}", "");
    is(
        "\\usepackage[stamp=false]{draftwatermark}\\SetWatermarkText{Not yet}",
        "",
    );
    is(
        "\\usepackage{draftwatermark}\\DraftwatermarkOptions{stamp=false}",
        "",
    );
    is(
        "\\usepackage[stamp=false]{draftwatermark}\\DraftwatermarkOptions{stamp=true,text=Sample}",
        "Sample",
    );
    for first in ["firstpage", "firstpageonly=true"] {
        assert_eq!(
            marked(&format!("\\usepackage[{first}]{{draftwatermark}}")),
            (
                String::new(),
                vec!["The watermark “DRAFT” was left out.".into()]
            )
        );
    }
}

#[test]
fn contents_go_as_deep_as_they_went() {
    let text = "\\tableofcontents\n\\section{One}\n\\subsection{Two}\n\\subsubsection{Three}";
    let first = |setup: &str| {
        let (text, _) = body(setup, text);
        text.split("\n\n").next().unwrap().to_string()
    };
    assert_eq!(first(""), "#outline()");
    assert_eq!(first("\\setcounter{tocdepth}{2}"), "#outline(depth: 2)");
}

#[test]
fn appendices_and_lists_of_figures_come_along() {
    let (text, notes) = body(
        "",
        "\\listoffigures\\listoftables\n\\section{One}\n\\appendix\n\\section{More}\\label{m}\nSee Appendix~\\ref{m}.",
    );
    assert_eq!(
        text,
        "#outline(title: [List of Figures], target: figure.where(kind: image))\n\n#outline(title: [List of Tables], target: figure.where(kind: table))\n\n= One\n\n#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)\n\n= More <m>\n\nSee Appendix~#ref(<m>, supplement: none)."
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn an_appendix_with_no_numbers_has_no_letters() {
    let (text, _) = body("", "\\section*{One}\\appendix\\section*{Extra}");
    assert_eq!(text, "= One\n\n= Extra");
}

#[test]
fn headings_numbered_by_hand_are_not_numbered_twice() {
    let (text, notes) = body(
        "\\setcounter{secnumdepth}{0}",
        "\\section{1 Summary}\\label{one}\nSee \\hyperref[one]{Section 1} and \\hyperref[gone]{this}.",
    );
    assert_eq!(
        text,
        "= 1 Summary <one>\n\nSee #link(<one>)[Section 1] and this."
    );
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("“this”"), "{notes:?}");
}

#[test]
fn a_file_that_is_not_text_is_refused() {
    let folder = Folder::new();
    folder.write("paper.tex", b"PK\x03\x04\x00\x00\x08");
    assert!(import(&folder.path("paper.tex")).is_err());
}

#[test]
fn landscape_pages_are_turned() {
    let wide = "One.\n\\begin{landscape}Wide.\\end{landscape}\nThree.";
    let (text, _) = body("\\usepackage{pdflscape}", wide);
    assert_eq!(
        text,
        "One.\n\n#set page(flipped: true)\n\nWide.\n\n#set page(flipped: false)\n\nThree."
    );
}

#[test]
fn footnotes_whose_text_comes_later_go_where_their_marks_are() {
    let (text, notes) = body(
        "",
        "One\\footnotemark{} and two\\footnotemark.\\footnotetext{First.}\\footnotetext{Second.}\n\n\\begin{tabular}{l}Tide\\footnotemark[7]\\end{tabular}\\footnotetext[7]{High.}\n\nNone\\footnotemark[9].",
    );
    assert_eq!(
        text,
        "One#footnote[First.] and two#footnote[Second.].\n\n#table(\n  columns: 1,\n  stroke: none,\n  [Tide#footnote[High.]],\n)\n\nNone."
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn headings_are_numbered_as_the_document_says() {
    let numbering = |class: &str, setup: &str, text: &str| {
        let folder = Folder::new();
        let text =
            format!("\\documentclass{{{class}}}{setup}\\begin{{document}}{text}\\end{{document}}");
        folder.write("paper.tex", text.as_bytes());
        let imported = import(&folder.path("paper.tex")).unwrap();
        check(&imported);
        let line = imported.main.lines().find(|l| l.contains("set heading("));
        line.unwrap().to_string()
    };
    let text = "\\section{A}\\subsection{B}";
    for (class, setup, text, pattern) in [
        ("article", "", text, "1.1"),
        (
            "article",
            "\\renewcommand{\\thesection}{\\Roman{section}}",
            text,
            "I.1",
        ),
        (
            "article",
            "\\renewcommand\\thesection{\\arabic{section}.}\\renewcommand{\\thesubsection}{\\thesection\\alph{subsection})}",
            text,
            "1.a)",
        ),
        // Neither can be said in one pattern.
        (
            "article",
            "\\renewcommand{\\thesubsection}{\\alph{subsection}}",
            text,
            "1.1",
        ),
        (
            "article",
            "\\renewcommand{\\thesection}{\\thesection}",
            text,
            "1.1",
        ),
        (
            "book",
            "\\renewcommand{\\thechapter}{\\Alph{chapter}}",
            "\\chapter{A}\\section{B}",
            "A.1",
        ),
        // What an appendix changes is not for the headings before it.
        (
            "article",
            "",
            "\\section{A}\\appendix\\renewcommand{\\thesection}{\\Roman{section}}\\section{B}",
            "1.1",
        ),
    ] {
        let expected = format!("#set heading(numbering: \"{pattern}\")");
        assert_eq!(numbering(class, setup, text), expected, "{setup}");
    }
}

#[test]
fn floats_and_lists_the_document_makes() {
    let (text, notes) = body(
        "\\usepackage{newfloat}\\DeclareFloatingEnvironment[name=Map,listname={All maps}]{chart}\\newfloat{listing}{tbp}{lol}\\floatname{listing}{Listing}",
        "\\listof{chart}{Maps}\\listoflistings\n\\begin{chart}Sea\\caption{A sea}\\label{s}\\end{chart}\nSee Map~\\ref{s}.\n\\begin{listing}\\begin{verbatim}\nx\n\\end{verbatim}\\caption{Code}\\end{listing}",
    );
    assert_eq!(
        text,
        "#outline(title: [Maps], target: figure.where(kind: \"map\"))\n\n#outline(title: [List of Listings], target: figure.where(kind: raw))\n\n#figure(\n  [Sea],\n  caption: [A sea],\n  kind: \"map\",\n  supplement: [Map],\n) <s>\n\nSee #ref(<s>).\n\n#figure(\n  [```\n  x\n  ```],\n  caption: [Code],\n  kind: raw,\n)"
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn a_numbered_list_can_pass_over_numbers() {
    let (text, _) = body(
        "",
        "\\begin{enumerate}\\item One\\begin{enumerate}\\setcounter{enumii}{2}\\item Three\\end{enumerate}\\setcounter{enumi}{4}\\item Five\\item Six\\end{enumerate}",
    );
    assert_eq!(
        text,
        "#set enum(numbering: \"1.a.\")\n\n+ One\n  3. Three\n5. Five\n+ Six"
    );
}

#[test]
fn lines_across_the_page_are_lines() {
    let (text, notes) = body(
        "",
        "One\\hrule height 1pt Two\n\n\\noindent\\rule{0.8\\textwidth}{0.4pt}\n\nA \\rule{0pt}{3ex}strut and \\rule{1cm}{1cm} box.\n\n\\hrule\nThree",
    );
    assert_eq!(
        text,
        "One\n\n#line(length: 100%)\n\nTwo\n\n#line(length: 100%)\n\nA strut and box.\n\n#line(length: 100%)\n\nThree"
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn a_note_on_the_title_or_an_author_is_kept() {
    let (text, notes) = body(
        "",
        "\\title{Tides\\footnotemark[2]}\\author{A. Smith\\footnotemark[1]}\\maketitle\\footnotetext[1]{University of Hull}\\footnotetext[2]{With thanks.}\n\nWords.",
    );
    assert_eq!(
        text,
        "#title[Tides#footnote[With thanks.]]\n\nA. Smith\n\nUniversity of Hull\n\nWords."
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn what_goes_round_several_citations_is_kept() {
    let folder = Folder::new();
    folder.write(
        "w.bib",
        b"@book{a, title={A}, year=2001}\n@book{b, title={B}, year=2002}\n",
    );
    let cited = |cites: &str| {
        let text = format!(
            "\\documentclass{{article}}\\usepackage{{biblatex}}\\addbibresource{{w.bib}}\\begin{{document}}{cites}.\n\\printbibliography\\end{{document}}"
        );
        folder.write("paper.tex", text.as_bytes());
        let imported = import(&folder.path("paper.tex")).unwrap();
        check(&imported);
        let line = imported.main.lines().find(|l| l.contains("#cite("));
        line.unwrap().to_string()
    };
    assert_eq!(
        cited("\\cites()(p. 5){a}{b}"),
        "#cite(<a>)#cite(<b>, supplement: [p. 5])."
    );
    assert_eq!(
        cited("\\cites(see)(for more)[3]{a}[5]{b}"),
        "see #cite(<a>, supplement: [3])#cite(<b>, supplement: [5]) for more."
    );
}

#[test]
fn numbers_made_of_very_many_numbers_are_left_at_once() {
    let many = |of: &str, by: &str| format!("\\renewcommand{{\\the{of}}}{{{}}}", by.repeat(20_000));
    let setup = many("subsection", "\\thesection") + &many("subsubsection", "\\thesubsection");
    let (text, _) = body(&setup, "\\section{A}\\subsection{B}\\subsubsection{C}");
    assert_eq!(text, "= A\n\n== B\n\n=== C");
}

const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"30\" height=\"20\"/>";

/// `floats` with a picture for them, past the settings.
fn pictured(class: &str, floats: &str) -> String {
    let folder = Folder::new();
    folder.write("a.svg", SVG.as_bytes());
    let text = format!(
        "\\documentclass{class}\n\\usepackage{{subcaption,svg}}\n\\begin{{document}}\n{floats}\n\\end{{document}}\n"
    );
    folder.write("paper.tex", text.as_bytes());
    let imported = import(&folder.path("paper.tex")).unwrap();
    check(&imported);
    assert_eq!(imported.notes, Vec::<String>::new());
    let main = imported.main.split("\n\n");
    let main: Vec<&str> = main.skip_while(|b| b.starts_with("#set ")).collect();
    main.join("\n\n").trim_end().to_string()
}

#[test]
fn pictures_side_by_side_each_keep_their_own_caption_and_label() {
    let text = pictured(
        "{article}",
        "See \\ref{low} and \\ref{high}.\n\n\\begin{figure}[ht]\\centering\n\\begin{minipage}[t]{0.49\\linewidth}\\centering\\includegraphics[width=\\linewidth]{a.svg}\\caption{Low water}\\label{low}\\end{minipage}\\hfill\n\\begin{minipage}[t]{0.49\\linewidth}\\centering\\includegraphics[width=\\linewidth]{a.svg}\\captionof{figure}{High water}\\label{high}\\end{minipage}\n\\end{figure}",
    );
    assert_eq!(
        text,
        "See #ref(<low>, supplement: none) and #ref(<high>, supplement: none).\n\n#grid(\n  columns: (1fr, 1fr),\n  gutter: 1em,\n  [#figure(\n    image(\"assets/a.svg\"),\n    caption: [Low water],\n  ) <low>],\n  [#figure(\n    image(\"assets/a.svg\"),\n    caption: [High water],\n  ) <high>],\n)"
    );
}

#[test]
fn the_parts_of_a_figure_have_letters() {
    let text = pictured(
        "{article}",
        "See Figure~\\ref{b}, page~\\pageref{b}.\n\n\\begin{figure}\n\\begin{subfigure}{0.6\\textwidth}\\includegraphics[width=\\textwidth]{a.svg}\\caption{Morning}\\label{a}\\end{subfigure}\n\\begin{subfigure}{0.38\\textwidth}\\includegraphics[width=\\textwidth]{a.svg}\\caption{Evening}\\label{b}\\end{subfigure}\n\\caption{A day}\\label{day}\n\\end{figure}",
    );
    assert_eq!(
        text,
        "See #ref(<day>)b, #ref(<day>, form: \"page\").\n\n#figure(\n  grid(\n    columns: (0.6fr, 0.38fr),\n    gutter: 1em,\n    [#image(\"assets/a.svg\")],\n    [#image(\"assets/a.svg\")],\n  ),\n  caption: [A day: (a) Morning, (b) Evening],\n) <day>"
    );
}

#[test]
fn a_row_across_the_columns_takes_no_number() {
    let text = pictured(
        "[twocolumn]{article}",
        "\\begin{figure*}\n\\begin{minipage}{0.5\\textwidth}\\includegraphics{a.svg}\\caption{One}\\end{minipage}%\n\\begin{minipage}{0.5\\textwidth}\\includegraphics{a.svg}\\caption{Two}\\end{minipage}\n\\end{figure*}",
    );
    assert!(text.starts_with("#figure(\n  grid(\n"), "{text}");
    assert!(
        text.ends_with("  ),\n  numbering: none,\n  placement: auto,\n  scope: \"parent\",\n)"),
        "{text}"
    );
}

#[test]
fn a_note_beside_a_picture_is_no_part_of_it() {
    let text = pictured(
        "{article}",
        "\\begin{figure}\n\\begin{minipage}{\\linewidth}\\includegraphics{a.svg}\\end{minipage}\n\\begin{minipage}{0.9\\linewidth}Note: a thing.\\end{minipage}\n\\caption{With a note}\n\\end{figure}",
    );
    assert_eq!(
        text,
        "#figure(\n  image(\"assets/a.svg\"),\n  caption: [With a note],\n)\n\nNote: a thing."
    );
}

#[test]
fn parts_in_parts_without_end_are_safe() {
    let deep = "\\begin{center}".repeat(3000);
    let nested = "\\begin{minipage}{1cm}\\caption{a}\\end{minipage}".repeat(300);
    with(
        "",
        &format!("\\begin{{figure}}{deep}{nested}\\end{{figure}}"),
    );
    let parts = "\\begin{minipage}{1cm}\\caption{a}\\begin{figure}".repeat(500);
    with(
        "",
        &format!("\\begin{{figure}}{parts}{parts}\\end{{figure}}"),
    );
}

#[test]
fn pictures_that_share_a_caption_stand_side_by_side() {
    let two = |width: &str| {
        let one = format!("\\includegraphics[width={width}\\textwidth]{{a.svg}}");
        let floats = format!("\\begin{{figure}}\n{one}\n{one}\n\\caption{{Two}}\n\\end{{figure}}");
        pictured("{article}", &floats)
    };
    let row = "#figure(\n  grid(\n    columns: (1fr, 1fr),\n    gutter: 1em,\n    [#image(\"assets/a.svg\")],\n    [#image(\"assets/a.svg\")],\n  ),\n  caption: [Two],\n)";
    assert_eq!(two("0.48"), row);
    // Small ones stay small.
    assert_eq!(two("0.2"), row.replace("a.svg\"", "a.svg\", width: 40%"));
    assert!(two("0.9").contains("columns: (1fr,)"));
}

#[test]
fn the_language_is_the_one_the_document_is_mostly_in() {
    let of = |setup: &str, words: &str| {
        let main = with(setup, words).main;
        let start = main.find("lang: \"").unwrap() + 7;
        main[start..start + 2].to_string()
    };
    for (setup, words, language) in [
        ("\\usepackage[main=german, english]{babel}", "Worte.", "de"),
        ("\\usepackage[english, vietnamese]{babel}", "Words.", "vi"),
        (
            "\\usepackage[bidi=basic]{babel}\n\\babelprovide[import, main]{hebrew}\n\\babelprovide[import]{french}",
            "המעבורת",
            "he",
        ),
        ("\\usepackage{ctex}", "夜间渡轮", "zh"),
    ] {
        assert_eq!(of(setup, words), language, "{setup}");
    }
}

#[test]
fn what_fills_a_line_has_words_at_the_right() {
    // #424.
    let (words, _) = body(
        "",
        "\\textbf{Master \\hfill 2019}\n\nWhy? \\hspace*{\\fill} three marks\n\nOver\\hfill\\\\ the page\\hfill\n\nNear \\hspace{1em} by",
    );
    let expected = [
        "*Master #h(1fr) 2019*",
        "Why? #h(1fr) three marks",
        "Over \\ the page",
        "Near by",
    ];
    assert_eq!(words, expected.join("\n\n"));
}

#[test]
fn empty_space_down_the_page_stays() {
    // #427.
    let (words, _) = body(
        "",
        "\\begin{titlepage}\\centering\\vspace*{2cm}\nAwarded to\\\\[1.5cm]\nSam Lowe\n\n\\vfill\nMay 2026\n\\vfill\n\\end{titlepage}\n\\newpage\nWords.\\vspace{2mm}\n\n\\begin{itemize}\\item One\\vspace{3cm}\\end{itemize}\\vspace{\\stretch{2}}\nFoot.\\vfill",
    );
    let expected = [
        "#v(2cm)",
        "#align(center)[Awarded to]",
        "#v(1.5cm)",
        "#align(center)[Sam Lowe]",
        "#v(1fr)",
        "#align(center)[May 2026]",
        // Both share what the page has left, so the last has a say too.
        "#v(1fr)",
        "#pagebreak()",
        "Words.",
        "- One",
        "#v(2fr)",
        "Foot.",
        "#v(1fr)",
    ];
    assert_eq!(words, expected.join("\n\n"));

    // With none further up it holds nothing apart.
    let (words, _) = body("", "Words.\n\n\\vfill\n\\newpage\nMore.\\vfill");
    assert_eq!(words, "Words.\n\n#pagebreak()\n\nMore.");
}

#[test]
fn a_line_that_ends_with_linebreak_ends_there() {
    // #480. With less than 4 it is only a hint.
    let (words, _) = body(
        "",
        "One\\linebreak two\\linebreak[4] three\\linebreak[2] four",
    );
    assert_eq!(words, "One \\ two \\ three four");
}

#[test]
fn paragraphs_hang_as_tex_and_a_package_have_them() {
    let (text, notes) = body(
        "\\usepackage{hanging}",
        "One.\n\n\\hangindent=2em \\hangafter=1 \\noindent Two.\n\nThree.\n\n\\begin{hangparas}{.5in}{1}\nFour.\n\nFive.\n\\end{hangparas}\n\nSix.\n\n\\hangindent 1cm\\hangafter-2 Seven.",
    );
    let at = text.find("One.").unwrap();
    assert_eq!(
        text[at..],
        *"One.\n\n#hanging-indent[Two.]\n\nThree.\n\n#hanging-indent-2[Four.]\n\n#hanging-indent-2[Five.]\n\nSix.\n\nSeven."
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn columns_of_a_set_width_keep_their_shares() {
    let columns = |table: &str, spec: &str| {
        let inside = format!("\\begin{{{table}}}{spec}\na & b \\\\\n\\end{{{}}}", {
            table.split('}').next().unwrap()
        });
        let (text, _) = body("\\usepackage{tabularx}", &inside);
        let line = text.lines().find(|l| l.contains("columns: ")).unwrap();
        line.trim().trim_end_matches(',').to_string()
    };
    // As Quoin writes them, in brackets of their own.
    let ours = "{>{\\hsize=0.667\\hsize\\linewidth=\\hsize}X>{\\hsize=1.333\\hsize}X}";
    let across = "tabularx}{\\linewidth";
    assert_eq!(columns(across, ours), "columns: (1fr, 2fr)");
    assert_eq!(columns(across, "{XX}"), "columns: (1fr, 1fr)");
    assert_eq!(
        columns(across, "{p{0.25\\textwidth}X}"),
        "columns: (1fr, 3fr)"
    );
    assert_eq!(columns("tabular", "{p{4cm}|m{8cm}}"), "columns: (1fr, 2fr)");
    // One as wide as its words, or two that leave most of the line.
    assert_eq!(columns("tabular", "{lp{8cm}}"), "columns: 2");
    assert_eq!(columns("tabular", "{p{2cm}p{3cm}}"), "columns: 2");
}

/// The words from the first heading on, and how the first pages count.
fn counted(tex: &str) -> (String, bool) {
    let folder = Folder::new();
    folder.write("paper.tex", tex.as_bytes());
    let imported = import(&folder.path("paper.tex")).unwrap();
    check(&imported);
    let main = imported.main;
    let from = main.find("\n= ").unwrap();
    (
        main[from..].trim().to_string(),
        main.contains("numbering: \"i\""),
    )
}

#[test]
fn the_numbers_of_pages_start_again() {
    let again = |to: &str, look: &str, from: u8| {
        format!("#pagebreak({to}){look}\n#counter(page).update({from})\n#pagebreak(weak: true)")
    };
    let arabic = "\n#set page(numbering: \"1\")";
    let article = |between: &str| {
        counted(&format!(
            "\\documentclass{{article}}\\begin{{document}}\\pagenumbering{{roman}}\\section{{A}}One.{between}\\section{{B}}Two.\\end{{document}}"
        ))
    };
    for between in [
        "\\newpage\\pagenumbering{arabic}",
        "\\clearpage\n\\pagenumbering{arabic}\n\\setcounter{page}{1}\n",
        "\\pagenumbering{arabic}\\newpage ",
        "\\clearpage\\setcounter{page}{1}\\pagenumbering{arabic}",
    ] {
        let there = format!("= A\n\nOne.\n\n{}\n\n= B\n\nTwo.", again("", arabic, 1));
        assert_eq!(article(between), (there, true), "{between}");
    }
    // Only the number, and one that LaTeX changes halfway down a page.
    let there = format!("= A\n\nOne.\n\n{}\n\n= B\n\nTwo.", again("", "", 5));
    assert_eq!(article("\\newpage\\setcounter{page}{5}"), (there, true));
    let there = "= A\n\nOne.\n\n= B\n\nTwo.".to_string();
    assert_eq!(article("\\pagenumbering{arabic}"), (there, false));

    // A book has commands for it, and its preface has no number.
    let book = |options: &str| {
        counted(&format!(
            "\\documentclass[{options}]{{book}}\\begin{{document}}\\frontmatter\\tableofcontents\\chapter{{Preface}}Thanks.\\mainmatter\\chapter{{Tides}}One.\\backmatter\\chapter{{After}}Last.\\end{{document}}"
        ))
    };
    for (options, to) in [("a4paper", "to: \"odd\""), ("openany", "")] {
        let (words, roman) = book(options);
        assert!(roman);
        let main = again(to, arabic, 1);
        assert!(words.starts_with("= Preface <"), "{words}");
        assert!(
            words.contains(&format!("\n\n{main}\n\n= Tides\n\n")),
            "{words}"
        );
    }
}

#[test]
fn boxes_stay_boxes() {
    let setup = "\\usepackage[most]{tcolorbox}\n\\definecolor{sea}{HTML}{0B62C4}\n\\tcbset{calm/.style={colback=sea!10}}\n\\newtcolorbox{keypoint}[2][]{colback=green!5!white,colframe=green!50!black,title={#2},#1}\n\\newtcbtheorem{law}{Law}{calm}{lw}\n\\newmdenv[backgroundcolor=yellow!20,hidealllines=true]{aside}";
    let read = |inside: &str| {
        let imported = with(setup, inside);
        check(&imported);
        let at = imported.main.find("Before.").unwrap();
        let text = imported.main[at..].trim_end().to_string();
        (text, common::styles(&imported), imported.notes)
    };
    let (text, styles, notes) = read(
        "Before.\n\\begin{keypoint}{Mind the \\emph{step}}\nIt is wet.\n\\begin{itemize}\\item Go slow\\end{itemize}\n\\end{keypoint}\nAfter.\n\n\\begin{tcolorbox}[calm]\nFlat calm.\n\n\\tcblower\n\nThen wind.\n\\end{tcolorbox}\n\n\\begin{aside}\nOne.\n\\end{aside}\n\n\\begin{leftbar}\nTwo.\n\nThree.\n\\end{leftbar}",
    );
    assert_eq!(
        text,
        "Before.\n\n#keypoint[\n\n*Mind the _step_*\n\nIt is wet.\n\n- Go slow\n\n]\n\nAfter.\n\n#boxed[\n\nFlat calm.\n\nThen wind.\n\n]\n\n#aside[One.]\n\n#boxed-2[\n\nTwo.\n\nThree.\n\n]"
    );
    assert_eq!(notes, Vec::<String>::new());
    for colour in ["#f2fff2", "#008000", "#e7eff9", "#ffffcc", "#000000"] {
        assert!(styles.contains(colour), "{colour} in {styles}");
    }
    // One in a list is what is most like it there.
    let (text, ..) =
        read("Before.\n\\begin{itemize}\\item A\n\\begin{framed}B\\end{framed}\\end{itemize}");
    assert!(text.contains("- A\n\n  #quote(block: true)[B]"), "{text}");
    let (text, ..) = read(
        "Before. See law~\\ref{lw:tide}.\n\n\\begin{law}{Tides}{tide}\nThey turn.\n\\end{law}",
    );
    assert!(
        text.contains("See law~1.\n\n#law[*Law 1* (Tides). They turn.]"),
        "{text}"
    );
}

#[test]
fn larger_and_smaller_words_keep_their_size() {
    let (text, notes) = body(
        "",
        "\\begin{center}{\\Huge\\bfseries My Thesis\\par}\\end{center}\n\n\\section{\\large Heading}\n\nPlain {\\small smaller} and {\\fontsize{20}{24}\\selectfont big} words.\n\n\\begin{table}\\small\\begin{tabular}{ll}a & b\\\\ c & {\\footnotesize d}\\end{tabular}\\end{table}\n\n\\large Large. \\normalsize Usual.",
    );
    for words in [
        "#text(size: 2.5em)[*My Thesis*]",
        "= Heading",
        "Plain #text(size: 0.9em)[smaller] and #text(size: 2em)[big] words.",
        "[a], [b],",
        "#text(size: 0.8em)[d]",
        "#text(size: 1.25em)[Large.] Usual.",
    ] {
        assert!(text.contains(words), "{words} in {text}");
    }
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn a_part_of_the_page_in_columns_is_read() {
    // #501.
    let made = |body: &str| {
        let main = with(
            "\\usepackage{multicol}",
            &format!("Before.\n{body}\nAfter."),
        )
        .main;
        let words = main.split_once("Before.\n\n").unwrap().1;
        words.strip_suffix("\n\nAfter.\n").unwrap().to_string()
    };
    let two = "\\begin{multicols}{2}[Across both.]\nOne.\n\\columnbreak\n\nTwo.\n\\end{multicols}";
    assert_eq!(
        made(two),
        "Across both.\n\n#columns(2, gutter: 2em)[\n\nOne.\n\n#colbreak()\n\nTwo.\n\n]"
    );
    // Quoin has two or three.
    let four = "\\begin{multicols*}{4}\nOne.\n\\end{multicols*}";
    assert_eq!(made(four), "#columns(3, gutter: 2em)[\n\nOne.\n\n]");
    // A box in a list or in columns has none of its own.
    let inside = "\\begin{multicols}{2}\n\\begin{multicols}{2}\nOne.\n\\columnbreak\n\nTwo.\n\\end{multicols}\n\\end{multicols}";
    assert_eq!(
        made(inside),
        "#columns(2, gutter: 2em)[\n\nOne.\n\nTwo.\n\n]"
    );
    let list = "\\begin{itemize}\n\\item One.\n\\begin{multicols}{2}\nTwo.\n\\end{multicols}\n\\end{itemize}";
    assert_eq!(made(list), "- One.\n\n  Two.");
}

#[test]
fn colours_behind_cells_and_words_on_their_side() {
    // #542.
    let (text, notes) = body(
        "\\usepackage[table]{xcolor}",
        r"\begin{tabular}{ll}
\rowcolor{gray!20} Name & Score \\ \hline
\rule{0pt}{40pt}\multirow[t]{2}{*}{\cellcolor{yellow}Both} & \cellcolor[HTML]{FF4136}5 \\
 & \begin{sideways}Up it goes\end{sideways} \\
Rest & \rotatebox[origin=c]{-90}{Down} \\
\end{tabular}",
    );
    for cell in [
        "table.cell(rowspan: 2, fill: rgb(\"#ffff00\"))[Both]",
        "table.cell(fill: rgb(\"#ff4136\"))[5]",
        "[#rotate(-90deg, reflow: true)[Up it goes]]",
        "[#rotate(90deg, reflow: true)[Down]]",
        "table.header(table.cell(fill: rgb(\"#e6e6e6\"))[Name]",
    ] {
        assert!(text.contains(cell), "no {cell} in {text}");
    }
    assert_eq!(notes, Vec::<String>::new());
    // The colours that Quoin has for every other row are one setting.
    let (text, _) = body(
        "",
        r"\rowcolors{3}{gray!5}{white}
\begin{tabular}{l}
Name \\ \hline
A \\
B \\
C \\
D \\
\end{tabular}",
    );
    assert!(text.contains("calc.even(y) { luma(242) }"), "{text}");
    assert!(!text.contains("table.cell"), "{text}");
}

/// Issue #546.
#[test]
fn a_table_has_the_lines_that_it_has_in_latex() {
    let lines = |spec: &str, rows: [&str; 3]| {
        let [over, under, last] = rows;
        let table = format!(
            "\\begin{{tabular}}{{{spec}}}\n{over}Boat & Trips \\\\\n{under}Ada & 4 \\\\\n{under}Bea & 7 \\\\\n{last}\\end{{tabular}}"
        );
        let main = body("", &table).0;
        let stroke = main.lines().find(|l| l.contains("stroke:"));
        stroke.map(|l| l.trim().to_string())
    };
    let line = "\\hline\n";
    let level = Some("stroke: (x: none, y: 0.5pt),".to_string());
    assert_eq!(lines("ll", [""; 3]), Some("stroke: none,".into()));
    assert_eq!(lines("ll", [line; 3]), level);
    // Those of a grid, and those at the top and the bottom alone, go by the
    // look of the document.
    assert_eq!(lines("|l|l|", [line; 3]), None);
    assert_eq!(lines("ll", ["\\toprule\n", "", "\\bottomrule\n"]), None);
}

/// Issue #572.
#[test]
fn a_percent_sign_in_an_address_is_no_comment() {
    let text = "\\newcommand{\\see}[1]{(see #1)}\n\\see{\\href{https://a.org/b%20c}{it}} and \\url{https://a.org/%\n   long}, not % this\n\\lstinline{a % b} but \\mintinline{py}{7 % 2}.";
    let main = body("", text).0;
    assert!(
        main.trim_end().ends_with(
            "(see #link(\"https://a.org/b%20c\")[it]) and #link(\"https://a.org/long\"), not `a % b` but `7 % 2`."
        ),
        "{main}"
    );
}
