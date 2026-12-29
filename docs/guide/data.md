# Numbers, tables and charts from data

Quoin can take a number, a table or a chart from a CSV, TSV or JSON file. When
the file changes, so does the document, and nobody has to retype a number.

## Add some data

1. Put the cursor where it should go, and choose **Data** above the page.
2. Choose a file. From Excel or another spreadsheet, save the sheet as CSV first. If
   it is not in the document's folder yet, Quoin copies it there. You can also drop the
   file on the writing, which does both steps.
3. Choose to show it as one number or word, a table, or a chart.
4. Choose the columns, and look at the drawing to see that it is right.
5. For a table or chart, write a caption. For a chart, write alt text too: say
   what it shows, for readers who cannot see it.
6. Choose **Add number**, **Add table** or **Add chart**.

To change a table or chart later, choose **Change table** or **Change chart**
under it. For a number, click it.

If the numbers come from an analysis in Tally, choose **From Tally** instead.
See [Figures from Tally](tally.md).

## A letter or certificate for each person

A document can have a copy for each row of a file: a letter for each person,
or a certificate for each name.

1. Put the cursor where a name or an address should go, or select a word that keeps
   its place, such as NAME. Choose **Data**, or type `mail merge` in Find anything (Ctrl+K).
2. Choose the file, then **A copy for each row**, and choose the column.
3. Do the same for anything else that differs. Take it all from one file.

The writing shows the name of each column. The pages show the copy for the
first row, and the buttons above them go to the others. A cell with nothing in
it leaves nothing, and a line with nothing else on it goes too, so an address without a
second line has no gap in it.

**Print** asks whether you want the copy on the pages or all of them.

To make the copies, choose **Export** and **PDF**. You can have a PDF for each
row, in a new folder and each named by a column, or all of them in one PDF to print. That one has
no tags for screen readers, so send people a PDF of their own. The other
formats export the copy on the pages.

For address labels, name badges or place cards, choose **Labels or cards on sheets**
instead: see [Labels, name badges and cards](exporting.md#labels-name-badges-and-cards).

Without Quoin, `typst compile main.typ --input row=2` makes the second.

## Keep it up to date

Replace the file in the document's folder with a new one of the same name.
The pages change at once, whether or not you were looking at that part.

Keep the column names the same. If a column or row that the document uses has
gone, or two columns have the name it asks for, Quoin says so. It never prints
a wrong or empty number in its place.

A number that the file writes with a sign, such as 62% or £1,200, keeps it on
the page and beside a chart. **Write 0.5 as 50%** leaves those as they are.
A chart needs numbers of one kind, so Quoin will not draw pounds and per cent
on one scale.

Alt text and captions do not change by themselves. Read them again after the
data changes.

## Charts

To draw a table that is in the document already, put the cursor in it, press Ctrl+K, type
`chart` and choose **Make a chart of this table**. Its numbers go into a CSV file in the
document's folder, without a row for the total, and the same window opens on them. The chart
follows that file and not the table, so make it again when the table changes.

There are four kinds: columns, bars, lines and points. Columns and bars compare
amounts, lines show change over time, and points show how two numbers go
together.
