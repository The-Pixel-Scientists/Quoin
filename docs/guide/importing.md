# Importing

Quoin can turn a Word, LibreOffice, LaTeX or Markdown document, or a web page, into a Quoin document. The
original is only read, never changed.

1. Choose **Import** on the start screen or in the File menu, and pick the file.
2. Pick where the new document should go.

You can also choose the file in **Open**, or drop it on Quoin's window, and Quoin asks before it
imports it. A dropped file comes without the pictures and chapters kept beside it, so
use **Import** for a document that has them.

If something could not come across, Quoin lists it when the document opens.
Read that list before you go on.

## From Word

Quoin opens `.docx`, `.docm` and `.dotx` files. Save an older `.doc` file as
`.docx` in Word first. To take only the look of a Word file, for new documents,
[make a template from it](templates.md#make-one-from-a-word-file).

These come across:

- the title, headings, lists, tables, captions, cross-references and links. Lines that
  start with one of Word's check boxes, and lists with boxes for bullets, become a
  list to tick off. Boxes to answer with, such as ☐ Yes ☐ No, stay as they are. Words that a tab puts at
  the right of a line, such as dates in a CV, are still there, with the dots up to them
  if they have any, and so are tabs between words. Three or more columns made with tabs, as
  in a programme, become a table without lines, and so do labels of different lengths with
  a tab after each. Three spaces or more between two words become a tab. Four or more empty paragraphs in a
  row become as much empty space. Captions can have names of their own, such as "Map 1"
- the room that a form has for its answers: lines to write on, also those typed as dots
  or underscores, empty boxes, and empty cells with their height. "Click or tap here to
  enter text." is a line to write on, and a list to choose from is a row of boxes to tick
- which lines a table has, rows high enough to write in, words on their side, and the
  colours behind its cells, with white words on the dark ones. A table in one of Word's own designs
  keeps its colours too: the first row, every other row, and the bold first column or last row
- boxes with a colour behind them, lines round them or a line down the side, as [styles of your
  own](styles.md), with their headings, lists and tables in them. Text boxes are among them,
  each after the paragraph that it was beside
- bullets typed in the cells of a table, as real lists
- the words of a cover page from Word's own gallery, with the title first. Places on it that
  nobody filled in, such as "[Company name]", stay out, and so do its shapes
- what Quoin's own Word files keep together on one page
- part of a document in two or three columns, where the rest is in one
- charts, as [charts of Quoin's own](data.md) in Quoin's colours, with their numbers in the
  `data` folder. A pie or a ring becomes bars. The words of SmartArt come in as a list
- captions above the tables, where all of them are there
- pictures, with their alt text, and those that stand side by side in a table of
  their own. One between two steps of a numbered list is in the first of them, so the
  numbers go on. One that the words go round stands on its own before them, at the same side
- pictures that were cropped, turned by a quarter or put in a circle, as they looked.
  The whole picture is kept too, so **Crop** can show the rest of it again
- words that are clearly larger or smaller than those round them, and a large first letter,
  which goes back to its word
- words in another language than the rest, where the file says which
- footnotes and equations, with their numbers. Endnotes become footnotes
- the clauses of an agreement, which count under their headings, and references to them
  by number. Schedules keep their own, such as "Schedule 1", as words in their headings.
  The places to sign are there too
- a line under each main heading, where all of them have one
- heading numbers, also when they were typed by hand, and words such as
  "Section 2.1" or "Figure 3" that point to one. They keep up from then on
- citations made with Zotero, Mendeley, EndNote or Word itself, with their page
  numbers and their style. What they are from goes in `references.bib` beside
  the document, and the list of references is Quoin's from then on. Any that
  cannot be read stay as words, and the notes after the import say so
- styles the document made for itself, as [styles of your own](styles.md) that
  you can use and change
- an [index](index-glossary.md), with the words marked for it
- page size, margins, columns and text size
- the language, from the letters it is in where the file says English of a document
  that is not. One in Arabic or Hebrew still runs from the right
- indented first lines, where most of the text has them, also under headings, and lines that are one and a half
  or double as far apart in most of the text
- numbers for the lines
- where the page numbers start again or change to i, ii, iii, and pages that have to be on
  the right or the left
- the lines of an address, with no space between them, and what is right under a name with
  a price or a year at the side, as in a menu or a CV
- long quotations that are set in from both sides, or from the left with where they are
  from in brackets at the end
- the header, the footer and the page number, with "Page 1" as it was, which you can change in **Settings**, and
  whether the first page is without them
- words across the pages, such as DRAFT, and a line round the page, where they are the
  same on every page
- the sign of bulleted lists, where all of them have the same dash, square, circle,
  tick or arrow
- the colour of the headings, where all of them have the same one
- a picture as large as the page behind the words, such as a letterhead, on every page or
  the first alone
- comments, with their answers, on the words they were on

These do not:

- fonts
- the lines round words in a box with a heading in it, when it has no colour behind it:
  the words are with the rest
- columns in only some of the document, where they are more than three or most of it is
  in another number of them. The title, or a picture or table on its own, stays across
  all the columns
- pictures in the header or footer, and any that are only for some pages
- numbers with three parts in the clauses of an agreement, such as 1.1.1. They become
  (a), and the notes after the import say so
- hidden text and old Windows drawings
- macros, which Quoin never reads

Tracked changes are taken as accepted. If you need to keep a record of them,
deal with them in Word or LibreOffice before you import.

## From LibreOffice

Quoin opens LibreOffice's own files too, `.odt` and `.ott`, with no need to save them as
Word files first. OpenOffice and Google Docs save such files as well. All that comes across
from Word comes across from these: the lists above hold for both.

Some of it goes by other names in LibreOffice:

- frames with a picture and its caption become figures, and other frames with words in
  them become boxes
- a landscape page style is a landscape page here, and a section in columns has its columns
- formulas from Math become equations, and charts become [charts of Quoin's own](data.md)
- the citations of Zotero's add-on for LibreOffice become Quoin's, unless they were made as
  bookmarks

A file with a password has to be saved without it first.

## From WordPad, TextEdit and other rich text

Quoin opens rich text files, `.rtf`. TextEdit on a Mac saves these unless told otherwise,
WordPad did for thirty years, and many older programs still do. Styles, headings, lists,
tables, pictures, footnotes, links, comments, equations, headers and footers come across, as
far as the program wrote them down.

A file that ends in `.doc` comes in where it is rich text, a web page or a newer Word document
inside, as many of those that other programs make are. One from Word 2003 or older does not:
open it in Word or LibreOffice, save it as `.docx`, and import that.

## From a web page

Quoin opens `.html` files: a page that you saved in a browser, and what Notion, Google Docs,
Confluence, Jupyter and many other programs save. When you save a page in a browser, choose the
whole page, so that its pictures are saved beside it.

These come across:

- the title, headings, lists, tables with their merged cells, captions, quotations, code and
  links. Links that only worked on the page's own site get its address, where the page says it
- pictures beside the page or in it, and drawings. One that is still on the web becomes a link
- footnotes, also those that a page lists at its end, as Wikipedia does
- equations, whatever draws them
- what is bold, italic, underlined or highlighted, words in the middle or at the right, and
  the colours behind cells
- a list of links to the page's own headings, as a table of contents
- new pages, where a program wrote them for the printer

The menus, the footer and what else stands around the page's own words stay out, and so do its
buttons, videos and advertisements. Fonts and colours of words are the page's own business: your
document has its own.

## Tidy up headings and lists made by hand

Many files have headings that are only bold words, and lists that are only
typed signs. Quoin keeps them as they are, and offers to make real ones after
the import. You can ask for it later as well, in any document: find **Tidy up
the document** with Find anything.

You see what it found, and take the tick off what should stay as it is:

- bold, larger or underlined lines become headings, and a line in the middle at the top
  becomes the title
- "Works Cited", "References" and the like in the middle become headings too
- numbers typed before headings go, and Quoin numbers them from then on. It sees them with a
  tab after them too, as in the minutes of many meetings
- lines that start with a typed bullet, dash, number or letter become a list
- lines that start with a typed box, such as □ or ☑, become a list to tick off
- clauses with typed numbers, such as 2.1 and then (a), become numbered clauses that count
  under their headings. Where the words say one, as in "see 2.1(a)", they go on saying the
  right number when the clause moves
- a heading with a colour behind it stays in its box
- a line such as "Table 1: Budget" beside a table or picture becomes its caption
- the places that say "Table 1" or "Fig. 2" follow that table or figure, so they stay right
  when another goes before it
- headings that all have the same colour, a line under them or their place in the middle
  have it from then on as one setting
- a table of contents with typed dots and page numbers becomes one that Quoin keeps
  up to date

It does this for the file you are in. Undo takes it all back at once.

## From LaTeX

Pick the main `.tex` file, and leave the rest of the project where it is beside
it. Quoin also reads the chapters, bibliography and pictures it brings in.

These come across: sections and how they are numbered, contents and lists of
figures, labels and references, citations with their BibTeX file and style,
equations, theorems, boxes made with `tcolorbox`, `mdframed` or `framed`, tables with
the widths of their columns, the colours behind their cells and words on their side, figures, figures side by side and in parts, the alt
text of pictures where `\includegraphics` has one, the part of them that `trim` and `clip` leave, footnotes, lists, code, larger and smaller words, page size, margins, two columns and what runs across
them, a part in columns with `multicols`, numbered lines, wide pages, what `samepage` keeps together, empty space down the page, text size, indented first lines where
`\parindent` sets them, and headers and footers set with
`fancyhdr` or `scrlayer-scrpage`. So do words across the pages set with
`draftwatermark`, and kinds of figure the document makes for itself, such as
maps. Commands the document defines for itself are worked out as they are read.

Words marked with `\index` come across too, and so does the
[index](index-glossary.md) made from them.

Packages are not run. Where Quoin does not know a command, it keeps the words
and leaves out what the command did to them. The numbers of theorems are written
as they stand, so they do not change if you add one.

## From Markdown

Headings, lists, tables, footnotes, quotes, code, links, pictures and equations
come across, and so do tables, lists and centred lines written in it as HTML. Pictures that are on
a website become links, because Quoin does not fetch them.

Quoin also reads what other programs add to Markdown:

- **Pandoc, Quarto and R Markdown** (`.md`, `.qmd` and `.rmd`): citations and
  their `.bib` or `.json` file, captions, references to figures, tables,
  equations and sections, callouts as boxes in their own colours, notes in the line, page breaks, and the
  title, abstract, contents and numbering from the settings at the top
- **GitHub**: notes, tips and warnings, as boxes in their own colours
- **Obsidian**: callouts, as boxes too, highlights, pictures with a width, and links to a
  heading. Links to other notes keep only their words, and hidden comments stay
  behind

Quoin does not run the code in a Quarto or R Markdown document, so its charts
and results are not there. To have them, render the document to Word or to one web page first and
import that.
