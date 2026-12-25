// SPDX-License-Identifier: MIT-0
//
// The Poster template. Colours, type, margins and the grid are in look.toml;
// the slots are listed in typst.toml.

#import "kit.typ": colour, dress, gutter, held, lay-out, pour, prompt, put, sheet, shows, slot

#let look = toml("look.toml")

#let poster(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)
  show title: set text(size: look.fonts.size * 3.4pt)
  let part(name) = if shows(slots, name) { block(put(slots, name)) }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      for name in ("authors", "message", "picture") { part(name) }
      put(slots, "body")
      part("contact")
    },
    pages: {
      set columns(gutter: gutter(look))
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" })
      place(top, scope: "parent", float: true, clearance: 1.6em, {
        title(put(slots, "title"))
        if shows(slots, "authors") { block(below: 1.2em, text(size: 1.15em, put(slots, "authors"))) }
        if shows(slots, "message") {
          block(width: 100%, fill: colour(look, "headings"), inset: (x: 1.4em, y: 1.3em), {
            set text(size: 1.7em, weight: "bold", fill: white)
            set par(leading: 0.5em)
            put(slots, "message")
          })
        }
        if shows(slots, "picture") {
          set image(width: 100%, height: 190mm, fit: "cover")
          block(width: 100%, above: gutter(look), put(slots, "picture"))
        }
      })
      show heading.where(level: 1): set block(above: 1.3em)
      put(slots, "body")
      if shows(slots, "contact") {
        place(bottom, scope: "parent", float: true, clearance: 1.2em, block(
          width: 100%,
          stroke: (top: 4pt + colour(look, "accent")),
          inset: (top: 0.8em),
          put(slots, "contact"),
        ))
      }
    },
  )
}
