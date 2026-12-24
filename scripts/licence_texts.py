#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Gather the licences of everything inside Quoin's installers.

Nearly every open licence asks that its text and copyright lines travel with
the software. This writes them to one text file: Quoin's own licence and
notices, the fonts and dictionaries, then every Rust crate built in on this
system and every interface package that ships, each under the names of the
parts that use it. A text shared word for word is written once.

A few crates name their licence but leave its text out of the package. For
those it uses the text from another crate of the same project, or the general
text of the licence, or the MIT text with the authors the crate names. It
fails when a part has none of these, so nothing ships without its licence.

Usage:
    python3 scripts/licence_texts.py --out src-tauri/licences/LICENCES.txt
        [--target x86_64-pc-windows-msvc]

It needs cargo and pnpm, with the interface's packages installed. Standard
library only.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LICENCE_FILE = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense|ofl)", re.IGNORECASE)
# Files that only look like a licence by their name.
NOT_TEXT = {".rs", ".js", ".ts", ".mjs", ".cjs", ".json", ".toml", ".py", ".html", ".c", ".h", ".map"}
RULE = "=" * 78
# Said in the general text of each licence that needs no names filled in.
GENERAL = {
    "Apache-2.0": "TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION",
    "MPL-2.0": "Mozilla Public License Version 2.0",
    "CC0-1.0": "CC0 1.0 Universal",
    "Unlicense": "This is free and unencumbered software released into the public domain",
}
MIT = """MIT License

Copyright (c) {holders}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""


@dataclass
class Part:
    name: str
    version: str
    licence: str
    folder: Path
    project: str = ""
    authors: list[str] = field(default_factory=list)
    texts: list[str] = field(default_factory=list)

    @property
    def title(self) -> str:
        return f"{self.name} {self.version}".strip()


def texts_in(folder: Path) -> list[str]:
    """The licence files of a package, those of code inside it as well."""
    found = []
    for path in sorted(folder.rglob("*")):
        inside = path.relative_to(folder)
        if "node_modules" in inside.parts or path.suffix.lower() in NOT_TEXT:
            continue
        if LICENCE_FILE.match(path.name) and path.is_file():
            text = path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
            if text and text not in found:
                found.append(text)
    return found


def project_of(address: str | None) -> str:
    """The address of a crate's repository, without the folder inside it."""
    found = re.match(r"https?://[^/]+/[^/]+/[^/#?]+", address or "")
    return found.group(0).removesuffix(".git").lower() if found else ""


def crates(metadata: dict) -> list[Part]:
    """The crates built into the app: not Quoin's own, nor build or test ones."""
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    todo = [p["id"] for p in metadata["packages"] if p["name"] == "quoin" and not p["source"]]
    seen: set[str] = set()
    while todo:
        here = todo.pop()
        if here in seen:
            continue
        seen.add(here)
        todo += [d["pkg"] for d in nodes[here]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    parts = []
    for package in (packages[i] for i in seen):
        if not package["source"]:
            continue
        folder = Path(package["manifest_path"]).parent
        parts.append(
            Part(package["name"], package["version"], package["license"] or "", folder,
                 project_of(package["repository"]), package["authors"], texts_in(folder))
        )
    return parts


def interface(listed: dict) -> list[Part]:
    """The packages in the interface, as `pnpm licenses list` gives them."""
    parts = []
    for licence, packages in listed.items():
        for package in packages:
            # Types are gone once the interface is built.
            if package["name"].startswith("@types/") or package["name"] == "csstype":
                continue
            for version, folder in zip(package["versions"], package["paths"]):
                author = package.get("author")
                parts.append(
                    Part(package["name"], version, licence, Path(folder),
                         project_of(package.get("homepage")), [author] if author else [], texts_in(Path(folder)))
                )
    return parts


def fill(parts: list[Part]) -> list[str]:
    """Gives a text to each part that came without one. Answers with those left."""
    general = {}
    for licence, words in GENERAL.items():
        found = [t for p in parts for t in p.texts if words in t]
        if found:
            general[licence] = min(found, key=len)
    left = []
    for part in parts:
        if part.texts:
            continue
        named = re.split(r"[^\w.+-]+", part.licence)
        siblings = [p for p in parts if p.project and p.project == part.project and p.texts and p.licence == part.licence]
        ready = [general[name] for name in named if name in general]
        if siblings:
            part.texts = list(siblings[0].texts)
        elif ready:
            part.texts = [ready[0]]
        elif "MIT" in named:
            holders = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in part.authors) or f"the {part.name} authors"
            part.texts = [MIT.format(holders=holders).strip()]
        else:
            left.append(f"{part.title} ({part.licence or 'no licence named'})")
    return left


def write(own: list[tuple[str, str]], parts: list[Part]) -> str:
    out = [
        "Quoin, and the licences of everything inside it",
        "",
        "Quoin itself is under the GNU Affero General Public License, version 3 or",
        "later. The first text below is that licence. The source code is at",
        "https://github.com/The-Pixel-Scientists/Quoin",
        "",
        "After it come the notices and licences of the fonts, the dictionaries and the",
        "other projects' code that Quoin is built from, each under the names of the",
        "parts it covers.",
    ]
    for title, text in own:
        out += ["", RULE, title, RULE, "", text.strip()]
    users: dict[str, list[str]] = {}
    for part in sorted(parts, key=lambda p: (p.name.lower(), p.version)):
        for text in part.texts:
            names = users.setdefault(text, [])
            named = f"{part.title} ({part.licence})"
            if named not in names:
                names.append(named)
    for text, names in users.items():
        out += ["", RULE, *names, RULE, "", text]
    return "\n".join(out) + "\n"


def own_texts(root: Path) -> list[tuple[str, str]]:
    files = [
        ("Quoin", "LICENSE"),
        ("Quoin: notices", "NOTICE"),
        ("Quoin: files copied into documents made from a template", "src-tauri/starters/LICENSE"),
        ("Quoin: sample documents", "src-tauri/samples/LICENSE"),
        ("Atkinson Hyperlegible Next", "app/src/fairfold/fonts/OFL.txt"),
    ]
    found = [(title, (root / name).read_text(encoding="utf-8")) for title, name in files]
    for path in sorted((root / "crates/quoin-compile/fonts").glob("*OFL.txt")):
        found.append((f"Font: {path.name.split('.')[0]}", path.read_text(encoding="utf-8")))
    for path in sorted((root / "src-tauri/dictionaries").glob("*.LICENSE")):
        found.append((f"Dictionary: {path.name.split('.')[0]}", path.read_text(encoding="utf-8")))
    return found


def ask(command: list[str], folder: Path) -> str:
    program = shutil.which(command[0])
    if not program:
        sys.exit(f"{command[0]} is not here")
    done = subprocess.run([program, *command[1:]], cwd=folder, capture_output=True, text=True, encoding="utf-8")
    if done.returncode != 0:
        sys.exit(f"{' '.join(command)} failed:\n{done.stderr or done.stdout}")
    return done.stdout


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--target", help="the system built for; this one when left out")
    args = parser.parse_args(argv)
    target = args.target or re.search(r"^host: (\S+)", ask(["rustc", "-vV"], ROOT), re.MULTILINE).group(1)
    metadata = json.loads(ask(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target], ROOT))
    parts = crates(metadata) + interface(json.loads(ask(["pnpm", "licenses", "list", "--prod", "--json"], ROOT / "app")))
    left = fill(parts)
    if left:
        print("These parts have no licence text:\n  " + "\n  ".join(left), file=sys.stderr)
        return 1
    text = write(own_texts(ROOT), parts)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(parts)} parts for {target}, {len(text) // 1000} kB, in {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
