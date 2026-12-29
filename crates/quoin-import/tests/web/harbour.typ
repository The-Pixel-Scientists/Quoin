#set document(title: "Harbour report")
#set page(paper: "a4", numbering: "1")
#set text(lang: "en", region: "gb")
#show list: it => if it.body-indent != 1.4em and it.children.all(i => i.body.fields().at("children", default: (i.body,)).first(default: []).fields().at("text", default: "").starts-with(regex("[☐☑☒]"))) { show regex("^[☐☑☒]( |$)"): t => h(-1.4em) + box(width: 1.4em, text(1.2em, font: "DejaVu Sans Mono", t.text.first() + "\u{fe0e}")) + h(0pt, weak: true); list(marker: [], body-indent: 1.4em, tight: it.tight, ..it.children) } else { it }
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }
#show title: set align(center)

#title[Harbour report]

12 May 2026

#outline()

The *quay* is *old*, and _so_ *_is_* the wall.#footnote[Built in 1802.] See #link(<tides>)[Tides], #link("https://www.example.org/reports/2025/x.html")[last year] and #link("https://www.example.org/map?x=1")[the map].

= Tides <tides>

Water is H#sub[2]O. \ Next line.

New paragraph & more~words.

- One

  - One a

- Two

  More

- ☑ Done

#set enum(numbering: "a.")

3. Three
+ Four

/ Quay: A wall.
/ Pier: A walk.

= Boats

#figure(
  table(
    columns: 3,
    align: (auto, right, right),
    table.header[Boat][2025][2026],
    [Ada], [4], [5],
    table.cell(rowspan: 2)[*Bea*], [4], [5],
    table.cell(colspan: 2)[None],
  ),
  caption: [Boats by year],
)

#figure(
  image("assets/map.png", alt: "A map", width: 3.18cm),
  caption: [The bay],
)

#quote(block: true)[Mind the gap.]

```python
def a():
    return 1
```

#align(right)[Right side]

#align(center)[Middle]

Left cell

Right cell

Euler: $x = y^2$.

#image("assets/drawing.svg", alt: "A wave")
