# Checking your writing

## Spelling

Words the dictionary does not know are underlined. Press F7 on one, or
right-click it, for suggestions.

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

## Count the words

- The foot of the window says which page the cursor is on and how many words there are,
  or how many you have selected. Rest the pointer on the number for how long they take to
  read, and to read aloud. Click the number to see what the words are in, to set a
  limit, and to see how easy they are to read, for writing in English. Click the page, or press Ctrl+G, to go to another.
- The words at the foot of the window are those of the whole document. Click them to see
  how many are in headings, footnotes, tables and captions, and to set a word limit. The
  foot then says how much of it you have used, with or without those.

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
describe an equation, fill in **In words** where you edit it, or choose **Put it
in words** there and change what is not as you would say it. Where the list has
more than one, **Put all equations in words** does them together, in English
only. Read them through afterwards: Quoin works them out from the symbols and
cannot tell what yours mean.

The check finds only what can be told by rule. It cannot tell whether alt text is
right, so read that yourself.
