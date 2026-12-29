// SPDX-License-Identifier: MIT-0
//
// The CV template. Colours, type, margins and the grid are in look.toml;
// the slots are listed in typst.toml. It is one column with nothing beside
// anything else, so that software that sorts applications reads it in order.

#import "kit.typ": colour, dress, held, lay-out, line-under, pour, prompt, put, sheet, shows, slot

#let look = toml("look.toml")

#let cv(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)
  show title: set text(size: look.fonts.size * 2.2pt)
  show title: set block(below: 0.45em)

  let part(name) = if shows(slots, name) { block(put(slots, name)) }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      part("role")
      part("contact")
      put(slots, "body")
    },
    word: {
      show heading.where(level: 1): line-under.with(0.7pt + colour(look, "rule"))
      title(put(slots, "title"))
      part("role")
      part("contact")
      put(slots, "body")
    },
    pages: {
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" })
      show heading.where(level: 1): set block(
        width: 100%,
        above: 1.6em,
        below: 0.9em,
        stroke: (bottom: 0.7pt + colour(look, "rule")),
        inset: (bottom: 0.35em),
      )
      show heading.where(level: 2): set block(above: 1.3em, below: 0.6em)
      title(put(slots, "title"))
      if shows(slots, "role") {
        block(above: 0.4em, text(size: 1.2em, fill: colour(look, "accent"), put(slots, "role")))
      }
      part("contact")
      v(0.6em)
      put(slots, "body")
    },
  )
}
