// SPDX-License-Identifier: MIT-0
//
// The Invoice template. Colours, type, margins and the grid are in
// look.toml; the slots are listed in typst.toml.

#import "kit.typ": colour, dress, gutter, held, in-a-row, lay-out, line-across, pour, prompt, put, sheet, shows, slot, spans

#let look = toml("look.toml")

#let invoice(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)

  let part(name) = if shows(slots, name) { block(put(slots, name)) }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      for name in ("sender", "recipient", "details") { part(name) }
      put(slots, "body")
      part("payment")
    },
    word: {
      in-a-row((7, 5), title(put(slots, "title")), part("sender"))
      line-across(1.2pt + colour(look, "accent"))
      in-a-row((7, 5), part("recipient"), part("details"))
      v(1.2em)
      put(slots, "body")
      part("payment")
    },
    pages: {
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" })
      let halves = grid.with(columns: spans(look, 7, 5), column-gutter: gutter(look))
      halves(title(put(slots, "title")), part("sender"))
      block(above: 1.4em, below: 1.6em, line(length: 100%, stroke: 1.2pt + colour(look, "accent")))
      halves(part("recipient"), part("details"))
      v(1.2em)
      put(slots, "body")
      if shows(slots, "payment") {
        block(width: 100%, above: 2.2em, breakable: false, fill: colour(look, "tint"), inset: 1.2em, put(slots, "payment"))
      }
    },
  )
}
