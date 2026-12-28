#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: invoice

#slot("title")

Invoice

#slot("sender")

Ashdown Joinery \
4 Quay Street \
Eastmouth EM1 2AB

#slot("recipient")

The Harbour Office \
The Old Customs House \
Eastmouth EM1 1AA

#slot("details")

Invoice number: 27 \
Date: 2 April 2026 \
Pay by: 2 May 2026

#slot("body")

#table(
  columns: (1fr, auto, auto, auto),
  align: (left, right, right, right),
  table.header([Item], [Quantity], [Price], [Amount]),
  [Oak handrail, by the metre], [12], [£48.00], [£576.00],
  [Brackets, galvanised], [9], [£6.50], [£58.50],
  [Fitting, by the day], [2], [£260.00], [£520.00],
  [*Total*], [], [], [*£1,154.50*],
)

Thank you for your order. The rail is guaranteed for five years.

#slot("payment")

Please pay by bank transfer to Ashdown Joinery and quote invoice number 27.
