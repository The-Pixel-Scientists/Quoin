#set document(title: "Piers and quays", author: "Robin Ashdown")
#set page(paper: "a4", margin: (x: 2cm, y: 2.5cm), numbering: "1", header: [Piers and quays], footer: align(center, [Page #context counter(page).display()]))
#set text(lang: "en", region: "us", size: 12pt)
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }
#show columns.where(gutter: 2em): it => layout(size => { let gap = 2em.to-absolute(); let n = it.count; let all = columns(n, gutter: gap, it.body); if it.body.at("children", default: ()).any(c => c.func() == colbreak) { return all }; let high = measure(width: (size.width - gap * (n - 1)) / n, it.body).height / n; let fits = range(80).map(i => high + i * 1pt).find(h => h < size.height * 60% and measure(width: size.width, height: h, all).height < h); if fits == none { all } else { block(height: fits, breakable: false, all) } })
#show table.cell: it => if type(it.fill) == color and luma(it.fill).components().first() < 46% { set text(fill: white); show heading: set text(fill: white); it } else { it }
#set heading(numbering: "1.1")
#show list: it => if it.body-indent != 1.4em and it.children.all(i => i.body.fields().at("children", default: (i.body,)).first(default: []).fields().at("text", default: "").starts-with(regex("[☐☑☒]"))) { show regex("^[☐☑☒]( |$)"): t => h(-1.4em) + box(width: 1.4em, text(1.2em, font: "DejaVu Sans Mono", t.text.first() + "\u{fe0e}")) + h(0pt, weak: true); list(marker: [], body-indent: 1.4em, tight: it.tight, ..it.children) } else { it }
#show title: set align(center)

#import "/quoin-styles.typ": boxed

#import "/quoin-data.typ": data-value, data-table, data-chart

#title[Piers and quays]

#align(center)[_A survey made up for a test_]

#outline()

= Where they are

The quay runs along the river, and the pier goes out from it.

It was built in 1790#footnote[So says the plaque.], and mended *twice* _since_ as told here.

- Bring a torch
- Bring a map
  + Open the gate
    + Lift the latch
    + Push
  + Walk through

== Second part <second-part>

#quote(block: true)[Mind the step, it says on the wall.]

```
cargo run --release
```

The mark is on every bollard.

#figure(
  image("assets/a.png", alt: "A blue square with a wave", width: 5cm),
  caption: [The mark of the harbour],
)

#figure(
  table(
    columns: (1fr, 1fr, 1fr),
    fill: (_, y) => if y == 0 { rgb("#1f4e79") },
    table.header(table.cell(align: center)[Pier], table.cell(align: center)[Length], table.cell(align: center)[Built]),
    table.cell(rowspan: 2)[North \ South], [120 m], [1790],
    [80 m], [1822],
    [Total], table.cell(colspan: 2)[200 m],
  ),
  caption: [The piers],
) <fig-the-piers>

The load is $frac(sum_(i = 1)^n x_i, (1 + sqrt(y))) + integral_a^b f (x) d x$ at most.

$ mat(delim: "[", a, b; c, d) arrow(v) = \{ x \ y\} $

#align(center)[*Boats a day*]

#figure(
  data-chart("/data/chart5.csv", kind: "column", x: "Name", y: ("North", "South"), y-title: "Boats"),
  numbering: none,
  alt: "Column chart: Boats a day",
)

The tide comes in twice a day, as a rule.

See #ref(<second-part>, form: "page") for more, or section #ref(<second-part>, supplement: none) and #ref(<fig-the-piers>).

#columns(2, gutter: 2em)[

In columns, words run down one side and then the other.

]

#set page(flipped: true)

= The long table

On its side.

- ☐ I agree

Beside it.

#boxed[A note in a shape]
