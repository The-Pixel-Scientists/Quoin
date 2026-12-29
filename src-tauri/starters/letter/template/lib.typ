// SPDX-License-Identifier: MIT-0
//
// The Letter template. Colours, type, margins and the grid are in look.toml;
// the slots are listed in typst.toml.

#import "kit.typ": colour, dress, gutter, held, in-a-row, lay-out, pour, prompt, put, sheet, shows, slot, spans

#let look = toml("look.toml")

#let letter(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)
  show title: set text(size: look.fonts.size * 1.2pt)
  show title: set block(above: 2em, below: 1.2em)

  let part(name) = if shows(slots, name) { block(put(slots, name)) }
  let subject = if shows(slots, "subject") { title(put(slots, "subject")) }

  set document(title: held(slots, "subject"))
  lay-out(
    flow: {
      for name in ("sender", "recipient", "date") { part(name) }
      subject
      put(slots, "body")
      part("sign-off")
    },
    word: {
      in-a-row((7, 5), [], part("sender"))
      v(1.5em)
      part("recipient")
      part("date")
      subject
      put(slots, "body")
      v(1em)
      part("sign-off")
    },
    pages: {
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" })
      grid(
        columns: spans(look, 7, 5),
        column-gutter: gutter(look),
        [], part("sender"),
      )
      v(1.5em)
      part("recipient")
      v(1em)
      part("date")
      subject
      put(slots, "body")
      if shows(slots, "sign-off") { block(above: 2em, breakable: false, put(slots, "sign-off")) }
    },
  )
}
