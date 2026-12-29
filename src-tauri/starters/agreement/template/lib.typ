// SPDX-License-Identifier: MIT-0
//
// The Agreement template. Colours, type, margins and the grid are in
// look.toml; the slots are listed in typst.toml.

#import "kit.typ": colour, dress, held, lay-out, line-across, pour, prompt, put, sheet, shows, slot

#let look = toml("look.toml")

#let agreement(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)

  // The clauses under each heading count with it: 2.1 and 2.2 under 2.
  let clauses = {
    set heading(numbering: "1.")
    set enum(spacing: 0.9em)
    put(slots, "body")
  }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      put(slots, "parties")
      clauses
      put(slots, "schedules")
      put(slots, "signatures")
    },
    word: {
      title(put(slots, "title"))
      line-across(1.2pt + colour(look, "accent"))
      put(slots, "parties")
      clauses
      put(slots, "schedules")
      put(slots, "signatures")
    },
    pages: {
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1 of 1" })
      title(put(slots, "title"))
      block(above: 1em, below: 1.6em, line(length: 100%, stroke: 1.2pt + colour(look, "accent")))
      put(slots, "parties")
      clauses
      if shows(slots, "schedules") { block(above: 2em, put(slots, "schedules")) }
      // The places to sign stay together, after all that is signed.
      if shows(slots, "signatures") { block(above: 2.4em, breakable: false, width: 100%, put(slots, "signatures")) }
    },
  )
}
