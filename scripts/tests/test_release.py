# SPDX-License-Identifier: AGPL-3.0-or-later
"""Tests for what a release is made with. Run: python3 -m unittest discover -s scripts/tests"""

import datetime as dt
import json
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import licence_texts as lt  # noqa: E402
import release_manifest as rm  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
NOW = dt.datetime(2027, 5, 14, 12, 0, tzinfo=dt.timezone.utc)
FILES = [
    "Fairfold-Quoin_0.1.0_x64-setup.exe",
    "Fairfold-Quoin_0.1.0_x64_en-US.msi",
    "Fairfold-Quoin_macos-arm64.app.tar.gz",
    "Fairfold-Quoin_macos-x64.app.tar.gz",
    "Fairfold-Quoin_0.1.0_amd64.AppImage",
]


class ManifestTests(unittest.TestCase):
    def setUp(self):
        kept = tempfile.TemporaryDirectory()
        self.addCleanup(kept.cleanup)
        self.folder = Path(kept.name)
        for name in FILES:
            (self.folder / name).write_bytes(b"x")
            (self.folder / f"{name}.sig").write_text(f"sig-{name}\n")
        (self.folder / "Fairfold-Quoin_0.1.0_amd64.deb").write_bytes(b"x")

    def build(self, tag="v0.1.0"):
        return rm.manifest(self.folder, tag, "The-Pixel-Scientists/Quoin", "Notes", NOW)

    def test_every_system_has_its_file_and_signature(self):
        data = self.build()
        self.assertEqual((data["version"], data["pub_date"]), ("0.1.0", "2027-05-14T12:00:00Z"))
        self.assertEqual(len(data["platforms"]), 7)
        self.assertEqual(
            data["platforms"]["windows-x86_64"],
            {
                "signature": "sig-Fairfold-Quoin_0.1.0_x64-setup.exe",
                "url": "https://github.com/The-Pixel-Scientists/Quoin/releases/download/v0.1.0/Fairfold-Quoin_0.1.0_x64-setup.exe",
            },
        )

    def test_it_stops_when_something_is_missing_or_doubtful(self):
        with self.assertRaisesRegex(rm.ManifestError, "starts with v"):
            self.build(tag="0.1.0")
        (self.folder / "Other-setup.exe").write_bytes(b"x")
        with self.assertRaisesRegex(rm.ManifestError, "expected one file"):
            self.build()
        (self.folder / "Other-setup.exe").unlink()
        (self.folder / f"{FILES[4]}.sig").write_text("")
        with self.assertRaisesRegex(rm.ManifestError, "has no signature"):
            self.build()


class LicenceTextTests(unittest.TestCase):
    def part(self, name, licence, texts=(), project="", authors=()):
        return lt.Part(name, "1.0.0", licence, Path("."), project, list(authors), list(texts))

    def test_a_part_without_a_text_gets_the_right_one(self):
        apache = "Apache License\n" + lt.GENERAL["Apache-2.0"]
        parts = [
            self.part("whole", "Apache-2.0", [apache]),
            self.part("bare", "MIT/Apache-2.0"),
            self.part("sister", "BSD-3-Clause", ["Copyright Sister"], "https://github.com/a/b"),
            self.part("brother", "BSD-3-Clause", project="https://github.com/a/b"),
            self.part("alone", "MIT", authors=["Ada Lovelace <ada@example.org>"]),
        ]
        self.assertEqual(lt.fill(parts), [])
        self.assertEqual(parts[1].texts, [apache])
        self.assertEqual(parts[3].texts, ["Copyright Sister"])
        self.assertIn("Copyright (c) Ada Lovelace\n", parts[4].texts[0])
        written = lt.write([("Quoin", "AGPL")], parts)
        self.assertEqual(written.count(apache), 1)
        self.assertIn("bare 1.0.0 (MIT/Apache-2.0)\nwhole 1.0.0 (Apache-2.0)\n", written)

    def test_a_part_with_no_licence_to_give_is_named(self):
        self.assertEqual(lt.fill([self.part("odd", "BSD-3-Clause")]), ["odd 1.0.0 (BSD-3-Clause)"])

    def test_only_what_is_built_in_counts(self):
        def package(name, source="registry"):
            return {"id": name, "name": name, "version": "1", "source": source, "license": "MIT", "authors": [],
                    "repository": None, "manifest_path": str(ROOT / "docs" / "Cargo.toml")}

        def dep(name, kind=None):
            return {"pkg": name, "dep_kinds": [{"kind": kind}]}

        metadata = {
            "packages": [package("quoin", None), package("used"), package("builder"), package("tester")],
            "resolve": {"nodes": [
                {"id": "quoin", "deps": [dep("used"), dep("builder", "build"), dep("tester", "dev")]},
                *({"id": name, "deps": []} for name in ("used", "builder", "tester")),
            ]},
        }
        self.assertEqual([p.name for p in lt.crates(metadata)], ["used"])


class VersionTests(unittest.TestCase):
    def test_the_app_and_its_installers_have_one_version(self):
        cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
        own = tomllib.loads((ROOT / "src-tauri" / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
        version = own if isinstance(own, str) else cargo["workspace"]["package"]["version"]
        self.assertEqual(json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))["version"], version)


if __name__ == "__main__":
    unittest.main()
