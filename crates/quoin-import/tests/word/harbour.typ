#set document(title: "Harbour safety review", author: "A. Writer")
#set page(paper: "a4", margin: (x: 3.17cm, y: 2.54cm), numbering: "1", number-align: left, header: [Draft for the board], footer: align(left, [Page #context counter(page).display()]))
#set text(lang: "en", region: "gb", size: 11pt, hyphenate: true)
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }
#show selector(heading).or(title): set text(fill: rgb("#365f91"))
#show figure.where(kind: table): set figure.caption(position: top)

#import "/quoin-styles.typ": term, key-message

#title[Harbour safety review]

_What we found in 2026_

= Summary

We walked the quay and *counted* every _loose bollard_. A #term[fender] costs £40 \* 2 = £80 \#budget \$x\$.

#key-message[Fix the bollards first.]

== Findings

- Bollards
- Ladders
  - Rungs
- Lights

+ Close the gate
+ Call the office

#quote(block: true)[A word of caution]

#figure(
  image("assets/image1.png", width: 8cm),
  caption: [The quay at low tide],
) <fig-the-quay-at-low-tide>

As #ref(<fig-the-quay-at-low-tide>, supplement: none) shows, it is blue.

#figure(
  table(
    columns: (1fr, 1fr, 1fr),
    align: (auto, right, right),
    table.header[Berth][Bollards][Loose],
    table.cell(fill: rgb("#d3dfee"))[*North*], table.cell(fill: rgb("#d3dfee"))[12], table.cell(fill: rgb("#d3dfee"))[3],
    [*South*], [9], [1],
    table.cell(fill: rgb("#d3dfee"))[*All*], table.cell(fill: rgb("#d3dfee"))[21], table.cell(fill: rgb("#d3dfee"))[4],
  ),
  caption: [Counts by berth],
)

#pagebreak()

= Merged

#table(
  columns: (1fr, 1fr, 1fr),
  table.cell(colspan: 2)[Wide], [],
  [one \ two], [], table.cell(rowspan: 2)[Tall],
  [], [],
)

#align(center)[Centred]
