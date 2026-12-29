# Architecture

Quoin is one native program: a Tauri 2 shell with the Typst compiler built
in, and a web interface with two panes, the editor and the page preview.

```
Interface (web view)                        Shell (Tauri 2, Rust)
+---------------+  +--------------+         +----------------+  +----------------+  +-----------+
| Editor pane   |  | Page preview |  <--->  | Source mapper  |  | Typst compiler |->| Exporters |
+---------------+  +--------------+         +----------------+  +----------------+  +-----------+
                                                    |                   ^
                                              text patches            source
                                                    v                   |
                                            +---------------------------------+     +----------------+
                                            | Document folder (Typst source)  | <-> | Git, optional  |
                                            +---------------------------------+     +----------------+
```

## The parts

| Part | Built with | What it does |
| --- | --- | --- |
| Interface | React 19, Vite, Tailwind 4, Radix, Fairfold's tokens and components, ProseMirror with Tiptap core, MathLive | The Write, Design and Layout workspaces, the page preview and the source view |
| Source mapper | Rust, `typst-syntax` | Turns each edit into a patch on the exact span of source it is about |
| Typst compiler | `typst`, `typst-pdf`, `typst-svg`, `typst-ide` | Compiles the folder in milliseconds, draws changed pages, maps a click on a page back to the source |
| Exporters | Typst (`typst-pdf`, `typst-svg`, `typst-render`, `typst-html`), plus Quoin's own Word, PowerPoint, EPUB and LaTeX writers, which start from Typst's HTML document so computed text and MathML maths arrive as the reader sees them | PDF, PDF/A, PDF/UA-1, PNG, SVG, web page, Word, PowerPoint, EPUB, LaTeX |
| Assistant connection | Rust, JSON-RPC over stdio | An optional MCP server for an assistant the person brings, off by default |
| Importers | Rust (`crates/quoin-import`), `pulldown-cmark`, `hayagriva` | Read documents written elsewhere into a new document folder |
| Shell | Tauri 2 | Windows, menus and file dialogs, file association, signed updates |

## Interface patterns

The interface follows the same patterns as The Pixel Scientists' other
desktop apps: an app shell with workspace header, command palette,
Preferences dialog, toasts and shortcuts, built on a pinned, unedited copy
of Fairfold's tokens and components. Basic and Expert modes are a stored
preference chosen on first open, not a toggle inside a workspace.

Expert mode adds workspace presets. A preset is data, not code: a TOML file
naming the panels and their docking positions, toolbar items, pinned
commands, shortcut overrides, snippets, the default template and export
presets. Shipped presets are read only and live in the app; edited copies
live in the user's config folder, and a document may carry its own in
`.quoin/presets/`. Every item a preset can name is a registered command or
panel id, so presets cannot run code, and an unknown id is skipped with a
warning rather than breaking the layout.

Shortcut overrides go in a `[shortcuts]` table, one chord per command id,
such as `math = "Mod+Shift+E"`, where `Mod` is Ctrl, or ⌘ on a Mac. Only the
keys the page owns can change. The keys of the desktop menus (New, Open,
Save and the like) and the editor's own (undo, copy, paste) stay put. A
chord that clashes with another command is dropped, from both sides, and
each command keeps its own keys.

A top-level `pinned` list, such as `pinned = ["export", "preview"]`, names
the commands Find anything shows first, before anything is typed. The ids
it may name are listed in `app/src/shell/pinnable.ts`. An `[export]` table,
such as `format = "a-2b"` (and `ppi` for PNG), sets what the Export dialog
starts on with that preset, in place of the last choice used. A `toolbar`
list picks the Insert bar's buttons (ids in `app/src/shell/toolbar.ts`), and
`[[snippets]]` tables (`name`, `text`) hold plain text to paste from it.
Snippets are pasted as words, never run as Typst.

## Comments

Comments live in `.quoin/comments.json` beside the source, never in the
Typst, so the document compiles the same with or without them and git can
merge them like any other text. Each thread is anchored by the words it is
on plus up to 32 characters either side (the web annotation "text quote"
idea) and a hint of where it last was. Edits around the words, in Quoin or
in any other editor, leave them to be found again; if the words themselves
go, the thread stays and is shown as detached until someone deletes it.
The name on each message is the person's own, set in Preferences.

Word files carry them both ways. Going out (`remarks.rs` in `quoin-compile`),
marks are put in Typst's HTML at the words, which it knows the source of.
Coming in (`docx/remarks.rs` in `quoin-import`), the file is read twice, once
with signs where the comments start and end, and the two texts are compared.

A reviewed copy that comes back (`docx/reviewed.rs` in `quoin-import`, and
`reviewed.rs` in `quoin-source`) is matched to the document by its words.
What survives a save was tried with LibreOffice. The words, comments, answers,
tracked changes and bookmarks do. Word's paragraph ids do not, and runs are
split afresh. Bookmarks are not used, since a copy sent before they were added
has none, and the words have been enough. A paragraph is the same one if it
reads the same, in order, or shares at least half its words with one between two
that do. A change is offered only where the words Word started from are still
there. To tell changes made with tracking off, the document is sent to Word again
in memory and the two files are compared.

A PDF carries them out (`pdf_comments.rs` in `quoin-compile`). They are added to
Typst's file as an incremental update, so what Typst wrote stays byte for byte.
Where to put each one comes from the pages, whose letters know their source.

## Grammar

Off until the person chooses who checks. `crates/quoin-grammar` holds Quoin's own
rules, which are word lists. LanguageTool is asked over HTTP by
`src-tauri/src/grammar.rs`, which refuses any address that is not this
computer's. The page (`app/src/app/grammar.ts`) sends each paragraph once, a moment
after the typing stops, with a sign in the place of whatever is not words. What the
person ignores is in `.quoin/grammar.txt`.
[Decision 3](adr/0003-grammar.md) says why there is no larger checker built in.

## Equations in the writing

Typst draws them in the shell (`equations.rs` in `quoin-compile`), each on a page of
its own, after what the file defines, imports and sets for its maths. A mark that
does not show says where its line is, so the drawing stands on the line of the words
around it. One that fails alone has no drawing, and the page shows its source. The
editor still holds the source, which is what a copy takes.

## Assistants

Quoin has no AI in it. Someone who uses an assistant can connect it over the
Model Context Protocol (MCP), and the connection is off until they switch it
on in Preferences. Off, nothing listens.

```
Assistant's app  <-- stdio -->  quoin --mcp  <-- this computer only -->  Quoin, open
```

The assistant's app starts `quoin --mcp`, which opens no window. It answers
the protocol itself and passes each tool call to the Quoin that is open, on
a port of the computer's own loopback address. The port and a fresh secret
are in `assistant-link.json` in the config folder, readable by the person's
account only, and go when the switch does.

The assistant can read the outline, text, template slots and source of the open
documents' `.typ` files, check for problems, and take pictures of pages or the PDF. It
is never told where a document is on the computer, and cannot read data
files, hidden files or anything outside the folder.

Changes have a switch of their own. A change is asked for in words ("in this
block, make this phrase that"), and `crates/quoin-source/src/reading.rs`
turns it into the smallest patch, tries it on a copy and refuses it unless
every other block reads as it did. Locked source is out of reach. The window
makes the change between the person's own edits, so their typing always
wins, and it is one step of undo. It is not saved until they save.

Preferences lists each call by tool, time and outcome. The list stays in
memory and holds no words from a document.

## Unsaved writing

Files change only when the person saves, or has asked Quoin to save by itself. Until then the page sends the shell
a copy of what is unsaved, at most two seconds behind the typing, and
`src-tauri/src/unsaved.rs` keeps one file per window in `unsaved` in the app's
local data folder, which only the person's account can read. It goes when the
writing is saved or the window closes with the person's say. One still there
when its document is opened again was left by a crash, and the page offers it
back as unsaved text, saying so if the saved file has changed since.

A fault in an edit, an export, an import or the drawing of the pages does not
come to that. `src-tauri/src/steady.rs` holds it to that one piece of work, and
the document stays as it was. A panic anywhere else still ends the program.

## Versions

A version is a git commit, made by `crates/quoin-versions` with libgit2
built in, so git need not be installed. The interface says version, not
commit: many writers have never met git, and those who have can use any git
program on the same folder.

- **Nothing is kept until asked.** Saving the first version makes the
  repository, unless the folder is already in one. The panel says first how
  many files that takes in. A folder that holds everything, such as
  Downloads, is refused.
- **Only the document.** Inside a larger repository, a version holds this
  folder's files and no others, and work staged elsewhere stays staged.
- **Going back loses nothing.** Quoin saves a version of how things are,
  puts the older files back, and saves that as a new version on top. No
  history is ever rewritten. If an ignored file would be written over,
  Quoin stops and says so.
- **Nothing runs.** libgit2 runs no hooks and no filter programs, so a
  folder from someone else cannot run code. Files that need such a program
  (Git LFS) are refused rather than stored wrongly.
- **Per document.** Saving a version with every save is kept in the
  repository's own settings (`quoin.versiononsave`), which are not shared.

### Publishing

Publishing is `git push` to one address the person sets: a git website, an
SSH server or a shared folder. Bringing in versions is a fetch and a merge.

- **Nothing is forced.** When the published copy has versions this one does
  not, publishing stops and offers to bring them in. They are joined when no
  lines clash. When some do, the document is left as it was until the person
  has said what to keep in each place (`crates/quoin-versions/src/settle.rs`).
  The answers name the two versions they are for, and are used on no others.
- **Quoin's own lists never clash.** Comments and dictionary words are joined
  entry by entry, since lines joined by git could leave a list nobody can read.
- **libgit2's own network code is not built in.** A website is reached with
  the HTTP client the updater already uses, and an SSH server with the
  computer's own `ssh`, so the person's keys and settings work. Addresses
  that start with plain `http` are refused, except on this computer.
- **A token goes to one address.** It is kept in the system keychain
  (Keychain on a Mac, Credential Manager on Windows, the Secret Service on
  Linux) under that exact address. It is sent only to that scheme, host and
  port. A redirect to another site is stopped before anything is sent. A
  computer with no keychain keeps the token in memory until Quoin closes.
- **The folder's git settings are not trusted.** A document may come from
  someone else, so its settings cannot choose a program, a proxy or another
  place for the token to go.
- **The page never reads a token.** It can hand one to the shell
  (`src-tauri/src/publish.rs`) or have it removed, and nothing more.
- **A first copy arrives whole or not at all.** Opening a published document
  puts it together in a folder beside the one chosen and renames that at the
  end, so nothing is ever written among files already there. Links inside it
  arrive as small text files, since one could lead anywhere on the computer.

### What changed

Comparing two versions draws the later one's pages with the changes marked,
and lists every change beside them. `quoin-source` compares the two texts of
each file, block by block and then word by word, and writes a marked copy for
one compile. `docs/adr/0002-redline.md` says why. An older version is taken
out into a private temporary folder that goes when the comparison closes, so
the document's own folder is never touched.

## Live data

A document can take numbers, tables and charts from CSV, TSV and JSON files
in its folder. The page always shows what the file says now, so a new export
or a rerun analysis changes the document without anyone retyping a number.

The work is done by three Typst functions, `data-value`, `data-table` and
`data-chart`, in `quoin-data.typ`. Quoin puts that file in the document's
folder on first use and never changes it afterwards. The document then
compiles anywhere Typst does, needs no package or network, and keeps drawing
as it did when it was written. The file is under MIT-0, so it places no
conditions on the document it is copied into. `quoin-index.typ`, for an index
and a glossary (#307), is made and licensed the same way.

```typst
#import "/quoin-data.typ": data-value, data-table, data-chart

In Wales #data-value("/data/survey.csv", row: "Wales", column: "share", percent: true) agreed.

#figure(
  data-chart("/data/survey.csv", kind: "bar", x: "region", y: "share"),
  caption: [Agreement by region],
  alt: "Bars for four regions. Northern Ireland is highest at 71%.",
)
```

- A JSON file can hold single values, reached by a path such as
  `"response.rate"`, and tables: a list of records, a list of rows with the
  names first, or a record of columns. `at:` leads to a table further in.
- Rows and list items count from 1. A row can also be named by what its
  first column says, so it is still found after the file is sorted.
- When the file no longer has what the document asks for, Typst stops with a
  message that names the file and the column. It never prints a wrong or
  empty number.
- The shell watches the folder, so a changed file redraws the page. The
  visual editor asks the shell to draw each use with the same functions
  (`draw_data`), so it shows what the page shows.

## Figures from Tally

[Tally](https://github.com/The-Pixel-Scientists/Tally), the statistics app
from the same project, writes the figures of its Report into every project it
saves. [Its docs/FIGURES.md](https://github.com/The-Pixel-Scientists/Tally/blob/main/docs/FIGURES.md)
describes the format. Quoin takes them from there (`src-tauri/src/tally.rs`).

- An analysis is copied into `tally/<project>.json` in the document's folder
  the first time something is taken from it, with its charts beside it as SVG.
  It keeps what Tally says of how it was made: the analysis and its choices,
  the weight and filter, when it was run, and a mark of the data. Rows of data
  are never in it. The file has the shape Tally's own does, less the analyses
  the document does not use. `picture` names a chart's file in place of `svg`,
  and `engine` and `saved_at` are on each analysis, since they may differ.
- On the page it is live data like any other, so nothing new is needed to
  compile it:
  `#data-value("/tally/survey.json", ("results", "a1b2c3", "tables", "Region", "cells", "Wales", "Per cent"))`.
  A figure is asked for by name. One that is not there any more stops the page
  with a message that says so.
- A chart is a picture whose alt text is read from the same file, so the two
  change together.
- Nothing changes by itself. When the document opens and when its window is
  returned to, Quoin holds the copy against the project and says if something
  on the page would read differently. The writer sees each figure before and
  after, and takes the newer ones or not. One analysis is only ever there in
  one version.
- Where a project is stays in Quoin's own settings on that computer. If it is
  beside the document or in its folder, `.quoin/tally.json` has the way there
  too, so both can be moved together. That can never name a drive or another
  computer. Without the project the document still opens, prints and exports.
- A project may come from anyone. Quoin reads it up to a limit and takes a
  chart only if it is a drawing and nothing else: no script, and nothing to
  fetch.

## Citing from Zotero

The citation dialog can search Zotero on the same computer, over the local
API Zotero offers other programs (`localhost:23119`). Its owner has to allow
that in Zotero's settings, and Quoin only reads.

- A cited item is copied into `zotero.bib` in the document's folder, so the
  document compiles without Zotero and on any computer. A `zotero.bib` that
  Quoin did not write is left alone, and Quoin's file is then `zotero-2.bib`.
  Paths to attached files are left out of the copy.
- `.quoin/zotero.json` keeps which item each entry came from. Quoin reads
  those items again when the document opens and when its window is returned
  to, and writes `zotero.bib` only if one changed.
- A citation key never changes once it is used, whatever Zotero calls the
  item later. An item deleted in Zotero, or a library this person cannot
  see, leaves the document's copy as it was.
- A document with no Zotero entries never contacts Zotero unless the person
  chooses it in the dialog.

## Frames on the page

A frame is a box at a fixed place on a page. In the source it is one call on
its own line:

```typst
#import "quoin-frames.typ": frame

#frame(x: 20mm, y: 35mm, width: 60mm, height: 40mm, rotate: 5deg)[Words]
```

- `x` and `y` run from the page's top left corner to the frame's, before it
  is turned. The frame takes no room in the text.
- `frame` comes from `quoin-frames.typ`, a small file Quoin copies into the
  document's folder, so the document compiles the same without Quoin. It is
  under MIT-0, so it places no conditions on the document it is copied into.
- A frame is on the page its call falls on, and moves with the text around
  the call if the text grows. Its words are read at that place, by a screen
  reader too. That is why frames are not drawn in Typst's page foreground,
  which a tagged PDF marks as decoration.
- A frame is drawn over the frames before it in the source. Changing its
  layer makes calls trade places.
- `fill`, `stroke`, `radius`, `inset` and `shape` say how it is drawn. The
  colour and the line are marked as decoration in a tagged PDF, and so is a
  frame that holds nothing, which is a plain shape.
- A picture in a frame is an `image` 100% wide and high, so it fits the frame
  at any size.
- In a web page, Word or LaTeX export, a frame's words and picture go in line,
  since there are no fixed pages, and a plain shape is left out.

Beside each frame the function leaves a note (Typst metadata) of where it
is. After each compile `quoin-compile` reads the notes back, and the shell
matches each to its call, so the interface knows which source to change when
a frame is dragged. A frame whose place is worked out by code, or drawn by a
loop, is shown but cannot be dragged.

In Expert mode, Arrange frames puts a layer over the page preview
(`app/src/frames/`). A drag moves only an outline, and letting go sends one
edit, so it is one undo. Edges snap to the margins, the page's middle, other
frames, and the template's grid: `columns`, `rows` and `gutter` (in
millimetres) under `[grid]` in `template/look.toml`, or twelve columns 5 mm
apart. With no `rows`, frames snap to the lines of the text instead. A frame
let go over another page has its call moved to a paragraph on that page.
Every drag has a keyboard equal: arrow keys, and boxes for exact values. In
Basic mode a frame's words are edited like any others, with no handles.

### Linked frames

Frames with the same `link` share their text. It fills the first, runs on
into the next, and so on, in the order the calls are written, which is the
order of the pages:

```typst
#frame(x: 20mm, y: 35mm, width: 60mm, height: 40mm, link: "story-1")[All the
words, as long as they are.]

#frame(x: 90mm, y: 35mm, width: 60mm, height: 40mm, link: "story-1")[]
```

Typst cannot carry text from one box to another, so `quoin-frames.typ`
measures how much each frame holds and cuts the text there. The first frame
measures for the whole chain and leaves the pieces in a note for the others.

- Paragraphs are cut between words, and lists between or inside items. A
  heading is never left at the end of a frame.
- Tables, pictures, equations and calls move whole, so one taller than its
  frame runs past the frame's edge.
- A single line of a paragraph can be left at the top or the end of a frame.
- Text with no room left runs past the edge of the last frame, and the page
  preview says so.
- Set and show rules among the words apply to the rest of the story, as they
  do in other text.

Words that were cut are written anew by the helper, so Typst no longer knows
where they came from. `quoin-compile` finds them again by the words around
them (`stories.rs`), so a click on the page still lands on the right word.

Taking a frame out of a chain, or deleting it, leaves its words in the
chain. Linked frames keep their order when layers change, since the order of
the calls is also the order of the text.

## The editing model

The editor owns a defined part of Typst, the house subset: paragraphs,
headings, emphasis, lists, tables, figures, footnotes, citations,
cross-references, maths, and calls to the template's own functions for
slots and frames. Anything else stays as a locked code block. It is shown as
a chip, edited in a source drawer, and never rewritten.

Edits are small text patches. A file opened and saved with no changes is
byte-for-byte the same; CI checks this against a corpus of real documents.

## Clauses, and references to items

Typst cannot refer to an item of a list, so a document that does has a rule for it, which
keeps the number of each item as it is drawn (`ITEMS` in `quoin-source/src/items.rs`). A
list that counts under its heading has a numbering function (`CLAUSES`) in its set rule.
Both are written in the document in plain Typst, so it is the same without Quoin. HTML
export does not call such functions, so `quoin-compile/src/numbers.rs` works the numbers
out there, for web pages, EPUB, Word and LaTeX alike.

## Pictures among words

A picture in an item of a list is a paragraph of that item, set in under its words
(`quoin-source/src/steps.rs`), as Typst needs for the numbers to go on after it. The
writing view shows it as a `shot`: a node among the words of the item or the cell, with
its range in the source like a chip has. A picture in a `box` stays on its line.

What else stands on its own in an item, such as a table or code, is drawn by the shell
like an equation (`quoin-compile/src/equations.rs`), with the document's own rules, and is
one node in the writing. One that needs the rest of the document, such as a reference in
it, shows its source.

A line to write on is an empty `box` as wide as what is left of the line, with a `stroke`
at its foot (`quoin-source/src/blanks.rs`). Typst's HTML leaves the stroke out, so
`quoin-compile/src/rules.rs` marks it, and each format draws its own: a tab with a line
before it in Word, `\hrulefill` in LaTeX, CSS in web pages and EPUB.

An empty box to draw in is the same `box` with a height in centimetres and a `stroke` all
round. In Word it is a text box that stands in the line, in LaTeX a `\framebox` as wide as
the line. What is typed after two or more lines, or after an empty box, starts a paragraph
or item of its own (`under_blanks` in `src-tauri/src/editor.rs`).

Words at both sides of a line have `#h(1fr)` between them, as people write it in Typst by
hand. The same file marks it for the exports: a tab that stops at the right in Word,
`\hfill` in LaTeX. In the writing it is a node that `gaps.ts` makes as wide as the room its
line has left, after each edit and when the page gets wider or narrower. With dots up to
the words at the right, as in a menu, it is a `box` that repeats a full stop in place of the
`h`, and goes the same ways: a tab with a dotted leader, `\dotfill`, a dotted border. From a
Word file, `quoin-import/src/docx/tabs.rs` measures the words roughly to say which stop a
tab gets to.

Empty space down the page is `#v(3em)`, or `#v(1fr)` for what the page has left. Typst's
HTML has neither, so `quoin-compile/src/spaces.rs` keeps them for the exports. Word cannot
fill a page, so a document with one of the second kind is laid out once more to see how
high each came out, and Word gets an empty line that is exactly 90% as high: its other
lines are often a little higher than Typst's, and one line too many starts a page. A web
page has no foot, and gets a fixed height. From a Word file such a line, or four or more
empty paragraphs in a row, is space again.

A line round the page is a `rect` as the page's `background` (`quoin-source/src/running.rs`),
known again by its exact words, as DRAFT is in the `foreground`. Word has it as a page
border, LaTeX draws it in the hook for the background, and a web page has it round all
of its words.

## Lines and colours of tables

Each choice in **Lines and shading** is one short `stroke:` or `fill:` value
(`quoin-source/src/table/look.rs`), known again by the same words. Anything else written
there is left as it is. Typst's HTML has neither lines nor colours of tables, so
`quoin-compile/src/table_look.rs` reads them from the table as it is laid out and puts them
on its cells, where the Word, LaTeX, web, EPUB and PowerPoint writers find them. The
height of the rows is room over and under the words in the same way, one of two `inset:`
values, which exports get as a least height for each row and imports know again by the
height that most of the rows have. A table
with the lines that Typst or the template gives every table has nothing said of it, and
each export draws it its own way.

Dragging the edge of a column (`columns.ts` and `columnDrag.ts` in the visual editor) sends
one new `columns:` value: shares such as `1.4fr` when the table is as wide as the text, and
per cent of it when not. A column added to such a table has the average of the others
(`add_width` in `quoin-source/src/table.rs`).

## Packages

A document may import packages from Typst Universe. Those on the computer
are used as they are. For any other, Typst's error names it, and the interface
offers to fetch it (`src-tauri/src/packages.rs`).

- **Nothing without a yes.** The question names every package the document's
  files import that is missing. The packages those need in turn are only
  known once they are here, so the question says they come too, and Quoin
  names all that came.
- **Typst's own folders.** Packages go in the cache folder where the Typst
  program keeps them, so each is fetched once for all.
- **An archive is not trusted.** Only plain files and folders are unpacked,
  never over one another, never outside the package's folder, and only up to
  a size. It is unpacked beside its place and moved there once it is whole and
  its manifest names the package that was asked for.
- **What a package can do** is up to Typst, which gives its code no files but
  the package's own and no network.

## Large pictures

Typst keeps every picture unpacked while a document is open, which for a photo from a
phone is 36 MB. The pages on screen are therefore set with photos that have fewer dots
(`lighter.rs`), and the visual editor shows the same ones. They are as large on the page
to a hundred thousandth, or they are left alone, so that no line can move between the
preview and an export. Exports read the files as they are, through `ExportWorld`.
**Smaller file, to send by email** gives an export pictures with 200 dots to the inch at
the size they are drawn (`smaller.rs`).

A cropped picture is a new file beside the whole one (`crop.rs`), named so that the way
back can be found. One that is turned (`turn.rs`) is too, and is always made from the
picture as it was, however often it is turned.

## Import

Importing makes a new document folder and never changes the original. Each
format has a reader that produces the same model of blocks and runs, and one
writer turns that model into Typst in the house subset, so the visual editor
can edit everything that came across. Pictures are copied into `assets/`.
Anything that could not come across is listed for the person once the
document opens; nothing is left out silently.

From Word it takes what is written and what each part is, not how Word laid
it out. Headings, lists, captions, cross-references, footnotes, equations,
tables and pictures become Typst's own. A style the document made for itself
becomes a function in `main.typ`, listed in `quoin.toml` so the visual editor
offers it by name. Page size, margins, page numbers, text size and the
colour of headings come across; fonts, headers, footers and columns do not.
Tracked changes are taken as accepted. `.docx`, `.docm` and `.dotx` files
open; macros are never read.

LibreOffice's own files (`.odt`, `.ott`) are first made into the parts of a
Word file, in memory, and the Word reader reads those (`src/odt` in
`quoin-import`). The two say much the same things in other words, so all that
the one reader finds holds for both, and a fix to it is a fix to both.

Rich text (`.rtf`) goes the same way (`src/rtf`). It says how each paragraph
looks in full, where Word says how one differs from its style, so the reader
writes down the difference. A file without styles gets one from how most of
its words look.

A web page (`.html`, `.htm`, `.xhtml`) is read into a tree by html5ever, the
parser of the Servo browser, and `src/web` goes through that. It takes the
part that the page calls its main one, and the plainest rules of its styles,
as those are what programs write that save a document as a page. No script
runs and nothing is fetched. The HTML in Markdown goes the same way.

From LaTeX it takes the document described, not the page TeX would make.
Macros and environments the document defines unfold as they are read;
packages are not run, so a command only a package knows leaves its words
behind and is in the list. Sections, labels and references, citations and
their BibTeX file, theorems, units, tables and figures come across, and so
do the files it includes. Only LaTeX's own kinds of file are read that way,
and never by an absolute path.

TeX maths in Markdown and LaTeX becomes Typst maths. A command the converter does not
know shows as its own name in the equation, and is in that list.

Quoin has its own readers rather than bundling Pandoc (decided 22 December
2026, #26). Pandoc reads more, but it is a separate program of about
200 MB to ship, sign and update on each system, and its Typst would still
need rewriting to fit the house subset.

## A document

A document is a folder: `main.typ`, chapter files, a template package,
`assets/`, a bibliography (BibTeX or Hayagriva), data files, and
`quoin.toml` for settings. Git is optional. Where the folder is a git
repository, Quoin shows its history and can push to any remote.

`quoin.toml` is optional. Its keys so far:

```toml
main = "main.typ"     # the file to compile; must stay inside the folder
fonts = ["fonts"]     # font folders inside the document, searched first

[editor]              # names the visual editor may treat as house functions
functions = ["note", "theorem"]
values = ["accent"]
```

A document's template is a Typst package in its `template/` folder, whose
`typst.toml` declares the same lists, and its slots, under `[tool.quoin]`.
[Templates](TEMPLATES.md) is the format. The page preview compiles with
`sys.inputs.quoin` set to `"preview"`, which is how a template knows to show
its empty slots; exports leave it out.

## Decisions

- **Typst underneath, LaTeX as an export.** Typst's source is regular enough
  for a visual editor to change without breaking, it compiles in
  milliseconds inside the app, and it produces tagged PDF natively. LaTeX
  export serves journals and LaTeX users.
- **Own a subset, lock the rest.** Trying to understand all of Typst breaks
  on real files. Owning a subset and locking the rest keeps hand-written
  source safe.
- **One native program.** No separate runtime to install; Typst is a Rust
  library compiled into the shell.
- **Tauri, not Electron.** Smaller installers, at the cost of testing
  WebKitGTK on Linux with care.

## Packaging

| System | Installer | Signing |
| --- | --- | --- |
| Windows 10 and 11 | NSIS `.exe`, per user, no admin rights; MSI for IT teams | None |
| macOS 12 and later | `.dmg` per architecture | A seal of its own, which is not a certificate |
| Linux | AppImage, `.deb`, `.rpm` | None |

There is no paid certificate, so Windows and macOS warn people the first time and
[Installing Fairfold Quoin](INSTALL.md) says what to press. Updates inside the app
carry a signature of their own, and a release lists its files' checksums.

Every release carries a software bill of materials, a licence inventory and
its lockfiles.
