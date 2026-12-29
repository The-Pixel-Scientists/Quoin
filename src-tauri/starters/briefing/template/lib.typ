// SPDX-License-Identifier: MIT-0
//
// The Briefing template. Colours, type, margins and the grid are in
// look.toml; the slots are listed in typst.toml.

#import "kit.typ": colour, dress, gutter, held, in-a-row, lay-out, line-across, pour, prompt, put, said, sheet, shows, slot, spans

#let look = toml("look.toml")

#let briefing(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)

  let part(name) = if shows(slots, name) { block(put(slots, name)) }
  let section(name) = if shows(slots, name) {
    context heading(level: 1, numbering: none, outlined: false, said(name))
    put(slots, name)
  }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      part("details")
      section("points")
      section("ask")
      put(slots, "body")
      part("contact")
    },
    word: {
      title(put(slots, "title"))
      part("details")
      let points = if shows(slots, "points") { (fill: colour(look, "tint"), body: section("points")) }
      let ask = if shows(slots, "ask") {
        (top: 3pt + colour(look, "accent"), frame: 0.6pt + colour(look, "rule"), body: section("ask"))
      }
      if points != none and ask != none {
        in-a-row((7, 5), gutter: gutter(look), points, ask)
      } else {
        section("points")
        section("ask")
      }
      put(slots, "body")
      if shows(slots, "contact") {
        line-across(0.6pt + colour(look, "rule"))
        part("contact")
      }
    },
    pages: {
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" })
      let panel(content, ..style) = {
        show heading: set block(above: 0pt)
        show heading.where(level: 1): set text(size: 1.15em)
        block(width: 100%, inset: 1.2em, ..style, content)
      }
      place(top, scope: "parent", float: true, clearance: 1.8em, {
        block(width: 100%, fill: colour(look, "headings"), inset: (x: 1.4em, y: 1.5em), below: gutter(look), {
          set text(fill: white)
          show title: set text(fill: white)
          show title: set block(below: 0.5em)
          title(put(slots, "title"))
          part("details")
        })
        let points = if shows(slots, "points") {
          panel(fill: colour(look, "tint"), section("points"))
        }
        let ask = if shows(slots, "ask") {
          panel(stroke: (top: 3pt + colour(look, "accent"), rest: 0.6pt + colour(look, "rule")), section("ask"))
        }
        if points != none and ask != none {
          grid(columns: spans(look, 7, 5), column-gutter: gutter(look), points, ask)
        } else {
          points
          ask
        }
      })
      put(slots, "body")
      if shows(slots, "contact") {
        block(width: 100%, above: 2em, breakable: false, stroke: (top: 0.6pt + colour(look, "rule")), inset: (top: 0.9em), put(slots, "contact"))
      }
    },
  )
}
