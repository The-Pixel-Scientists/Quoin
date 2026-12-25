#set document(title: "Untitled")
#set page(paper: "a4")
#set text(lang: "en", region: "gb")
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }

#title[Untitled]


