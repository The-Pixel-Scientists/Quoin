# 2. How Quoin shows what changed between two versions

- Status: proposed, with the code that does it (#40)
- Date: 22 December 2026

## Question

A writer wants to see what changed since a version: words added and words
taken out, on the page, the way an editor marks up a proof. Quoin's versions
are git commits of Typst source. Where should the comparison happen?

## Choices

1. **Compare the source as text**, as git programs do. Exact, and quick to
   build. It shows markup rather than the document, and one changed word
   marks a whole paragraph, since Typst source often has a paragraph on one
   line.
2. **Compare the finished pages** as pictures or as text taken from a PDF. It
   needs no knowledge of Typst. One added line moves everything after it, so
   most of the document looks changed.
3. **Mark the changes in the source, then draw it.** The mapper already
   knows the blocks and words of a document, so it can compare those and
   write a marked copy for one compile.
4. **Keep track while typing**, as Word does. It misses every change made in
   another editor, by another person or by a script, and it puts
   bookkeeping in the document.

## Decision

The third. `quoin_source::redline` takes the older and newer text of a file
and answers with the newer text, marked, and a list of the changes.

- **The marked copy is the newer text with pieces put in between.**
  Everything it sets up still works, and nothing in it is rewritten. It is
  never saved.
- **Removed text goes in as plain text.** What it was made of, such as a
  picture, a label or a function, may no longer exist.
- **Blocks are matched first, then words.** Blocks that share enough words
  are the same block, changed. Tables, footnotes, figures and calls to a
  template's functions are looked into, as far as the content blocks they
  are given.
- **Added is blue and underlined. Removed is red and struck through.** Never
  colour alone.
- **What a page cannot show is listed.** A changed setting, a definition or
  a picture's file has no words to mark. The list beside the pages holds
  every change, and is what a screen reader reads.
- **A change that will not draw is left unmarked.** A template's function may
  look closely at what it is given and fail on a mark. Quoin finds the change
  at fault, draws the page without marking it, and says so in the list.

## Results

- All 80 template files and 25 real documents, with words changed and
  blocks taken out, give a marked copy with no new syntax errors
  (`crates/quoin-source/tests/redline_corpus.rs`).
- Every marked copy of the real documents that stand alone compiled at once:
  39 of 39 (`crates/quoin-compile/tests/redline_corpus.rs`, run in CI with
  the exports).

## What it does not do

- Say who made each change. The list of versions does that.
- Accept or reject single changes. Going back to a version is whole.
- Follow a paragraph that moved: it is shown as removed in one place and
  added in the other.
- Keep the page breaks. Removed words take up room, so the marked pages run
  longer than the document.
