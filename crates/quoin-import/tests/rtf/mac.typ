#set document(title: "Packing list")
#set page(paper: "a4", margin: (x: 2.54cm, y: 2.54cm))
#set text(lang: "en", region: "gb", size: 12pt)
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }

#align(center)[#text(size: 1.5em)[*Packing list*]]

It’s a short trip. Read *all* of this, and #link("https://example.org")[the page].

- Boots
- A coat

+ Lock the door
+ Leave

アイ and 😀.

#table(
  columns: (1fr, 1fr),
  [Day], [Place],
)
