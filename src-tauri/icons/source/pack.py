# SPDX-License-Identifier: AGPL-3.0-or-later
"""Packs the PNGs from render.cjs into the icon files the Tauri bundle uses.

Small sizes (16 to 32 px) use the simplified drawing; larger ones the detailed
drawing. Windows and Linux get the version with less margin, macOS the one on
Apple's icon grid. Needs Pillow. See README.md.
"""

from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
BUILD = HERE / "build"
ICONS = HERE.parent


def png(name: str, size: int) -> Image.Image:
    return Image.open(BUILD / f"{name}-{size}.png").convert("RGBA")


def main() -> None:
    png("quoin-icon-small", 32).save(ICONS / "32x32.png")
    png("quoin-icon-full", 64).save(ICONS / "64x64.png")
    png("quoin-icon-full", 128).save(ICONS / "128x128.png")
    png("quoin-icon-full", 256).save(ICONS / "128x128@2x.png")
    png("quoin-icon-full", 512).save(ICONS / "icon.png")

    ico = [png("quoin-icon-small", s) for s in (16, 24, 32)] + [png("quoin-icon-full", s) for s in (48, 64, 256)]
    ico[-1].save(ICONS / "icon.ico", sizes=[i.size for i in ico], append_images=ico[:-1])

    icns = [png("quoin-icon-small", s) for s in (16, 32)] + [png("quoin-icon", s) for s in (64, 128, 256, 512, 1024)]
    icns[-1].save(ICONS / "icon.icns", append_images=icns[:-1])


if __name__ == "__main__":
    main()
