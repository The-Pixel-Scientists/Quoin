#set document(title: "Trip plan")
#set page(paper: "a4", numbering: "1")
#set text(lang: "en", region: "gb")
#show list: it => if it.body-indent != 1.4em and it.children.all(i => i.body.fields().at("children", default: (i.body,)).first(default: []).fields().at("text", default: "").starts-with(regex("[☐☑☒]"))) { show regex("^[☐☑☒]( |$)"): t => h(-1.4em) + box(width: 1.4em, text(1.2em, font: "DejaVu Sans Mono", t.text.first() + "\u{fe0e}")) + h(0pt, weak: true); list(marker: [], body-indent: 1.4em, tight: it.tight, ..it.children) } else { it }
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show table.cell: set align(start)
#show table: it => if it.children.any(c => c.func() == table.header) { show table.cell.where(y: 0): strong; it } else { it }
#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }

#title[Trip plan]

#table(
  columns: 2,
  [*Date*], [\@May 4, 2026],
)

= Boats

Bring *rope* and #highlight[oars].

- ☐ Buy rope
- ☑ Paint

- Nets
- Lamps

+ Row
+ Rest

💡

Mind the tide.

#quote(block: true)[Row on.]

*More*

Inside.

Left

Right

#table(
  columns: 2,
  table.header[Name][Age],
  [Ada], [9],
)

== Code

```javascript
let a = 1;
```
