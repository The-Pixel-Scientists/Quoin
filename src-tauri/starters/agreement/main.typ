#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: agreement

#slot("title")



#slot("parties")

This agreement is made on the date that the last of its parties signs it, between:

#set enum(numbering: "(1)")

#prompt(item: true)[Who the first party is, their address, and what they are called from here on, such as the “Owner”.]

#prompt(item: true)[Who the second party is, in the same way.]

#slot("body")

#set enum(full: true, numbering: (..n) => context { let n = n.pos(); let sign = if n.len() > 1 { numbering(("(a)", "(i)", "(A)").at(n.len() - 2, default: "(1)"), n.last()) } else { let over = counter(heading).get(); let over = if heading.numbering != none and over.sum() > 0 { numbering(heading.numbering, ..over) }; if type(over) == str { over.trim(".", at: end) + "." } + str(n.first()) }; state("list-number", ()).update(all => all.slice(0, calc.min(all.len(), n.len() - 1)) + (sign,)); sign })

= What the words mean

#prompt(item: true)[What a word with a capital letter means here, such as the “Boat” or the “Term”.]

= What each party does

#prompt(item: true)[What the first party gives or does. Press Tab for the points under a clause.]

#prompt(item: true)[What the second party gives or does.]

= Payment

#prompt(item: true)[How much, when, and what happens when it is late.]

= How it ends

#prompt(item: true)[When the agreement ends, and how either party can end it sooner.]

= General

#prompt(item: true)[Which country’s law it is under, and how it can be changed.]

#slot("schedules")



#slot("signatures")

#figure(
  table(
    columns: (auto, 1fr, auto, 1fr),
    rows: 2.2em,
    align: left + bottom,
    stroke: (x, _) => if calc.odd(x) { (bottom: 0.5pt) },
    table.cell(colspan: 2)[*First party*], table.cell(colspan: 2)[*Second party*],
    [Signature], [], [Signature], [],
    [Name], [], [Name], [],
    [Date], [], [Date], [],
  ),
  numbering: none,
)
