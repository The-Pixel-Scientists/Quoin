#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Write latest.json, which tells copies of Quoin about a new version.

Quoin fetches
https://github.com/The-Pixel-Scientists/Quoin/releases/latest/download/latest.json
and installs what it names only if the signature matches the public key
built in (src-tauri/UPDATES.md). This reads the signed files the Installers
workflow gathered and writes what Tauri 2 expects:

    windows-x86_64          the NSIS installer, for one person
    windows-x86_64-nsis     the same
    windows-x86_64-msi      the MSI, for copies installed from it
    darwin-aarch64          the .app.tar.gz for Apple chips
    darwin-x86_64           the .app.tar.gz for Intel chips
    linux-x86_64            the AppImage
    linux-x86_64-appimage   the same

A .deb or .rpm belongs to the system's package manager, so Quoin only tells
its owner that there is a new one. It fails unless every entry has exactly
one file and a signature.

Usage:
    python3 scripts/release_manifest.py --dir FILES --tag v0.1.0
        --repo The-Pixel-Scientists/Quoin --out latest.json [--notes TEXT]

Standard library only.
"""

from __future__ import annotations

import argparse
import datetime as dt
import fnmatch
import json
import sys
from pathlib import Path
from urllib.parse import quote

ENTRIES: list[tuple[list[str], str]] = [
    (["windows-x86_64", "windows-x86_64-nsis"], "*-setup.exe"),
    (["windows-x86_64-msi"], "*.msi"),
    (["darwin-aarch64"], "*_macos-arm64.app.tar.gz"),
    (["darwin-x86_64"], "*_macos-x64.app.tar.gz"),
    (["linux-x86_64", "linux-x86_64-appimage"], "*.AppImage"),
]


class ManifestError(ValueError):
    pass


def manifest(folder: Path, tag: str, repo: str, notes: str, now: dt.datetime) -> dict:
    if not tag.startswith("v") or len(tag) < 2:
        raise ManifestError(f"a release tag starts with v, such as v0.1.0, not {tag!r}")
    files = sorted(path.name for path in folder.iterdir() if path.is_file())
    platforms: dict[str, dict[str, str]] = {}
    for keys, pattern in ENTRIES:
        matches = [name for name in files if fnmatch.fnmatch(name, pattern)]
        if len(matches) != 1:
            raise ManifestError(f"expected one file matching {pattern} for {keys[0]}, found {matches or 'none'}")
        name = matches[0]
        signature = folder / f"{name}.sig"
        signed = signature.read_text(encoding="utf-8").strip() if signature.is_file() else ""
        if not signed:
            raise ManifestError(f"{name} has no signature ({name}.sig)")
        entry = {"signature": signed, "url": f"https://github.com/{repo}/releases/download/{quote(tag)}/{quote(name)}"}
        platforms.update({key: entry for key in keys})
    return {
        "version": tag[1:],
        "notes": notes,
        "pub_date": now.astimezone(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--dir", type=Path, required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--repo", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--notes", default="")
    args = parser.parse_args(argv)
    try:
        data = manifest(args.dir, args.tag, args.repo, args.notes, dt.datetime.now(dt.timezone.utc))
    except ManifestError as error:
        print(error, file=sys.stderr)
        return 1
    args.out.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
