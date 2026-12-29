// SPDX-License-Identifier: MIT-0
//
// The Leaflet template: a sheet on its side, printed on both sides and
// folded in three. Colours, type, margins and the grid are in look.toml; the
// slots are listed in typst.toml.
//
// The first page is the outside. From left to right it has the part that
// folds in, the back and the front, and the second page has the three parts
// inside, so that each is in its place once the sheet is folded.

#import "kit.typ": colour, dress, held, in-a-row, lay-out, pour, previewing, prompt, put, said, sheet, shows, slot

#let look = toml("look.toml")

#let leaflet(body) = {
  let slots = pour(body, toml("typst.toml"))
  show: dress.with(look)
  show title: set text(size: look.fonts.size * 2.9pt)
  show heading.where(level: 1): set text(size: 0.75em)

  let part(name) = if shows(slots, name) { block(width: 100%, put(slots, name)) }
  let contact() = if shows(slots, "contact") {
    context heading(level: 1, numbering: none, outlined: false, said("contact"))
    put(slots, "contact")
  }

  set document(title: held(slots, "title"))
  lay-out(
    flow: {
      title(put(slots, "title"))
      for name in ("line", "picture") { part(name) }
      // The three parts inside are together on a page here too.
      pagebreak()
      put(slots, "body")
      pagebreak()
      part("flap")
      contact()
    },
    word: {
      in-a-row(
        (1, 1, 1),
        gutter: (look.page.left + look.page.right) * 1mm,
        page: true,
        part("flap"),
        (align: bottom, body: contact()),
        (align: horizon, fill: colour(look, "tint"), body: {
          title(put(slots, "title"))
          for name in ("line", "picture") { part(name) }
        }),
      )
      pagebreak()
      put(slots, "body")
    },
    pages: context {
      // As much at each side of a fold as at the edge of the paper.
      let fold = (look.page.left + look.page.right) * 1mm
      // Where to fold, in Quoin's preview only, over what the document has
      // there, such as a word across the page.
      let over = page.foreground
      let folds = over + if previewing {
        for (at, share) in ((top, 1), (top, 2), (bottom, 1), (bottom, 2)) {
          place(at + left, dx: 100% * share / 3, line(length: 5mm, angle: 90deg, stroke: (paint: rgb("#6b6b6b"), thickness: 0.6pt, dash: "dashed")))
        }
      }
      set columns(gutter: fold)
      set page(..sheet(look), flipped: true, numbering: none, foreground: folds)

      page(
        grid(
          columns: (1fr, 1fr, 1fr),
          rows: (1fr,),
          column-gutter: fold,
          {
            show heading: set block(above: 0pt)
            part("flap")
          },
          align(bottom, {
            show heading: set block(above: 0pt)
            contact()
          }),
          {
            // Out to the fold and the edges of the paper.
            let edge = (top: look.page.top, bottom: look.page.bottom, left: look.page.left, right: look.page.right)
            place(top + left, dx: edge.left * -1mm, dy: edge.top * -1mm, context block(
              width: page.height / 3,
              height: page.width,
              fill: colour(look, "tint"),
              place(bottom, block(width: 100%, height: 9mm, fill: colour(look, "accent"))),
            ))
            v(1fr)
            title(put(slots, "title"))
            if shows(slots, "line") {
              set text(size: 1.15em)
              part("line")
            }
            v(1fr)
            if shows(slots, "picture") {
              set image(width: 100%, height: 70mm, fit: "cover")
              part("picture")
            }
            v(1fr)
          },
        ),
      )
      set page(columns: look.page.columns)
      show heading.where(level: 1): set block(above: 1.4em)
      put(slots, "body")
    },
  )
}
