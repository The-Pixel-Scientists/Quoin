# The house subset

Quoin's visual editor owns part of Typst, called the house subset. It shows
everything else as a locked chip and never rewrites it. This page says which
is which. The code that applies it is `crates/quoin-source`.

## Owned

**Blocks**

- Paragraphs: text with the inline markup below.
- Headings (`=` to `======`).
- Bullet, numbered and term list items (`-`, `+` or `1.`, `/ Term:`).
- Paragraph breaks and comments, kept exactly as written.

**Inline markup**

- Text, spaces, line breaks (`\`), escapes, shorthands (`--`, `...`, `~`)
  and smart quotes.
- Strong (`*...*`) and emphasis (`_..._`).
- Raw text and code blocks (`` `...` `` and fenced).
- Links, labels (`<name>`) and references (`@name`, with a supplement).
- Symbols written as `#sym.name` or `#emoji.name`.
- Maths (`$...$`), edited as a whole in the maths editor, as long as it holds
  no `#` code.

**Function calls** written as `#name(...)` or `#name[...]` in markup, where
the name is one of: `footnote`, `cite`, `ref`, `link`, `figure`, `table`
(with `table.cell`, `table.header`, `table.footer`, `table.hline` and
`table.vline`), `image`, `emph`, `strong`, `underline`, `strike`,
`highlight`, `smallcaps`, `sub`, `super`, `quote`, `linebreak`,
`pagebreak`, `colbreak`, `h`, `v`, `lorem`, `heading`, `align`,
`outline` and `bibliography`, plus any function the document's
template declares for its slots and frames.

**Names the document or its template declare.** Calls to a function, or
uses of a value such as `#product-name`, are also owned when:

- the document defines the name with a top-level `#let`;
- the document imports it by name from a file in its own folder
  (`#import "lib.typ": theorem`), not from a package;
- a file the document imports with `*` from its own folder defines it (the
  app reads those files and calls `Config::add_module_names`);
- the document's `quoin.toml` lists it under `[editor]`, or the template
  package's `typst.toml` lists it under `[tool.quoin]`:

```toml
[tool.quoin]
functions = ["definition", "theorem", "proof"]
values = ["product-name"]
```

A call is owned only when every argument is a string, number, length, label,
`true`, `false`, `auto`, `none`, a figure kind or alignment (`table`,
`image`, `raw`, `top`, `left`, `center` and the like), an array of those, another owned call, or a
content block (`[...]`) that is itself fully owned. Named arguments follow the
same rule.

## Locked

- `#set`, `#show`, `#let`, `#import`, `#include`, `#if`, `#for`, `#while`,
  `#{...}` and `#context`, as whole blocks.
- Any other function call, and an owned call with an argument outside the
  rule above. Inside a paragraph these become inline chips; the text around
  them stays editable.
- Maths that holds `#` code, and anything with a syntax error.

## How edits work

Every edit is a text patch: a byte range and the text that replaces it.
Quoin checks each patch before keeping it:

1. The range sits inside one owned block and touches no locked chip, unless
   it removes a chip whole.
2. The patched source is parsed again and must have no more syntax errors
   than before.
3. Every locked piece outside the range must still be there, unchanged.

Typed text is escaped so it reads back exactly as typed. These characters
are always escaped with a backslash:

```
\ * _ ` $ # [ ] < > @ ~ / = + -
```

A `.` is escaped only where it would make `...` or start a numbered list. Bold over part of a word uses `#strong[...]`, since `*`
needs a word boundary.

A file opened and saved with no edits is byte for byte the same, because
blocks are copied from the source, never regenerated. CI checks this on
every file in `tests/corpus`.

## What the corpus shows so far

The corpus is the starting `main.typ` of 80 templates from Typst Universe.
On 20 December 2026 the editor owned 47.5% of their bytes overall and 68% of their document bodies. That is low because
starter files are mostly template set-up (`#import`, `#show`, `#set` and
long configuration calls), which is meant to be locked. The prose those
files hold is owned. See `docs/adr/0001-spike-report.md` (#9).

## Real documents

`tests/corpus/documents` holds 25 real documents and chapters (theses,
papers, lecture notes, manuals and a book) from public repositories under
open licences (#55). On 20 December 2026 the editor owned 49% of their body
bytes as built. Most of the rest is the document's or template's own
functions, such as `definition`, `theorem`, `proof` and text values like
`#pmg`. With every such name declared the share rises to about 80%. Quoin now
infers the names a file defines itself and reads declarations (#56), which
takes single files to 51%; the rest needs each document's template files or
package manifest, which the app will supply when it opens a folder. The
largest items still locked after that are figures (#57), custom citation
calls with variable arguments, slides, and layout calls such as `block` and
`grid` (#58). Reproduce with `cargo run --example stats -- tests/corpus/documents`.
