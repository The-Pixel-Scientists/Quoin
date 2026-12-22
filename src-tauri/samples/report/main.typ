#set document(
  title: "Walking to school in Marlow Bridge",
  author: "The Quoin sample desk",
  description: "A sample report with a table, a chart, citations and links between sections.",
)
#set page(paper: "a4", margin: (x: 2.5cm, y: 2.5cm), numbering: "1")
#set text(lang: "en", region: "gb", size: 11pt)
#set par(justify: true)
#show link: underline
// What a screen reader says for the one equation in this report.
#set math.equation(alt: "Two times the square root of p times one minus p, divided by n")

= Walking to school in Marlow Bridge

This is a sample. Marlow Bridge does not exist, and every number, name and source in it is made up. Change anything you like: the sample is your own copy.

#outline(target: heading.where(level: 2))

== Summary

More children walked to Marlow Bridge's three schools in 2026 than in 2024. The rise was largest at Mill Lane, where two crossings opened in the spring. We recommend building the third crossing first, and counting again in October.

== What we counted <method>

Volunteers stood at each school gate for one week in May 2024 and again in May 2026. They counted children arriving on foot, by bike, by car and by bus.#footnote[Children who were dropped off nearby and walked the last street were counted as arriving on foot.] The method follows an earlier count in a nearby town @harrow2022.

A count at the gate has limits:

- It misses children who arrive early for breakfast club.
- One wet morning can change a whole week.
- It says how children travelled, and not why.

== What we found

@walking gives the share of children who walked. Every school went up, and @chart shows how far apart they still are.

#figure(
  table(
    columns: (1fr, auto, auto, auto),
    align: (left, right, right, right),
    table.header[School][2024][2026][Change],
    [Mill Lane], [41%], [58%], [+17],
    [St Anne's], [52%], [57%], [+5],
    [Riverside], [33%], [36%], [+3],
  ),
  caption: [Children who walked, as a share of all arrivals],
) <walking>

#figure(
  image("walking.svg", width: 80%, alt: "Bar chart of the share of children who walked in 2024 and 2026. Mill Lane rose from 41% to 58%, St Anne's from 52% to 57%, and Riverside from 33% to 36%."),
  caption: [The share who walked, before and after the crossings],
) <chart>

Mill Lane is the only school with new crossings, so it is tempting to give them the credit. The counts are too small to be sure. With _n_ children counted, the margin of error on a share _p_ is about

$ 2 sqrt((p (1 - p)) / n) $

which comes to 7 points for Mill Lane's 200 children. Its rise is larger than that. The rises at the other two schools are not.

== What should happen next

+ Build the third crossing, at Riverside, before the autumn term.
+ Count again in October, in #link(<method>)[the same way].
+ Ask families why they drive. A short survey has worked elsewhere @bell2024.

#bibliography("sources.bib", title: "Sources", style: "apa")
