# Templates

A template sets how a document looks and names the places its writing goes.
Quoin comes with fourteen starters:

- **Plain**: a title and a blank page.
- **Report**: a title block, a summary, contents and numbered pages.
- **Article**: two columns, with the title and abstract across the top.
- **Letter**: both addresses, a date, a subject and a sign-off.
- **Invoice**: a table of items with a total, and how to pay. It does for a quote
  or a receipt too.
- **Agreement**: who agrees, clauses that count under their headings, such as 2.1 and
  2.1(a), schedules, and places to sign that stay together. **Cross-reference** points at
  a clause and follows its number.
- **Certificate**: a page on its side with a line round it, a name in large letters
  and places to sign and date. With [a list of names](data.md#a-letter-or-certificate-for-each-person)
  it makes one for each person.
- **Leaflet**: a sheet on its side to fold in three. The first page is the outside,
  with the part that folds in, the back and the front, and the second page is the
  inside. Print it on both sides and turn the paper on its short edge. The pages show
  small marks where to fold, which are not printed.
- **CV**: your work, study and skills in one column.
- **Minutes**: who was there, numbered items and the actions.
- **Thesis**: a title page, abstract, contents and numbered chapters.
- **Briefing**: the key points and what is needed, then the detail.
- **Newsletter**: a main story with a picture, columns of news and dates.
- **Play script**: a title page, the characters, and the play. Type a name, press
  Return, type what they say, and press Return for the next name. For a stage
  direction, press Ctrl+K and type `direction`.
- **Poster**: a large A1 sheet, with a message to read from across the room.

## Start from one

1. Choose **From a template** on the start screen, or **New from Template…** in
   the File menu.
2. Each one shows a picture of its first page. Pick one, then pick where the
   document should go.

Or press Ctrl+K, type what you want to make, such as `invoice` or `flyer`, and press
Enter.

**Preferences** (Ctrl+,) has a setting for what **New document** starts from.

## Fill in the slots

All of them but Plain have slots: named places such as the title, the
summary and the byline. In the visual editor each slot starts with its name. An
empty one says what goes there. Click it and write.

- Press Tab at the end of one to go to the next, and Shift+Tab to go back.
- A slot can hold as many paragraphs, lists, tables and pictures as you like.
- Enter at the end of a title, a subtitle, a subject or a date goes on to the next
  slot. In an address it makes a new line, and pressed again on an empty one it goes
  on. **Shift+Enter** makes a second line in a title.
- The template decides where each slot goes on the page.
- On the pages, an empty slot shows as a labelled outline. It is left out of
  everything you export.

Choose **Slots** at the top for a list of them all, with the first words of what
is in each. From there you can:

- open a slot, and write in it
- select some writing on the page and choose **Move selection here**
- choose **Add picture…**, which copies the picture into the document's folder

You can also drag writing, a picture or a text file onto a slot. What is already
there stays, and the new part goes after it. A slot made for one picture swaps
the old picture for the new one.

## Write in place of the grey words

A new letter or report also says what to write under its headings, in grey. A
newsletter has grey headings as well, which become yours in the same way.
Click the grey words, or press Enter at the end of the line above. All of them
are selected, and the first thing you type takes their place.

- Tab goes to the next grey words, and Shift+Tab to the ones before.
- **Backspace** or **Delete** takes them out, and Undo brings them back.
- Any you leave are never printed, and never in what you export.
- A document made with an older version of Quoin has them as ordinary words.

## Change how it looks

Choose **Template** at the top of a document that has one. The template editor
opens beside the pages, and each change shows on them straight away. You can
change:

- the colours. Quoin warns you when words would be hard to read.
- the fonts for text and headings, and the text size. The list says which fonts
  come with Quoin, which are in the document's folder, and which are only on
  your computer, so other people may not have them.
- the paper, the margins and the page numbers.

Expert adds the space between lines, the size of each heading level, columns and
the grid. A template can leave some of these out, and then they are not offered.

**Undo** and **Redo** in the panel step through these changes. They are separate
from the ones for your writing. The changes save with the document and belong to
it alone.

## Give a document another template

A document can move to another template at any time: a report that came in from
Word, a plain page of notes, or a report that has to become a briefing.

1. Choose **Change Template…** in the File menu, or press Ctrl+K and type
   “change the template”.
2. Pick one. You can make one from a Word file here too.

What happens to your writing:

- What a slot held goes to the slot of the same name, or to one that means the
  same, such as from a summary to an abstract.
- A title on a plain page goes to the title slot. A first section called Summary
  or Executive summary goes to the summary.
- Anything without a place in the new template goes in its main part, so check
  the start and the end of it.
- The fonts, colours, margins and headings of before give way. The words of the
  header and footer stay.
- A list of contents goes if the new template makes its own.

**Put it back** in the message at the foot of the window undoes the whole change.
When the message has gone, press Ctrl+K and choose **Put the old template back**.
It works until you write something more or close Quoin. If you keep versions, Quoin
saves one first.

Styles that only the old template had, such as its key point panel, come off, and
their words stay. If the pages would not come out in the new template, Quoin says
why and leaves the document as it was.

## Keep a document as a template

Press Ctrl+K, choose **Save as template…** and give it a name. Quoin saves the
document, then keeps a copy of its files. It is listed under **Your templates**
from then on. Comments are not copied.

If the document has slots, Quoin offers to leave the writing and pictures out.
Pictures and files that the layout itself uses, such as a logo, still go in.
New documents then start with the look and empty slots.

Each document has its own copy of its template, in its `template` folder.
Changing one document never changes another, and the document still opens on a
computer that does not have the template.

## Make one from a Word file

If your organisation has a letterhead or a report template in Word, Quoin can make
a template from it:

1. Choose **From a template** on the start screen, or **New from Template…** in
   the File menu.
2. Under **Your templates**, choose **Make one from a Word file…** and pick the
   file. It can be a template (.dotx) or a document (.docx). Quoin only reads it.

What comes across:

- the paper, the margins and the columns
- the fonts, the text size, the spacing and the colours
- the look of the title and of four levels of heading
- the header and the footer, with their logo, lines and page numbers, and those of
  a first page that has its own
- the styles the file made for itself, under **Styles**

The dialog says what did not. Often that is a font that is not on your computer, a
logo in a format only Windows reads (WMF or EMF), a watermark or a cover page. The
writing stays behind too. To bring that into a document, choose
[Import](importing.md).

Word files made since 2023 mostly ask for the font **Aptos**. Word keeps its own copy,
which other apps cannot see. The message at the foot of the window has a button to
Microsoft's page, where it is free to download. Install it, then start Quoin again.

After that it is a template like any other. The template editor changes its colours,
fonts and margins, and in Expert the size of each heading. The header and footer are
in `template/lib.typ`, for people who know some Typst.

## Make one from scratch

A template is a few text files. [The template format](../TEMPLATES.md)
describes them, for people who know some Typst.
