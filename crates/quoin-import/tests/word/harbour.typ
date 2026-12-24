#set document(title: "Harbour safety review", author: "A. Writer")
#set page(paper: "a4", margin: (x: 3.17cm, y: 2.54cm), numbering: "1")
#set text(lang: "en", region: "gb", size: 11pt)
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show heading: set text(fill: rgb("#365f91"))

#let term(body) = text(style: "italic", fill: rgb("#a02020"), body)
#let key-message(body) = text(weight: "bold", fill: rgb("#1f4e79"), body)

= Harbour safety review

_What we found in 2026_

== Summary

We walked the quay and *counted* every _loose bollard_. A #term[fender] costs £40 \* 2 = £80 \#budget \$x\$.

#key-message[Fix the bollards first.]

=== Findings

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

As #ref(<fig-the-quay-at-low-tide>) shows, it is blue.

#figure(
  table(
    columns: (1fr, 1fr, 1fr),
    align: (auto, right, right),
    table.header[*Berth*][*Bollards*][*Loose*],
    [*North*], [12], [3],
    [*South*], [9], [1],
    [*All*], [21], [4],
  ),
  caption: [Counts by berth],
)

#pagebreak()

== Merged

#table(
  columns: (1fr, 1fr, 1fr),
  table.cell(colspan: 2)[Wide], [],
  [
    one

    two
  ], [], table.cell(rowspan: 2)[Tall],
  [], [],
)

#align(center)[Centred]
