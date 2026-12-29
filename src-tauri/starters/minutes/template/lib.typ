// SPDX-License-Identifier: MIT-0
//
// The Minutes template. Colours, type, margins and the grid are in
// look.toml; the slots are listed in typst.toml.

#import "kit.typ": colour, dress, held, lay-out, line-across, pour, prompt, put, said, sheet, shows, slot

#let look = toml("look.toml")

#let minutes(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)

  let part(name) = if shows(slots, name) { block(put(slots, name)) }
  let section(name) = if shows(slots, name) {
    context heading(level: 1, numbering: none, said(name))
    put(slots, name)
  }
  // The items are numbered, so that they can be named later.
  let items = {
    set heading(numbering: "1.")
    put(slots, "body")
  }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      part("details")
      section("present")
      items
      section("actions")
      part("next")
    },
    word: {
      title(put(slots, "title"))
      part("details")
      line-across(1.2pt + colour(look, "accent"))
      section("present")
      items
      section("actions")
      part("next")
    },
    pages: {
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" })
      title(put(slots, "title"))
      part("details")
      block(above: 1em, below: 1.4em, line(length: 100%, stroke: 1.2pt + colour(look, "accent")))
      section("present")
      items
      if shows(slots, "actions") {
        block(width: 100%, above: 2em, fill: colour(look, "tint"), inset: 1.2em, {
          show heading: set block(above: 0pt)
          section("actions")
        })
      }
      if shows(slots, "next") { block(above: 1.6em, put(slots, "next")) }
    },
  )
}
