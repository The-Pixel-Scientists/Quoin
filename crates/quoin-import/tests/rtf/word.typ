#set document(title: "Harbour works", author: "Jo Marsh")
#set page(paper: "a4", margin: (x: 2.54cm, y: 2.54cm), numbering: "1 of 1", header: [Harbour Trust])
#set text(lang: "en", region: "gb", size: 11pt)
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }
#show columns.where(gutter: 2em): it => layout(size => { let gap = 2em.to-absolute(); let n = it.count; let all = columns(n, gutter: gap, it.body); if it.body.at("children", default: ()).any(c => c.func() == colbreak) { return all }; let high = measure(width: (size.width - gap * (n - 1)) / n, it.body).height / n; let fits = range(80).map(i => high + i * 1pt).find(h => h < size.height * 60% and measure(width: size.width, height: h, all).height < h); if fits == none { all } else { block(height: fits, breakable: false, all) } })
#show selector(heading).or(title): set text(fill: rgb("#2f5496"))

#import "/quoin-styles.typ": boxed

#import "/quoin-index.typ": index-mark, index-list

= The “old” quay <the-old-quay>

It is “safe” in *winter*, not in _spring_, café 你好 😀 and H#sub[2]O.#footnote[A note with _slant_.] See #link("https://example.org/a")[the site] and #link(<the-old-quay>)[The “old” quay]. #highlight[Marked] and #text(fill: rgb("#c00000"))[red] new.

- First thing
- Second thing
  - Deeper

Then steps:

#set enum(numbering: "1.a.")

+ Tie up
  + bow first
+ Switch off

#table(
  columns: (1fr, 1fr, 1fr),
  stroke: none,
  table.header(table.cell(stroke: (bottom: 0.5pt))[Berth], table.cell(stroke: (bottom: 0.5pt))[Boats], table.cell(stroke: (bottom: 0.5pt))[Pay]),
  table.cell(rowspan: 2, stroke: (right: 0.5pt, bottom: 0.5pt, left: 0.5pt))[North], table.cell(colspan: 2, stroke: (right: 0.5pt, bottom: 0.5pt))[Wide],
  table.cell(stroke: (right: 0.5pt, bottom: 0.5pt))[9], table.cell(stroke: (right: 0.5pt, bottom: 0.5pt))[£350],
)

#align(center, image("assets/image1.png", alt: "A blue flag", width: 3.53cm))

#align(center)[A remark here after.]

$ x = frac(a + b, 2) y^2 [n] $

Beside it.

#boxed[Mind the *step*]

#pagebreak()

The end#index-mark("north", under: "harbour").

#set page(flipped: true)

#columns(2, gutter: 2em)[

Landscape in two columns.

]
