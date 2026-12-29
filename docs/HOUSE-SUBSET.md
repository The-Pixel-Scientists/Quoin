# The house subset

Quoin's visual editor owns part of Typst, called the house subset. It shows
everything else as a locked chip and never rewrites it. This page says which
is which. The code that applies it is `crates/quoin-source`.

## Owned

**Blocks**

- Paragraphs: text with the inline markup below.
- Headings (`=` to `======`).
- Bullet, numbered and term list items (`-`, `+` or `1.`, `/ Term:`).
- Paragraph breaks and comments, kept exactly as written.

**Inline markup**

- Text, spaces, line breaks (`\`), escapes, shorthands (`--`, `...`, `~`)
  and smart quotes.
- Strong (`*...*`) and emphasis (`_..._`).
- Raw text and code blocks (`` `...` `` and fenced), edited as a whole in a window
  of their own. A fence is longer than any run of backticks in the code.
- Links, labels (`<name>`) and references (`@name`, with a supplement).
- Symbols written as `#sym.name` or `#emoji.name`.
- Maths (`$...$`), edited as a whole in the maths editor, as long as it holds
  no `#` code but `#none`, for a matrix with no brackets. `#math.equation` with
  only `alt` and `block` is maths too.

**Function calls** written as `#name(...)` or `#name[...]` in markup, where
the name is one of: `footnote`, `cite`, `ref`, `link`, `figure`, `table`
(with `table.cell`, `table.header`, `table.footer`, `table.hline` and
`table.vline`), `image`, `emph`, `strong`, `underline`, `strike`,
`highlight`, `smallcaps`, `sub`, `super`, `quote`, `linebreak`,
`pagebreak`, `colbreak`, `h`, `v`, `lorem`, `heading`, `align`,
`outline`, `bibliography`, `title` (with one content block, as in
`#title[Tides]`), `rgb`, `luma` and `cmyk`, and the simple
layout calls `block`, `box`, `grid` (with `grid.cell`), `columns`, `place`,
`stack`, `pad` and `text`, and the live data functions `data-value`,
`data-table` and `data-chart`, plus any function the document's
template declares for its slots and frames.

**Names the document or its template declare.** Calls to a function, or
uses of a value such as `#product-name`, are also owned when:

- the document defines the name with a top-level `#let`;
- the document imports it by name from a file in its own folder
  (`#import "lib.typ": theorem`), not from a package;
- a file the document imports with `*` from its own folder defines it (the
  app reads those files and calls `Config::add_module_names`);
- the document's `quoin.toml` lists it under `[editor]`, or the template
  package's `typst.toml` lists it under `[tool.quoin]`:

```toml
[tool.quoin]
functions = ["definition", "theorem", "proof"]
values = ["product-name"]
```

**Styles.** The same tables may name the template's styles (#17). Each is
a function that takes one content block:

```toml
[editor]
paragraph-styles = ["note", "key-point"]
character-styles = ["term"]
next-styles = { note = "none", question = "answer", answer = "question" }
```

`next-styles` says what Return starts at the end of a paragraph in a style
(#520): another of the paragraph styles, or `"none"` for a plain paragraph. One
that is not in it goes on with itself.

A paragraph that is one call to a paragraph style, `#note[...]`, shows its
text with the style's name beside it. A character style's call,
`#term[...]`, shows its words marked in the run. Choosing a style changes
one call: the editor wraps the paragraph or the selected words, renames the
call, or takes it away. A style is an owned function too, so it needs no
entry under `functions`.

A document may also have styles of its own, in `quoin-styles.typ` beside its
main file (#305). Each is one `#let name(body) = ...` there, and a file that
uses one imports it by name: `#import "/quoin-styles.typ": key-finding`. The
editor offers them without any entry in `quoin.toml`, adds the import when a
style is first used in a file, and writes the definition as nested calls to
`block`, `align`, `pad`, `text` and the like. It changes only a definition it can
read back in that form. One written another way can still be used. A comment on
the same line says what comes after it, `// next: answer` or `// next: none`.

**Index and glossary.** A mark stands right after its words (#307):
`harbour#index-mark("harbour")`, `#index-mark("north wall", under: "harbour")` or
`WRP#glossary-mark("WRP", [World Risk Poll])`. The editor shows it as a chip and
writes it anew from a window. A mark whose arguments are anything but plain words
stays as it is. `#index-list(..)` and `#glossary-list(..)` alone on a line are
pieces like `#outline()`, of which the editor changes only the title. All four come
from `quoin-index.typ`, which Quoin copies into the document's folder and imports by
name in each file that uses one. No entry in `quoin.toml` is needed.

**Slots.** A template's `[[tool.quoin.slots]]` name the places its writing
goes (#30, [Templates](TEMPLATES.md)). `#slot("summary")` alone on a line
starts one. The editor shows the slot's name in its place, and the blocks
after it, up to the next marker, are ordinary blocks. A marker never joins
the paragraph before or after it.

**Prompts.** `prompts = ["prompt"]` in the same tables names the functions
that say what to write (#363). A paragraph that is one call to one,
`#prompt[Say why.]`, shows its words in grey. `#prompt(level: 1)[First story]`
is one for a heading of that level, and what is typed there is the heading
(#365). Typing there writes the new
words in place of the whole call, deleting any of it deletes the call, and
making a heading of it keeps the words and drops the call.

Arguments of an owned call that fall outside the house subset become
chips inside the call, so the rest stays editable: a figure whose body is a
drawing keeps an editable caption, and a table cell holding an unknown call
keeps its text. Owned argument values are strings, numbers, lengths
(including `-1em`), labels, `true`, `false`, `auto`, `none`, figure kinds,
alignments, named colours, `rgb`, `luma` and `cmyk`, arrays of those,
declared names, other owned calls, and content blocks (`[...]`).

## Locked

- `#set`, `#show`, `#let`, `#import`, `#include`, `#if`, `#for`, `#while`,
  `#{...}` and `#context`, as whole blocks.
- Any other function call. Inside a paragraph, or as an argument of an
  owned call, it becomes a chip; the text around it stays editable.
- Maths that holds `#` code, and anything with a syntax error.

## How edits work

Every edit is a text patch: a byte range and the text that replaces it.
Quoin checks each patch before keeping it:

1. The range sits inside one owned block and touches no locked chip, unless
   it removes a chip whole.
2. The patched source is parsed again and must have no more syntax errors
   than before.
3. Every locked piece outside the range must still be there, unchanged.

Typed text is escaped so it reads back exactly as typed. These characters
are always escaped with a backslash:

```
\ * _ ` $ # [ ] < > @ ~ / = + -
```

A `.` is escaped only where it would make `...` or start a numbered list. Bold over part of a word uses `#strong[...]`, since `*`
needs a word boundary.

A file opened and saved with no edits is byte for byte the same, because
blocks are copied from the source, never regenerated. CI checks this on
every file in `tests/corpus`.

## Edits the mapper offers

| Edit | What it writes |
| --- | --- |
| Type text | The text, escaped so it reads back exactly |
| Paste plain text | Blank lines start new paragraphs (or items, in a list); single line breaks become spaces |
| Paste with formatting | Words into the line, or headings, lists, tables, quotations and code between paragraphs, written as an import writes them. Items pasted into a list join it. Where the result would not read back the same, such as inside bold words, only the words go in |
| Link | `#link("...")[text]` for web and mail addresses only |
| Change a link | Its address only; a bare address becomes `#link("...")`. Removing one keeps its words |
| Chapter | `#include "chapters/name.typ"` as a block of its own, with the file named from the one it goes in. A new file starts with its name as a heading. Only an include of a plain string is a chapter; one worked out by code is locked |
| Pages of a PDF | One `#for n in (1, 2) { ... }` with an `image("/assets/paper.pdf", page: n)` in it, in a `page(margin: 0pt, ...)` where each has a page of its own. It is locked, and only this exact form is read back and changed |
| Appendices | `#set heading(numbering: "A.1", supplement: [Appendix])` and `#counter(heading).update(0)` before the first chapter that is one. Those after it need nothing |
| Footnote | `#footnote[...]` with the note's text escaped |
| Change a footnote | Only the words that differ, so formatting and references in the rest stay. Refused when a change crosses the edge of either |
| Reference | `@label`, or `#ref(<label>)` where text runs straight on; `labels()` lists the targets. Something with no name gets one, such as `<fig:tides>`, in the same undo step |
| Change a reference or citation | The label, and the supplement only when the page is changed, so one with emphasis stays as it is |
| Find and replace | Searches only the document's own text (never code, maths or chips); each replacement is escaped for where it lands, all in one patch. In every file, each file that has a match gets a patch of its own |
| Bold or italic | `*...*` or `_..._`, or `#strong[...]` / `#emph[...]` inside a word |
| Underline, superscript, subscript | `#underline[...]`, `#super[...]`, `#sub[...]` |
| Highlight, strikethrough | `#highlight[...]`, `#strike[...]` |
| Text colour | `#text(fill: rgb("#rrggbb"))[...]`, never one inside another. A call to `text` that sets more than a colour stays as it is |
| Larger or smaller words | `#text(size: 1.5em)[...]`, with one call for the size and another for the colour. The size is a share of the size round the words |
| Words of another language | `#text(lang: "cy")[...]`, in a call of its own beside those for the colour and the size |
| Quotation | `#quote(block: true)[...]` around whole paragraphs, with `attribution: [...]` for who it is from |
| Paragraphs in the middle or on the right | `#align(center)[...]` or `#align(right)[...]` around whole paragraphs. Taken away again, they are plain paragraphs |
| How a numbered list counts | `#set enum(numbering: "a.i.")` as a block before the list, with a sign for each level (`1`, `a`, `A`, `i` or `I`). What held before is set again after it when anything follows, since a table or another file may have lists too. Refused when the template or the main file sets it in Typst that cannot be repeated here. A rule that sets more than this stays, with another after it |
| Table of contents | `#outline()` as a block of its own, with `title` (words or `none`) and `depth`. A list of figures or tables has `target: figure.where(kind: image)` or `kind: table`, and no `depth` |
| Page break | `#pagebreak()` as a block of its own, with `to: "odd"` or `to: "even"` for the side it goes to |
| Page break that turns the pages after it | `#set page(flipped: true)` as a block of its own, after the first words, and `false` to turn them upright again. Before the first words it is a setting of the whole document |
| Lines to write on, or an empty box | `#box(width: 1fr, height: 1.8em, stroke: (bottom: 0.5pt))` for each line, or `#box(width: 1fr, height: 4cm, stroke: 0.5pt)`, on a new line (` \ `) of the paragraph. A single line goes after the words |
| Words at both sides of a line | `#h(1fr)` between them, or `#box(width: 1fr, repeat(gap: 0.2em)[.])` with dots. In the lines of a selection, one takes the place of the other |
| Something round several blocks | A box is a paragraph style's call, `#boxed[`, a line with `]` at its end, and empty lines between those and the blocks. What is kept on one page has `#block(breakable: false)[`, and a part in columns `#columns(2, gutter: 2em)[`, or 3. The first of either adds a `show` rule at the top, which lets something higher than a page run on, or makes the columns the same height. Only on the page itself, and no columns in columns |
| Line across the page | `#line(length: 100%)` as a block of its own. One of another length or at a slant stays as it was written |
| Shift+Enter, or Enter in a table cell | ` \ `, a new line in the same paragraph |
| Enter | A paragraph break, or a new `-` or `+` list item at the same indent |
| Move blocks up or down | Trades places with the block above or below, with the space between them kept. A list item takes those under it, comments go with what they are beside, and settings and slot markers stay |
| Tab, Shift+Tab in a list | Indents or outdents the item and the items nested under it |
| Delete at the end of a paragraph | Joins it to the next paragraph |
| Heading level | Changes the `=` marker only |
| Block kind | Swaps the marker between paragraph, heading and list item; one-line blocks only |
| Delete a range | Removes it, if that leaves no new syntax errors. A link or a formatting call goes with the last of its words |
| Edit an equation | Replaces the whole `$...$`, refused if the new maths does not parse. One described in words is `#math.equation(alt: "...", $...$)`, with `block: true` when it has its own line |
| Change a setting | Sets or adds a named argument on an owned call, such as a figure's `placement`; the value must be in the house subset |
| Run across the columns | Gives a figure `placement: auto` and `scope: "parent"`, and puts a figure round a picture or a table that has none, with these two last. Taking it back removes what it added, and that figure; a side the picture stood on is not remembered. A table of more than 30 rows is refused, since a figure that floats has to fit on one page |
| Add or delete a table row | Writes or removes a row of `[]` cells, on its own line when rows are written one per line |
| Add or delete a table column | Changes `columns` (a count, or an array of widths that gains `auto`) and every row with it |
| Live data | `#data-value(...)` in the sentence, or a figure holding `data-table(...)` or `data-chart(...)` as a block of its own, with the import it needs at the top of the file; undo takes both back in one step |
| Chart from Tally | A figure holding `image(...)`, whose `alt` is a `#data-value(...)` so that the words change with the picture |
| Change live data | Rewrites the call from the dialog's choices and keeps arguments the dialog does not know, such as `height` |
| Paragraph style | Wraps the paragraph in `#style[...]`, renames the style call it has, or removes the call |
| Write in an empty slot | Leaves an empty line after the slot's marker, adding the marker first when the document has none |
| Add a frame | `#frame(...)[]` on its own line, at a place in the text that falls on the page it was drawn on, and the import of `frame` the first time |
| Move, size or turn a frame | Only the values that changed, in the unit each already had, or millimetres |
| Sign of bulleted lists | `#set list(marker: [–])` near the top, with the sign |
| Higher rows in a table | `inset: (y: 9pt)`, or `inset: (y: 14pt)` to write in by hand |
| Colour, line, corners, space or shape of a frame | `fill`, `stroke`, `radius`, `inset` or `shape` in its call, only the one that changed. A line is `1pt + rgb("#12263a")` |
| Put a picture in a frame | `#image("/assets/crane.png", width: 100%, height: 100%, fit: "contain", alt: "...")` in a frame that holds nothing or another picture |
| Layer a frame | Trades places with other frame calls on its page; the text between them stays, and linked frames keep their order |
| Run a frame's text on into another | `link: "story-1"` on both, and on the same page the second call moves to just after the first |
| Take a frame out of a chain | Its `link`, and its words move to the next frame of the chain, or the one before |
| Delete a frame | The call, what it holds, and the blank line after it. A linked frame's words stay in the chain |
| Put text or a picture in a slot | New paragraphs, or `#image("/assets/...")`, at the end of the slot. In a picture slot that has one, the picture's path changes and its alt text goes |
| Move writing to a slot | The selected words, or whole blocks as they are written, go to the end of the slot. Locked Typst can move but does not change |
| Character style | Wraps the selected words in `#style[...]` (ending the call with `;` before a `[`), or removes the call around the cursor |

Table edits work on `table` and `grid`. They leave headers, footers and
lines alone, and refuse tables with merged cells or a column count Quoin
cannot read, rather than guess at the layout.

Every applied patch returns the patch that undoes it, so undo and redo are
patches too. Applying a patch reparses only the part of the tree it
touched (Typst's incremental reparser); tests check the result matches a
fresh read of the same text.

Nested list, numbered list and term items are blocks of their own, with a
`depth` (0 at the top level), so the editor shows one line per item. An item
that carries on with its own text after its nested items stays one block.

## The editor's view

`Document::view()` gives the editor what to draw: one `BlockView` per block,
each with inline runs (`Text` with strong and emphasis marks, `Call` for
footnotes, citations, figures and the like with their arguments, `Math`,
`Raw`, `Ref`, `Label`, `Link`, `Linebreak` and `Chip`). Every run carries its
byte range in the source. A `Text` run marked `exact` has the same text as
its source, so a cursor offset inside it maps straight to a source offset
for `insert_text` and the other edits; other runs are atomic. The view
serialises to JSON with serde for the interface.

## What the corpus shows so far

The corpus is the starting `main.typ` of 80 templates from Typst Universe.
On 20 December 2026 the editor owned 47.5% of their bytes overall and 68% of their document bodies. That is low because
starter files are mostly template set-up (`#import`, `#show`, `#set` and
long configuration calls), which is meant to be locked. The prose those
files hold is owned. See `docs/adr/0001-spike-report.md` (#9).

## Real documents

`tests/corpus/documents` holds 25 real documents and chapters (theses,
papers, lecture notes, manuals and a book) from public repositories under
open licences (#55). Measured on 20 December 2026 with
`cargo run --example stats -- tests/corpus/documents`:

| | Body bytes owned |
| --- | --- |
| House subset only | 58% |
| Default: names the file defines itself (#56) | 61% |
| Every name declared, as the app will do from template files (#56) | 92% |

What stays locked with every name declared is mostly `#set` and `#let`
lines, drawings (`cetz.canvas`, diagrams) and package calls such as `mermaid`.
