// Quoin live data, version 1.
//
// Numbers, tables and charts read from the CSV, TSV and JSON files in this
// folder. The page always shows what the file says now: change the file and
// the next compile follows. This is plain Typst with nothing to install, so
// the document compiles anywhere Typst does. Quoin adds this file when you
// first use live data. It never changes what is here afterwards, so edit it if
// you like.
//
//   #data-value("/data/results.json", "response.rate", digits: 1)
//   #data-value("/data/survey.csv", row: "Wales", column: "share")
//   #data-table("/data/survey.csv", columns: ("region", "share"))
//   #data-chart("/data/survey.csv", kind: "bar", x: "region", y: "share")
//   #data-each("/data/people.csv", "name")
//
// When a file no longer has what the document asks for, Typst stops with a
// message that says so, rather than printing a wrong or empty number.
//
// Copyright 2026 the Quoin contributors.
// SPDX-License-Identifier: MIT-0

// Reading files ----------------------------------------------------------

#let _name(file) = str(file).trim("/", at: start)

#let _read(file) = {
  let lower = lower(str(file))
  if lower.ends-with(".json") { return json(file) }
  if lower.ends-with(".tsv") { return csv(file, delimiter: "\t") }
  // Spreadsheets in much of Europe save CSV with semicolons.
  let first = read(file).split("\n").first(default: "")
  csv(file, delimiter: if ";" in first and "," not in first { ";" } else { "," })
}

#let _list(names) = names.map(n => "\"" + str(n) + "\"").join(", ", last: " and ")

// Follows a path such as "response.rate" or "waves.2.n" into JSON. Items of
// a list count from 1, like rows.
#let _follow(data, path, file) = {
  let steps = if type(path) == array { path } else { path.split(".") }
  for step in steps {
    if type(data) == dictionary {
      let step = str(step)
      assert(step in data, message: "\"" + step + "\" is not in " + _name(file) + ". It has " + _list(data.keys().slice(0, calc.min(8, data.len()))))
      data = data.at(step)
    } else if type(data) == array {
      let digits = str(step)
      assert(digits.match(regex("^[0-9]+$")) != none, message: "\"" + digits + "\" is not an item number in " + _name(file) + ". Items count from 1")
      let n = int(digits)
      assert(n >= 1 and n <= data.len(), message: _name(file) + " has no item " + digits + ". It has " + str(data.len()))
      data = data.at(n - 1)
    } else {
      panic("\"" + str(step) + "\" is not in " + _name(file))
    }
  }
  data
}

// Any file as a header and rows: CSV; or, in JSON, a list of records, a
// list of lists with the names first, a record of columns, or a record of
// single values.
#let _table(file, at: none) = {
  let data = _read(file)
  if at != none { data = _follow(data, at, file) }
  if type(data) == dictionary {
    let columns = data.pairs()
    assert(columns.len() > 0, message: _name(file) + " is empty")
    if columns.all(((_, v)) => type(v) == array) {
      let longest = calc.max(..columns.map(((_, v)) => v.len()))
      return (
        names: columns.map(((k, _)) => k),
        rows: range(longest).map(i => columns.map(((_, v)) => v.at(i, default: none))),
      )
    }
    return (names: ("name", "value"), rows: columns.map(((k, v)) => (k, v)))
  }
  assert(type(data) == array and data.len() > 0, message: _name(file) + " has no rows")
  if data.all(r => type(r) == dictionary) {
    let names = ()
    for r in data { for k in r.keys() { if k not in names { names.push(k) } } }
    return (names: names, rows: data.map(r => names.map(n => r.at(n, default: none))))
  }
  assert(data.all(r => type(r) == array), message: _name(file) + " is not a table: Quoin reads a list of records or a list of rows")
  (names: data.first().map(n => str(n).trim()), rows: data.slice(1))
}

#let _column(table, name, file) = {
  let at = table.names.position(n => n == name)
  assert(at != none, message: "There is no column \"" + str(name) + "\" in " + _name(file) + ". It has " + _list(table.names))
  let same = table.names.filter(n => n == name).len()
  assert(same == 1, message: str(same) + " columns in " + _name(file) + " are called \"" + str(name) + "\". Give each a name of its own in the file")
  at
}

// Numbers ----------------------------------------------------------------

#let _blank(v) = v == none or (type(v) == str and lower(v.trim()) in ("", "na", "n/a", "nan", "null", "-", ".", ".."))

// What a cell says, where a name is wanted.
#let _label(v) = if v == none { "" } else if type(v) == str { v.trim() } else if type(v) in (int, float) { str(v) } else { repr(v) }

// The number a cell holds and the signs written before and after it, or
// none. Reads 1,234.5, 62% and £1,200.
#let _parts(v) = {
  if type(v) in (int, float) { return (v, "", "") }
  if type(v) != str { return none }
  let s = v.trim().replace("\u{2212}", "-")
  let m = s.match(regex("^([-+]?)([£$€]?)([0-9]{1,3}(?:,[0-9]{3})+|[0-9]*)(\.[0-9]+)?([eE][-+]?[0-9]+)?(\s?%?)$"))
  if m == none or (m.captures.at(2) == "" and m.captures.at(3) == none) { return none }
  let (sign, before, whole, part, power, after) = m.captures
  whole = whole.replace(",", "")
  let n = if part == none and power == none { int(whole) } else {
    float((if whole == "" { "0" } else { whole }) + (if part == none { "" } else { part }) + (if power == none { "" } else { power }))
  }
  (if sign == "-" { -n } else { n }, before, after)
}

#let _number(v) = {
  let parts = _parts(v)
  if parts == none { none } else { parts.first() }
}

// A number in words' company: 1,234.50 or 62%. It keeps the signs the file
// has around it, or takes those in `signs`.
#let _written(v, digits: auto, percent: false, thousands: none, signs: auto) = {
  if _blank(v) { return "" }
  let as-is = digits == auto and not percent and thousands == none
  let parts = _parts(v)
  if parts == none or (as-is and type(v) == str) { return _label(v) }
  let (n, before, after) = parts
  if signs != auto { (before, after) = signs }
  // Something in per cent or in pounds already is not a share of one.
  let share = percent and before == "" and after == ""
  if share {
    n = n * 100
    after = "%"
  }
  // Sums such as 0.07 * 100 leave a tail in binary that nobody wrote.
  let places = if digits == auto { if share { 1 } else { 12 } } else { digits }
  let n = calc.round(float(n), digits: places)
  let text = str(calc.abs(n))
  let (whole, part) = if "." in text { text.split(".") } else { (text, "") }
  if digits != auto and digits > 0 {
    part = part + "0" * (digits - part.len())
  }
  if thousands != none and whole.len() > 3 {
    let lead = calc.rem(whole.len(), 3)
    let groups = if lead > 0 { (whole.slice(0, lead),) } else { () }
    for i in range(lead, whole.len(), step: 3) { groups.push(whole.slice(i, i + 3)) }
    whole = groups.join(thousands)
  }
  (if n < 0 { "\u{2212}" } else { "" }) + before + whole + (if part != "" { "." + part } else { "" }) + after
}

// One number or word from a file, as text.
//
// path: where it is in a JSON file, such as "response.rate".
// column, row: where it is in a table. A row is its number, from 1, or what
//   its first column says.
// digits: how many decimal places; auto keeps the file's own.
// percent: writes 0.62 as 62%. A value that has a % already keeps it.
// thousands: what goes between thousands, such as ",".
#let data-value(file, ..path, column: none, row: none, digits: auto, percent: false, thousands: none) = {
  let path = path.pos().at(0, default: none)
  let value = if column == none and row == none {
    assert(path != none, message: "data-value needs to know where to look in " + _name(file) + ": a path, or a row and a column")
    _follow(_read(file), path, file)
  } else {
    assert(column != none and row != none, message: "data-value needs both a row and a column")
    let table = _table(file, at: path)
    let c = _column(table, column, file)
    let found = if type(row) == int {
      assert(row >= 1 and row <= table.rows.len(), message: _name(file) + " has no row " + str(row) + ". It has " + str(table.rows.len()))
      table.rows.at(row - 1)
    } else {
      let hits = table.rows.filter(r => _label(r.at(0, default: none)) == row)
      assert(hits.len() > 0, message: "No row in " + _name(file) + " starts with \"" + row + "\"")
      assert(hits.len() == 1, message: str(hits.len()) + " rows in " + _name(file) + " start with \"" + row + "\". Give the row's number instead")
      hits.first()
    }
    found.at(c)
  }
  assert(type(value) not in (dictionary, array), message: "That part of " + _name(file) + " holds several values. Name one of them")
  assert(not _blank(value), message: "That value is empty in " + _name(file))
  _written(value, digits: digits, percent: percent, thousands: thousands)
}

// A table of a file's rows, in the document's own table style.
//
// columns: which columns, in order; auto shows all of them.
// headings: what to call them; auto uses the file's names.
// rows: how many rows at most; auto shows them all.
// at: where the table is inside a JSON file.
// digits, percent, thousands: as for data-value, for the columns of numbers.
#let data-table(file, columns: auto, headings: auto, rows: auto, at: none, digits: auto, percent: false, thousands: none) = {
  let table = _table(file, at: at)
  let names = if columns == auto { table.names } else if type(columns) == str { (columns,) } else { columns }
  // Every column by its place, since two may have the same name.
  let wanted = if columns == auto { range(names.len()) } else { names.map(n => _column(table, n, file)) }
  let headings = if headings == auto { names } else if type(headings) == str { (headings,) } else { headings }
  assert(headings.len() == names.len(), message: "data-table has " + str(names.len()) + " columns and " + str(headings.len()) + " headings")
  let shown = if rows == auto { table.rows } else { table.rows.slice(0, calc.min(rows, table.rows.len())) }
  // A column of numbers may have some it only bounds, such as <.001, or
  // hides behind a star.
  let bounded(v) = if type(v) == str { v.trim().trim(regex("[<>≤≥]\\s?"), at: start, repeat: false) } else { v }
  let numeric = wanted.map(c => {
    let filled = shown.map(r => r.at(c, default: none)).filter(v => not _blank(v) and v != "*")
    filled.len() > 0 and filled.all(v => _number(bounded(v)) != none)
  })
  std.table(
    columns: names.len(),
    align: (x, _) => if numeric.at(x) { right } else { left },
    std.table.header(..headings.map(h => [*#h*])),
    ..shown
      .map(r => wanted.enumerate().map(((i, c)) => {
        let v = r.at(c, default: none)
        if numeric.at(i) { [#_written(v, digits: digits, percent: percent, thousands: thousands)] } else if v == none { [] } else { [#_label(v)] }
      }))
      .flatten(),
  )
}

// Charts -----------------------------------------------------------------

// Checked for contrast between neighbours with common colour blindness, in
// this order. Use them in order.
#let _colours = ("#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647").map(rgb)
#let _ink = rgb("#191919")
#let _quiet = rgb("#5f5f5f")
#let _grid = 0.5pt + rgb("#e3e3e3")
#let _axis = 0.75pt + rgb("#9a9a9a")

// Round tick values that cover low to high.
#let _ticks(low, high, count: 5) = {
  if low == high { (low, high) = if low == 0 { (0, 1) } else { (calc.min(0, low), calc.max(0, high)) } }
  let rough = (high - low) / count
  let power = calc.pow(10.0, calc.floor(calc.log(rough)))
  let step = (1, 2, 2.5, 5, 10).map(m => m * power).find(s => s >= rough * 0.999)
  let from = calc.floor(low / step + 1e-9)
  let to = calc.ceil(high / step - 1e-9)
  range(int(from), int(to) + 1).map(i => calc.round(i * step, digits: 10))
}

// An axis of years reads 2,025 as a mistake, so along the bottom only
// numbers from 10,000 get a comma.
#let _tick-text(v, percent, from: 1000, signs: auto) = _written(v, percent: percent, thousands: if calc.abs(v) >= from { "," } else { none }, signs: signs)

// A marker: shape goes with colour, so neither carries the meaning alone.
#let _marker(series, fill, size: 5pt) = {
  let ring = 1pt + white
  let shape = calc.rem(series, 4)
  if shape == 0 { circle(radius: size / 2, fill: fill, stroke: ring) } else if shape == 1 { rect(width: size, height: size, fill: fill, stroke: ring) } else if shape == 2 {
    polygon(fill: fill, stroke: ring, (0pt, size), (size, size), (size / 2, 0pt))
  } else { polygon(fill: fill, stroke: ring, (size / 2, 0pt), (size, size / 2), (size / 2, size), (0pt, size / 2)) }
}

#let _draw(file, table, kind, x, y, names, height, colours, x-title, y-title, percent, digits, values, width) = {
  let x-column = _column(table, x, file)
  let y-columns = y.map(n => _column(table, n, file))
  // What the file writes around every number drawn goes around the chart's.
  let signs = ()
  for r in table.rows {
    for c in y-columns {
      let parts = _parts(r.at(c, default: none))
      if parts == none { continue }
      let (n, before, after) = parts
      // Nothing is nothing, in pounds or in per cent.
      if n != 0 or before + after != "" { signs.push((before, after.trim())) }
    }
  }
  let signs = signs.dedup()
  // One scale cannot hold pounds and shares, or 62% and 0.5 as they stand.
  let mixed = signs.len() > 1
  if mixed {
    let shares = signs.all(s => s in (("", ""), ("", "%")))
    assert(shares, message: "The numbers to draw from " + _name(file) + " have different signs, " + _list(signs.map(((b, a)) => b + a).filter(s => s != "")) + ". Draw numbers of one kind in each chart")
    assert(percent, message: "Some numbers to draw from " + _name(file) + " have a % and others do not. Write them the same way in the file, or use percent: true if the others are shares of 1")
  }
  let signs = if signs.len() == 1 { signs.first() } else { ("", "") }
  let percent = percent and signs == ("", "")
  let cell(r, c) = {
    let v = r.at(c, default: none)
    if _blank(v) { return none }
    let (n, _, after) = if _parts(v) == none { (none, "", "") } else { _parts(v) }
    // Beside shares of one, 62% is 0.62.
    if percent and mixed and "%" in after { n = n / 100 }
    assert(n != none, message: "\"" + str(v) + "\" in the column \"" + table.names.at(c) + "\" of " + _name(file) + " is not a number, so it cannot be drawn")
    n
  }
  let series = y-columns.map(c => table.rows.map(r => cell(r, c)))
  let labels = table.rows.map(r => _label(r.at(x-column, default: none)))
  let known = series.flatten().filter(v => v != none)
  assert(known.len() > 0, message: "There are no numbers to draw in " + _list(y) + " of " + _name(file))

  let line-height = measure([Ag]).height
  let gap = line-height * 0.6
  let bars = kind in ("bar", "column")
  let (low, high) = (calc.min(..known), calc.max(..known))
  // Bars grow from nothing, so their axis has to include it. A line may
  // start higher when all of it is far from zero.
  if bars or (low > 0 and low < high * 0.6) { low = calc.min(low, 0) }
  if bars or (high < 0 and high > low * 0.6) { high = calc.max(high, 0) }
  let ticks = _ticks(low, high, count: if kind == "bar" and width < 8cm { 3 } else { 5 })
  let (from, to) = (ticks.first(), ticks.last())
  let at(v) = (v - from) / (to - from)
  let written(v) = _written(v, digits: digits, percent: percent, thousands: ",", signs: if percent { auto } else { signs })
  let tick(v) = _tick-text(v, percent, signs: if percent { auto } else { signs })

  if y.len() > 1 {
    for (i, name) in names.enumerate() {
      box({
        box(baseline: 0.5pt, if bars { rect(width: 7pt, height: 7pt, radius: 1.5pt, fill: colours.at(i)) } else { _marker(i, colours.at(i), size: 7pt) })
        h(4pt)
        text(fill: _ink, name)
      })
      h(1.2em)
    }
    v(gap)
  }

  if kind == "bar" {
    // Names down the side, bars across.
    let widest = calc.min(calc.max(..labels.map(l => measure(l).width)), width * 0.35)
    let names-shown = labels.map(l => box(width: widest, align(right, text(fill: _ink, l))))
    let inset-left = widest + gap
    let room = if values { calc.max(..known.map(v => measure(written(v)).width)) + 6pt } else { measure(tick(to)).width / 2 }
    let plot = width - inset-left - room
    let thick = calc.min(16pt, 34pt / y.len())
    let slot = calc.max(..names-shown.map(n => measure(n).height + gap), (thick + 1.5pt) * y.len() + gap * 1.3)
    let tall = slot * labels.len()
    if x-title != none { block(below: gap, width: 100%, text(x-title)) }
    block(width: width, height: tall + gap + line-height, {
      for t in ticks {
        let px = inset-left + plot * at(t)
        place(line(start: (px, 0pt), end: (px, tall), stroke: _grid))
        let label = tick(t)
        place(dx: px - measure(label).width / 2, dy: tall + gap, label)
      }
      let zero = inset-left + plot * at(0)
      for (r, label) in names-shown.enumerate() {
        let middle = slot * (r + 0.5)
        place(dy: middle - measure(label).height / 2, label)
        for (s, values-of) in series.enumerate() {
          let v = values-of.at(r)
          if v == none { continue }
          let end = inset-left + plot * at(v)
          let top = middle - (thick * y.len() + 1.5pt * (y.len() - 1)) / 2 + s * (thick + 1.5pt)
          let round = if v < 0 { (left: 2pt, rest: 0pt) } else { (right: 2pt, rest: 0pt) }
          place(dx: calc.min(zero, end), dy: top, rect(width: calc.abs(end - zero), height: thick, fill: colours.at(s), radius: round))
          if values {
            let word = text(fill: _ink, written(v))
            let m = measure(word)
            place(dx: if v < 0 { zero + 4pt } else { end + 4pt }, dy: top + (thick - m.height) / 2, word)
          }
        }
      }
      place(line(start: (zero, 0pt), end: (zero, tall), stroke: _axis))
    })
    if y-title != none { block(above: gap, width: 100%, align(center, text(y-title))) }
    return
  }

  // Everything else stands on a horizontal axis.
  let inset-left = calc.max(..ticks.map(t => measure(tick(t)).width)) + gap
  let above = if values { line-height + 4pt } else { line-height / 2 }
  if y-title != none { block(below: gap, width: 100%, text(y-title)) }

  // Names along the bottom, or numbers when x is numbers and the kind is points.
  let across = table.rows.map(r => _number(r.at(x-column, default: none)))
  let scaled = kind == "points"
  if scaled { across = table.rows.map(r => cell(r, x-column)) }
  let x-ticks = if scaled { let k = across.filter(v => v != none); _ticks(calc.min(..k), calc.max(..k)) } else { () }
  let inset-right = if scaled { measure(_tick-text(x-ticks.last(), false, from: 10000)).width / 2 + 2pt } else { 4pt }
  let plot = width - inset-left - inset-right
  let count = labels.len()
  let slot = plot / calc.max(count, 1)
  let x-at(i) = if scaled {
    inset-left + plot * (across.at(i) - x-ticks.first()) / (x-ticks.last() - x-ticks.first())
  } else { inset-left + slot * (i + 0.5) }

  let marks = ()
  if scaled {
    marks = x-ticks.map(t => (inset-left + plot * (t - x-ticks.first()) / (x-ticks.last() - x-ticks.first()), box(_tick-text(t, false, from: 10000))))
  } else {
    let widest = calc.max(..labels.map(l => measure(l).width))
    let word = calc.max(..labels.map(l => calc.max(0pt, ..l.split(" ").map(w => measure(w).width))))
    if widest <= slot - 4pt {
      marks = labels.enumerate().map(((i, l)) => (x-at(i), box(l)))
    } else if word <= slot - 4pt {
      marks = labels.enumerate().map(((i, l)) => (x-at(i), box(width: slot - 4pt, align(center, l))))
    } else if kind == "line" {
      // Too many to show: every second, third and so on.
      let every = calc.ceil((widest + 8pt) / slot)
      marks = labels.enumerate().filter(((i, _)) => calc.rem(i, every) == 0).map(((i, l)) => (x-at(i), box(l)))
    } else {
      marks = labels.enumerate().map(((i, l)) => (x-at(i), rotate(-90deg, reflow: true, box(l))))
    }
  }
  let foot = calc.max(0pt, ..marks.map(((_, m)) => measure(m).height))
  let tall = height
  block(width: width, height: above + tall + gap + foot, {
    let y-at(v) = above + tall * (1 - at(v))
    for t in ticks {
      place(line(start: (inset-left, y-at(t)), end: (inset-left + plot, y-at(t)), stroke: if t == 0 { _axis } else { _grid }))
      let label = tick(t)
      let m = measure(label)
      place(dx: inset-left - gap - m.width, dy: y-at(t) - m.height / 2, label)
    }
    for (px, m) in marks {
      place(dx: px - measure(m).width / 2, dy: above + tall + gap, m)
    }
    for (s, values-of) in series.enumerate() {
      let colour = colours.at(s)
      if kind == "column" {
        let thick = calc.min(24pt, (slot * 0.72 - 1.5pt * (y.len() - 1)) / y.len())
        let whole = thick * y.len() + 1.5pt * (y.len() - 1)
        for (i, v) in values-of.enumerate() {
          if v == none { continue }
          let round = calc.min(2pt, thick / 4)
          let round = if v < 0 { (bottom: round, rest: 0pt) } else { (top: round, rest: 0pt) }
          let px = x-at(i) - whole / 2 + s * (thick + 1.5pt)
          place(dx: px, dy: calc.min(y-at(0), y-at(v)), rect(width: thick, height: calc.abs(y-at(v) - y-at(0)), fill: colour, radius: round))
          if values {
            let word = text(fill: _ink, written(v))
            let m = measure(word)
            place(dx: px + (thick - m.width) / 2, dy: if v < 0 { y-at(0) - m.height - 3pt } else { y-at(v) - m.height - 3pt }, word)
          }
        }
      } else {
        let points = values-of.enumerate().filter(((i, v)) => v != none and (not scaled or across.at(i) != none))
        if kind == "line" {
          // A missing value leaves a gap, so the line never crosses it.
          let drawing = ()
          let last = none
          for (i, v) in points {
            let p = (x-at(i), y-at(v))
            drawing.push(if last == i - 1 { curve.line(p) } else { curve.move(p) })
            last = i
          }
          place(curve(stroke: (paint: colour, thickness: 1.5pt, cap: "round", join: "round"), ..drawing))
        }
        let size = 6pt
        // Dots on a long line would hide it; keep its two ends.
        if kind == "line" and count > 24 { points = if points.len() > 1 { (points.first(), points.last()) } else { points } }
        for (i, v) in points {
          place(dx: x-at(i) - size / 2, dy: y-at(v) - size / 2, _marker(s, colour, size: size))
        }
        if values and kind == "line" and points.len() > 0 {
          let (i, v) = points.last()
          let word = text(fill: _ink, written(v))
          let m = measure(word)
          place(dx: calc.min(x-at(i) - m.width / 2, width - m.width), dy: y-at(v) - m.height - 5pt, word)
        }
      }
    }
    if bars { place(line(start: (inset-left, y-at(0)), end: (inset-left + plot, y-at(0)), stroke: _axis)) }
  })
  if x-title != none { block(above: gap, width: 100%, align(center, text(x-title))) }
}

// A chart of a file's rows. Put it in a figure with a caption, and an `alt`
// that says what it shows.
//
// kind: "column", "bar", "line" or "points".
// x: the column with the names (or, for points, the numbers) along the axis.
// y: the column to draw, or several.
// names: what the key calls each; auto uses the file's names.
// values: writes each bar's number on it, and a line's last; auto does so
//   for up to 12 bars of one colour.
// x-title, y-title: what the names are, and what the numbers measure.
// digits, percent: as for data-value.
// at: where the table is inside a JSON file.
#let data-chart(file, kind: "column", x: none, y: none, names: auto, values: auto, x-title: none, y-title: none, digits: auto, percent: false, height: 6cm, colours: auto, at: none) = {
  assert(kind in ("column", "bar", "line", "points"), message: "\"" + str(kind) + "\" is not a kind of chart. Use \"column\", \"bar\", \"line\" or \"points\"")
  let table = _table(file, at: at)
  assert(table.rows.len() > 0, message: _name(file) + " has no rows under its header")
  let x = if x == none { table.names.first() } else { x }
  let y = if y == none { table.names.slice(1, 2) } else if type(y) == str { (y,) } else { y }
  assert(y.len() > 0, message: "data-chart needs a column of numbers to draw: give it as y")
  let colours = if colours == auto { _colours } else if type(colours) == array { colours } else { (colours,) }
  assert(y.len() <= colours.len(), message: "A chart shows up to " + str(colours.len()) + " columns at once. Split it into two")
  let names = if names == auto { y } else if type(names) == str { (names,) } else { names }
  assert(names.len() == y.len(), message: "data-chart draws " + str(y.len()) + " columns and has " + str(names.len()) + " names")
  let values = if values == auto { kind in ("bar", "column") and y.len() == 1 and table.rows.len() <= 12 } else { values }
  // The text settings go outside the context that measures with them.
  let drawing(width) = {
    set text(size: 0.8em, fill: _quiet, hyphenate: false)
    set par(leading: 0.4em, spacing: 0.4em, justify: false, first-line-indent: 0pt, hanging-indent: 0pt)
    // Room for the tails of the letters at its foot, which Typst leaves out.
    block(inset: (bottom: 0.25em), context _draw(file, table, kind, x, y, names, height, colours, x-title, y-title, percent, digits, values, width))
  }
  // Typst has `target` only while web pages are switched on.
  let web = "target" in dictionary(std)
  context if web and (dictionary(std).target)() == "html" {
    std.html.frame(block(width: 15cm, drawing(15cm)))
  } else {
    layout(size => block(width: 100%, breakable: false, align(left, drawing(size.width))))
  }
}

// Copies -----------------------------------------------------------------

// What this copy's row says, as text: the name on a certificate, or the
// address on a letter. Quoin makes a copy for each row of the file, and so
// does Typst, one at a time:
//
//   typst compile main.typ --input row=2
//
// Until then the pages show the first row. An empty cell leaves nothing.
//
// at: where the table is inside a JSON file.
// digits, percent, thousands: as for data-value.
#let data-each(file, column, at: none, ..written) = {
  let table = _table(file, at: at)
  let row = int(sys.inputs.at("row", default: "1"))
  assert(row >= 1 and row <= table.rows.len(), message: _name(file) + " has no row " + str(row) + ". It has " + str(table.rows.len()))
  let cell = table.rows.at(row - 1).at(_column(table, column, file), default: none)
  // Na and Null are names too, and a dash is a dash.
  if _blank(cell) { return _label(cell) }
  if at == none { data-value(file, row: row, column: column, ..written) } else { data-value(file, at, row: row, column: column, ..written) }
}

// Empty lines ------------------------------------------------------------

// Closes the gap that an empty cell leaves on a line of its own, such as the
// second line of an address. With
//
//   #show par: data-lines
//
// a line goes where there is nothing on it but empty cells.
#let data-lines(it) = {
  // Typst's own marks for where something starts and ends stay, or it would
  // lose count.
  let mark(c) = repr(c.func()) == "tag"
  let empty(c) = {
    if c.func() == text { return c.text == "" }
    // In bold it is as empty.
    let inside = c.fields().at("body", default: c.fields().at("child", default: none))
    type(inside) == content and empty(inside)
  }
  let gone(line) = line.any(empty) and line.all(c => empty(c) or mark(c) or c.func() == [ ].func())
  let lines = it.body.fields().at("children", default: (it.body,)).split(linebreak())
  let kept = ()
  let marks = ()
  for line in lines {
    if gone(line) { marks += line.filter(mark) } else {
      kept.push((marks + line).join())
      marks = ()
    }
  }
  if kept.len() == lines.len() { return it }
  let after = marks.join()
  if kept.len() == 0 { return after }
  let (body, ..how) = it.fields()
  par(..how, kept.join(linebreak()) + after)
}
