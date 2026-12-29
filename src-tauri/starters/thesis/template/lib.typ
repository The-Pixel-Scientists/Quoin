// SPDX-License-Identifier: MIT-0
//
// The Thesis template. Colours, type, margins and the grid are in look.toml;
// the slots are listed in typst.toml.

#import "kit.typ": colour, dress, held, lay-out, new-pages, pour, prompt, put, said, sheet, shows, slot

#let look = toml("look.toml")

#let thesis(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)

  let part(name) = if shows(slots, name) { block(put(slots, name)) }
  let section(name) = if shows(slots, name) {
    context heading(level: 1, numbering: none, outlined: false, said(name))
    put(slots, name)
  }
  // A list of what has a caption, once something has one.
  let list(kind, name) = context {
    let found = query(figure.where(kind: kind, outlined: true))
    if found.any(it => it.caption != none) {
      pagebreak(weak: true)
      outline(title: said(name), target: figure.where(kind: kind))
    }
  }
  let contents = {
    outline(depth: 3)
    list(image, "figures")
    list(table, "tables")
  }
  let chapters = {
    set heading(numbering: "1.1")
    show heading.where(level: 1): it => pagebreak(weak: true) + it
    put(slots, "body")
  }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      for name in ("author", "degree", "date") { part(name) }
      section("abstract")
      section("acknowledgements")
      contents
      chapters
    },
    word: {
      v(6cm)
      align(center, {
        title(put(slots, "title"))
        v(1.5em)
        part("author")
        v(5cm)
        part("degree")
        part("date")
      })
      // The pages before the first chapter count in small roman numerals.
      new-pages(if look.page.numbers { "i" } else { "" })
      section("abstract")
      if shows(slots, "acknowledgements") { pagebreak() }
      section("acknowledgements")
      pagebreak()
      contents
      new-pages(if look.page.numbers { "1" } else { "" })
      chapters
    },
    pages: {
      let numbered(style) = if look.page.numbers { style }
      set page(..sheet(look))
      {
        set align(center)
        set par(justify: false)
        v(1fr)
        line(length: 30%, stroke: 1.5pt + colour(look, "accent"))
        v(1.5em)
        title(put(slots, "title"))
        v(2em)
        text(size: 1.25em, part("author"))
        v(1fr)
        part("degree")
        v(1em)
        part("date")
        v(1fr)
      }

      // The pages before the first chapter count in small roman numerals.
      show heading.where(level: 1): set block(below: 1.4em)
      set page(..sheet(look), columns: look.page.columns, numbering: numbered("i"))
      counter(page).update(1)
      section("abstract")
      if shows(slots, "acknowledgements") { pagebreak(weak: true) }
      section("acknowledgements")
      pagebreak(weak: true)
      show outline.entry.where(level: 1): set block(above: 1.3em)
      show outline.entry.where(level: 1): set text(weight: "bold")
      contents

      set page(..sheet(look), columns: look.page.columns, numbering: numbered("1"))
      counter(page).update(1)
      chapters
    },
  )
}
