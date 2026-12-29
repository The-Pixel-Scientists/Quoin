// SPDX-License-Identifier: MIT-0
//
// The Certificate template. Colours, type, margins and the grid are in
// look.toml; the slots are listed in typst.toml.

#import "kit.typ": colour, dress, gutter, held, in-a-row, lay-out, pour, prompt, put, sheet, shows, slot

#let look = toml("look.toml")

#let certificate(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)
  show title: set align(center)
  set align(center)

  let part(name, ..how) = if shows(slots, name) { block(..how, put(slots, name)) }
  let large(name) = if shows(slots, name) {
    show: block.with(above: 1.9em, below: 1.9em)
    set text(font: look.fonts.headings, size: look.fonts.size * 2.6pt, fill: colour(look, "accent"))
    put(slots, name)
  }

  set document(title: held(slots, "title"))
  lay-out(
    flow: align(center, {
      title(put(slots, "title"))
      part("opening")
      large("name")
      put(slots, "body")
      for name in ("signed", "date") { part(name) }
    }),
    word: {
      v(1.5cm)
      align(center, {
        title(put(slots, "title"))
        part("opening")
        large("name")
        put(slots, "body")
        v(1.5cm)
        // Each has a line over it to write on.
        let line = 0.6pt + colour(look, "text")
        let ends = ("signed", "date").filter(name => shows(slots, name)).map(name => (top: line, body: part(name)))
        if ends.len() > 1 { in-a-row((7, 9, 7), ends.first(), [], ends.last()) } else if ends.len() > 0 { in-a-row((8, 7, 8), [], ends.first(), []) }
      })
    },
    pages: {
      let inside = calc.min(..("top", "bottom", "left", "right").map(side => look.page.at(side))) * 1mm
      let edge(share, stroke) = place(center + horizon, rect(width: 100% - inside * share, height: 100% - inside * share, stroke: stroke))
      set page(..sheet(look), flipped: true, columns: look.page.columns, numbering: if look.page.numbers { "1" }, background: {
        edge(0.9, 2.4pt + colour(look, "accent"))
        edge(1.15, 0.6pt + colour(look, "rule"))
      })
      v(1fr)
      title(put(slots, "title"))
      part("opening", above: 1.6em)
      large("name")
      put(slots, "body")
      v(1fr)
      // Each has a line over it to write on.
      let ends = ("signed", "date").filter(name => shows(slots, name))
      grid(
        columns: (7cm,) * ends.len(),
        column-gutter: 1fr,
        ..ends.map(name => block(width: 100%, stroke: (top: 0.6pt + colour(look, "text")), inset: (top: 0.6em), put(slots, name))),
      )
    },
  )
}
