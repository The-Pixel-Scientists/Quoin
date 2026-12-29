// SPDX-License-Identifier: MIT-0
//
// The Play template: a script for the stage. Colours, type, margins and the
// grid are in look.toml; the slots are listed in typst.toml, with the styles
// below and which of them comes after which.

#import "kit.typ": colour, dress, held, lay-out, new-pages, pour, prompt, put, said, sheet, shows, slot

#let look = toml("look.toml")

/// Whoever speaks next, on the same page as what they say.
#let character(body) = block(width: 100%, above: 1.3em, below: 0.55em, sticky: true, align(center, strong(upper(body))))

/// What they say.
#let speech(body) = block(width: 100%, above: 0.55em, body)

/// What happens, or how something is done.
#let direction(body) = pad(left: 2cm, block(width: 100%, above: 1.1em, below: 1.1em, emph(body)))

#let play(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)
  show heading: set align(center)
  show heading.where(level: 1): set text(size: 0.8em)

  let part(name) = if shows(slots, name) { block(width: 100%, put(slots, name)) }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      for name in ("author", "contact") { part(name) }
      if shows(slots, "people") {
        pagebreak()
        put(slots, "people")
      }
      pagebreak()
      put(slots, "body")
    },
    word: {
      show heading: it => align(center, it)
      v(7cm)
      align(center, {
        title(put(slots, "title"))
        part("author")
      })
      v(9cm)
      part("contact")
      if shows(slots, "people") {
        pagebreak()
        put(slots, "people")
      }
      // The pages count from the first act.
      new-pages(if look.page.numbers { "1" } else { "" })
      put(slots, "body")
    },
    pages: {
      set page(..sheet(look))
      {
        set align(center)
        v(1fr)
        title(put(slots, "title"))
        v(1.5em)
        text(size: 1.2em, part("author"))
        v(2fr)
        set align(start)
        part("contact")
      }
      if shows(slots, "people") {
        pagebreak()
        put(slots, "people")
      }
      // The pages count from the first act.
      set page(..sheet(look), columns: look.page.columns, numbering: if look.page.numbers { "1" }, number-align: top + right)
      counter(page).update(1)
      // Each act starts a page.
      show heading.where(level: 1): it => pagebreak(weak: true) + it
      put(slots, "body")
    },
  )
}
