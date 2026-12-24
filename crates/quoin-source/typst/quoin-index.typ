// Quoin index and glossary, version 1.
//
// Words marked where they stand in the writing, and the two lists made from
// them. This is plain Typst with nothing to install, so the document compiles
// anywhere Typst does. Quoin adds this file when you first mark a word. It
// never changes what is here afterwards, so edit it if you like.
//
//   harbour#index-mark("harbour")
//   the north wall#index-mark("north wall", under: "harbour")
//   WRP#glossary-mark("WRP", [World Risk Poll])
//
//   #glossary-list()
//   #index-list(columns: 2)
//
// Copyright 2026 the Quoin contributors.
// SPDX-License-Identifier: MIT-0

// Whether this is becoming a web page rather than pages. Call it in a context.
#let _web() = "target" in dictionary(std) and (dictionary(std).target)() == "html"

/// Puts the page it is on in the index, for `word`. With `under`, that is
/// the entry `word` goes below.
#let index-mark(word, under: none) = {
  let entry = if under == none { (word,) } else { (under, word) }
  [#metadata(entry)<quoin-index>]
  // For programs that make an index of their own from a file.
  context if _web() {
    std.html.elem("span", attrs: (class: "quoin-index", data-entry: json.encode(entry, pretty: false)))
  }
}

/// Says in the glossary what `word` means.
#let glossary-mark(word, meaning) = [#metadata((word: word, meaning: meaning))<quoin-glossary>]

// Whether `loc` is above or below the words of its page.
#let _in-margin(loc) = {
  let height = if page.flipped { page.width } else { page.height }
  if type(height) != length { return false }
  let margin(side) = {
    let all = page.margin
    let one = if type(all) == dictionary { all.at(side, default: all.at("y", default: all.at("rest", default: auto))) } else { all }
    if one == auto { calc.min(page.width, page.height) * 2.5 / 21 } else { measure(v(one), height: height).height }
  }
  let y = loc.position().y
  y < margin("top") or y > height - margin("bottom")
}

// The marks with a label, without the copies of them that are made when a
// heading is repeated: in a table of contents, or in a header or footer.
#let _marks(label) = {
  let copies = query(selector(label).within(outline)).map(m => m.location())
  let headed = query(selector(label).within(heading))
  let own = headed.map(m => m.location())
  let values = headed.map(m => m.value)
  query(label).filter(m => {
    let loc = m.location()
    loc not in copies and (loc in own or m.value not in values or _web() or not _in-margin(loc))
  })
}

// How words sort: capitals and accents make no difference.
#let _key(word) = lower(word).normalize(form: "nfkd").replace(regex("[\p{M}\p{P}]"), "")

#let _title(title) = if title != none { heading(level: 1, numbering: none, title) }

// Where a mark is, as a page has it.
#let _page(loc) = {
  let n = loc.page-numbering()
  if n == none { return str(loc.page()) }
  // Of "1 of 9" or "– 1 –", only the first number.
  let first = counter(page).at(loc).first()
  if type(n) == str {
    let one = n.match(regex("[1aAiIαΑ一壹あいアイא가ㄱ*١۱१১ক①⓵]"))
    if one != none { n = one.text }
    numbering(n, first)
  } else {
    // As a page itself does, which gives a function the last number too.
    n(first, counter(page).final().first())
  }
}

// The pages in `places`, each once, and three or more in a row as "4–6",
// with each written by `one`.
#let _pages(places, one: loc => link(loc, _page(loc))) = {
  let runs = ()
  for loc in places {
    let page = loc.page()
    if runs.len() > 0 and runs.last().last().page() == page { continue }
    if runs.len() > 0 and runs.last().last().page() == page - 1 { runs.last().push(loc) } else { runs.push((loc,)) }
  }
  runs
    .map(run => if run.len() > 2 { one(run.first()) + "–" + one(run.last()) } else { run.map(one).join(", ") })
    .join(", ")
}

// The words of a heading, without any mark there is among them.
#let _words(it) = {
  if type(it) == str { it } else if it.has("text") { _words(it.text) } else if it.has("children") {
    it.children.map(_words).join()
  } else if it.func() == smartquote {
    if it.at("double", default: true) { "\"" } else { "’" }
  } else if it.has("body") { _words(it.body) } else if it.has("child") { _words(it.child) } else if it == [ ] { " " } else { "" }
}

// A web page has no page numbers, so there each place is the heading that it
// is under.
#let _headings(places) = {
  let seen = ()
  let out = ()
  for loc in places {
    let above = query(selector(heading).before(loc))
    let at = if above.len() > 0 { above.last().location() }
    if at in seen { continue }
    seen.push(at)
    out.push(link(loc, if at == none { "Start" } else { _words(above.last().body) }))
  }
  out.join(", ")
}

/// The index: every word marked for it, in order, with its pages.
#let index-list(title: [Index], columns: 2) = {
  _title(title)
  context {
    let entries = (:)
    for m in _marks(<quoin-index>) {
      let (word, ..under) = m.value
      let entry = entries.at(word, default: (at: (), under: (:)))
      if under.len() == 0 { entry.at.push(m.location()) } else {
        let below = under.first()
        entry.under.insert(below, entry.under.at(below, default: ()) + (m.location(),))
      }
      entries.insert(word, entry)
    }
    let web = _web()
    let places = if web { _headings } else { _pages }
    let line(word, at) = if at.len() == 0 { word } else [#word, #places(at)]
    let sorted = entries.pairs().sorted(key: ((word, _)) => (_key(word), word))
    let below(entry) = entry.under.pairs().sorted(key: ((word, _)) => (_key(word), word))
    if web {
      let list(items) = std.html.elem("ul", items.map(i => std.html.elem("li", i)).join())
      return std.html.elem("div", attrs: (role: "doc-index", data-columns: str(columns)), list(sorted.map(((word, entry)) => {
        line(word, entry.at)
        if entry.under.len() > 0 { list(below(entry).map(((word, at)) => line(word, at))) }
      })))
    }
    // For programs that make an index of their own from a file.
    let written(at) = if at.len() > 0 { _pages(at, one: _page) } else { "" }
    let lines = for (word, entry) in sorted {
      ((0, word, written(entry.at)),)
      for (word, at) in below(entry) { ((1, word, written(at)),) }
    }
    [#metadata(lines)<quoin-index-lines>]
    set par(justify: false, first-line-indent: 0pt, hanging-indent: 2em)
    let all = {
      let letter = none
      for (word, entry) in sorted {
        let first = _key(word).clusters().first(default: "")
        block(above: if letter in (none, first) { 0.65em } else { 1.3em }, below: 0.65em, breakable: false, line(word, entry.at))
        letter = first
        for (word, at) in below(entry) {
          block(above: 0.65em, below: 0.65em, pad(left: 1em, line(word, at)))
        }
      }
    }
    if columns > 1 { std.columns(columns, all) } else { all }
  }
}

/// The glossary: every word marked for it, in order, with what it means.
#let glossary-list(title: [Glossary]) = {
  _title(title)
  context {
    let seen = (:)
    for m in _marks(<quoin-glossary>) {
      if m.value.word not in seen { seen.insert(m.value.word, m.value.meaning) }
    }
    let sorted = seen.pairs().sorted(key: ((word, _)) => (_key(word), word))
    terms(..sorted.map(((word, meaning)) => terms.item(word, meaning)))
  }
}
