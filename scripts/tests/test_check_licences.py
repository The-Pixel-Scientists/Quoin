# SPDX-License-Identifier: AGPL-3.0-or-later
"""Tests for scripts/check_licences.py. Run: python3 -m unittest discover -s scripts/tests"""

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import check_licences as cl  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]


def policy(**changes):
    base = cl.Policy(
        allowed=["MIT", "Apache-2.0", "BSD-3-Clause"],
        allowed_per_package=["LGPL-3.0-or-later", "CC-BY-4.0"],
        denied=["GPL-2.0-only", "SSPL-1.0", "Commons-Clause"],
    )
    for key, value in changes.items():
        setattr(base, key, value)
    return base


def pkg(licence, ecosystem="js", production=True, name="left-pad", version="1.0.0"):
    return cl.Package(ecosystem, name, version, licence, production)


def exception(**changes):
    entry = {
        "package": "left-pad", "version": "1.0.0", "licence": "LGPL-3.0-or-later", "scope": "all",
        "reason": "No alternative", "approver": "A Maintainer", "date": "2026-12-20",
    }
    entry.update(changes)
    return entry


class ParseTests(unittest.TestCase):
    def test_precedence_and_binds_tighter_than_or(self):
        tree = cl.parse("MIT OR Apache-2.0 AND BSD-3-Clause")
        self.assertEqual(tree.conjunction, "or")
        self.assertEqual(tree.right.conjunction, "and")

    def test_with_exception_and_parentheses(self):
        tree = cl.parse("(MIT OR Apache-2.0) AND Apache-2.0 WITH LLVM-exception")
        self.assertEqual(tree.right, cl.Term("Apache-2.0", "LLVM-exception"))

    def test_deprecated_ids_and_plus(self):
        self.assertEqual(cl.parse("GPL-2.0"), cl.Term("GPL-2.0-only"))
        self.assertEqual(cl.parse("LGPL-2.1+"), cl.Term("LGPL-2.1-or-later"))
        self.assertEqual(cl.parse("Apache-1.0+"), cl.Term("Apache-1.0+"))

    def test_rejects_prose_and_broken_expressions(self):
        for text in ["", "BSD License", "MIT OR", "(MIT", "MIT)", "AND MIT", "MIT WITH", "Copyright (c) 2001"]:
            with self.subTest(text=text), self.assertRaises(cl.SpdxError):
                cl.parse(text)


class EvaluateTests(unittest.TestCase):
    def test_allowed(self):
        self.assertTrue(cl.evaluate(pkg("MIT"), policy()).ok)
        self.assertTrue(cl.evaluate(pkg("GPL-2.0-only OR MIT"), policy()).ok)

    def test_and_needs_every_part(self):
        verdict = cl.evaluate(pkg("MIT AND LGPL-3.0-or-later"), policy())
        self.assertFalse(verdict.ok)
        self.assertIn("needs a recorded exception", verdict.reason)

    def test_denied_with_no_way_out(self):
        verdict = cl.evaluate(pkg("MIT AND GPL-2.0"), policy())
        self.assertFalse(verdict.ok)
        self.assertIn("denied licence (GPL-2.0-only)", verdict.reason)

    def test_denied_exception_half(self):
        verdict = cl.evaluate(pkg("Apache-2.0 WITH Commons-Clause"), policy())
        self.assertIn("denied", verdict.reason)

    def test_with_needs_the_exact_combination(self):
        self.assertFalse(cl.evaluate(pkg("Apache-2.0 WITH LLVM-exception"), policy()).ok)
        allowed = policy(allowed=["Apache-2.0 WITH LLVM-exception"])
        self.assertTrue(cl.evaluate(pkg("Apache-2.0 WITH LLVM-exception"), allowed).ok)

    def test_invalid_spdx_fails_even_with_exception(self):
        verdict = cl.evaluate(pkg("BSD License"), policy(exceptions=[exception(licence="BSD License")]))
        self.assertIn("no valid SPDX", verdict.reason)

    def test_exception_passes_per_package_licence(self):
        verdict = cl.evaluate(pkg("LGPL-3.0-or-later"), policy(exceptions=[exception()]))
        self.assertTrue(verdict.ok)
        self.assertEqual(verdict.exception["reason"], "No alternative")

    def test_exception_must_match_version_and_licence(self):
        self.assertFalse(cl.evaluate(pkg("LGPL-3.0-or-later"), policy(exceptions=[exception(version="2")])).ok)
        self.assertFalse(cl.evaluate(pkg("LGPL-3.0-or-later"), policy(exceptions=[exception(licence="MIT")])).ok)

    def test_exception_cannot_pass_licence_outside_lists(self):
        entry = exception(licence="EUPL-1.2")
        verdict = cl.evaluate(pkg("EUPL-1.2"), policy(exceptions=[entry]))
        self.assertIn("does not allow even with an exception", verdict.reason)

    def test_development_exception_fails_when_shipped(self):
        p = policy(exceptions=[exception(scope="development")])
        self.assertTrue(cl.evaluate(pkg("LGPL-3.0-or-later", production=False), p).ok)
        self.assertIn("development-only", cl.evaluate(pkg("LGPL-3.0-or-later"), p).reason)

    def test_exception_needs_reason_approver_and_date(self):
        verdict = cl.evaluate(pkg("LGPL-3.0-or-later"), policy(exceptions=[exception(approver=" ")]))
        self.assertIn("needs a reason, an approver and a date", verdict.reason)

    def test_exception_can_name_its_ecosystem(self):
        p = policy(exceptions=[exception(ecosystem="other")])
        self.assertFalse(cl.evaluate(pkg("LGPL-3.0-or-later"), p).ok)
        self.assertTrue(cl.evaluate(pkg("LGPL-3.0-or-later", ecosystem="other"), p).ok)

    def test_clarification_replaces_declared_licence(self):
        p = policy(clarifications=[{"package": "left-pad", "version": "1.0.0", "licence": "MIT", "source": "LICENSE"}])
        clarified = cl.clarify(pkg("see LICENSE file"), p)
        self.assertEqual((clarified.licence, clarified.source), ("MIT", "clarified"))
        self.assertTrue(cl.evaluate(clarified, p).ok)


class PolicyFileTests(unittest.TestCase):
    def test_repository_policy_is_sound(self):
        self.assertEqual(cl.policy_problems(cl.Policy.load(ROOT / "licence-policy.json")), [])

    def test_every_listed_licence_parses(self):
        data = json.loads((ROOT / "licence-policy.json").read_text(encoding="utf-8"))
        for licence in data["allowed"] + data["allowedPerPackage"] + data["denied"]:
            if licence == "Commons-Clause":  # an exception, listed so it is denied in any WITH
                continue
            with self.subTest(licence=licence):
                cl.parse(licence)

    def test_licence_in_two_lists(self):
        problems = cl.policy_problems(policy(denied=["MIT"]))
        self.assertIn("MIT is in both allowed and denied", problems)

    def test_incomplete_entries(self):
        p = policy(exceptions=[exception(scope="sometimes")], clarifications=[{"package": "x", "version": "1"}])
        problems = cl.policy_problems(p)
        self.assertTrue(any("scope development or all" in item for item in problems))
        self.assertTrue(any("clarification for x@1 is missing licence, source" in item for item in problems))


class MainTests(unittest.TestCase):
    def test_nothing_to_check_passes_unless_required(self):
        empty = ROOT / "scripts" / "tests" / "_empty"
        empty.mkdir(exist_ok=True)
        try:
            (empty / "licence-policy.json").write_text(json.dumps({"allowed": ["MIT"]}))
            self.assertEqual(cl.main(["--root", str(empty)]), 0)
            self.assertEqual(cl.main(["--root", str(empty), "--require", "js"]), 1)
        finally:
            (empty / "licence-policy.json").unlink()
            empty.rmdir()


if __name__ == "__main__":
    unittest.main()
