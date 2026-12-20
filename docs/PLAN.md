# Plan

What Quoin is, what v1.0 holds and how it is built. The
[roadmap](ROADMAP.md) says when.

Last updated 20 December 2026.

## What Quoin is

A desktop app for Windows, macOS and Linux that feels like a word processor
and grows into page layout, with plain Typst source underneath as the real
document. It is for people who write reports, papers, theses, briefings and
newsletters, and want a finished-looking page without a subscription, an
account or a fight with the layout.

## Why it is needed

No tool today is open source, works on plain-text source, handles both
writing and layout, and is pleasant for someone who has never seen markup.
Word processors fight layout; layout tools are expensive or hard going;
LaTeX and Typst editors put markup first. The open Typst editors that exist
each cover one slice: writing only, or templates on one system.

## How it grows

1. **Write.** Structured writing with styles, headings, lists, tables,
   figures, footnotes, citations, cross-references and visual maths, with
   the page preview updating as you type.
2. **Design.** Page templates with named slots. Text and pictures are poured
   into slots from a panel.
3. **Lay out.** Free frames dragged, sized and rotated on the page, snapping
   to the template's grid.
4. **Linked text frames.** Text that flows from one box into another. Parked
   until steps 1 to 3 have users.

## What v1.0 holds

- Writing: styles, headings, lists, tables, figures, footnotes, captions,
  cross-references, outline panel, find and replace, spelling.
- Maths: visual input, with Typst maths in the source view.
- Citations: BibTeX and Hayagriva files, CSL styles, a Zotero export watched
  for changes.
- Templates: a starter gallery, slots, and a template editor for colours,
  fonts, margins and grid.
- Layout: free frames with snapping, rotation, layering, images and shapes.
- Live data: values, tables and charts read from CSV or JSON in the folder.
- Review: comments stored beside the source; history and compare from git.
- Export: PDF, PDF/A, PDF/UA-1, PNG, SVG, Word, web page and LaTeX.
- Import: Word and Markdown, and any Typst file.
- Accessibility: tagged PDF, alt text prompts, a heading order check, and
  keyboard access to everything.
- Signed installers and updates for all three systems.

## After v1.0

Linked text frames, text wrap round shapes, tracked changes shown as a
redline between two git versions, EPUB and slides, a live Zotero link, and
LaTeX import.

## Out of scope on purpose

- No AI features.
- No telemetry and no accounts.
- No hosted service. Sharing is a file, a PDF or a git remote of your
  choice.

## Rules

- A file opened and saved with no changes is byte-for-byte the same.
- The editor never rewrites source it does not own.
- No document text, file name or path goes into a log.
- UK English, plain words, no em dashes.
