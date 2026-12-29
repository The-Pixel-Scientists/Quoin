# Getting started

## Choose how much to see

The first time Quoin opens, it asks for Basic or Expert.

- **Basic** shows the writing tools most documents need.
- **Expert** also shows every file in the document, the Typst behind each
  change and how long the pages took to draw.

Both work on the same documents, and you can swap at any time in
**Preferences** (Ctrl+,).

## Make a document

Choose **New document**, or press Ctrl+N, then pick where it should go. To
begin from a report, letter or poster, choose **From a template** instead
([Templates](templates.md)). In Basic, **More ways to start** has the rest: a whole
folder, a published document, or one to import.

A Quoin document is a folder. Its text is in `main.typ`, a plain text file in
the [Typst](https://typst.app/docs/) language, with its pictures and other
files beside it. You do not need to know Typst to write in Quoin.

To give someone the document itself, choose **File > Send a Copy as One File**
([more](exporting.md#send-the-document-itself)). To give them something to read,
[export it](exporting.md).

If you would rather start with something finished, open one of the
[samples](samples.md).

## Write

Click on the page and type. Paragraphs, headings and lists look roughly as
they will in the finished document.

- Enter starts a new paragraph. Shift+Enter starts a new line in the same one, as in
  an address or a verse. In a table, Tab goes to the next cell, and from the last one
  to a new row.
- The first line of a new document is its **Title**. What you type there is also the
  title in **Settings**, which PDF, Word and EPUB files carry. Once you give Settings a
  different one, each keeps its own. The title has no number and is not in the contents. To make a
  title of another line, choose **Title** in the menu beside **Pages**.
- To turn a paragraph into a heading or a list item, use the menu beside
  **Pages** at the top, or press Ctrl+Alt+1, 2 or 3 for a heading and Ctrl+Alt+0 for a
  plain paragraph. Select several paragraphs first to turn all of them into one list.
  Tab and Shift+Tab move every selected item of a list a level in or out.
- Or type it: `# ` at the start of a paragraph makes a heading, `## ` a smaller one,
  `- ` a list and `1. `, `1) ` or `(a) ` a numbered one. Typst's `= ` makes a heading too. To keep what you typed, undo once.
- **Undo**, or Ctrl+Z, takes back the last thing you typed, up to where you last paused, or
  the last change. **Redo** puts it in again.

There is more on [writing](writing.md), [tables](tables.md), [pictures](pictures.md),
[the look of the page](page.md), [long documents](long-documents.md) and
[checking](checking.md).

## See the pages

Choose **Pages** at the top, or press `Ctrl+\`, to see the pages exactly as they
will print. They change as you write. Click a word on a page to put the cursor
there in the text. In Basic, choose **Pages** again to go back to writing at
that place.

## Save

Press Ctrl+S. Quoin saves only when you ask it to. **Save As…** in the File
menu makes a copy of the whole document and opens it. To keep earlier copies to
go back to, use [versions](versions.md).

**Rename…** in the File menu gives the document another name, which is the name of its
folder on your computer. The title on its pages stays as you wrote it. **Open the
Document’s Folder** beside it shows where it is, to copy it or send it from there. To
delete a document, delete its folder.

To have it done for you, which other programs call AutoSave, tick **Save by itself** in Preferences (Ctrl+,). Quoin then
saves a few seconds after you stop typing, and when you leave the window or close it,
and **Saved** stands above the title. When it cannot, because the disk is full or
the file has changed elsewhere, it stops and tells you once. Press Ctrl+S to
choose what to do, and it goes on from there.

If someone else changed the file meanwhile, Quoin asks. **Keep both** puts the other
version beside yours, listed as "(other version)". Open it to see what differs, and to
remove it when you have what you want from it.

If Quoin stops before you save, because of a power cut for example, open the
document again. Quoin offers to bring back what you had written, up to the last
few seconds. It comes back unsaved, so look it over and press Ctrl+S. The copy
is kept in Quoin's own folder on your computer, and is deleted when you save or
when you close without saving.

## Find anything

Press Ctrl+K and type a few letters of what you want: a file, an action
such as "export" or "zoom", or something to do to the writing, such as "footnote",
"landscape" or "tally". It knows the words other programs use, so "insert row",
"word count" and "clear formatting" find what you mean, with the keys for it
beside it. You can ask in your own words too, such as "how do I add page numbers",
and a small slip in the typing does no harm. Some things have no button in Basic, to
keep it uncluttered, but you can still find them here. While the pages show, choosing
something for the writing goes back to it first, with the cursor where you left it.
Press Ctrl+/ for a list of every keyboard shortcut.

Right-click in the writing for what goes with the thing under the pointer: cut, copy
and paste, rows and columns in a table, the size and alt text of a picture, a comment
or a link on some words. The Menu key, or Shift+F10, opens the same where the cursor
is.

- F6 goes to the next part of the window: the files, the buttons, the writing and
  each panel. Shift+F6 goes to the one before. Each part remembers where you were.

## This guide

Press F1 for help, or choose **Quoin Guide** in the Help menu. These pages open beside your
writing, so that you can read and try at the same time. Type a few words at the top to
search all of them. They are part of Quoin, so they work without a connection. Esc closes
them.

**Find anything** (Ctrl+K) looks in the guide too, and lists what it finds there after what
you can do.

## Make it larger on the screen

Press Ctrl+= to make the writing larger, Ctrl+- to make it smaller and Ctrl+0 to put it
back. Turning the mouse wheel with Ctrl held down does the same. When you are looking
at the pages, it is the pages that grow. None of this changes the document or how it
prints. Quoin remembers the size of the writing, and it is under **Size** in
Preferences too.

## Offline and privacy

Quoin works without a connection, and what you write stays private. It has no accounts, keeps no record of what you do and
has no AI built in. It goes to the internet only to look for a new version of itself, which
you can turn off in Preferences, and when you ask it to: to fetch a
[package](packages.md), look up a DOI, or [publish a document](versions.md#publish-them).

## Report a problem

If you find a bug, or miss something, tell us on
[Quoin's issues page](https://github.com/The-Pixel-Scientists/Quoin/issues). Say what you
did, what happened, and which version you have: **About** in the Help menu says so, or in the
Fairfold Quoin menu on a Mac. That page is public, so leave out anything private.
