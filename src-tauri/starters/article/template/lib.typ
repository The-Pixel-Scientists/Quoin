// SPDX-License-Identifier: MIT-0
//
// The Article template. Colours, type, margins and the grid are in
// look.toml; the slots are listed in typst.toml.

#import "kit.typ": colour, dress, gutter, held, lay-out, pour, prompt, put, said, sheet, shows, slot

#let look = toml("look.toml")

#let article(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)

  let front = {
    title(put(slots, "title"))
    if shows(slots, "authors") { block(below: 1.6em, put(slots, "authors")) }
  }
  let abstract = if shows(slots, "abstract") {
    context heading(level: 1, numbering: none, outlined: false, said("abstract"))
    put(slots, "abstract")
  }
  let keywords = if shows(slots, "keywords") { block(above: 1.2em)[*#context said("keywords")* #put(slots, "keywords")] }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      front
      abstract
      keywords
      put(slots, "body")
    },
    pages: {
      set columns(gutter: gutter(look))
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" })
      place(top, scope: "parent", float: true, clearance: 2.2em, {
        front
        block(width: 100%, stroke: (y: 0.6pt + colour(look, "rule")), inset: (y: 1.2em), {
          show heading: set text(size: 1em)
          show heading: set block(above: 0pt, below: 0.7em)
          abstract
          keywords
        })
      })
      put(slots, "body")
    },
  )
}
