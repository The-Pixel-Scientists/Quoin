# Quoin's desktop shell

Tauri 2, with the Typst compiler built in through `crates/quoin-compile`.
One window per document; the interface in `app/` runs inside it.

| File | What it does |
| --- | --- |
| `src/document.rs` | Open, new and Save As for document folders; reading, writing and compiling them (issues #10 and #14) |
| `src/files.rs` | Recent documents (`recent.json` in the config folder), files the system asks Quoin to open, the save dialog |
| `src/menu.rs` | The native menu bar, file dialogs and new windows |
| `src/update.rs` | Signed updates and the ways to switch the check off (see `UPDATES.md`) |
| `icons/` | App icons, made from `icons/source/` (see its README) |

```sh
cargo test -p quoin               # the shell's own tests
cargo tauri dev                   # the app, against pnpm dev in app/
cargo tauri build                 # installers for this system
```

On Linux the shell needs WebKitGTK 4.1 and GTK 3 development packages
(`libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev`).

## Opening documents

A document is a folder with a main file, `main.typ` unless the folder's
`quoin.toml` names another (`main = "thesis.typ"`). `quoin.toml` can also
list folders of fonts that travel with the document (`fonts = ["fonts"]`,
the default); paths must stay inside the folder. Opening a `.typ` file
opens the whole document when its folder, or one above it, has
`quoin.toml`; otherwise the file is the document on its own. A
`quoin.toml` that cannot be read is reported, not ignored. `.typ` files are
associated with Quoin as an alternate editor, so Quoin appears in Open With
without taking over a default the person already chose.

Folders open from the file manager too (#89), again without Quoin becoming
the default for them: "Open with Fairfold Quoin" on a folder, or inside one, in
File Explorer (written by both Windows installers from `windows/`, removed
on uninstall); a folder dropped on the Dock icon on macOS
(`public.folder`, as a viewer of alternate rank); and Open With on Linux
(`inode/directory` in the desktop file). A folder with no `main.typ` and
no `quoin.toml` starts from its only Typst file; with none, or several,
Quoin says so rather than guessing.

A second launch (a double-clicked file, or `quoin path`) hands its documents
to the running app, which opens the first in the front window.

## Installers

| System | Installer |
| --- | --- |
| Windows | NSIS `.exe`, per user with no admin rights, and an MSI for IT teams. The MSI's `upgradeCode` in `tauri.conf.json` must never change |
| macOS | One `.dmg` per chip: Apple silicon and Intel |
| Linux | AppImage, `.deb` and `.rpm` |

`.github/workflows/installers.yml` builds them on every push to main and on
pull requests labelled `installers`.

Nothing in the shell uses the network except the update check. Typst
packages are read from the folders where Typst keeps them on this computer;
a package that is not there is reported as an error in the document.
