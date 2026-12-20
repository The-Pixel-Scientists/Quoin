# Quoin's app icon

The drawings here are the dark tiles from `assets/icon/`, placed for each
system. See that folder for what the mark means and its colours.

Copyright 2026 the Quoin contributors. The drawings and the files made from
them are under CC BY 4.0, like the sources in `assets/icon/`.

## Drawings

| File | Used for |
| --- | --- |
| `quoin-icon.svg` | macOS, on Apple's icon grid, 64 px and up |
| `quoin-icon-full.svg` | Windows and Linux, 48 px and up, with less margin |
| `quoin-icon-small.svg` | Every system at 16 to 32 px: the heavier drawing, full bleed |

## Making the icon files

The files one folder up (`32x32.png`, `128x128.png`, `128x128@2x.png`,
`icon.png`, `icon.ico`, `icon.icns`) are made from these drawings. After
changing a drawing, from this folder:

```sh
node render.cjs   # needs Playwright and its Chromium
python pack.py    # needs Pillow
```

`render.cjs` writes PNGs to `build/`, which git ignores. Don't use
`tauri icon` for this: it makes every size from one drawing, so the small
sizes lose the heavier version.
