#set document(title: "Harbour plan")
#set page(paper: "a4", numbering: "1")
#set text(lang: "en", region: "gb")
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }
#show title: set align(center)

#title[Harbour plan]

For the council

= Aims

*Open*~all year, _if we can_#footnote[Money allowing.]. See #link("https://example.org/a?b=1")[the site]

- One
  - One a
  - One b
    - Deep
  - One c
- Two

+ First
  + Sub
+ Second

#pagebreak()

= Costs

#table(
  columns: 2,
  [Boat], [12],
  [Net], [3],
)
