# Index and glossary

An index at the back of a document lists words with the pages they are on. A
glossary lists words with what they mean. In Quoin you mark the words where they
stand, and the lists make themselves and keep up as the document changes.

Marking words and adding the lists needs Expert, which you can turn on in
**Preferences** (Ctrl+,). In Basic, marks and lists that are already there stay
as they are.

## Mark a word

1. Select the word, or put the cursor right after it.
2. Choose **More**, then **Index**. You can also press Ctrl+K and type `index`.
3. Choose which list it is for:
   - **The index**: change what the index calls it, if you like. To put it below
     another word, such as “north wall” below “harbour”, type that word under
     **Under another word**.
   - **The glossary**: type what the word means.
4. Choose **Mark it**.

A small label, **index** or **glossary**, shows where the mark is. It is only in
the editor and is not printed. Click it to change the mark or take it away. If
you cut or copy the words with the label, the mark goes with them.

Mark a word for the index at each place you want the reader sent to. For the
glossary, once is enough. If you explain a word twice, the glossary uses the first.

## Print the lists

Put the cursor where the list goes, usually on an empty line at the end. Choose
**More**, then **Contents**, and pick **Index** or **Glossary**. The list covers
the whole document, with all its chapters.

The index is in two columns. Three pages or more in a row are written as 4–6.
Words are sorted without regard to capitals or accents.

## In other programs

- **Word**: the index is one of Word's own. It starts with Quoin's page numbers.
  Word lays out pages of its own, so click in the index there and press F9 to put
  them right. The marks are hidden. The glossary is a list of words in bold with
  their meanings.
- **LaTeX**: the marks are `\index` commands and LaTeX makes the index, so run
  `makeindex` as well. Overleaf does that by itself.
- **Web page, EPUB and slides**: these have no page numbers, so the index gives the
  heading each word is under, as a link.

An index in a Word or LaTeX document that you [import](importing.md) comes in as
one of these, with its marks. An entry that only sends the reader to another word,
such as “quay, see harbour”, is left out.

## Where they are kept

The first time you mark a word, Quoin puts `quoin-index.typ` in the document's
folder. It is a small Typst file that makes the lists. It is under the MIT-0
licence, so you may use it in any document, with or without Quoin.
