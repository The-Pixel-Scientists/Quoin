# Exporting

Choose **Export** at the top, or press Ctrl+E. Pick what to make, then where to
save it. Quoin starts on the choice you made last time. In Basic, the formats most
people want come first; choose **More formats** for the others.

The place to save it starts beside the document. When it is made, choose **Open** in
the message to look at it in the program your computer has for that kind of file.

## A smaller file, to send by email

Photos from a phone or a camera have many times the dots that a page can show, and a
report with a lot of them can be too large for an email. When that is so, Export has
**Smaller file, to send by email**. The pictures keep 200 dots to the inch at the size
they have on the page, which is sharp on a screen and on most printers. Nothing on the
pages moves, and the pictures in the document's folder stay as they are.

It is there for PDF, PDF/UA-1, Word, PowerPoint, web pages and EPUB. A print shop, an
archive and a journal get the pictures whole.

## Print

Choose **Print** in the File menu, or press Ctrl+P. The pages print as **Pages**
shows them. Every sheet is the size of the first page: a page that lies the other
way is turned to fit, and a larger one is made smaller.

## Which one to choose

| You want to | Choose |
| --- | --- |
| Send it for reading, or print it yourself | PDF |
| Print it yourself as a booklet, such as an order of service | Booklet to print and fold |
| Make address labels, name badges or place cards | Labels or cards on sheets |
| Have it printed and cut by a print shop | PDF for a print shop |
| Meet an accessibility requirement | PDF/UA-1 |
| Deposit it in an archive or repository | PDF/A-2b, unless they ask for another |
| Let someone edit it in Word | Word document |
| Give a talk | PowerPoint slides |
| Read it on a phone or an e-reader | EPUB book |
| Put it on a website or in an email | Web page |
| Send it to a journal, or work on it in Overleaf | LaTeX |
| Put pages in something else | PNG or SVG pictures |

## A booklet to fold

Choose **Booklet to print and fold** for an order of service, a programme or a short
guide. It makes a PDF with two pages side by side, in the order that is right once the
sheets are folded.

1. Under **Settings**, set the page size to A5. Two of them fill a sheet of A4 at their
   own size. Larger pages are made smaller to fit, and their words with them. Letter
   pages go on Letter.
2. Export the booklet, open it and print it on both sides of the paper, turned over the
   short edge. Many programs choose that by themselves for this file.
3. Lay the sheets in each other as they come out and fold them down the middle.

Each sheet holds four pages. When yours do not come to a multiple of four, the last ones
are blank, so a picture for the back cover goes on the last page of the four. Print one
copy first, as some printers turn the paper the other way.

## Labels, name badges and cards

1. Start a new document. Under **Settings**, choose the size of a label or a card in
   the **Paper** list. The packet of labels says how large they are and how many there
   are to a sheet.
2. Write one label, or one on each page.
3. Export **Labels or cards on sheets**. One page fills the sheet with copies of
   itself. More go on one after another, along each row.
4. Print the PDF at 100% or "actual size". Many print windows make pages a little
   smaller to fit, and then the words drift off the labels further down. Try it on plain
   paper first and hold it against a sheet of labels to the light.

For an address on each label, take the name and the address from a spreadsheet: see
[A letter or certificate for each person](data.md#a-letter-or-certificate-for-each-person).
There is then one label for each row.

When some labels have come off a sheet already, say which one to start at. Count along
each row from the top left.

Sizes that labels are sold in go where they are on the sheet. Cards and any other size
go edge to edge in the middle of a sheet of A4, with short lines in the margin to cut
along where there is room for them. US sizes go on US Letter.

## For a print shop

A print shop prints on larger paper and cuts it to size. The cut can fall a little
out of place, so anything that touches the edge of a page has to go on past it, or
a white line may show. This is called bleed, and most print shops ask for 3 mm.

Choose **PDF for a print shop**. Around each page it puts:

- 3 mm more of whatever touches the edge. Quoin mirrors the page there, so a
  picture, a band of colour or a coloured page goes on without a break. You do not
  have to change the document
- crop marks at the corners, to cut along

The file also says where the cut and the bleed are, in a way that a print shop's
programs read. It has no links, comments or accessibility tags, so send people the
ordinary PDF to read.

Colours are as you chose them. If the print shop asks for CMYK, check whether it
does that itself: many do.

What you put past the edge of a page yourself is left out, and the mirrored page is
there instead. If you know Typst and want yours, set the `bleed` of the page to
3 mm or more. You can do that for each side.

## A PDF with the comments on it

If the document has comments, tick **With the comments** when you choose PDF. Each
one is on its words, with who wrote it, when, and the answers, and the pages stay
as they were. People read them in the comments list of their PDF reader. A settled
comment is grey. One whose words have gone is a note at the top of the first page.

It starts unticked each time, so that nobody sends comments by accident. The PDF/UA
and PDF/A choices never have comments: those copies are for keeping, or for a check
of the document itself. Quoin does not bring comments back from a PDF, so ask for
the Word file if you want them in the document.

## What carries over

PDF, PNG and SVG look exactly like the pages in Quoin. The others keep the
words and their structure, and leave out most of the page layout. Word and LaTeX
keep the columns you choose in **Settings**, with what runs across them, and the
look of a [template](templates.md) as far as each can have it. Part of a page that you
put in two or three columns is in them in Word, LaTeX and web pages. Words in
a grid or a box of your own follow one another in reading order, and
centred words and headings stay centred. Tabs line words up in all of them.

In Word, a figure or a table with a caption stays on one page with it.

## Send the document itself

To let someone work on the document in Quoin, choose **File > Send a Copy as One
File**. It makes one `.quoin` file with the writing and everything it uses:
pictures, data, bibliography and template. Email it or share it like any other
file.

Some things go only if you tick them:

- its comments
- other files in its folder, which the document does not use
- its versions. They hold everything ever taken out of the document, and the name
  and email address of whoever saved each one

If the document uses a font that is on your computer only, Quoin tells you. The
pages will look different without it.

To open a `.quoin` file, choose **File > Open**, or double-click it. Quoin asks
where to keep it and makes an ordinary document folder there. That copy is
separate: changes to it do not come back to the one that was sent. The file is a
zip, so it can also be opened without Quoin.

## PDF/UA-1

PDF/UA-1 is the standard for documents that work with assistive technology.
The accessibility check finds what is in the way
([Checking your writing](checking.md#check-that-everyone-can-use-it)). Quoin
will not make a PDF/UA-1 until the document has:

- a title in its settings
- alt text on every picture and chart, and words for every equation
- headings that start at the first level and do not skip one

If something is missing, the message says what it is. Passing these checks does
not prove that a document is easy to use. Read it through, and check that the
alt text says what the picture shows.

## Word document

A document made from a template looks like it in Word: the same fonts, sizes and
colours, margins, columns, table lines and width of pictures. Tables keep the lines
and the colours you gave them. What stands on a coloured
panel, such as a report's summary, is in a shaded box. Lines that a template draws round
or between things stay behind, and so do panels in the main text. A box of your own is
there with all that is in it. In Word, headings and list items in one keep their own look
where the style also changes the letters.
The styles in Word have the look, so whatever is written there gets it too. The two
fonts that come with Quoin, Source Serif 4 and Source Sans 3, go along inside the
file, which makes it a little under a megabyte larger. Any other font has to be on the
computer that opens it. A poster comes out as A4, to scale.

Headings, lists, tables, footnotes and links use Word's own styles, so
restyling the document in Word works as usual. So do
[styles of your own](styles.md), under the names you gave them. Footnotes sit
at the foot of the page, and Word numbers them. The boxes of a list to tick off can be ticked in Word. A link to a figure, table or heading jumps to it.
Word numbers the headings, appendices, figures and tables too, so they keep up
when someone adds one there. To bring "see Figure 3" and the lists up to date
after that, press Ctrl+A and then F9. Numbers that Word cannot count to by
itself, such as those that start again at some point, are written out.
Equations can be edited in Word, and keep their numbers. The header, footer and page numbers you set in
Settings come across, and so do words across the page such as DRAFT, a line round the page and a picture behind it. A template's own header, footer or letterhead
comes too, and so does one written in Typst: its words can be edited in Word, its page
numbers count, and its pictures and lines stand where they do on Quoin's pages. A table
of contents has page numbers too. Word lays out pages of its own, so choose **Update
Table** on it there to put them right. An [index](index-glossary.md) is Word's own
too: click in it and press F9.
The paper and its margins are the document's, and pages on their side are so in
Word too. A page break, or a chapter that starts on the right, starts a new page there,
on the same side, and page numbers that start again do so in Word. Drawings and diagrams arrive as pictures. Pictures side by side are in a
table with no lines, each over its caption.

Citations are ones that Zotero can work with. Someone who has it can add to them in
Word, choose another style and have the list of works made again. Without it
they are ordinary words. They stay words for Zotero too in three cases: in a style
that cites in notes, in a document with more than one list of works, and when the
list has works that you do not cite.

If the document has comments, tick **With the comments** to send them too, with
their answers. Leave it unticked for a clean copy.

### Bring back a reviewed copy

When someone has been through the Word file, open the document and choose
**File > Bring Back a Reviewed Word File**. Quoin shows what they did:

- new comments and answers, which go in the Comments panel
- each tracked change, to tick or leave, new bullets and table rows among them
- differences that Word did not track. Some of these may be your own changes,
  made since you sent the copy
- changes to make by hand, such as one to a figure that comes from your data. These go in the Comments panel too, unless you say not to

Nothing changes until you press the button, and then Undo takes it back. New
words come in plain, so any bold or italic has to be put on again. Where somebody made
words bold or changed their colour, Quoin says which words. You can bring
the same file back twice: what the document has already is not offered again.

## PowerPoint slides

- The title becomes the title slide, and so does a main heading at the top if there
  is only one and no title.
- Each heading below that starts a slide.
- Text, lists, pictures, tables and equations go on the slide of the heading
  they come under. What does not fit carries on to another slide. Pictures side by
  side stay together on one.
- Footnotes go in the speaker notes.

Slides suit short text. The sample **A garden behind the library** is written
as a talk, and is a good one to copy from.

The slides take their fonts and colours from the document, as the theme that
**Design** in PowerPoint changes. The fonts that come with Quoin are not in
PowerPoint, so Calibri and Cambria stand in for them.

Equations show and can be edited in PowerPoint. Other apps may show them as a
line of plain text.

## EPUB book

Each top heading starts a chapter. If the document has no title and only one top
heading, at its start, that is taken as the title and the headings below it start
the chapters. Readers choose their own font and text size. The headings have the
colours of the document where the page is light.

An EPUB needs a title. Quoin uses the one in the document's settings, or the
first heading if there is none.

## Web page

You get one file with the pictures inside it. It has the fonts, colours and table
lines of the document and its template, with its coloured panels, and fits a phone as well as a large screen.
A font that is not on the reader's computer gives way to one like it. A wide table
scrolls by itself, and pictures side by side go one under the other where there is no
room. If you write a `style` of your own in Typst, the page has that and
none of Quoin's.

It is laid out for people using a
screen reader too: headings start at the first level and footnotes link both
ways. The page takes its title from the document's settings, or the first
heading if there is none.

## LaTeX

You get a .zip with `main.tex`, the pictures and, if you cite anything,
`references.bib`. In Overleaf, upload the .zip as a new project and it builds as
it is. A document in Greek, Cyrillic, Arabic, Japanese or another script needs
LuaLaTeX, which you choose as the compiler in the project's settings. The top of
`main.tex` says so when it does. LaTeX can't take SVG pictures, so those go as PNG.

The file is written the way people write LaTeX, so a journal or a co-author can
work on it:

- Sections, figures, tables, equations and footnotes are numbered by LaTeX, and
  the places that point to them use `\ref`. The contents and the lists of figures
  are LaTeX's too.
- Citations use `\cite` and its like. `references.bib` has the works you cite and
  no others, without abstracts or notes. BibLaTeX makes the list, in its style
  nearest to yours. To build it on your own computer, run Biber as well.
- Equations are LaTeX maths.
- Pictures have their alt text, which LaTeX has had a place for since 2021. An older
  one still builds the file.
- Tables have the lines and colours you gave them, but for the colour of a cell that
  runs over several rows. All the lines are of one thickness.
- Pages you turned on their side stay that way, for wide tables, and a page break
  still starts a page.
- In a document made from a template, the authors, the date and the abstract are
  where LaTeX has places for them, which is where a journal's own class looks. The
  columns and the colour of the headings are the template's.
- The paper, its margins, the header, the footer and the page numbers are yours or
  the template's, with a letterhead where it has one.
- Columns are kept, though LaTeX has no more than two, and so are column breaks and
  numbered lines.
  What runs across the columns is a `figure*` or a `table*`.

Some things LaTeX would do differently, and those are written out as words: a
number you set by hand, and citations in a style that puts them in footnotes. The
place where each page ends is LaTeX's own.

## PNG and SVG pictures

You get one picture for each page. For PNG, 150 pixels an inch is enough for
screens and 300 suits print. SVG stays sharp at any size.
