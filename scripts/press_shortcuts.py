#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Press the menu's keyboard shortcuts in Quoin on Windows.

The keys go through Windows, as a person's do, with the page in focus. That
is the point: WebView2 keeps such keys from the native menu, and choosing the
menu items any other way works even when the keys do nothing (issue #177).

    Ctrl+O        one Open dialog, owned by the Quoin window and over it (issue #180)
    Ctrl+N        one New document dialog, not in Quoin's own folder (issue #181)
    Ctrl+Shift+N  a second window, and only one
    Ctrl+W        that window closes, and the first stays
    Ctrl+Q        Quoin ends

Usage:
    python scripts/press_shortcuts.py --app "C:\\...\\quoin.exe"

Standard library only. It needs a signed-in desktop, and takes the keyboard
and mouse while it runs.
"""

from __future__ import annotations

import argparse
import ctypes
import os
import subprocess
import sys
import time

CTRL, SHIFT, ESCAPE = 0x11, 0x10, 0x1B
KEY_UP = 0x2
LEFT_DOWN, LEFT_UP = 0x2, 0x4
OWNER = 4                       # GetWindow: the window that owns this one
GET_TEXT = 0xD                  # WM_GETTEXT
DIALOG = "#32770"               # the class of Windows' own dialogs


class Rect(ctypes.Structure):
    _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long), ("right", ctypes.c_long), ("bottom", ctypes.c_long)]


def user32():
    u = ctypes.WinDLL("user32", use_last_error=True)
    for name in ("GetWindow", "GetForegroundWindow"):
        getattr(u, name).restype = ctypes.c_void_p
    u.GetWindow.argtypes = [ctypes.c_void_p, ctypes.c_uint]
    for name in ("IsWindowVisible", "SetForegroundWindow"):
        getattr(u, name).argtypes = [ctypes.c_void_p]
    u.GetWindowThreadProcessId.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    u.GetClassNameW.argtypes = u.GetWindowTextW.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p, ctypes.c_int]
    u.EnumChildWindows.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
    u.SendMessageTimeoutW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_wchar_p, ctypes.c_uint, ctypes.c_uint, ctypes.c_void_p]
    u.GetWindowRect.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    return u


class Desktop:
    def __init__(self, pid: int):
        self.u, self.pid = user32(), pid

    def windows(self) -> list[tuple[int, str, str]]:
        """This process's visible windows, as (handle, class, title)."""
        found = []

        @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
        def each(handle, _):
            pid = ctypes.c_ulong()
            self.u.GetWindowThreadProcessId(handle, ctypes.byref(pid))
            if pid.value == self.pid and self.u.IsWindowVisible(handle):
                kind, title = ctypes.create_unicode_buffer(256), ctypes.create_unicode_buffer(256)
                self.u.GetClassNameW(handle, kind, 256)
                self.u.GetWindowTextW(handle, title, 256)
                found.append((handle, kind.value, title.value))
            return True

        self.u.EnumWindows(each, None)
        return found

    def main(self) -> list[int]:
        return [h for h, kind, title in self.windows() if kind != DIALOG and title.endswith("Quoin")]

    def dialogs(self) -> list[int]:
        return [h for h, kind, _ in self.windows() if kind == DIALOG]

    def says(self, handle: int) -> list[str]:
        """The words on everything in a window, such as the folder a file dialog shows."""
        found = []

        @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
        def each(child, _):
            text = ctypes.create_unicode_buffer(1024)
            self.u.SendMessageTimeoutW(child, GET_TEXT, 1024, text, 0, 2000, None)
            if text.value:
                found.append(text.value)
            return True

        self.u.EnumChildWindows(handle, each, None)
        return found

    def rect(self, handle: int) -> Rect:
        r = Rect()
        self.u.GetWindowRect(handle, ctypes.byref(r))
        return r

    def focus(self, handle: int) -> None:
        """Bring a window forward and click in its page, at its empty left edge, so the page has the keyboard."""
        self.u.SetForegroundWindow(handle)
        r = self.rect(handle)
        self.u.SetCursorPos(r.left + 12, (r.top + r.bottom) // 2)
        self.u.mouse_event(LEFT_DOWN, 0, 0, 0, 0)
        self.u.mouse_event(LEFT_UP, 0, 0, 0, 0)
        time.sleep(0.5)

    def press(self, *keys: int) -> None:
        for key in keys:
            self.u.keybd_event(key, 0, 0, 0)
        time.sleep(0.05)
        for key in reversed(keys):
            self.u.keybd_event(key, 0, KEY_UP, 0)


def until(what, seconds: float):
    """What `what` returns once it is true, or its last answer after so long."""
    end = time.monotonic() + seconds
    while not (got := what()) and time.monotonic() < end:
        time.sleep(0.25)
    return got


def check(app: str) -> list[str]:
    # Started in its own folder, as its shortcut starts it.
    quoin = subprocess.Popen([app], cwd=os.path.dirname(os.path.abspath(app)))
    d = Desktop(quoin.pid)
    try:
        if not until(d.main, 60):
            return [f"no Quoin window opened; this process has {d.windows()}"]
        first = d.main()[0]

        # The page takes a while to load the first time, so the first key is tried until it is answered.
        end = time.monotonic() + 90
        while not d.dialogs() and time.monotonic() < end:
            d.focus(first)
            d.press(CTRL, ord("O"))
            until(d.dialogs, 5)
        time.sleep(2)               # long enough for a second dialog, if the key was heard twice
        dialogs = d.dialogs()
        if len(dialogs) != 1:
            return [f"Ctrl+O opened {len(dialogs)} dialogs, not 1; this process has {d.windows()}"]
        print("Ctrl+O opens one dialog")
        problems = []
        if d.u.GetWindow(dialogs[0], OWNER) != first:
            problems.append("the Open dialog does not belong to the Quoin window")
        over, under = d.rect(dialogs[0]), d.rect(first)
        if not (over.left < under.right and over.right > under.left and over.top < under.bottom and over.bottom > under.top):
            problems.append("the Open dialog is not over the Quoin window")
        if not problems:
            print("The dialog belongs to the Quoin window and is over it")
        d.u.SetForegroundWindow(dialogs[0])
        d.press(ESCAPE)
        if not until(lambda: not d.dialogs(), 10):
            return [*problems, "Escape did not close the Open dialog"]

        d.focus(first)
        d.press(CTRL, ord("N"))
        until(d.dialogs, 20)
        time.sleep(2)
        dialogs = d.dialogs()
        if len(dialogs) != 1:
            return [*problems, f"Ctrl+N opened {len(dialogs)} dialogs, not 1"]
        print("Ctrl+N opens one dialog")
        words = d.says(dialogs[0])
        folder = next((w for w in words if w.startswith("Address: ")), None)
        if folder is None:
            problems.append(f"the New document dialog names no folder; it says {words}")
        elif not folder.endswith("Documents"):
            problems.append(f"the first New document dialog does not start in Documents: {folder}")
        else:
            print("The first New document dialog starts in Documents")
        d.u.SetForegroundWindow(dialogs[0])
        d.press(ESCAPE)
        if not until(lambda: not d.dialogs(), 10):
            return [*problems, "Escape did not close the New document dialog"]

        d.focus(first)
        d.press(CTRL, SHIFT, ord("N"))
        until(lambda: len(d.main()) > 1, 20)
        time.sleep(2)
        opened = [h for h in d.main() if h != first]
        if len(opened) != 1:
            return [*problems, f"Ctrl+Shift+N opened {len(opened)} windows, not 1"]
        print("Ctrl+Shift+N opens one window")

        # The new window's page has to load before it hears a key.
        end = time.monotonic() + 60
        while len(d.main()) > 1 and time.monotonic() < end:
            d.focus(opened[0])
            d.press(CTRL, ord("W"))
            until(lambda: len(d.main()) < 2, 5)
        if d.main() != [first]:
            return [*problems, f"Ctrl+W in the second window left {len(d.main())} windows, not the first alone"]
        print("Ctrl+W closes the window it is pressed in")

        d.focus(first)
        d.press(CTRL, ord("Q"))
        try:
            quoin.wait(20)
            print("Ctrl+Q ends Quoin")
        except subprocess.TimeoutExpired:
            problems.append("Ctrl+Q did not end Quoin")
        return problems
    finally:
        if quoin.poll() is None:
            quoin.kill()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--app", required=True, help="quoin.exe")
    args = parser.parse_args(argv)
    if sys.platform != "win32":
        print("This check is for Windows.", file=sys.stderr)
        return 2
    problems = check(args.app)
    for problem in problems:
        print(f"::error::{problem}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
