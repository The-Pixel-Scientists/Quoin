// SPDX-License-Identifier: MIT-0
//
// How this document looks. main.typ holds the words.

#let look(body) = {
  set document(
    title: "Walking to school in Long Bridge",
    author: "The Quoin sample desk",
    description: "A sample report with a table, a chart, citations and links between sections.",
  )
  set page(paper: "a4", margin: (x: 2.5cm, y: 2.5cm), numbering: "1")
  set text(lang: "en", region: "gb", size: 11pt)
  set par(justify: true)
  show link: underline
  // What a screen reader says for the one equation in this report.
  set math.equation(alt: "Two times the square root of p times one minus p, divided by n")

  body
}
