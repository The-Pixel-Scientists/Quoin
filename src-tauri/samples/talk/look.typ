// SPDX-License-Identifier: MIT-0
//
// How this document looks. main.typ holds the words.

#let look(body) = {
  set document(
    title: "A garden behind the library",
    author: "The Quoin sample desk",
    description: "A sample talk, written to be exported as PowerPoint slides.",
  )
  set page(paper: "a4", margin: 2.5cm, numbering: "1")
  set text(lang: "en", region: "gb", size: 11pt)

  body
}
