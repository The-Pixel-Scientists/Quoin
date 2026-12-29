# Templates

A Quoin template sets how a document looks and names the places its writing
goes. This page is the format, for anyone making a template by hand. The
template editor and the slot panel work on the same files.

A document carries its template in its own folder, so it always compiles,
with or without Quoin, and never changes because a template was updated
somewhere else.

```
my-report/
  main.typ             the writing
  quoin.toml           the document's settings
  template/
    typst.toml         the template's name, slots and styles
    look.toml          colours, fonts, margins and grid
    lib.typ            the page layout
    kit.typ            Quoin's helper, the same in every template
```

`template/` is an ordinary Typst package folder. Quoin comes
with fourteen, in `src-tauri/starters/`, each a complete example: Report,
Article, Letter, Invoice, Agreement, Certificate, Leaflet, CV, Minutes, Thesis,
Briefing, Newsletter, Play script and Poster.

## Filling slots

A slot is a named place in the template. A document starts one with a marker
on a line of its own, and every paragraph, heading, table or figure up to the
next marker goes into it:

```typst
#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: report

#slot("title")

Safety at work

#slot("summary")

Most people feel safe at work.

- Reporting is low.
- Training helps.
```

In the visual editor each marker shows as the slot's name. The Slots panel
lists every slot, with the first words of what is in it:

- Drag writing from the page onto a slot to move it there. Drop a picture,
  a text file or words from another app to add them. Pictures are copied
  into the document's `assets` folder.
- Without a mouse, choose the slot to put the cursor in it, **Move selection
  here** or **Add picture…**.
- What is already in the slot stays, with the new arrival after it. A picture
  put in a picture slot takes the place of the one there.
- Clicking an empty slot on the page puts the cursor in it.

How it works:

- Slots can come in any order. The template decides where each one goes.
- Writing before the first marker, and writing in a slot the template does
  not have, goes in the main slot, so changing template never loses words.
- An empty slot shows as a labelled outline in Quoin's preview. It is left
  out of every export.
- A slot says what goes somewhere, never where on the page. Boxes placed by
  hand are frames, which the document owns.

## Changing a template without code

Choose **Template** at the top of a document that has one. The template
editor opens beside the pages, and every change shows on them at once:

- colours, with a warning when words would be hard to read against white
  paper or the panel colour;
- fonts, sorted into those that come with Quoin, those in the document's own
  folder and those on this computer only, which other people may not have;
- text size, paper, margins and page numbers. Expert adds the space between
  lines, the size of each heading level, columns and the grid.

Undo and Redo, on the panel or by the usual keys while you are in it, step
through the changes. They are written to `template/look.toml` when you save
the document, and nothing else in that file is touched: comments and values
of your own stay as they are. The editor offers only the values the file has.

**Change Template** moves a document that is written already. It fills slots by
name, so call yours what the shipped templates do where they mean the same:
`title`, `summary` or `abstract`, `byline` or `authors`, `contact`, `body`.

**Save as template** keeps the look for new documents. It leaves the writing
and pictures out unless you ask to keep them.

## `typst.toml`

The package manifest, with Quoin's part under `[tool.quoin]`:

```toml
[package]
name = "my-report"
version = "1.0.0"
entrypoint = "lib.typ"

[tool.quoin]
title = "My report"                  # the name people see
look = "look.toml"
prompts = ["prompt"]                 # calls that say what to write
paragraph-styles = ["key-point"]     # see HOUSE-SUBSET.md
character-styles = []
next-styles = { key-point = "none" } # what Return goes on with, see HOUSE-SUBSET.md

[[tool.quoin.slots]]
name = "title"                       # letters, digits, - and _
label = "Title"                      # the name people see
hint = "what the report is called"   # shown while it is empty
kind = "line"                        # line, text (the default) or picture

[[tool.quoin.slots]]
name = "body"
label = "Report"
hint = "the report itself"
main = true                          # exactly one slot is the main one
```

Slots are listed in the order they are usually written. `kind` is a guide for
the person and the slot panel. It does not stop anything going in.

## `look.toml`

Everything the template editor changes. `lib.typ` reads it, so changing a
value here changes the document without touching any Typst.

```toml
[colours]              # "#rrggbb"
text = "#1f2328"
headings = "#12263a"
accent = "#9a3412"     # links and rules
tint = "#eef2f5"       # the fill of panels
rule = "#b8c2cc"       # thin lines

[fonts]
body = "Source Serif 4"
headings = "Source Sans 3"
size = 10.5            # points
leading = 0.72         # space between lines, in ems
scale = 1.18           # how much bigger each step up is
justify = false

[page]                 # millimetres
paper = "a4"
top = 28
bottom = 25
left = 25
right = 25
columns = 1
numbers = true         # page numbers

[grid]
columns = 12
rows = 16
gutter = 5             # millimetres
```

The grid divides the space inside the margins. Templates line their parts up
to its columns, and frames snap to it.

A template that Quoin makes from a Word file has no `scale`. It has the size of
each level under `[headings]` (`title`, `level-1` to `level-4`), and a colour for
each level that is not like the first (`heading-2` and so on). The template editor
offers those where they are.

A template may add tables and keys of its own for `lib.typ` to read. Quoin
leaves the ones it does not know as they are.

## `lib.typ` and `kit.typ`

`lib.typ` defines the function the document shows itself with. It takes the
document apart with `pour`, then lays each slot out with `put`:

```typst
#import "kit.typ": dress, held, lay-out, pour, prompt, put, sheet, shows, slot
#let look = toml("look.toml")

#let my-report(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)
  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      put(slots, "body")
    },
    pages: {
      set page(..sheet(look))
      title(put(slots, "title"))
      put(slots, "body")
    },
  )
}
```

| From `kit.typ` | What it does |
| --- | --- |
| `slot(name)` | The marker. `lib.typ` must import it so that the document gets it |
| `prompt[Say why.]` | A paragraph of `main.typ` that says what to write there. Only the preview has it. `prompt(level: 1)[First story]` is for a heading that the writer makes up, `prompt(style: speech)[What they say]` for a paragraph in one of the template's styles, and `prompt(item: true)[What has to be done.]` for an item of a numbered list. `lib.typ` must import it too |
| `pour(body, manifest)` | Takes the document apart into the manifest's slots |
| `put(slots, name)` | The slot's content, or its outline when it is empty in the preview |
| `held(slots, name)` | The slot's content, or `none` |
| `shows(slots, name)` | Whether to draw a heading or panel around the slot |
| `said(name)` | A word the template prints itself, such as the heading over an abstract, in the document's language: `abstract`, `summary`, `points`, `ask`, `present`, `actions`, `dates`, `contact`, `figures`, `tables`, `acknowledgements` or `keywords`. Put `context` before the whole heading: `context heading(level: 1, said("summary"))` |
| `dress.with(look)` | Fonts, colours, headings, tables and spacing from `look.toml` |
| `sheet(look)` | Paper and margins, for `set page(..)` |
| `colour(look, name)` | A colour from `look.toml` |
| `spans(look, 2, 1)`, `gutter(look)` | Column widths on the grid, here two thirds and one third |
| `lay-out(pages:, flow:, word:)` | `pages` for paper, `flow` for a web page and LaTeX, and `word` for a Word document, which gets `flow` where there is no `word` |

Word lays its pages out itself, so `word` says only what goes where on them. It
can have `pagebreak()`, `v(..)` with a height, `align(center, ..)` and these:

| From `kit.typ` | What Word gets |
| --- | --- |
| `in-a-row((7, 5), a, b)` | The parts next to each other, here with 7 and 5 twelfths of the width. `gutter:` is the room between them, and `page: true` makes them as high as the page. A part can be a dictionary: `(body: .., fill: .., top: 0.6pt + black, frame: .., align: bottom)` |
| `line-across(1pt + red)` | A line across the text |
| `line-under.with(1pt + red)` | A line under headings: `show heading.where(level: 1): line-under.with(..)` |
| `new-pages("i", from: 1)` | A new page, from where the pages count from the start again with such numbers. Those before the first one have no numbers where the document's first page has none |

Put each slot on the page once, in the flow. Content in a page's header,
footer, foreground or background is decoration to a screen reader, so slots
do not belong there.

## Accessibility

Every template Quoin ships passes these, and yours should too:

- With its slots filled it exports to PDF/UA-1 and PDF/A-2b with no errors,
  and veraPDF finds nothing wrong with either.
- The title uses Typst's `title`, and headings start at level 1.
- Text, headings and accent have a contrast of at least 4.5 to 1 on white
  and on the tint.

## Adding a template to Quoin

Put `template/`, `main.typ` and `example.typ` in a folder under
`src-tauri/starters/`, and list it in `SHIPPED` in `src-tauri/src/starters.rs`.
`main.typ` is what a new document starts with: every slot marked, and the
body sketched, with a `#prompt[..]` under each heading. `example.typ` is the same document filled in, for its picture
in **New from template**. Use only fonts that come with Quoin. The tests check
the slots, the contrast, both PDF standards and the typing speed.

## Licence

The template files Quoin puts in a document are under MIT-0 (MIT No
Attribution). Your document, and any template you make from one of these, is
yours to share, sell or keep as you like, with no credit needed. The rest of
Quoin is under the GNU AGPL.
