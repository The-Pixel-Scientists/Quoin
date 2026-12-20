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

## How it looks and works

Quoin shares one interface family with The Pixel Scientists' other desktop
apps, so someone who knows one knows the others:

- Fairfold's tokens and components: ink on paper, one accent colour (for
  Quoin, a printer's red), light, dark and system schemes, WCAG 2.2 AA.
- A command palette on Ctrl+K (Cmd+K on a Mac) that reaches every action.
- Preferences on Ctrl+, for the scheme, updates, dictionaries and mode.
- Native menus and file dialogs, toasts for results, drop a file anywhere
  to open or insert it, and keyboard shortcuts listed in the palette.
- **Basic and Expert modes.** Basic is the guided path: start from a
  template, write in the Write workspace, pour content into slots, and
  export, with no source view. Expert adds the Design and Layout
  workspaces' fine controls, the source view and locked-block editing. The
  person chooses on first open; the choice persists and changes in
  Preferences.
- **Workspace presets in Expert mode.** Expert people arrange the
  interface for the way they work: which panels show and where, the toolbar,
  pinned palette commands, shortcuts, snippets, the default template and
  export presets. Quoin ships presets for common ways of working (Writer,
  Academic, Designer, Editor and Technical); each can be duplicated, edited,
  renamed and switched from the palette. A preset is a small TOML file, so it
  can be shared, kept in a document folder for a repeat job, or reset to the
  shipped version. Basic mode keeps one fixed layout.

The interface follows [our interface principles](INTERFACE-PRINCIPLES.md),
shared by every product we build and each backed by published research.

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

- No AI built in. People can bring their own assistant through an optional
  MCP server (#50), off by default.
- No telemetry and no accounts.
- No hosted service. Sharing is a file, a PDF or a git remote of your
  choice.

## Rules

- A file opened and saved with no changes is byte-for-byte the same.
- The editor never rewrites source it does not own.
- No document text, file name or path goes into a log.
- UK English, plain words, no em dashes.
