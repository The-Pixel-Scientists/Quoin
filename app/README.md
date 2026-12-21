# Quoin's interface

The window, the editor and the page preview, in React 19, Vite, Tailwind 4
and Radix, on Fairfold's design tokens and components, shared with our other
desktop apps so they look and behave alike. The Tauri shell (`src-tauri/`)
loads it; on its own it runs in a browser on a sample document whose page
was recorded when the app was built.

```sh
pnpm install
pnpm dev          # http://localhost:5174, on the sample document
pnpm test         # Vitest: the window, preferences, contrast and accessibility
pnpm typecheck
pnpm build        # app/dist, which the shell bundles
```

Node 22.12 or later and pnpm 10. To run the desktop app, from `src-tauri/`:
`cargo tauri dev`.

## Layout

| Folder | What it holds |
| --- | --- |
| `src/fairfold/` | Fairfold's tokens, base styles, typeface and a few components, copied unchanged |
| `src/app/` | The window's state, the shell connection (`backend.ts`), preferences and the document sheet |
| `src/shell/` | Side column, command palette, Preferences, first open, messages and shortcuts |
| `src/editor/` | The editing pane (the visual editor over the house subset arrives with issue #12) |
| `src/preview/` | The page preview: Typst's SVG pages at a zoom the person sets |
| `src/ui/` | Quoin's own small parts: mark and icons |
| `src/sample/` | The browser's sample document and its recorded page |

## How the shell is reached

Every call is a Tauri command on the window's own document (see
`src-tauri/src/document.rs`): `open_document`, `new_document`,
`save_document_as`, `read_file`, `write_file`, `set_source`, `compile`,
`export_pdf`, and `jump_from_click` and `jump_from_cursor`, which link a
point on a page to the text that drew it and back. `compile` takes the hashes of the pages the interface already
holds and sends back only the pages that changed. Paths are relative to the
document folder and the shell refuses any that would leave it.

To record the sample page again after changing `src/sample/main.typ`:

```sh
cargo run --release -p quoin-compile --example render -- app/src/sample > app/src/sample/pages.json
```

## How Fairfold's interface is shared

The files under `src/fairfold/` are exact copies, pinned to the Fairfold
commit in `src/fairfold/fairfold.json`; `src/fairfold-copies.test.ts` fails if
one is edited here. To take Fairfold's latest:

```sh
pnpm fairfold:sync ../path/to/Fairfold
```

Quoin's additions go in `src/quoin.css` (checked in both schemes by
`tokens.test.ts`) and `src/ui/`.

## Design rules

- The same window as our other apps: side column, sheet, Ctrl+K (Cmd+K) to
  find anything, Preferences on Ctrl+, and messages at the foot.
- Basic or Expert is asked once, on first open, and changed in Preferences.
  Expert adds controls; it never moves one that Basic has.
- The page is dark ink on light paper in both schemes unless the person
  chooses otherwise. The editing view has its own reading font and size,
  separate from the document's fonts.
- Each edit is drawn again at once, with no wait timer. When the document
  has an error, the last good pages stay, dimmed, and the problem is listed
  with a button that selects the text it is about.
