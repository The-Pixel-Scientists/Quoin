#set document(title: "Harbour safety review", author: ("Ann Lee", "Bo Reyes"))
#set page(paper: "a4", margin: (x: 2cm, y: 2cm), numbering: "1")
#set text(lang: "en", region: "gb", size: 11pt)
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }
#set par(justify: true)
#set heading(numbering: "1.1")
#show <unnumbered>: set heading(numbering: none)
#show enum: it => if type(it.numbering) == function { it } else { let (children, numbering: way, full, ..rest) = it.fields(); let count(..n) = { let n = n.pos(); let signs = way.matches(regex("[1aAiI]")); let sign = if full or signs == () { numbering(way, ..n) } else { way.slice(0, signs.first().start) + numbering(signs.at(n.len() - 1, default: signs.last()).text, n.last()) + way.slice(signs.last().end) }; state("list-number", ()).update(all => all.slice(0, calc.min(all.len(), n.len() - 1)) + (sign,)); sign }; enum(..rest, full: true, numbering: count, ..children) }
#show ref: it => { let to = it.element; if it.form != "normal" or to == none or to.func() in (heading, figure, footnote) or to.func() == math.equation and to.block { it } else { if type(it.supplement) == content { it.supplement + sym.space.nobreak }; link(it.target, ("", ..state("list-number", ()).at(it.target)).join().trim(".", at: end)) } }
#set math.equation(numbering: "(1)")
#show math.equation.where(block: true): it => if it.numbering == none or it.has("label") { it } else { counter(math.equation).update(n => n - 1); math.equation(block: true, numbering: none, it.body) }
#show figure.where(kind: table): set figure.caption(position: top)

#title[Harbour safety review]

Ann Lee, Bo Reyes, May 2026

Funded by the port.

*Abstract*

We counted bollards.

#outline()

= Summary <sec:sum>

We walked the _north_ quay (12 berths) and the _south_ quay (9). It costs £5 – or 10 % more — in the “worst” case.#footnote[See #link("https://example.org/a_b").] See #ref(<sec:find>), #ref(<fig:q>), #ref(<tab:b>) and Eq.~(#ref(<eq:v>, supplement: none)). As #cite(<lee2020>, form: "prose") and others see #cite(<lee2020>)#cite(<reyes>, supplement: [p.~3]) say. *Bold _both_ on*.

= Not numbered <unnumbered>

Café, naïve, Škoda, Øre, #smallcaps[Small], `a_b`, `x_1 % y`.

== Findings <sec:find>

$ op("Var") (X) = frac(1, n) sum_(i = 1)^n (x_i - macron(x))^2, quad x in RR $ <eq:v>

$ a = b $

$ a & = b \ & = c $

#figure(
  image("assets/quay.png", width: 80%),
  caption: [The quay at *low* tide.],
) <fig:q>

#figure(
  table(
    columns: 3,
    align: (auto, right, right),
    table.header([Berth], table.cell(colspan: 2, align: center)[Bollards], [], [All], [Loose]),
    table.cell(rowspan: 2)[North], [12], [3],
    [9], [1],
    [South], [5.2 × 10³~kg/m²], [3%],
  ),
  caption: [Bollards by berth],
) <tab:b>

+ Close the gate. <it:one>
+ Call:
  - the office
  - \+ the pilot

Step~#ref(<it:one>) first. Words stay.

*Lemma 1* (Lee). All quays end.

_Proof_. By walking. ∎

By Lemma~1, ??.

```python
def f(x): % not a comment
    return x
```

#quote(block: true)[Nobody has fallen in.]

#text(fill: rgb("#ff0000"))[Red] #h(1fr) done.

#bibliography("references.bib", style: "apa")
