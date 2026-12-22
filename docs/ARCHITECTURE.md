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
| Exporters | Typst (`typst-pdf`, `typst-svg`, `typst-render`, `typst-html`), plus Quoin's own Word and LaTeX writers, which start from Typst's HTML document so computed text and MathML maths arrive as the reader sees them | PDF, PDF/A, PDF/UA-1, PNG, SVG, web page, Word, LaTeX |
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
  document's folder, so the document compiles the same without Quoin.
- A frame is on the page its call falls on, and moves with the text around
  the call if the text grows. Its words are read at that place, by a screen
  reader too. That is why frames are not drawn in Typst's page foreground,
  which a tagged PDF marks as decoration.
- A frame is drawn over the frames before it in the source. Changing its
  layer makes calls trade places.
- In a web page, Word or LaTeX export, a frame's words go in line, since
  there are no fixed pages.

Beside each frame the function leaves a note (Typst metadata) of where it
is. After each compile `quoin-compile` reads the notes back, and the shell
matches each to its call, so the interface knows which source to change when
a frame is dragged. A frame whose place is worked out by code, or drawn by a
loop, is shown but cannot be dragged.

## The editing model

The editor owns a defined part of Typst, the house subset: paragraphs,
headings, emphasis, lists, tables, figures, footnotes, citations,
cross-references, maths, and calls to the template's own functions for
slots and frames. Anything else stays as a locked code block. It is shown as
a chip, edited in a source drawer, and never rewritten.

Edits are small text patches. A file opened and saved with no changes is
byte-for-byte the same; CI checks this against a corpus of real documents.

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

A template package can declare the same `[editor]` lists under
`[tool.quoin]` in its `typst.toml`.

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
| Windows 10 and 11 | NSIS `.exe`, per user, no admin rights; MSI for IT teams | Authenticode |
| macOS 12 and later | `.dmg` per architecture | Developer ID, notarised |
| Linux | AppImage, `.deb`, `.rpm` | Signed checksums |

Every release carries a software bill of materials, a licence inventory and
its lockfiles.
