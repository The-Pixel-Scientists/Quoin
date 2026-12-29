#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: agreement

#slot("title")

Agreement to hire a boat

#slot("parties")

This agreement is made on the date that the last of its parties signs it, between:

#set enum(numbering: "(1)")

+ Eastmouth Harbour Trust, of the Old Customs House, Eastmouth EM1 1AA (the “Owner”)
+ Jo Marsh, of 2 Net Lane, Eastmouth EM1 3CD (the “Hirer”)

#slot("body")

#set enum(full: true, numbering: (..n) => context { let n = n.pos(); let sign = if n.len() > 1 { numbering(("(a)", "(i)", "(A)").at(n.len() - 2, default: "(1)"), n.last()) } else { let over = counter(heading).get(); let over = if heading.numbering != none and over.sum() > 0 { numbering(heading.numbering, ..over) }; if type(over) == str { over.trim(".", at: end) + "." } + str(n.first()) }; state("list-number", ()).update(all => all.slice(0, calc.min(all.len(), n.len() - 1)) + (sign,)); sign })

= What the words mean

+ The “Boat” is the rowing boat described in Schedule 1, with all that is listed there.
+ The “Term” is from 1 May 2027 to 30 September 2027.

= What each party does

+ The Owner lets the Boat to the Hirer for the Term, clean and fit for the harbour.
+ The Hirer must:
  + keep the Boat clean, and moored at the Net Loft steps when it is not in use;
  + carry no more than four people; and
  + tell the Owner of any damage within two days.
+ The Hirer must not take the Boat past the harbour wall, nor let it to anyone else.

= Payment

+ The Hirer pays £240 for the Term, by 1 May 2027.
+ The Hirer also pays a deposit of £100. The Owner gives it back within 14 days of the end of the Term, less the cost of any damage that the Hirer has to pay for.

= How it ends

+ This agreement ends with the Term.
+ Either party can end it sooner with 14 days of notice in writing. The Owner then gives back the payment for the days that are left.

= General

+ Changes to this agreement are in writing and signed by both parties.
+ This agreement is under the law of England and Wales.

#slot("schedules")

= Schedule 1: The Boat

- _Curlew_, a clinker rowing boat of 14 feet, painted blue, number EM 27
- Two pairs of oars and four rowlocks
- An anchor with 20 metres of line
- Four life jackets, tested in March 2027

#slot("signatures")

#figure(
  table(
    columns: (auto, 1fr, auto, 1fr),
    rows: 2.2em,
    align: left + bottom,
    stroke: (x, _) => if calc.odd(x) { (bottom: 0.5pt) },
    table.cell(colspan: 2)[*For the Owner*], table.cell(colspan: 2)[*The Hirer*],
    [Signature], [], [Signature], [],
    [Name], [], [Name], [],
    [Date], [], [Date], [],
  ),
  numbering: none,
)
