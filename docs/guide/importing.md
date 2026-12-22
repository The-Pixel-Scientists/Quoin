# Importing

Quoin can turn a Word document or a Markdown file into a Quoin document. The
original file is only read, never changed.

1. Choose **Import** on the start screen or in the File menu, and pick the file.
2. Pick where the new document should go.

If something could not come across, Quoin lists it when the document opens.
Read that list before you go on.

## From Word

Quoin opens `.docx`, `.docm` and `.dotx` files. Save an older `.doc` file as
`.docx` in Word first.

These come across:

- headings, lists, tables, captions, cross-references and links
- pictures, with their alt text
- footnotes and equations. Endnotes become footnotes
- styles the document made for itself, which the visual editor then offers by
  name
- page size, margins, page numbers, text size and language

These do not:

- fonts, columns, headers and footers
- comments, hidden text and old Windows drawings
- macros, which Quoin never reads

Tracked changes are taken as accepted. If you need to keep a record of them,
deal with them in Word before you import.

## From Markdown

Headings, lists, tables, footnotes, quotes, code, links, pictures and equations
come across. Pictures that are on a website become links, because Quoin does not
fetch them.
