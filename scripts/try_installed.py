#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Try an installed copy of Quoin, and an upgrade from an older one.

The Installers workflow runs this on a machine that has never had Quoin
(issue #35):

    try     start the app on a small document and use it through its own
            assistant connection: read the text, add a paragraph, set the
            pages and get the PDF. Adding a paragraph goes through the
            window, so an interface that never appears fails too
    mark    leave files in Quoin's settings and data folders, as a person
            who had used the older version would have
    check   after a newer installer: one copy is registered with the system,
            at the newer version, and the files are still there

Usage:
    python3 scripts/try_installed.py try --app PATH
    python3 scripts/try_installed.py mark
    python3 scripts/try_installed.py check --format FORMAT --version VERSION

FORMAT is nsis, msi, dmg, deb or rpm. Close Quoin before `try`. It switches
the assistant connection on while it runs and puts the setting back after.
Standard library only.
"""

from __future__ import annotations

import argparse
import base64
import json
import os
import plistlib
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

IDENTIFIER = "org.thepixelscientists.quoin"
PRODUCT = "Quoin"
PACKAGE = "quoin"
MARKER = "upgrade-marker.txt"
WORDS = "Set in type on a clean machine."
DOCUMENT = '#set document(title: [Trial])\n#set text(lang: "en")\n\n= Trial\n\nThe first paragraph.\n\n$ a^2 + b^2 = c^2 $\n'


class Failed(Exception):
    pass


def folders() -> list[Path]:
    """The settings folder, then the data folder where that is another."""
    home = Path.home()
    if sys.platform == "win32":
        return [Path(os.environ["APPDATA"]) / IDENTIFIER, Path(os.environ["LOCALAPPDATA"]) / IDENTIFIER]
    if sys.platform == "darwin":
        return [home / "Library" / "Application Support" / IDENTIFIER]
    config = Path(os.environ.get("XDG_CONFIG_HOME") or home / ".config")
    data = Path(os.environ.get("XDG_DATA_HOME") or home / ".local" / "share")
    return [config / IDENTIFIER, data / IDENTIFIER]


class Connection:
    """Quoin's assistant connection, as an assistant's app would use it."""

    def __init__(self, app: Path):
        self.process = subprocess.Popen(
            [str(app), "--mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8"
        )
        self.last = 0
        hello = {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "try", "version": "1"}}
        self.version = self.ask("initialize", hello)["serverInfo"]["version"]
        self.send({"method": "notifications/initialized"})

    def send(self, message: dict) -> None:
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
        self.process.stdin.flush()

    def ask(self, method: str, params: dict, wait: float = 60) -> dict:
        self.last += 1
        # A connection that never answers is ended, which ends the read below.
        timer = threading.Timer(wait, self.process.kill)
        timer.start()
        try:
            self.send({"id": self.last, "method": method, "params": params})
            line = self.process.stdout.readline()
        except OSError as error:
            raise Failed(f"the connection closed at {method}: {error}") from error
        finally:
            timer.cancel()
        if not line:
            raise Failed(f"no answer to {method} within {wait:.0f} s")
        answer = json.loads(line)
        if "error" in answer:
            raise Failed(f"{method}: {answer['error']}")
        return answer["result"]

    def tool(self, tool_name: str, **arguments) -> dict:
        result = self.ask("tools/call", {"name": tool_name, "arguments": arguments})
        if result.get("isError"):
            raise Failed(f"{tool_name}: {said(result)}")
        return result

    def close(self) -> None:
        self.process.kill()
        self.process.wait()


def said(result: dict) -> str:
    return " ".join(part.get("text", "") for part in result.get("content", []))


def until(what: str, seconds: float, running: subprocess.Popen, attempt):
    """Tries again until it works, the app ends, or the time is up."""
    deadline = time.monotonic() + seconds
    while True:
        try:
            return attempt()
        except Failed as error:
            if running.poll() is not None:
                raise Failed(f"Quoin ended by itself with code {running.returncode} ({what})") from error
            if time.monotonic() > deadline:
                raise Failed(f"{what} within {seconds:.0f} s: {error}") from error
        time.sleep(1)


def use(app: Path, running: subprocess.Popen, wait: float) -> None:
    connection = Connection(app)
    try:
        print(f"Connected to Quoin {connection.version}")

        def opened() -> dict:
            text = connection.tool("read_text")["structuredContent"]
            if "The first paragraph." not in json.dumps(text):
                raise Failed(f"the document reads {text}")
            return text

        until("the document did not open", wait, running, opened)
        print("The document is open")

        def added() -> None:
            revision = opened()["revision"]
            connection.tool("insert_block", kind="paragraph", text=WORDS, revision=revision)

        until("the window did not take a new paragraph", wait, running, added)
        if WORDS not in json.dumps(connection.tool("read_text")["structuredContent"]):
            raise Failed("the new paragraph is not in the text")
        print("The window took a new paragraph")

        checked = connection.tool("check_document")["structuredContent"]
        if checked.get("pages") != 1 or checked.get("errors"):
            raise Failed(f"expected one page with no errors, not {checked}")
        content = connection.tool("read_pdf")["content"]
        blobs = [part["resource"]["blob"] for part in content if "blob" in part.get("resource", {})]
        if not blobs or not base64.b64decode(blobs[0]).startswith(b"%PDF-"):
            raise Failed("no PDF came back")
        print("The pages are set and the PDF is made")
    finally:
        connection.close()


def try_app(app: Path, wait: float) -> None:
    if not app.is_file():
        raise Failed(f"there is no app at {app}")
    settings = folders()[0] / "assistant.json"
    settings.parent.mkdir(parents=True, exist_ok=True)
    before = settings.read_bytes() if settings.is_file() else None
    settings.write_text(json.dumps({"enabled": True, "changes": True}), encoding="utf-8")
    document = Path(tempfile.mkdtemp(prefix="quoin-trial-")) / "trial"
    document.mkdir()
    (document / "main.typ").write_text(DOCUMENT, encoding="utf-8")
    running = subprocess.Popen([str(app), str(document)])
    try:
        use(app, running, wait)
        if running.poll() is not None:
            raise Failed(f"Quoin ended by itself with code {running.returncode}")
    finally:
        running.terminate()
        try:
            running.wait(timeout=20)
        except subprocess.TimeoutExpired:
            running.kill()
        if before is None:
            settings.unlink(missing_ok=True)
        else:
            settings.write_bytes(before)


def mark() -> None:
    for folder in folders():
        folder.mkdir(parents=True, exist_ok=True)
        (folder / MARKER).write_text("written before the upgrade\n", encoding="utf-8")
        print(f"Marked {folder}")


def windows_versions(hives) -> list[str]:
    import winreg

    found = []
    for hive, view in hives:
        try:
            root = winreg.OpenKey(hive, r"Software\Microsoft\Windows\CurrentVersion\Uninstall", 0, winreg.KEY_READ | view)
        except OSError:
            continue
        with root:
            for index in range(winreg.QueryInfoKey(root)[0]):
                with winreg.OpenKey(root, winreg.EnumKey(root, index)) as entry:
                    try:
                        if winreg.QueryValueEx(entry, "DisplayName")[0] == PRODUCT:
                            found.append(winreg.QueryValueEx(entry, "DisplayVersion")[0])
                    except OSError:
                        continue
    return found


def registered(fmt: str) -> list[str]:
    """The versions of Quoin the system knows of for this kind of installer."""
    if fmt == "nsis":
        import winreg

        return windows_versions([(winreg.HKEY_CURRENT_USER, 0)])
    if fmt == "msi":
        import winreg

        machine = winreg.HKEY_LOCAL_MACHINE
        return windows_versions([(machine, winreg.KEY_WOW64_64KEY), (machine, winreg.KEY_WOW64_32KEY)])
    if fmt == "dmg":
        apps = sorted(Path("/Applications").glob(f"{PRODUCT}*.app"))
        return [plistlib.loads((app / "Contents" / "Info.plist").read_bytes())["CFBundleShortVersionString"] for app in apps]
    command = {
        "deb": ["dpkg-query", "-W", "-f", "${Version}\n", PACKAGE],
        "rpm": ["rpm", "-q", "--qf", "%{VERSION}\n", PACKAGE],
    }[fmt]
    return subprocess.run(command, capture_output=True, text=True).stdout.split()


def check(fmt: str, version: str) -> None:
    versions = registered(fmt)
    if versions != [version]:
        raise Failed(f"expected one copy at {version}, found {versions or 'none'}")
    for folder in folders():
        if not (folder / MARKER).is_file():
            raise Failed(f"the file left in {folder} is gone")
    print(f"Upgraded in place to {version}: one copy, and the person's files are still there")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    trying = commands.add_parser("try")
    trying.add_argument("--app", type=Path, required=True)
    trying.add_argument("--wait", type=float, default=90, help="seconds to give each step")
    commands.add_parser("mark")
    checking = commands.add_parser("check")
    checking.add_argument("--format", required=True, choices=["nsis", "msi", "dmg", "deb", "rpm"])
    checking.add_argument("--version", required=True)
    args = parser.parse_args(argv)
    try:
        if args.command == "try":
            try_app(args.app, args.wait)
        elif args.command == "mark":
            mark()
        else:
            check(args.format, args.version)
    except Failed as error:
        print(f"FAIL {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
