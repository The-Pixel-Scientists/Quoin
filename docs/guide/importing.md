# Importing

Quoin can turn a Word, LaTeX or Markdown document into a Quoin document. The
original is only read, never changed.

1. Choose **Import** on the start screen or in the File menu, and pick the file.
2. Pick where the new document should go.

You can also drop the file on Quoin's window, and Quoin asks before it imports
it. A dropped file comes without the pictures and chapters kept beside it, so
use **Import** for a document that has them.

If something could not come across, Quoin lists it when the document opens.
Read that list before you go on.

## From Word

Quoin opens `.docx`, `.docm` and `.dotx` files. Save an older `.doc` file as
`.docx` in Word first. To take only the look of a Word file, for new documents,
[make a template from it](templates.md#make-one-from-a-word-file).

These come across:

- the title, headings, lists, tables, captions, cross-references and links
- pictures, with their alt text
- footnotes and equations. Endnotes become footnotes
- styles the document made for itself, as [styles of your own](styles.md) that
  you can use and change
- an [index](index-glossary.md), with the words marked for it
- page size, margins, page numbers, text size and language
- comments, with their answers, on the words they were on

These do not:

- fonts, columns, headers and footers
- hidden text and old Windows drawings
- macros, which Quoin never reads

Tracked changes are taken as accepted. If you need to keep a record of them,
deal with them in Word before you import.

## From LaTeX

Pick the main `.tex` file, and leave the rest of the project where it is beside
it. Quoin also reads the chapters, bibliography and pictures it brings in.

These come across: sections, contents, labels and references, citations and
their BibTeX file, equations, theorems, tables, figures, footnotes, lists, code,
page size, margins and text size. Commands the document defines for itself are
worked out as they are read.

Words marked with `\index` come across too, and so does the
[index](index-glossary.md) made from them.

Packages are not run. Where Quoin does not know a command, it keeps the words
and leaves out what the command did to them. The numbers of theorems are written
as they stand, so they do not change if you add one.

## From Markdown

Headings, lists, tables, footnotes, quotes, code, links, pictures and equations
come across. Pictures that are on a website become links, because Quoin does not
fetch them.
