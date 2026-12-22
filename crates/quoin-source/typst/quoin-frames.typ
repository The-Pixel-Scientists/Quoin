// SPDX-License-Identifier: MIT-0
// Quoin frames, version 2.
//
// Quoin copies this file into a document that has frames, so the document
// compiles the same with or without Quoin. Quoin replaces it when a newer
// version comes, so keep your own functions in another file.

// Text that runs on from frame to frame. Typst cannot carry text from one
// box to another, so this measures how much each frame holds and cuts the
// text there: a paragraph between words, a list between or inside items.
// Anything else, such as a picture, a table or an equation, moves whole.
//
// A part of the text is content or, once it can be cut inside, a dictionary
// of what it is (`func`), its own parts, and how to draw them (`wrap`).

#let _sequence = [a *b*].func()
#let _space = [ ].func()
#let _styled = {
  set text(red)
  [a]
}.func()

#let _marks = (
  strong, emph, underline, overline, highlight, strike, smallcaps, super, sub,
)
#let _words = (text, smartquote, link, ref, raw, footnote, math.equation, box)

#let _func(part) = if type(part) == dictionary { part.func } else { part.func() }
#let _is-blank(part) = _func(part) in (_space, parbreak)
#let _is-item(part) = _func(part) in (list.item, enum.item)
#let _is-inline(part) = {
  let block = type(part) == content and part.at("block", default: false)
  _func(part) in _marks + _words + (_space,) and not block
}

/// What is in `it`, in order.
#let _parts(it) = {
  if it == none { return () }
  if it.func() == _sequence { return it.children.map(_parts).flatten() }
  (it,)
}

#let _draw(parts) = {
  let drawn(p) = if type(p) == dictionary { (p.wrap)(_draw(p.parts)) } else { p }
  parts.map(drawn).join()
}

#let _without-lead(parts) = {
  let first = parts.position(p => not _is-blank(p))
  if first == none { () } else { parts.slice(first) }
}

/// `part` as something that can be cut inside, or `none`.
#let _open(part) = {
  if type(part) == dictionary { return part }
  let f = part.func()
  if f == _styled {
    let wrap(body) = _styled(body, part.styles)
    return (func: f, wrap: wrap, parts: _parts(part.child))
  }
  let wrap = if f == list.item {
    body => list.item(body)
  } else if f == enum.item {
    body => enum.item(part.at("number", default: auto), body)
  } else if f == link {
    body => link(part.dest, body)
  } else if f in _marks {
    let set-by-hand = part.fields()
    let _ = set-by-hand.remove("body")
    let _ = set-by-hand.remove("label", default: none)
    body => f(..set-by-hand, body)
  } else { return none }
  (func: f, wrap: wrap, parts: _parts(part.body))
}

/// The most of `0..=max` that `fits`. Looks further ahead each time, so a
/// long text costs no more to measure than what the frame can hold.
#let _most(max, fits) = {
  let (low, step) = (0, 8)
  let high = calc.min(step, max)
  while low < high and fits(high) {
    low = high
    step *= 2
    high = calc.min(low + step, max)
  }
  while low + 1 < high {
    let middle = calc.quo(low + high, 2)
    if fits(middle) { low = middle } else { high = middle }
  }
  low
}

/// The rest of an item cut in two: indented like it, with no second bullet
/// or number. `gap` is the space to the next item, when that is close.
#let _carry-on(item, gap, body) = context {
  let bullet = list.marker
  let number = enum.numbering
  let rest = {
    set list(marker: if type(bullet) == function {
      level => hide(bullet(level))
    } else if type(bullet) == array { bullet.map(hide) } else { hide(bullet) })
    set enum(numbering: (..n) => hide(numbering(number, ..n)))
    item({
      set list(marker: bullet)
      set enum(numbering: number)
      body
    })
  }
  if gap { block(below: par.leading, rest) } else { rest }
}

/// The items after one that was cut, as close to it as they were.
#let _more(body) = context block(above: par.leading, body)

/// The number of the item after `parts` in a numbered list.
#let _next-number(parts) = {
  let run = ()
  for p in parts.rev() {
    if _func(p) == enum.item { run.push(p) } else if not _is-blank(p) { break }
  }
  let next = if enum.start == auto { 1 } else { enum.start }
  for p in run.rev() {
    let own = p.at("number", default: auto)
    next = if own == auto { next + 1 } else { own + 1 }
  }
  next
}

// Typst turns a straight quote into a closing one only after an opening one
// in the same paragraph, so a quotation that carries on starts with one that
// nobody sees or hears.
#let _still-quoted = pdf.artifact(text(size: 0pt, smartquote()))

/// Whether a quotation is still open after `parts`.
#let _in-quotes(parts) = {
  let start = parts.rev().position(p => _func(p) == parbreak)
  let here = if start == none { parts } else { parts.slice(parts.len() - start) }
  let marks = here.filter(p => {
    p == _still-quoted or _func(p) == smartquote and p.at("double", default: true)
  })
  calc.odd(marks.len())
}

/// `rest` as the next frame draws it. `cut` says whether it starts in the
/// middle of a part.
#let _resume(before, rest, cut) = {
  let rest = _without-lead(rest)
  if rest.len() == 0 or not _is-item(rest.first()) { return rest }
  let first = _open(rest.first())
  let own = rest.first().at("number", default: auto)
  let number = if own == auto { _next-number(before) } else { own }
  let ordered = first.func == enum.item
  let item(number) = if ordered { enum.item.with(number) } else { list.item }
  let after = rest.slice(1)
  if not cut {
    return ((..first, number: number, wrap: item(number)),) + after
  }

  let end = after.position(p => not _is-item(p) and not _is-blank(p))
  let run = after.slice(0, if end == none { after.len() } else { end })
  let after = after.slice(run.len())
  let next = _without-lead(run)
  let lead = run.slice(0, run.len() - next.len())
  let close = next.len() > 0 and not lead.any(p => _func(p) == parbreak)
  let carried = (
    func: _carry-on,
    parts: first.parts,
    wrap: _carry-on.with(item(number), close),
  )
  if next.len() == 0 { return (carried,) + run + after }
  if ordered and _func(next.first()) == enum.item {
    let own = next.first().at("number", default: auto)
    let number = if own == auto { number + 1 } else { own }
    next.first() = (.._open(next.first()), number: number, wrap: item(number))
  }
  if close { next = ((func: _more, parts: next, wrap: _more),) }
  (carried, parbreak()) + next + after
}

/// Cuts `parts` where they stop fitting: what goes in and what is left.
/// `alone` says that nothing else is in the frame yet.
#let _split(parts, fits, alone) = {
  let n = _most(parts.len(), n => fits(parts.slice(0, n)))
  if n == parts.len() { return (parts, ()) }
  let (head, next, after) = (parts.slice(0, n), parts.at(n), parts.slice(n + 1))
  let alone = alone and head.all(_is-blank)
  let into = none
  let left = (next,)
  let split-words = false
  if _func(next) == text and "text" in next.fields() {
    // Between words, or between any two characters of a script without
    // spaces.
    let unspaced = "\\p{Han}\\p{Hiragana}\\p{Katakana}\\p{Thai}"
    let word = regex("[" + unspaced + "]|[^\\s" + unspaced + "]+\\s*|\\s+")
    let words = next.text.matches(word).map(m => m.text)
    let up-to(n) = text(words.slice(0, n).join().trim(at: end))
    let n = _most(words.len(), n => fits(head + (up-to(n),)))
    if n > 0 {
      split-words = true
      into = up-to(n)
      left = if n < words.len() { (text(words.slice(n).join()),) } else { () }
    }
  } else {
    let opened = _open(next)
    if opened != none {
      let whole(parts) = (..opened, parts: parts)
      let (a, b) = _split(opened.parts, a => fits(head + (whole(a),)), alone)
      if not a.all(_is-blank) {
        into = whole(a)
        left = if opened.func == _more { b } else if b.len() == 0 { () } else { (whole(b),) }
      }
    }
  }
  let cut = into != none and left.len() > 0
  let rest = if cut and _func(next) == _more {
    left + after
  } else { _resume(head, left + after, cut) }
  // The line the cut falls on is as wide as the lines before it.
  let mid = if into == none {
    head.len() > 0 and _is-inline(head.last()) and _is-inline(next)
  } else { split-words }
  if mid and _in-quotes(head) { rest.insert(0, _still-quoted) }
  if into != none { head.push(into) }
  if mid { head.push(linebreak(justify: par.justify)) }

  // A heading stays with the text under it.
  let last = head.rev().position(p => not _is-blank(p))
  if last != none {
    let at = head.len() - 1 - last
    if _func(head.at(at)) == heading and not (alone and head.slice(0, at).all(_is-blank)) {
      rest = head.slice(at) + rest
      head = head.slice(0, at)
    }
  }
  (head, rest)
}

#let _fits(body, size) = {
  measure(width: size.width, body).height <= size.height + 0.01pt
}

/// What each of a story's frames holds, and whether it is too much for the
/// last one. The last holds all that is left, so that text with no room
/// runs past its edge where people see it, as it does in any other frame.
#let _pour(story, sizes) = {
  let rest = _parts(story)
  let held = ()
  for size in sizes.slice(0, -1) {
    let fits(parts) = _fits(_draw(parts), size)
    let (into, left) = _split(_without-lead(rest), fits, true)
    held.push(_draw(into))
    rest = left
  }
  let last = _draw(_without-lead(rest))
  (held: held + (last,), over: not _fits(last, sizes.last()))
}

/// A frame at a fixed place on the page. `x` and `y` run from the page's
/// top left corner to the frame's, before it is turned. The frame takes no
/// room in the text, sits on the page its call falls on, and is drawn over
/// what comes before it.
///
/// Frames with the same `link` share their text: it fills the first, runs
/// on into the next, and so on in the order the frames are written.
#let frame(
  x: 20mm,
  y: 20mm,
  width: 80mm,
  height: 50mm,
  rotate: 0deg,
  link: none,
  body,
) = context {
  // A web page or a Word file has no fixed pages, so the words go in line.
  if target() == "html" { return block(body) }

  let size = (width: width.to-absolute(), height: height.to-absolute())
  let held = body
  let over = false
  let story = none
  if link == none { over = not _fits(body, size) } else {
    let linked(it) = it.value.link == link
    let frames = query(<quoin-frame>).filter(linked)
    let before = query(selector(<quoin-frame>).before(here())).filter(linked).len()
    // The first frame measures for all of them, since measuring is slow.
    if before == 0 and frames.len() > 0 {
      story = _pour(
        frames.map(it => it.value.body).join(parbreak()),
        frames.map(it => (width: it.value.width, height: it.value.height)),
      )
    }
    // Until every frame can see that, the words stay where they are written,
    // so that the headings and notes among them never go missing.
    let poured = query(<quoin-story>).filter(linked)
    if poured.len() > 0 {
      let poured = poured.first().value.story
      held = poured.held.at(before, default: none)
      over = poured.over and before + 1 == poured.held.len()
    }
  }

  let here-at = here().position()
  place(left, dx: x - here-at.x, dy: y - here-at.y, {
    // Tells Quoin where the frame is, which words in the source it holds,
    // and what its guides follow: the margins and the space between lines.
    [#metadata((
        x: x.to-absolute(),
        y: y.to-absolute(),
        ..size,
        rotate: rotate,
        margin: page.margin,
        line: measure[H].height + par.leading.to-absolute(),
        link: link,
        over: over,
        body: body,
      )) <quoin-frame>]
    if story != none [#metadata((link: link, story: story)) <quoin-story>]
    std.rotate(
      rotate,
      origin: center + horizon,
      box(width: width, height: height, held),
    )
  })
}
