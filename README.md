# Quoin

A friendly writer and page layout app for Windows, macOS and Linux, made by
The Pixel Scientists.

Quoin feels like a word processor and grows into page layout. Underneath,
every document is plain [Typst](https://typst.app/docs/) source in a folder,
so nothing is locked in a binary format, the history fits in git, and the
file still opens in ten years. It installs from one file, works offline, and
needs no account or subscription.

A quoin (said "coin") is the wedge a printer uses to lock type into a page.

## Status

Quoin is at the planning stage. There is nothing to install yet. The
[plan](docs/PLAN.md) says what it will be and the [roadmap](docs/ROADMAP.md)
says when, with a beta planned for 14 May 2027 and v1.0 for 10 September
2027.

## What it will do

- **Write.** Styles, headings, lists, tables, figures, footnotes, maths,
  citations from BibTeX or Zotero, and cross-references, with the finished
  pages beside the text as you type.
- **Design.** Page templates with named slots, like master pages: a cover, a
  two-column body, a pull quote, a figure panel. Pour text and pictures in.
- **Lay out.** Free frames dragged and sized on the page, snapping to the
  grid.
- **Use live data.** Numbers, tables and charts read from CSV or JSON files
  in the document folder, so a rerun of your analysis updates the text.
- **Export.** PDF (including PDF/A and tagged PDF/UA-1), Word, PowerPoint,
  EPUB, web page, LaTeX, PNG and SVG. Import from Word, Markdown
  and LaTeX.
- **Keep the source.** One click shows the Typst source, and any Typst file
  opens. Anything the editor does not understand is kept exactly as written.

Quoin has no AI built in, no accounts and no telemetry. It reaches the
network only to fetch a Typst package you ask for, check for updates (which
you can switch off), or push to a git remote you set up. Citing from Zotero
talks only to the copy of Zotero on your own computer. If you want an
assistant, you can connect your own over MCP; the connection is off until you
switch it on.

## Guides

[How to use Quoin](docs/guide/README.md): getting started, templates, frames,
data, versions, importing, exporting and connecting an assistant.

## How it is built

- **Typesetting.** The [Typst](https://github.com/typst/typst) compiler,
  running inside the app as a Rust library.
- **Shell.** [Tauri 2](https://v2.tauri.app/): windows, menus, file dialogs,
  updates.
- **Interface.** React, Tailwind and Radix with a ProseMirror editor, in the
  [Fairfold](https://github.com/The-Pixel-Scientists/Fairfold) style: ink on
  paper, one accent colour, light and dark schemes, and WCAG 2.2 AA.

[Architecture](docs/ARCHITECTURE.md) has the detail.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems through
[SECURITY.md](SECURITY.md), never in a public issue.

## Licence

The software is licensed under the
[GNU Affero General Public License v3.0 or later](LICENSE). Documentation in
`docs/` is licensed under [CC BY 4.0](LICENSE-docs). [NOTICE](NOTICE) lists
anything adopted from another project.

Using Quoin, and owning the documents you make with it, carries no
obligation. The licence's conditions apply only to people who distribute a
changed version of the app.
