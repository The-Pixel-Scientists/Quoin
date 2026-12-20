# 1. Spike report: can a visual editor own Typst source safely?

- Status: accepted. Aaron chose go, with the three conditions, on 20 December 2026 (#9)
- Date: 20 December 2026

## Question

Quoin's plan rests on one bet: a visual editor can change Typst source
without breaking it or rewriting what it does not understand. If that fails,
the fallback is a template-and-form editor. The spike tests the bet before
any interface work.

## What was built

- `crates/quoin-source`: parses Typst with `typst-syntax` 0.15.1 and maps it
  into owned and locked blocks, with inline chips for locked calls inside
  prose. The rules are in `docs/HOUSE-SUBSET.md`.
- Four edits as text patches: insert text, set heading level, make strong
  and delete. Each patch is reparsed and refused if it adds a syntax error
  or changes locked source.
- A corpus of 80 starting files from Typst Universe templates
  (`tests/corpus`), and CI on Linux, Windows and macOS.

## Results

| Check | Result |
| --- | --- |
| Files that save back byte for byte | 80 of 80 |
| Blocks cover each file with no gaps or overlaps | 80 of 80 |
| Text inserted at the end of every owned block, touching nothing else | every case passes (several hundred) |
| Awkward typed text (`#let`, `= x`, `$`, `//`, `...`, `1.` at line start and more) reads back exactly | 22 of 22 |
| Bytes owned, whole files | 47.5% |
| Bytes owned, document bodies (from the first prose block on) | 68.0% |
| Open a 555 KB document (release build) | 14 ms |
| One keystroke on that document, with full reparse and checks | 21 ms |

The whole-file figure is low because starter files open with template
set-up (`#import`, `#show`, `#set`, configuration), which is meant to be
locked. In the bodies, the commonest locked items were:

- `figure` (42), mostly holding shapes or package calls inside;
- package functions such as `qty` (30), `gls` (7) and `LaTeX` (12);
- `#let`, `#show`, `#set`, `#include` and `#import` lines (about 90 in all);
- `metadata` (24) and template-specific calls.

Widening the subset to `lorem`, `heading`, `align`, `outline`,
`bibliography`, figure kinds, alignments and `sym.` symbols took body
coverage from 64.7% to 68.0% and cut chips from 322 to 223.

## Reading

The safety half of the bet holds: nothing the editor does can change source
it does not own, every file survives a save untouched, and typing is fast
enough for the 100 ms budget even with a full reparse. Incremental reparse
(`typst_syntax::reparse`) is there if larger documents need it.

The coverage half is promising but not yet proven. Starter files are not
real documents. Most of what stays locked in their bodies is either set-up
that should be locked or package functions, which a later step can own by
letting a package or template declare its own functions (as `Config`
already allows for template slots).

## Recommendation

Go, with three conditions for the Foundations phase:

1. Measure 20 or more real documents (theses, papers, reports) before the
   Writer phase starts, aiming for 85% of body bytes owned (#55).
2. Let templates and packages declare which of their functions the editor
   may own, and what their arguments mean (#56).
3. Own figure and table internals (cells, captions, images) properly,
   since they are the largest single locked item (#57).

## Follow-up: real documents

The first condition was measured the same evening (#55): 25 real
documents, 49% of body bytes owned as built and about 80% with template
functions declared. See `docs/HOUSE-SUBSET.md`. The 85% target now rests on
#56, #57 and #58.

## Not yet tested

- Mapping blocks into the ProseMirror editor and back (#12).
- Edits inside tables, figures and maths.
- Undo across patches, and edits from two places at once (source view and
  visual editor).

## Tools

- `cargo run --example stats -- tests/corpus` prints body coverage and the
  commonest locked items.
- `cargo run --release --example speed` times opening and one keystroke.
