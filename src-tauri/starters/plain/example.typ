#set document(title: "Notes from the quay")
#set page(paper: "a4")
#set text(lang: "en", region: "gb")
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }

#title[Notes from the quay]

The first boat came in at ten past six, before the light. By seven there were four, and somebody had put the kettle on.

= What changed

The new timetable starts on Monday. The early boat now waits for the bus, which nobody asked for and everybody likes.

= What did not

The wind. It has been in the west for nine days.
