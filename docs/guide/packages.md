# Packages

Some documents use packages: Typst code that other people have written and
shared on [Typst Universe](https://typst.app/universe/), for diagrams, chemistry,
theorems and much else.

When a document needs one that is not on your computer, the pages stop changing
and the foot of the window says **package not found**.

1. Choose **Get the package** beside that message.
2. Quoin names every package it is about to fetch. Choose **Get packages**.

What those need in turn comes with them, and Quoin says what came. Nothing is
fetched unless you say yes, and nothing about your document is sent.

## Things to know

- Packages are kept in Typst's own folder, so you fetch each one once and
  other Typst programs find it too.
- A package is other people's work. It can draw on your pages, but Typst does not
  let it read your other files or reach the network.
- To use a new one, write its import in the Typst view, such as
  `#import "@preview/cetz:0.4.0"`. Typst Universe gives you the line to copy.
- Packages whose names start with `@local` are your own. Quoin finds them
  on your computer and never looks for them online.
