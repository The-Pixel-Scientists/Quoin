#set document(title: "Tide")
#set page(paper: "a4", numbering: "1")
#set text(lang: "en")
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }

#title[Tide]

For other uses, see #link("https://en.wikipedia.org/wiki/Tide_(disambiguation)")[Tide (disambiguation)].

#table(
  columns: 2,
  table.cell(colspan: 2)[*Tides*],
  table.cell(colspan: 2)[
    #image("assets/map.png", alt: "Low tide", width: 6.61cm)

    Low tide
  ],
  [*Period*], [12 h 25 min],
)

*Tides* are the rise and fall of #link("https://en.wikipedia.org/wiki/Sea_level")[sea levels]#footnote[Ada Vale (2020). _Tides_.]<note-1> caused by the #link("https://en.wikipedia.org/wiki/Moon")[Moon].#footnote["The Moon". #link("https://example.org/moon")[Example].]#footnote(<note-1>)

= Physics

#figure(
  image("assets/map.png", width: 6.61cm),
  caption: [The Moon's pull],
)

The force is

$ F = frac(G m M, d^2) $

- Spring tides
- Neap tides

#figure(
  table(
    columns: 2,
    align: (auto, right),
    table.header[Place][Height (m)],
    [#link("https://en.wikipedia.org/wiki/Bay_of_Fundy")[Bay of Fundy]], [16.3],
    [Bristol], [14.5],
  ),
  caption: [Heights],
)
