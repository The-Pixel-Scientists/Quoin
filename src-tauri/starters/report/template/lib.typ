// SPDX-License-Identifier: MIT-0
//
// The Report template. Colours, type, margins and the grid are in look.toml;
// the slots are listed in typst.toml.

#import "kit.typ": colour, dress, held, lay-out, pour, prompt, put, said, sheet, shows, slot

#let look = toml("look.toml")

/// A paragraph set in a tinted panel.
#let key-point(body) = block(
  width: 100%,
  fill: colour(look, "tint"),
  stroke: (left: 2.5pt + colour(look, "accent")),
  inset: (x: 1.1em, y: 0.9em),
  body,
)

#let report(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)

  let front = {
    title(put(slots, "title"))
    if shows(slots, "subtitle") {
      block(below: 1.3em, text(size: 1.3em, fill: colour(look, "headings"), put(slots, "subtitle")))
    }
    if shows(slots, "byline") { block(put(slots, "byline")) }
  }
  let summary = if shows(slots, "summary") {
    context heading(level: 1, numbering: none, outlined: false, said("summary"))
    put(slots, "summary")
  }

  let contents = outline(depth: 2)

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      front
      summary
      contents
      put(slots, "body")
    },
    pages: {
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" })
      place(top, scope: "parent", float: true, clearance: 2em, {
        line(length: 100%, stroke: 3pt + colour(look, "accent"))
        v(1.6em, weak: true)
        front
        if summary != none {
          show heading: set block(above: 0pt)
          block(width: 100%, fill: colour(look, "tint"), inset: 1.4em, above: 1.6em, summary)
        }
      })
      show outline.entry: set block(above: 0.75em)
      contents
      put(slots, "body")
    },
  )
}
