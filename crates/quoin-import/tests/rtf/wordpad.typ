#set document(title: "Dear all")
#set page(paper: "a4")
#set text(lang: "en", region: "gb", size: 11pt)
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }

#text(size: 1.45em)[*Dear all*]

Please bring:

- a pen
- paper

Then:

+ sit down
+ write

And again:

+ stand up
+ go

#text(lang: "ru")[Привет #underline[under] #strike[out]] x#super[2]
