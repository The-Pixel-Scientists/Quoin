// SPDX-License-Identifier: MIT-0
//
// The Newsletter template. Colours, type, margins and the grid are in
// look.toml; the slots are listed in typst.toml.

#import "kit.typ": colour, dress, gutter, held, lay-out, line-across, pour, prompt, put, said, sheet, shows, slot, spans

#let look = toml("look.toml")

#let newsletter(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)
  show title: set text(size: look.fonts.size * 3.6pt)

  let part(name) = if shows(slots, name) { block(put(slots, name)) }
  let section(name) = if shows(slots, name) {
    context heading(level: 1, numbering: none, outlined: false, said(name))
    put(slots, name)
  }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      for name in ("issue", "picture", "lead") { part(name) }
      put(slots, "body")
      section("dates")
      section("contact")
    },
    word: {
      title(put(slots, "title"))
      line-across(3pt + colour(look, "accent"))
      part("issue")
      line-across(0.6pt + colour(look, "rule"))
      for name in ("picture", "lead") { part(name) }
      put(slots, "body")
      section("dates")
      section("contact")
    },
    pages: {
      set columns(gutter: gutter(look))
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" })
      place(top, scope: "parent", float: true, clearance: 1.6em, {
        show title: set block(below: 0.35em)
        title(put(slots, "title"))
        block(width: 100%, stroke: (top: 3pt + colour(look, "accent"), bottom: 0.6pt + colour(look, "rule")), inset: (y: 0.7em), put(slots, "issue"))
        if shows(slots, "picture") {
          set image(width: 100%, height: 62mm, fit: "cover")
          block(width: 100%, above: 1.2em, put(slots, "picture"))
        }
        if shows(slots, "lead") {
          set text(size: 1.12em)
          show heading.where(level: 1): set text(size: 1.25em)
          show heading.where(level: 1): set block(above: 0pt)
          block(width: 100%, above: 1.4em, put(slots, "lead"))
        }
        line(length: 100%, stroke: 0.6pt + colour(look, "rule"))
      })
      show heading.where(level: 1): set text(size: 0.85em)
      put(slots, "body")

      let dates = if shows(slots, "dates") { section("dates") }
      let contact = if shows(slots, "contact") { section("contact") }
      if dates != none or contact != none {
        place(bottom, scope: "parent", float: true, clearance: 1.6em, {
          show heading: set block(above: 0pt)
          block(width: 100%, fill: colour(look, "tint"), inset: 1.3em, {
            if dates != none and contact != none {
              grid(columns: spans(look, 7, 5), column-gutter: gutter(look), align: top, dates, contact)
            } else {
              dates
              contact
            }
          })
        })
      }
    },
  )
}
