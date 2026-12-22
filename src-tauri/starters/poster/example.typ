#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: poster

#slot("title")

Small boats, big weather

#slot("authors")

Robin Ashdown and Jo Marsh, University of Eastmouth

#slot("message")

Harbours that talk to each other every morning turn back fewer boats, and lose fewer too.

#slot("picture")

#image(
  bytes("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 360 128'><rect width='360' height='128' fill='#cfe3dc'/><circle cx='286' cy='38' r='17' fill='#f2c879'/><path d='M0 84q45-26 95-8t100-6 90 4 75-8v62H0z' fill='#5d8f7d'/><path d='M0 100q30-7 60 0t60 0 60 0 60 0 60 0 60 0v28H0z' fill='#1f5a55'/><path d='M150 94h62l-10 15h-42z' fill='#8a3b12'/><path d='M178 91V44l27 47zM174 91V54l-19 37z' fill='#fffaf0'/></svg>"),
  alt: "A small boat with white sails crossing the bay at sunrise.",
)

#slot("body")

= Why it matters

Small harbours decide each day whether boats should sail. Most decide alone, with one forecast and a look out of the window.

A wrong call costs a day’s fishing, or a good deal more.

= What we did

We followed twelve harbours through a winter. Six joined a shared call at 6 am; six carried on as before.

= What we found

#table(
  columns: (1fr, auto, auto),
  table.header([], [Shared call], [Alone]),
  [Boats turned back], [7%], [12%],
  [Rescues], [3], [8],
)

Harbour masters on the call changed their minds more often, and earlier.

= What it means

- A ten-minute call costs almost nothing.
- It works best when the smallest harbour speaks first.
- Forecasts help most when people discuss them.

= What comes next

We are running the call along the whole coast this winter. If your harbour would like to join, please tell us which morning suits you.

#slot("contact")

Read the full paper at example.org/small-boats
