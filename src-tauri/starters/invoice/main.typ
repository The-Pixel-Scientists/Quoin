#import "template/lib.typ": *
#set text(lang: "en", region: "gb")
#show: invoice

#slot("title")

Invoice

#slot("sender")



#slot("recipient")



#slot("details")

Invoice number: \
Date: \
Pay by:

#slot("body")

#table(
  columns: (1fr, auto, auto, auto),
  align: (left, right, right, right),
  table.header([Item], [Quantity], [Price], [Amount]),
  [], [], [], [],
  [], [], [], [],
  [], [], [], [],
  [*Total*], [], [], [],
)

#slot("payment")

#prompt[Say how to pay, such as the bank account and what to quote.]
