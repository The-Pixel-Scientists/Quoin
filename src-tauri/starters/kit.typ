// SPDX-License-Identifier: MIT-0
//
// Quoin's template kit. Every template carries this file, unchanged, beside
// its own lib.typ, so a document made from it compiles with plain Typst too.
//
// A document fills a template's slots with markers. `#slot("summary")` on a
// line of its own starts the slot called "summary", and everything up to the
// next marker goes into it. The template takes the document apart at the
// markers with `pour`, then lays each slot out with `put`.

/// Starts a slot. What follows, up to the next marker, fills it.
#let slot(name) = metadata((quoin: "slot", name: name))

#let _is-marker(it) = {
  it.func() == metadata and type(it.value) == dictionary and it.value.at("quoin", default: none) == "slot"
}
#let _sequence = [a *b*].func()
#let _styled = { set text(red); [a] }.func()
#let _is-space(it) = it == [ ] or it.func() in (parbreak, linebreak)

/// The document as a flat list of pieces with the markers at the top. A set
/// or show rule in the document wraps all that follows it, markers too, so
/// each stretch between two markers is wrapped in the rule on its own. One
/// that is in a slot (`inside`) ends with it: pages turned on their side in
/// the main part say nothing of a panel that is laid out after it.
#let _pieces(body, inside: false) = {
  if body.func() == _sequence {
    let out = ()
    for child in body.children {
      let pieces = _pieces(child, inside: inside)
      inside = inside or pieces.any(_is-marker)
      out += pieces
    }
    return out
  }
  if body.func() != _styled { return (body,) }
  let out = ()
  let run = ()
  let ended = false
  let wrapped(run, ended) = if run.len() == 0 { () } else if ended { run } else { (_styled(run.join(), body.styles),) }
  for piece in _pieces(body.child, inside: inside) {
    if _is-marker(piece) {
      out += wrapped(run, ended)
      run = ()
      ended = inside
      out.push(piece)
    } else { run.push(piece) }
  }
  out + wrapped(run, ended)
}

#let _trim(pieces) = {
  let from = pieces.position(p => not _is-space(p))
  if from == none { return () }
  let to = pieces.len() - pieces.rev().position(p => not _is-space(p))
  pieces.slice(from, to)
}

/// Whether this is Quoin's page preview, which shows where empty slots are.
/// They are left out of every export.
#let previewing = sys.inputs.at("quoin", default: none) == "preview"

/// Says what to write in a paragraph of a new document, such as
/// `#prompt[Say why you are writing.]`, or in a heading, `#prompt(level: 1)[First
/// story]`. Quoin puts what is typed there in its place. Like the names of
/// empty slots it is only in the preview, and left out of every export.
#let prompt(level: none, body) = if previewing {
  let words = text(fill: rgb("#6b6b6b"), body)
  if level == none { words } else { heading(level: level, outlined: false, words) }
}

/// Takes a document apart into the slots `manifest` (the template's
/// typst.toml) declares. Anything before the first marker, and any slot the
/// template does not have, goes into the main slot, so no words are lost.
#let pour(body, manifest) = {
  let declared = manifest.tool.quoin.slots
  let main = declared.find(s => s.at("main", default: false)).name
  let names = declared.map(s => s.name)
  let found = (:)
  let now = main
  for piece in _pieces(body) {
    if _is-marker(piece) {
      now = if piece.value.name in names { piece.value.name } else { main }
    } else {
      found.insert(now, found.at(now, default: ()) + (piece,))
    }
  }
  let slots = (:)
  for s in declared {
    let pieces = _trim(found.at(s.name, default: ()))
    slots.insert(s.name, (
      content: if pieces.len() > 0 { pieces.join() },
      label: s.at("label", default: s.name),
      hint: s.at("hint", default: ""),
    ))
  }
  slots
}

/// What a slot holds, or `none` when it is empty.
#let held(slots, name) = slots.at(name).content

/// Whether a slot takes up room: it holds something, or this is the preview.
/// Ask this before drawing a panel, rule or heading around a slot.
#let shows(slots, name) = held(slots, name) != none or previewing

/// A slot's content. An empty one shows its name and hint in the preview,
/// and nothing anywhere else. The link there tells Quoin which slot was
/// clicked. The box grows with the page, so a poster's can be read too.
#let put(slots, name) = {
  let s = slots.at(name)
  if s.content != none { return s.content }
  if not previewing { return none }
  context {
    let by = if type(page.width) == length { calc.max(1, page.width / 210mm) } else { 1 }
    link("quoin:slot/" + name, box(
      stroke: (paint: rgb("#6b6b6b"), thickness: 0.6pt * by, dash: "dashed"),
      fill: white,
      radius: 2pt * by,
      inset: (x: 5pt * by, y: 3.5pt * by),
      text(
        font: "Source Sans 3",
        size: 9pt * by,
        weight: "regular",
        style: "normal",
        fill: rgb("#595959"),
        [*#s.label*#if s.hint != "" [: #s.hint]],
      ),
    ))
  }
}

/// Lays a document out on pages with `pages`, or as one plain run of text
/// with `flow` where there are no pages: a web page, Word and LaTeX.
#let lay-out(pages: none, flow: none) = context {
  if target() == "html" { flow } else { pages }
}

/// Page settings from a template's look.toml, for `set page(..sheet(look))`.
#let sheet(look) = (
  paper: look.page.paper,
  margin: (
    top: look.page.top * 1mm,
    bottom: look.page.bottom * 1mm,
    left: look.page.left * 1mm,
    right: look.page.right * 1mm,
  ),
)

/// A colour from look.toml, by name.
#let colour(look, name) = rgb(look.colours.at(name))

/// Column widths for `parts` of the page's grid, such as `(2, 1)` for two
/// thirds and one third, each a whole number of the grid's columns. Use it
/// with `column-gutter: gutter(look)`.
#let gutter(look) = look.grid.gutter * 1mm
#let spans(look, ..parts) = {
  let total = parts.pos().sum()
  let count = look.grid.columns
  let ends = ()
  let sofar = 0
  for p in parts.pos() {
    sofar += p
    ends.push(calc.round(count * sofar / total))
  }
  let widths = ()
  let start = 0
  for end in ends {
    let n = calc.max(1, end - start)
    widths.push((100% + gutter(look)) * n / count - gutter(look))
    start = end
  }
  widths
}

/// Type, colours and spacing from look.toml, for `show: dress.with(look)`.
#let dress(look, body) = {
  let size = look.fonts.size * 1pt
  let step(n) = size * calc.pow(look.fonts.scale, n)
  let heads = (look.fonts.headings, "Source Sans 3", "Libertinus Serif")
  set text(font: (look.fonts.body, "Source Serif 4", "Libertinus Serif"), size: size, fill: colour(look, "text"))
  set par(leading: look.fonts.leading * 1em, spacing: look.fonts.leading * 1em + 0.55em, justify: look.fonts.justify)
  show title: set text(font: heads, size: step(4.5), weight: "bold", fill: colour(look, "headings"))
  show title: set par(leading: 0.4em, justify: false)
  show title: set block(above: 0pt, below: 0.6em)
  show heading: set text(font: heads, weight: "bold", fill: colour(look, "headings"))
  show heading: set par(justify: false)
  show heading: set block(above: 1.7em, below: 0.8em)
  show heading.where(level: 1): set text(size: step(2.2))
  show heading.where(level: 2): set text(size: step(1))
  show heading.where(level: 3): set text(size: step(0))
  show link: set text(fill: colour(look, "accent"))
  show link: it => if type(it.dest) == str { underline(it) } else { it }
  show figure.caption: set text(font: heads, size: 0.88em)
  show figure: set block(above: 1.6em, below: 1.6em)
  // A long table goes on over the pages, and a short one stays whole.
  show figure.where(kind: table): it => context {
    set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2)
    it
  }
  set figure(gap: 0.9em)
  set table(stroke: (x, y) => (top: if y <= 1 { 0.7pt + colour(look, "headings") }, bottom: 0.4pt + colour(look, "rule")), inset: (x: 0.6em, y: 0.5em))
  show table: it => if it.children.any(c => c.func() == table.header) {
    show table.cell.where(y: 0): set text(font: heads, weight: "bold")
    it
  } else {
    it
  }
  set list(marker: ([•], [–]))
  body
}
