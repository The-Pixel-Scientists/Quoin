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
- Ctrl+Down goes to the next paragraph and Ctrl+Up to the start of this one or the
  one before. With Shift as well they select, a paragraph at a time.
- To take bold, colour and the like off, select the words and press Ctrl+Space. With
  nothing selected it does the word the cursor is in. Links and footnotes stay.
- Or type it: `# ` at the start of a paragraph makes a heading, `## ` a smaller one,
  `- ` a list and `1. `, `1) ` or `(a) ` a numbered one. Typst's `= ` makes a heading too. To keep what you typed, undo once.
- For a list to tick off, type `[] ` at the start of a paragraph, or choose **Item to
  tick off** in the menu beside **Pages**. Click a box to tick it, and again to take the
  tick off. **Tick the item off** in Find anything does the same from the keyboard. The
  pages, PDFs and web pages show the boxes in place of bullets.
- For a questionnaire or a form, write each question as a numbered item and press Enter.
  Tab and `[] ` start the answers, each with a box to tick, and Shift+Tab goes back to
  the next question and its number. For an answer in words, press Ctrl+K and type
  `lines`: **Lines to write on** puts as many as you ask for under the question. A single
  one goes after the words on the line, as in "Name:". They go up to the side of the
  page, also in Word, LaTeX and web pages. What you type after them goes on a line of its
  own below.
- For a drawing or a longer answer, press Ctrl+K, type `empty box` and choose **An empty
  box to draw or write in**. Say how high it is, in centimetres. It is as wide as the
  writing. To change its height, delete the box and add another.
- For words at both sides of a line, such as a job and its dates in a CV, or a question
  and its marks, write the first ones, press Ctrl+K, type `right` and choose **Put the
  rest of the line at the right**. What comes next is at the right of the line. For words
  that are there already, select the ones to move first. Do it twice in one line for some
  at the left, in the middle and at the right. Backspace takes it away.
- For dots between a dish and its price, or a name and a page number, press Ctrl+K after
  the first words, type `dots` and choose **Fill the line with dots**. What comes next is
  at the right. With several lines selected that have something at the right already, all
  of them get dots. Choose it again to take them away.
- To line words up under each other, such as the times of a programme and what happens
  then, press Tab between them. What follows starts at the next of a row of places
  half an inch apart, as in Word, and **Pages** shows exactly where. Press Tab again for
  the place after that. Backspace takes a tab away. For more than a few lines, or words
  that need a second line, a table does it better: with the cursor in one of the lines,
  press Ctrl+K and choose **Turn the lines into a table**. **Turn the table into lines**
  does the opposite.
- To put a list in order, press Ctrl+K in it, type `sort` and choose **Sort the list, A
  to Z**, or **Z to A**. An item takes what is under it along, and a numbered list still
  counts from the top. Select some of the items to sort only those, or select paragraphs
  to sort them, such as a list of sources. Dates go from the first to the last.
- For empty space down the page, press Ctrl+K and type `space`. **Add empty space** takes
  a number of lines or centimetres, or all that the page has left, which puts what
  follows at the foot of the page. **Put what comes next at the foot of the page** does
  that in one go. Click the space in the writing to change it or take it out. Word, LaTeX
  and web pages get it too.
- For a page with its words in the middle from top to bottom, such as a title page or a
  dedication, press Ctrl+K on it, type `middle` and choose **Put this page in the
  middle, top to bottom**. It puts empty space above and below what is on that page.
  Choose it again to take them out.
- To set a paragraph apart in a shaded box, press Ctrl+K and type `box`. Select several
  paragraphs first, with any headings, lists, pictures and tables between them, and one
  box goes round them all. The cursor in a list or a table puts the whole of it in one.
  Enter in the box goes on in it, and Enter again on the empty line leaves it. **Take the
  box off** in Ctrl+K leaves the words. The first box makes a style called Boxed, which
  you can change for all of them in [Styles](styles.md). Word, LaTeX, web pages and
  e-books get the box too.
- For a list of ingredients or a comparison in columns while the rest of the page runs
  across, select it, press Ctrl+K, type `columns` and choose **Put what is selected in
  two columns**, or three. The cursor in a list takes the whole of it. The pages make
  the columns the same height, unless you **Add a column break** in them to say where the
  next one starts. In the writing they go down one after the other, with a dashed line at
  the side. **Take this out of its columns** has them run across again.
- For code or a command, type it between two backticks: `` `ls -l` ``. For lines of it,
  type three backticks and press Enter, or press Ctrl+K and choose **Add code…**. It
  opens a window to write or paste them in, and to say what language they are in, which
  gives its words their colours on the pages. Code stays exactly as it is typed.
  In a step of a list it goes under the words, and the numbers go on after it. To
  change it, click it. **Make the selected words code** in Ctrl+K does that.
- To keep a question with its answers, or some words with the table they are about, select
  them, press Ctrl+K, type `keep together` and choose **Keep what is selected on one
  page**. They go to the next page together when they do not fit on this one. Something
  higher than a page still goes on over the next. **Let it run over two pages** takes it
  off. It is the same in Word and LaTeX files, and when a web page is printed.
- Two hyphens between words become a long dash, and with a space on each side, or
  between figures as in 1990--1995, a short one. Three dots and a space become an
  ellipsis, and `1/2`, `1/4` and `3/4` with a space after them become ½, ¼ and ¾. Undo
  once gives back what you typed.
- Enter at the end of a heading starts a plain paragraph. At its start it makes room
  above, and in the middle it makes two headings.
- Where headings have numbers, one such as Acknowledgements can go without: put the
  cursor under it and choose **Take the number off the heading** in **Find anything**
  (Ctrl+K). The others count on as if it were not there. **Give the heading its number
  back** undoes it.
- A heading written the long way in Typst, as `#heading(numbering: none)[Thanks]`, shows
  as a grey box with its words in. Click it and choose **Write in this heading** to have
  one you can write in.
- The foot of the window says which page the cursor is on and how many words there are,
  or how many you have selected. Rest the pointer on the number for how long they take to
  read, and to read aloud. Click the number to see what the words are in, to set a
  limit, and to see how easy they are to read, for writing in English. Click the page, or press Ctrl+G, to go to another.
- For bold, italic and underlined words, select them and press Ctrl+B, Ctrl+I or
  Ctrl+U. Ctrl+Shift+P raises words, as in x², and Ctrl+Shift+B lowers them, as in
  H₂O. The same keys take it off again, and there are buttons for all of them.
- To highlight words to come back to, press Ctrl+Shift+H, and to strike them through,
  Ctrl+Shift+X. Both are under **More** too. For **Text colour**, press Ctrl+K and type
  `colour`: your template's colours come first, then some that are easy to read, and it
  says when another is not. All three go with the document to a PDF, Word, slides, the web and LaTeX.
- To make some words larger or smaller, such as the name on a certificate, select them
  and press Ctrl+] or Ctrl+[, or choose from the sizes under **More**, **Size**. The
  sizes go by the text round the words, so they keep in step when you change the size of
  the text in **Settings**. For all headings, or every note, a [style](styles.md) is less
  work.
- To give some words the look of others, put the cursor in those that have it and press
  Ctrl+Shift+C. Then select the words to give it to and press Ctrl+Alt+V, as often as you
  like, in another document too. It takes bold, colours and the like, and a style for
  words, and leaves the paragraph as it is.
- To keep two words on one line, such as `Mr Smith` or `10 km`, press Ctrl+Shift+Space
  between them in place of the space.
- To put words in capitals or back in small letters, select them and press Shift+F3.
  Press it again for the next: small letters, a capital for each word, then all in
  capitals. With nothing selected it changes the word you are in. **All in capitals**,
  **A capital for each sentence** and the others are in **Find anything** (Ctrl+K).
- **Add today’s date** is in **Find anything** too, written as your document's
  language writes it. It does not change tomorrow.
- To set a paragraph apart as a quotation, choose **Quotation**. **Say who it is
  from** adds a name under it. Press Enter after its last word to write on below.
- **Centre** and **Right** set the paragraph you are in, or all you have selected, in
  the middle or on the right. Choose the same one again to put it back. Enter goes on
  there, and Enter again on the empty line goes back to the left. In a heading they
  move all the headings of that level, so that they look alike.
- **Contents** adds a table of contents, with the title and the depth of heading
  you choose. **What to list** makes it a list of the figures or the tables that
  have a caption instead. **Page break**, or Ctrl+Enter, starts a new page. Click either one in
  the writing to change it or take it out.
- Where all the writing is in columns, or part of it, **Add a column break** in **Find anything** has what
  comes next start in the next column. Click it and press Delete to take it out.
- Type `---` or `***` on a line of its own and press Enter for a line across the page. It
  is in **Find anything** too. Backspace just after it takes it out.
- For a wide table, put a page break before it, click the break and tick **Turn the
  pages after it on their side**. Do the same after the table to turn them upright
  again. To have the whole document on its side, press Ctrl+K, type `landscape` and
  choose **Turn the pages on their side, or upright**.
- A long table goes on over the pages, with its header row at the top of each. A short
  one stays in one piece. In a document from before this, Quoin says when rows are
  lost at the foot of a page, and **Let it go on over the pages** puts it right. It
  also says when words run off the paper.
- With the cursor in a table, its tools show above the page: add a row or a column,
  merge a cell with the next one, and have a column stand on the left, in the middle
  or on the right. **More** has the rest: move, sort and delete rows and columns, copy
  a row to the row under it, and merging with the cell below.
- Drag the edge of a column to make it wider or narrower. The one beside it gives way,
  and the last edge changes how wide the whole table is. Escape puts it back while the
  button is down. **Column widths** under **More** takes them in numbers, in per cent of
  the text or in centimetres. **Table as wide as the text** and **Table as wide as its
  words** are there too. A new table is as wide as the text.
- When one column has sentences in it and the others a word or two, choose **Columns to
  suit their words** there: it gets more of the width, and the table is not so high.
  **Columns all the same width** puts them back.
- To change several cells at once, drag from one to another, or hold Shift and use the
  arrows. The block between them is chosen, and the tools above the page are for all of
  it: merge or empty the cells, set their words left, centre or right, or delete their
  rows or columns. With three rows in the block you can add three more in one go.
  **Bold**, colours, copy and Delete work on the block too. **Select the whole row**,
  **column** or **table** in Find anything picks all of it.
- For a list in a cell, type `-` or `1.` and a space at the start of a line, or select
  the lines and choose **Bulleted item** or **Numbered item** in the menu beside
  **Pages**. Enter starts the next item, and Enter on an empty one ends the list.
  Backspace at the start of an item takes it out.
- When a table has grown too wide, **Swap rows and columns** under **More** in its tools
  turns it the other way round. The first column becomes the header row.
- **Lines and shading** in the table's tools gives it all its lines, only those across,
  one under the top row or none, and shades the top row, every other row or both.
  **Colour behind** is for the cell you are in, or for all that you have selected.
  Exports keep both.
- For a rota or a form to fill in by hand, press Ctrl+K, type `row height` and choose
  **High enough to write in by hand**. It is in the same window as the lines, and rows
  still grow with what is typed in them. Word, LaTeX and web pages get rows as high.
- For a column of days, dates, times or numbers, type the first one, press Ctrl+K, type
  `fill` and choose **Fill the cells below with what comes next**. After Monday comes
  Tuesday, and after Week 1 comes Week 2. Type two to say how far apart they are, such as
  09:00 and 09:30. Names can take turns: type them all once and then the first one again.
  **Fill the cells beside** does the same along a row. Only empty cells are filled.
- For a total, put the cursor in its cell, press Ctrl+K, type `sum` and choose **Add up
  the numbers above**. The sum is written as they are, with the same currency sign and
  decimals, and Quoin says when a cell above is no number. Where there are none above, it adds up
  those before it in the row. It is worked out once: do it again after a change.
  **Average of the numbers above** works the same way.
- For an invoice or an order, put the cursor in the column for the amounts and choose
  **Multiply the two columns before it**, under **More** in the table's tools. Every row
  that has a quantity and a price gets its amount, and one Undo takes them all back.
- For an agreement or minutes that people sign, press Ctrl+K and choose **Places to
  sign**. Write who signs, each on a line of their own, and tick what they fill in, such as
  a name and a date. The places stay together on one page.
- For a rota or a planner, press Ctrl+K and choose **Add a calendar of a month**. It is a
  table like any other, with room to write in each day and the names of the days in the
  language of the document.
- Cells copied from a spreadsheet and pasted in a table go into its cells, from the one
  the cursor is in, over what is there. The table grows to fit them. Pasted anywhere
  else they are a new table.
- To put things in another order, press Alt+Shift+Up or Alt+Shift+Down (Control+Shift
  on a Mac). It moves the paragraph, list item, picture, table or chapter you are in,
  or all that you have selected, past the one above or below. **Move up** and **Move
  down** do the same.
- For a long document, **Chapter** adds one as a file of its own. Give it a name,
  then click it in the writing to open it. **Back to** at the top goes back to the
  document, and each opens again where you left it. To take a chapter out, put the cursor just after it and press Backspace
  twice. Its file stays, and **Chapter** can put it in again. **Settings**,
  cross-references, citations and the word count take in the whole document,
  whichever chapter you are in.
- For an appendix, tick **It is an appendix** when you add the chapter. It is
  Appendix A, and the chapters after it are B, C and so on. In a document of one file,
  put the cursor in its heading, press Ctrl+K, type `appendix` and choose **Start the
  appendices here**. Away from a heading it starts a new one for you to name. The same
  search takes the letters off again.
- The words at the foot of the window are those of the whole document. Click them to see
  how many are in headings, footnotes, tables and captions, and to set a word limit. The
  foot then says how much of it you have used, with or without those.
- **Cross-reference** lists every heading, figure, table, equation and numbered item in
  the whole document. Choose one, and it reads as on the page, such as "Table 1". The number
  follows any change, and stands before the table's caption as well.
- For pictures, tables, footnotes, cross-references, citations, equations, links
  and comments, use the buttons above the page.
- **Special character** has the signs and letters that no key has, such as °, é and
  →. Type part of a name to find one, and press Enter. Those you used last are at
  the top.
- In a numbered list, the choice of how it counts also has **Count from another
  number**, for a list that goes on from an earlier one.
- For an agreement, a policy or a set of rules, choose **1.1 1.2 1.3** there. The list
  then counts under its heading, 2.1 and 2.2 with (a) and (b) below them, and so do the
  numbered lists after it. A cross-reference to an item gives its whole number, such as
  2.1(a), and keeps up when you move, add or delete a clause.
- To change or remove a footnote, cross-reference or citation, click it. For a
  link, put the cursor in its words and choose **Change link**.
- An equation looks as it does on the pages, with its number when it has one. Click
  it to change it. One that needs
  something Quoin cannot give it there, such as a value the pages work out, shows
  its Typst between dollar signs instead.
- For a new one, choose **Equation**, type it in and press Enter: `x^2` for a
  square, `1/2` for a fraction, `sqrt` for a root. On an empty line it gets a line
  of its own. Expert shows the Typst beside it;
  in Basic, choose **Show the Typst**.
- **Comment** is about the words you selected, or the word the cursor is in.
  Comments are beside the writing, or under it in a small window. **Close** puts them
  away. **View > Comments**, or the number of comments at the foot of the window,
  brings them back.
- A web or mail address becomes a link when you type a space or press Enter after
  it, or paste it on its own. To keep it as plain words, undo once.
- When you delete something that a cross-reference points at, the pages say `??` in
  its place, and the foot of the window says where. Click the reference to point it
  at something else. If the list of sources goes, **Put the list back** is there too.
  The same goes for a heading that you turn into a paragraph, as it has no number.
- To cite something new, choose **Citation**, then **New source**, and fill in the
  form. With a DOI, **Look it up** fills it in from [doi.org](https://doi.org);
  only the DOI is sent, and only when you press it. The document keeps its sources in
  `sources.bib`. To change one later, choose it in **Citation**, then **Change this
  source**.
- If Zotero is open on this computer, **Citation** can look in it too.
- When you cite something, **Page or part** adds the place in it, such as `p. 14`.
  Click the citation to change that later.
- You can also drop a file on the writing. A picture or a data file (CSV, TSV or
  JSON) goes where you drop it, once you have said what it shows. The words of a
  plain text file go straight in. A `.bib` or `.yml` bibliography is copied into
  the document, ready for **Citation**.
- What you paste from Word, an email or a web page keeps its headings, bold and
  italic words, links, lists and tables. Its fonts, colours and sizes stay behind.
  Ctrl+Shift+V pastes only the words. Plain text keeps its lists, and the lines of
  an address, a poem or a hymn. A copied picture, such as a screenshot, goes
  in as a dropped one does.
- What you cut or copy in Quoin can be pasted anywhere in the same document, chapters
  too, with its pictures, tables, live data and footnotes. After a cut,
  what refers to a picture still does once it is pasted. Pasted into Word or an email, lists,
  links, tables, pictures and footnotes arrive as what they are.
- To delete a picture, a table or a chart, click it and press Delete. Backspace just after
  one chooses it, and a second press deletes it. For a table, **More** has **Delete
  table**.
- A footnote from Word, LibreOffice or Google Docs is pasted as a footnote. Pictures
  among the words are left out, and Quoin says how many: copy each one on its own, or
  use **Picture**.
- For a page of photos, choose several files at once with **Picture**, or drop them on
  the writing together. One window asks what each of them shows, and how many go in a
  row. Tall and wide ones in a row are as high as each other, with nothing cut off.
- When you add a picture, say what it shows. A screen reader reads that out to
  people who cannot see it. The words stay under the picture as you write, and
  **Change alt text** beside them changes them.
- A picture that was dropped or pasted has no caption. **Add a caption** beside its
  alt text puts one under it to write in, and gives the picture a number. In a
  table it is in the table's tools. To take a caption off again, delete its words
  and press Backspace once more.
- To make a picture larger or smaller, pull one of its lower corners. Its size shows as
  it changes, and Escape puts it back. **Size** beside the alt text makes it a share of
  the width of the text, or an exact width. A picture with no caption can also go to
  the left or right. Word files, web pages and the rest keep the size.
- **Crop** beside that cuts off what you do not want. Drag the edges, or type how much
  to take off each side. What is left stays as large as it was, and is a file of its
  own: the whole picture stays in the document's folder, and **Crop** can show it again.
  **Square** keeps the sides as long as each other, and **Circle** cuts a round picture,
  such as a photo of someone in a CV.
  If there is something in it that nobody should see, take the whole one out of the
  folder before you send that. Drawings in SVG and PDF cannot be cropped.
- **Turn** turns a photo or a scan that lies on its side, a quarter to the right with each
  click. It stays as large as it was, and turning it all the way round leads back to the
  first file. Ctrl+K has a turn to the left.
- **Replace** puts another picture there, such as a newer version. Its size, its place, its
  caption and its alt text stay, so check that the alt text is still true.
- In a list, a picture goes in the item you are in, under its words, and the numbers go
  on after it: press Enter for the next step, or write on for more words in the same one.
  In a table it goes in the cell. **Change caption** beside its alt text opens a box
  to write the caption in.
- A table, code or a quotation in an item of a list shows as it does on the pages. Click
  it to change it, a table or a quotation in Typst.
- A small picture on a line of words, as Word files often have, is chosen with a click.
  Enter then asks for its alt text, and Ctrl+K has its size and crop.
- Two to four pictures or charts can stand side by side, each with its own caption
  and number. Add them one under the other, then choose **Put beside the one above**
  on the lower one. **Move left** changes the order and **Take out of the row** puts
  one on its own again. The same commands are under Ctrl+K while you are in its
  caption.
- Pictures in a row can share one caption, with (a) and (b) in it for each. While
  you are in a caption, press Ctrl+K and choose **Give the row of pictures one
  caption**, or **Give each picture its own caption** to go back.
- To write on after a picture or a table, press Enter in its caption, or click the
  page below it.
- In a list, press Tab to put an item under the one above it, and Shift+Tab or
  Backspace to bring it back out. It gets a number, a bullet or a box to match the
  items it is among then. In a table, Tab and Shift+Tab go from cell to
  cell. At the end of one of a template's slots, Tab goes to the next, as in a
  form. After words in a paragraph it lines up what comes next. To move on from the
  page to the buttons, press Escape and then Tab; type to carry on where you were.
- F6 goes to the next part of the window: the files, the buttons, the writing and
  each panel. Shift+F6 goes to the one before. Each part remembers where you were.
- Ctrl+Z takes back the last thing you typed, up to where you last paused, or
  the last change.

Some parts of a document sit in a grey box, such as a table of contents. These
are written in Typst. Click one to see what it says and change it.

**Settings** at the top changes the whole document: its title, paper, margins,
language, fonts, text size and the space between lines, and whether both edges
of the text line up. **Between paragraphs** is a space, or an indented first line
as in a novel or a journal. It also has columns, and numbers for the lines, which
journals often ask for so that reviewers can point to one. Word and LaTeX files
take these with them. In columns, the title runs across all of them, and so can a
picture or table: tick **Run across all the columns** in the size of the picture,
or choose **Across all columns** in the tools of the table. It then goes to the
top or the foot of a page, so a table has to fit on one. A font that is only on your computer is marked, because
other people will see another in its place.

The **Language** is what "Figure", "Contents", the dates and a template's own
headings, such as "Summary", are written in, where words break at the end of a
line, and what a screen reader reads the document in. In Arabic, Hebrew, Persian or Urdu, the pages and the writing run from the right.

Long words are broken with a hyphen at the ends of lines when both edges line up. The
box under that one breaks them without it, or never.

**Bulleted lists** has other signs than the round one: a dash, a square, a circle, a tick
or an arrow, for every list in the document.

**Colour of the headings** is for all of them and the title. Choose one from the list, or
**Another colour** for one of your own, such as `#a32020`. Word, slides, web pages and LaTeX
files have it too, though LaTeX leaves the title black.

**Colour of the page** makes it another than white, such as cream for people who find
black on white hard to read. Pages, PDF, web pages and LaTeX files have it. Word shows it
on the screen, and prints it only if you choose so in Word's own options, under Display.
For an envelope, choose its size in the **Paper** list. The address then starts
where the post looks for it, and **Margins** moves it.

Find anything (Ctrl+K) knows each setting by name: type `margins`, `page numbers` or
`font` to open Settings at that one.

**Settings** also sets the header, the footer and the page numbers, which print
on every page and go into a Word document. **Words across the page** puts a word
such as DRAFT over every page, in large pale letters, in PDF, Word and LaTeX
files and on paper. Empty the box to take it off again. **Line round the page** draws a
thin, thick or double line a centimetre in from the edge, as on a certificate.

**Picture behind the page** fills every page, or the first alone, with a picture under
the words, such as a letterhead or the border of a certificate. One of another shape than
the paper is cut at its sides, or at the top and bottom. The pages show it, and so do
PDF, Word and LaTeX files. Web pages have no pages, so they go without.

A cover looks better
with the header, footer and number left off the first page, and there is a box
to tick for that.

### Books, reports in chapters and theses

- **Paper** has the sizes that books are printed in, such as 6 × 9 inches and the UK
  paperback.
- **Margins**: **Wider on the inside, for binding** leaves room where the pages
  are bound. The wide side changes from page to page.
- **Main headings** can start a page, however you move the chapters about, or
  **Start a page on the right, as in a book**. The page before is left empty where
  it has to be.
- **Line under each main heading** draws one across the page, as many CVs and minutes
  have it. Word, LaTeX, web pages and e-books get it too.
- **Put the main heading that each page is under in the header** saves readers from turning
  back to see where they are. A page that a chapter starts on goes without.

- **Start counting the pages again**, in Find anything, puts in a page break after which
  the numbers start from 1, or from any other. Tick **Number the pages before it i, ii,
  iii** where a book has its contents and preface. Click the page break to change it, and
  a table of contents gives the numbers as they are printed.

Word and LaTeX files take these with them.

Three stars between two scenes of a story are in Find anything, as **Add a scene
break**.

A document made from a template has its fonts and page numbers under
**Template**. **Heading numbers** there numbers the headings, and
cross-references then show the number. Without it they read as the heading's
words.

Words the dictionary does not know are underlined. Press F7 on one, or
right-click it, for suggestions.

For words in another language, such as a Welsh greeting or a Latin name, select them,
press Ctrl+K and type `language of the words`. They have a line of dots under them from
then on, only in the writing, and their spelling is left alone. A screen reader reads
them out in that language, and Word, web pages, slides and LaTeX know which it is too.
A word that is underlined offers the same when you press F7 on it.

## Find your way round a long document

The headings are listed under the file's name on the left, with their numbers when
they have them. The one you are writing under is marked. Click another to go
there, in the writing or on the pages. **Find anything** (Ctrl+K) goes to a heading
too, by any of its words.

To move a section, with everything under its heading, drag it up or down the list.
The two arrows beside a heading do the same a step at a time, and so do Alt and the
up or down arrow key with the keyboard in the list. A small section can go into
another large one. Alt and the right arrow key put a section inside the one above it,
with all its headings a level lower, and the left arrow key brings it back out. Find
anything has these two as well. Page breaks, the start of the appendices and the list of
references stay where they are, and Ctrl+Z puts the section back.

In Expert, the **Outline** panel lists the headings of every file in the document.

## Have words put right as you type

**Preferences** (Ctrl+,) has a list of its own for this, **Replace as you type**. Say
what you type and what goes in its place: `teh` and "the", or `wrt` and "with regard to".
A space, a full stop or Enter after the word replaces it. One Undo gives back what you
typed. A word with a capital at its start gets one. The list is yours, on this computer,
and not part of any document.

## Check the grammar

Grammar is off until you choose who checks it, under **Grammar** in Preferences
(Ctrl+,). What may be a slip then has two straight lines under it, where a spelling
has one wavy line. Press F7 on it, or right-click it, to see why and what could stand
there instead. **Ignore in this document** leaves it alone from then on, and the
document keeps that in `.quoin/grammar.txt`.

- **Quoin** looks for a short list of common slips in English, such as "could of",
  "the the", "a hour" and "they was". It would rather miss one than underline what is
  right, so it is no substitute for reading your work through.
- **LanguageTool** is a free program that knows many more. You install it on your own
  computer and start it when you want it:
  1. Install [Java](https://adoptium.net) 17 or later.
  2. Download LanguageTool from its page on
     [running it yourself](https://dev.languagetool.org/http-server), and unzip it.
  3. In that folder, run
     `java -cp languagetool-server.jar org.languagetool.server.HTTPServer --port 8081`
     and leave its window open. On a Mac with Homebrew, `brew install languagetool`
     and `brew services start languagetool` do all three.
  4. In Preferences, choose **LanguageTool** and press **See if it answers**.

LanguageTool reads about 25 other languages too, and checks their spelling as well. A
document is read in the language that its settings give it. Quoin's own spelling and
grammar know only English, so they leave the others alone rather than underline every
word.

Neither sends your words anywhere. Quoin asks LanguageTool only on this computer, and
refuses any other address. The LanguageTool app for Windows and the add-ons for
browsers do not answer other programs, so they will not do here.

The grammar check reads the writing page. It leaves code, equations and what Typst
works out alone.

## Find and replace words

Press Ctrl+F while you write, or Ctrl+H on Windows and Linux. Enter goes to the next
match and Shift+Enter to the one before. **Replace** changes the one you are on, and
**Replace all** changes them all. A match may be bold in part: what goes in its place looks as its first
letter did.

In a document with more than one file, tick **Every file** to look in all of them.
The matches are listed file by file; click one to go to it. **Replace all** then
changes every file at once. They stay unsaved, and **Undo** on the message takes
all of it back. The files of a template are left out, and so are code and
equations.

## See the pages

Choose **Pages** at the top, or press `Ctrl+\`, to see the pages exactly as they
will print. They change as you write. Click a word on a page to put the cursor
there in the text. In Basic, choose **Pages** again to go back to writing at
that place.

## Check that everyone can use it

When something would stop a person who uses a screen reader, or who moves
through the document by its headings, the line at the bottom of the window says
how many things there are to put right. Click it to see them. You can also type
"accessibility" in **Find anything** (Ctrl+K), or start from **Export**.

The list covers every file in the document and keeps up as you write. It looks
for:

- no title, or no language
- a first heading below level 1, a level that is skipped, and a heading with no
  words
- a picture or chart with no alt text, and an equation with no words
- a table with no header row
- a link that says only "here" or "read more"

The button beside each one goes to it, or opens the box that puts it right. To
describe an equation, fill in **In words** where you edit it.

The check finds only what can be told by rule. It cannot tell whether alt text is
right, so read that yourself.

## Save

Press Ctrl+S. Quoin saves only when you ask it to. **Save As…** in the File
menu makes a copy of the whole document and opens it. To keep earlier copies to
go back to, use [versions](versions.md).

**Rename…** in the File menu gives the document another name, which is the name of its
folder on your computer. The title on its pages stays as you wrote it. **Open the
Document’s Folder** beside it shows where it is, to copy it or send it from there.

To have it done for you, tick **Save by itself** in Preferences (Ctrl+,). Quoin then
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

## Make it larger on the screen

Press Ctrl+= to make the writing larger, Ctrl+- to make it smaller and Ctrl+0 to put it
back. Turning the mouse wheel with Ctrl held down does the same. When you are looking
at the pages, it is the pages that grow. None of this changes the document or how it
prints. Quoin remembers the size of the writing, and it is under **Size** in
Preferences too.
