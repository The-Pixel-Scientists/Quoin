# Accessibility

What works in Quoin without a mouse or without sight, what has been tried, and what is
known not to work. It is written for the people who use it and for whoever audits it
([#36](https://github.com/The-Pixel-Scientists/Quoin/issues/36)). The aim is WCAG 2.2 AA
for the app and PDF/UA-1 for the PDFs it makes.

## With only a keyboard

- **F6** and **Shift+F6** go round the parts of the window: the files, the buttons, any
  tools for what the cursor is in, the writing, each panel, and any message with
  something to press.
- **Tab** goes from control to control. In a table it goes from cell to cell, and in a
  list it moves an item under the one above.
- The arrow keys go from cell to cell in a table, and out of it at the edges.
- **Ctrl+K** finds any file or action by name, and **Ctrl+/** lists every shortcut.
  In Expert, Preferences can change most of them.
- A dialog keeps the keyboard until it closes, then gives it back to where it was.
- Frames on the page move and change size with the arrow keys.

## With a screen reader

- The writing is one text box. Headings give their level, tables their rows, columns and
  headings, and pictures their alt text.
- Page counts and word counts are at the foot of the window to be read when wanted. Errors
  are read out once they have stayed for a moment.
- The page preview is a drawing with no words in it. To hear the finished document, export
  it as a PDF, a web page or an EPUB, which all carry their headings, lists, tables and
  alt text.

## What has been tried

| What | With | When |
| --- | --- | --- |
| Most screens and dialogs, contrast aside | axe, in the tests | On each change |
| The main window and 30 dialogs, contrast too, in light and dark | axe, in Chromium | December 2026 |
| Windows' contrast themes, for what is chosen and what is not | Forced colours in Chromium, on Linux | December 2026 |
| A small laptop's screen at 200% (683 by 330), and wider spacing between letters, words and lines | Chromium, on Linux | December 2026 |
| The main window, the dialogs and the panels in the app itself | Keyboard only, on Linux | December 2026 |
| The same | Orca 46, on Linux | December 2026 |
| PDFs of the templates and samples | veraPDF, for PDF/UA-1 and PDF/A-2b | On each change |

Not tried yet: NVDA, JAWS or Narrator on Windows, VoiceOver on a Mac, or anyone who uses
one every day.

## Known to fall short

- On Linux, Orca keeps single letters for going round a web page, such as T for the next
  table, and takes this window for one, so some letters never reach the writing. Press
  **Orca+Z** (Insert+Z on most keyboards) once to turn that off, then write as usual.
- On Linux, Orca does not read out messages as they appear, such as "Saved". The app marks
  them to be read, and Orca does not act on that in this kind of window.
- On Linux, and probably on a Mac, the web view does not tell a screen reader about
  paragraphs, so the writing reads as lines.
- A list item says its words but not how deep it is in the list.
