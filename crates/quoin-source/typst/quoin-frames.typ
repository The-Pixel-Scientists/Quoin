// SPDX-License-Identifier: AGPL-3.0-or-later
// Quoin frames, version 1.
//
// Quoin copies this file into a document that has frames, so the document
// compiles the same with or without Quoin. Quoin replaces it when a newer
// version comes, so keep your own functions in another file.

/// A frame at a fixed place on the page. `x` and `y` run from the page's
/// top left corner to the frame's, before it is turned. The frame takes no
/// room in the text, sits on the page its call falls on, and is drawn over
/// what comes before it.
#let frame(
  x: 20mm,
  y: 20mm,
  width: 80mm,
  height: 50mm,
  rotate: 0deg,
  body,
) = context {
  // A web page or a Word file has no fixed pages, so the words go in line.
  if target() == "html" { return block(body) }

  let here-at = here().position()
  place(left, dx: x - here-at.x, dy: y - here-at.y, {
    // Tells Quoin where the frame is, which words in the source it holds,
    // and what its guides follow: the margins and the space between lines.
    [#metadata((
        x: x.to-absolute(),
        y: y.to-absolute(),
        width: width.to-absolute(),
        height: height.to-absolute(),
        rotate: rotate,
        margin: page.margin,
        line: measure[H].height + par.leading.to-absolute(),
        body: body,
      )) <quoin-frame>]
    std.rotate(
      rotate,
      origin: center + horizon,
      box(width: width, height: height, body),
    )
  })
}
