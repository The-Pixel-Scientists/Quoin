// Lesson 8: user interface and visual design: Control nodes and layout, the
// theme, input and focus, feedback and colour, animation.
#import "theme.typ": *

#let demo = "/demos/courier"

#show: presentation.with(number: 8, title: "User interface and visual design")

#cover(
  number: 8,
  title: [User interface and visual design],
  subtitle: [Layout, theme, keyboard navigation, feedback, animation],
)

#let rule-table(columns, inset: (x: 12pt, y: 11pt), ..cells) = table(
  columns: columns,
  stroke: (x, y) => if y == 0 { (bottom: 1.5pt + colors.ink) } else { (bottom: 0.75pt + colors.rule) },
  inset: inset,
  ..cells,
)
#let shot(name, width: 100%) = box(stroke: 1pt + colors.rule, radius: 4pt, clip: true, image("screenshots/" + name + ".png", width: width))
#let caption(body) = align(center, text(size: 15pt, fill: colors.muted, body))

// ----------------------------------------------------------------- Screens ----

#section([The interface of the game])

#slide[The three screens of Courier][
  #grid(
    columns: (1fr, 1fr, 1fr),
    column-gutter: 14pt,
    row-gutter: 10pt,
    shot("game-menu"), shot("game-warehouse"), shot("game-pause"),
    caption[Main menu: a scene of its own], caption[Match: level and HUD], caption[Pause: a menu over the match],
  )
  #v(0.6em)
  #set text(size: 18pt)
  The menus and the HUD are built from `Control` nodes, the user interface nodes of Godot. The game itself is made of `Node2D` nodes.
]

#slide[`Control` nodes and canvas layers][
  #set text(size: 17pt)
  #rule-table(
    (auto, 1fr, 1fr),
    inset: (x: 10pt, y: 10pt),
    table.header([], [*Node2D*], [*Control*]),
    [*Geometry*], [a position, a rotation and a scale], [a rectangle, placed by anchors or by a container],
    [*Appearance*], [set node by node], [taken from a theme],
    [*Input*], [read in `_unhandled_input`], [mouse, keyboard focus, signals such as `pressed`],
  )
  #v(0.4em)
  A `CanvasLayer` draws its children on a separate layer, which does not follow the camera. In the level, `Hud` is on layer 1, `PauseMenu` on layer 2 and `FadeIn` on layer 10, so each one covers the previous.
]

// ------------------------------------------------------------------ Layout ----

#section([Layout])

// Small drawings of layouts: a parent rectangle and the rectangles of its
// children, in points.
#let anchor-color = rgb("#3FA34D")
#let child-fill = colors.state.lighten(55%)
#let mini(width: 150pt, height: 84pt, label: none, body) = stack(
  spacing: 8pt,
  box(width: width, height: height, fill: colors.panel, stroke: 1pt + colors.rule, radius: 3pt, clip: true, body),
  if label != none { align(center, text(size: 14pt, label)) },
)
#let rect-at(x, y, w, h, fill: child-fill, dash: none) = place(top + left, dx: x, dy: y,
  rect(width: w, height: h, fill: fill, stroke: (paint: colors.state, thickness: 1pt, dash: dash), radius: 2pt))
#let pin(x, y) = place(top + left, dx: x - 4pt, dy: y - 4pt, circle(radius: 4pt, fill: anchor-color, stroke: none))

// Child placed by anchors (fractions of the parent) with a margin of 8 points
// and, along an axis where both anchors coincide, a fixed size.
#let anchored(l, t, r, b, label, width: 150pt, height: 84pt, cw: 46pt, ch: 22pt) = mini(width: width, height: height, label: label, {
  let m = 8pt
  let axis(a0, a1, total, size) = if a0 == a1 {
    if a0 == 0 { (m, size) } else if a0 == 1 { (total - m - size, size) } else { (total * a0 - size / 2, size) }
  } else { (total * a0 + m, total * (a1 - a0) - 2 * m) }
  let (x, w) = axis(l, r, width, cw)
  let (y, h) = axis(t, b, height, ch)
  rect-at(x, y, w, h)
  for (ax, ay) in ((l, t), (r, t), (l, b), (r, b)) { pin(width * ax, height * ay) }
})

#slide[Containers arrange their children][
  #side-by-side(
    ratios: (1fr, 1.25fr),
    scene-tree(
      (level: 0, icon: "CanvasLayer", name: "Hud"),
      (level: 1, icon: "PanelContainer", name: "Bar"),
      (level: 2, icon: "MarginContainer", name: "Margin"),
      (level: 3, icon: "VBoxContainer", name: "Rows"),
      (level: 4, icon: "HBoxContainer", name: "Top"),
      (level: 5, icon: "Label", name: "BatteryLabel"),
      (level: 5, icon: "ProgressBar", name: "BatteryBar"),
      (level: 5, icon: "Label", name: "ProgressLabel"),
      (level: 4, icon: "Label", name: "ParcelLabel"),
      (level: 1, icon: "PanelContainer", name: "Message"),
      (level: 2, icon: "Label", name: "MessageLabel"),
    ),
    [
      #set text(size: 17pt)
      - `PanelContainer` draws a background and fits its child inside it.
      - `MarginContainer` leaves a margin around its child.
      - `VBoxContainer` and `HBoxContainer` place their children in a column or in a row.
      #v(0.3em)
      #note[No child of a container has a position set by hand. When a text gets longer, the container moves the controls that follow it.]
    ],
  )
]

#slide[The most common containers][
  #let box-row(n, vertical: false) = {
    let (W, H) = (150pt, 84pt)
    for i in range(n) {
      if vertical { rect-at(40pt, 8pt + i * 24pt, 70pt, 18pt) } else { rect-at(8pt + i * 47pt, 31pt, 40pt, 22pt) }
    }
  }
  #set text(size: 14pt)
  #grid(
    columns: (1fr,) * 4,
    row-gutter: 22pt,
    align: center,
    mini(label: [`HBoxContainer`: a row], box-row(3)),
    mini(label: [`VBoxContainer`: a column], box-row(3, vertical: true)),
    mini(label: [`GridContainer`: a grid], {
      for i in range(3) { for j in range(2) { rect-at(8pt + i * 47pt, 10pt + j * 36pt, 40pt, 28pt) } }
    }),
    mini(label: [`CenterContainer`: the centre], rect-at(52pt, 31pt, 46pt, 22pt)),
    mini(label: [`MarginContainer`: margins], rect-at(14pt, 14pt, 122pt, 56pt)),
    mini(label: [`PanelContainer`: a background], {
      place(top + left, rect(width: 150pt, height: 84pt, fill: editor-colors.background, radius: 3pt))
      rect-at(10pt, 10pt, 130pt, 64pt)
    }),
    mini(label: [`ScrollContainer`: a scrolled area], {
      rect-at(8pt, 8pt, 124pt, 110pt)
      place(top + left, dx: 138pt, dy: 8pt, rect(width: 5pt, height: 68pt, fill: colors.rule, radius: 2pt))
      place(top + left, dx: 138pt, dy: 8pt, rect(width: 5pt, height: 30pt, fill: colors.faint, radius: 2pt))
    }),
    mini(label: [`TabContainer`: one page at a time], {
      for i in range(3) { place(top + left, dx: 8pt + i * 34pt, dy: 6pt, rect(width: 30pt, height: 12pt, fill: if i == 0 { child-fill } else { colors.rule }, radius: 2pt)) }
      rect-at(8pt, 20pt, 134pt, 56pt)
    }),
  )
  #v(0.3em)
  #note[Containers nest: the main menu is a `VBoxContainer` inside a `CenterContainer`, the bar of the HUD a `VBoxContainer` inside a `MarginContainer` inside a `PanelContainer`.]
]

#slide[The main menu in the editor][
  #side-by-side(
    ratios: (1fr, 1.6fr),
    crop("editor-menu-large", (15, 185, 402, 325), width: 9.5cm),
    crop("editor-menu-large", (455, 300, 969, 560), width: 16cm),
  )
  #v(0.3em)
  #set text(size: 17pt)
  `Center` fills the screen and centres `Column`, which stacks the picture, the texts and the buttons. Adding a button to `Column` moves the others to keep the column centred.
]

#slide[Size flags share the free space][
  #let row(label, cells) = mini(width: 330pt, height: 40pt, label: label, {
    for (x, w, expanded) in cells {
      if expanded != none { rect-at(x, 6pt, expanded, 28pt, fill: none, dash: "dashed") }
      rect-at(x + if expanded != none and expanded > w { (expanded - w) / 2 } else { 0pt }, 9pt, w, 22pt)
    }
  })
  #side-by-side(
    ratios: (1.3fr, 1fr),
    alignment: top,
    stack(
      spacing: 14pt,
      row([no child expands: they keep their minimum width], ((6pt, 60pt, none), (72pt, 70pt, none), (148pt, 60pt, none))),
      row([the middle child has _Fill_ and _Expand_], ((6pt, 60pt, none), (72pt, 186pt, none), (264pt, 60pt, none))),
      row([the middle child has _Shrink Center_ and _Expand_], ((6pt, 60pt, none), (72pt, 70pt, 186pt), (264pt, 60pt, none))),
    ),
    [
      #align(center, crop("editor-hud-large", (1430, 435, 410, 225), width: 8.5cm))
      #v(0.3em)
      #set text(size: 16pt)
      In the HUD, `ProgressLabel` has _Fill_ and _Expand_ and aligns its text to the right, so the score stays at the right edge of the bar.
    ],
  )
  #v(0.2em)
  #note[In the Inspector, size flags are under _Layout › Container Sizing_. They take effect only on the children of a container.]
]

#slide[Anchors place a control in its parent][
  #set text(size: 14pt)
  #grid(
    columns: (1fr,) * 4,
    row-gutter: 22pt,
    align: center,
    anchored(0, 0, 1, 1, [_Full Rect_: backgrounds]),
    anchored(0, 0, 1, 0, [_Top Wide_: the bar of the HUD]),
    anchored(0.5, 0.5, 0.5, 0.5, [_Center_: the end message]),
    anchored(0, 1, 1, 1, [_Bottom Wide_: a bottom bar]),
    anchored(0, 0, 0, 0, [_Top Left_: the default]),
    anchored(1, 0, 1, 0, [_Top Right_: a counter]),
    anchored(1, 1, 1, 1, [_Bottom Right_: a hint]),
    anchored(0, 0, 0, 1, [_Left Wide_: a side panel]),
  )
  #v(0.3em)
  #set text(size: 16pt)
  The green points are the anchors, fractions of the parent's rectangle from 0 to 1. Each edge of the control keeps its distance from its anchor when the parent changes size.
]

#slide[Choosing a preset in the editor][
  #align(center, crop("editor-hud-bar-large", (455, 515, 969, 115), width: 24cm))
  #v(0.4em)
  #side-by-side(
    ratios: (1fr, 1.4fr),
    alignment: top,
    align(center, crop("editor-hud-bar-large", (1437, 860, 402, 95), width: 9cm)),
    [
      #set text(size: 17pt)
      When `Bar` is selected, the 2D view shows its anchors in green at the corners of the parent. The preset is chosen in the Inspector, under _Layout › Anchors Preset_.
    ],
  )
  #v(0.2em)
  #note[The children of a container have no anchors: the container decides their position. Anchors apply to controls whose parent is not a container, such as `Bar` and `Message`, children of the `CanvasLayer`.]
]

#slide[A low resolution scaled by whole factors][
  #side-by-side(
    ratios: (1.15fr, 1fr),
    alignment: top,
    stack(
      spacing: 10pt,
      code(demo + "/project.godot", parts: ("[display]", "window/size/viewport_width"), lang: "ini", highlight: ("viewport_", "stretch/"), size: 12pt),
      code(demo + "/project.godot", parts: ("[rendering]", "textures/canvas_textures"), lang: "ini", highlight: ("default_texture_filter", "snap_2d"), size: 12pt),
    ),
    [
      #set text(size: 16pt)
      - The game is drawn at 384 × 216 pixels, 24 × 13.5 tiles of 16 pixels; the window opens at three times that size.
      - `canvas_items` scales the 2D content and the interface together; `integer` allows only whole factors, so each pixel of the sprites becomes a square of equal pixels.
      - Textures use the _Nearest_ filter (`0`), which keeps the edges sharp, and positions are rounded to whole pixels.
    ],
  )
]

// ------------------------------------------------------------------- Theme ----

#section([The theme])

#slide[One theme for the whole project][
  #side-by-side(
    ratios: (1fr, 1fr),
    alignment: top,
    code(demo + "/ui/theme.tres", parts: ("id=\"StyleBoxFlat_button_focus\"",), lang: "ini", size: 13pt),
    [
      #set text(size: 17pt)
      `ui/theme.tres` is a `Theme` resource, set as the project theme in _Project Settings › GUI › Theme › Custom_.

      #v(0.4em)
      For each type of control the theme defines colours, constants, fonts, font sizes and styles. The styles of the buttons are `StyleBoxFlat` resources: a background, borders and inner margins.

      #v(0.4em)
      #note[The theme is edited in the editor's _Theme_ panel, which opens when the resource is selected.]
    ],
  )
]

#slide[Where a control finds a style][
  #set text(size: 18pt)
  + An override set on the control itself (`theme_override_*`).
  + The theme of the control, or of the nearest ancestor that has one.
  + The project theme.
  + The default theme of Godot.
  #v(0.4em)
  #note[The search stops at the first match. The bar of the HUD uses overrides (step 1) for its own colours; every other control in Courier takes its style from the project theme (step 3).]
]

#slide[Type variations extend a type][
  #side-by-side(
    ratios: (1fr, 1fr),
    alignment: top,
    stack(
      spacing: 10pt,
      code(demo + "/ui/theme.tres", parts: ("TitleLabel/base_type",), lang: "ini", size: 13pt),
      code(demo + "/ui/main_menu.tscn", parts: ("[node name=\"Title\"",), lang: "ini", highlight: ("theme_type_variation",), size: 13pt),
    ),
    [
      #set text(size: 17pt)
      `TitleLabel` is a variation of `Label`: it has every item of `Label` and redefines the font size and the colour.

      #v(0.4em)
      The title of the main menu is a plain `Label` that selects the variation in _Theme Type Variation_.

      #v(0.4em)
      #note[The relation resembles inheritance between classes. A change to `Label` in the theme also reaches `TitleLabel`.]
    ],
  )
]

// ------------------------------------------------------------------- Input ----

#section([Keyboard and pause])

#slide[The menus work without a mouse][
  #side-by-side(
    ratios: (1fr, 1fr),
    alignment: top,
    code(demo + "/ui/main_menu.gd", parts: ("func _ready",), highlight: ("grab_focus",), size: 13pt),
    [
      #set text(size: 17pt)
      When a menu opens, its first button takes the keyboard focus.

      #v(0.4em)
      The arrow keys move the focus to the nearest button in that direction (`ui_up`, `ui_down`), and Enter or Space press it (`ui_accept`).

      #v(0.4em)
      In the theme, `Button/styles/focus` is the same style as `hover`, so the focused button is always visible.
    ],
  )
]

#slide[The interface receives input before the game][
  #side-by-side(
    ratios: (1fr, 1fr),
    alignment: top,
    [
      #set text(size: 17pt)
      + `_input`
      + `_gui_input` of the controls
      + `_shortcut_input`
      + `_unhandled_key_input`
      + `_unhandled_input`
    ],
    [
      #set text(size: 17pt)
      Godot passes each event along this sequence until a node marks it as handled.

      #v(0.4em)
      The states of the robot, the level and the pause menu read the commands in `_unhandled_input`. An event used by a focused button does not reach them.
    ],
  )
]

#slide[Pausing the match][
  #side-by-side(
    ratios: (1.2fr, 1fr),
    alignment: top,
    code(demo + "/ui/pause_menu.gd", parts: ("func _unhandled_input", "func open", "func close"), highlight: ("paused =", "set_input_as_handled"), size: 12pt),
    [
      #set text(size: 16pt)
      While `paused` is true, the nodes whose _Process › Mode_ is _Pausable_ stop.

      #v(0.3em)
      #rule-table(
        (auto, 1fr),
        inset: (x: 8pt, y: 7pt),
        table.header([*Mode*], [*Runs*]),
        [Inherit], [as the parent (the default)],
        [Pausable], [only when not paused],
        [When Paused], [only when paused],
        [Always], [always: `PauseMenu`],
        [Disabled], [never: the robot at the end],
      )
    ],
  )
]

// ------------------------------------------------------------ Visual design ----

#section([Visual design])

#slide[Each action has a visible effect][
  #set text(size: 16pt)
  #rule-table(
    (auto, 1fr),
    inset: (x: 10pt, y: 9pt),
    table.header([*Event*], [*Effect*]),
    [the robot is near an object it can use], [the prompt "E" appears over the object],
    [the robot picks up a parcel], [the parcel appears on the robot, in the colour of its kind; the HUD describes it],
    [a parcel is delivered], [the progress in the HUD is highlighted for a moment],
    [the robot moves or charges], [the robot bounces, or its colour pulses],
    [the battery drops below 25%], [the bar turns red],
    [the battery runs out], [the robot turns grey and a message appears],
    [the switch is used], [the lever changes position and the door slides],
  )
]

#slide[Contrast of the theme colours][
  #side-by-side(
    ratios: (1.3fr, 1fr),
    alignment: top,
    [
      #set text(size: 16pt)
      #rule-table(
        (1fr, auto),
        inset: (x: 10pt, y: 9pt),
        table.header([*Pair of colours*], [*Ratio*]),
        [labels on the panel of the HUD], [16.3 : 1],
        [text of a button on the button], [9.5 : 1],
        [text of the focused button on yellow], [8.8 : 1],
        [green bar on the empty bar], [4.8 : 1],
        [red bar on the empty bar], [2.7 : 1],
      )
    ],
    [
      #set text(size: 16pt)
      The ratio compares the relative luminance of two colours, from 1 : 1 to 21 : 1.

      #v(0.4em)
      The Web Content Accessibility Guidelines (WCAG 2.2) require at least 4.5 : 1 for text and 3 : 1 for graphical elements.

      #v(0.4em)
      #note[The red bar falls below 3 : 1. Its length still shows the charge, and the empty part of the bar is visible.]
    ],
  )
]

#slide[Colour is not the only signal][
  #set text(size: 18pt)
  - Among people of European descent, about 8% of men and 0.5% of women have a colour vision deficiency, most often between red and green. The green and the red of the battery differ by only 1.8 : 1 in luminance.
  - In Courier the colour is always paired with another signal:
    - the battery: the length of the bar;
    - the kind of a parcel: its name in the HUD;
    - the bays: the letters A, B and C.
  #v(0.3em)
  #note[Simulators of colour vision deficiencies, available as browser extensions and image editor filters, show how a screenshot looks.]
]

#slide[Hierarchy and legibility in the main menu][
  #side-by-side(
    ratios: (1.1fr, 1fr),
    shot("game-menu"),
    [
      #set text(size: 16pt)
      - The title is the largest element and uses the accent colour, which also marks the focused button.
      - The goal and the buttons use the default size, 8 pixels, which become 24 on the screen.
      - The list of controls is less opaque (`modulate` with alpha 0.7), because it is read once.
      - Labels have a dark outline of 2 pixels, which keeps them legible over the floor of the warehouse.
    ],
  )
]

// --------------------------------------------------------------- Animation ----

#section([Animation])

#slide[A `Tween` changes a property over time][
  #code(demo + "/ui/hud.gd", parts: ("func show_progress",), highlight: ("create_tween", "tween_property", "kill()"), size: 13pt)
  #v(0.2em)
  #set text(size: 17pt)
  - The label starts in the accent colour, read from the theme, and returns to white in 0.6 seconds.
  - A delivery during the highlight stops the previous `Tween`, which would otherwise keep changing the same property.
  - A `Tween` created by a node stops when the node leaves the tree, and pauses with it.
]

#slide[A fade at the start of the match][
  #side-by-side(
    ratios: (1.2fr, 1fr),
    alignment: top,
    code(demo + "/ui/fade_in.gd", highlight: ("tween_property", "tween_callback"), size: 12.5pt),
    [
      #set text(size: 17pt)
      `FadeIn` is a scene with a black `ColorRect`. Its `Tween` lowers the alpha of the colour to 0, then removes the scene.

      #v(0.4em)
      The steps of a `Tween` run one after the other. `tween_callback` adds a method call as the last step.

      #v(0.4em)
      #note[The level contains an instance of `fade_in.tscn`. The script of the level does not change. The rectangle ignores the mouse (`mouse_filter`).]
    ],
  )
]

#slide[`AnimationPlayer` plays animations with keyframes][
  #set text(size: 16pt)
  #rule-table(
    (auto, 1fr, auto, auto),
    inset: (x: 10pt, y: 9pt),
    table.header([*Animation*], [*Tracks*], [*Length*], [*Loop*]),
    [`Move`], [`offset` of `Sprite2D` and `ParcelSprite`: 0, then 1 pixel up], [0.3 s], [yes],
    [`Charge`], [`self_modulate` of `Sprite2D`: white, then light green], [0.8 s], [yes],
    [`RESET`], [the initial value of every animated property], [—], [no],
  )
  #v(0.4em)
  - The robot's animations are in `robot/robot_animations.tres`, an `AnimationLibrary` used by its `AnimationPlayer`.
  - A track changes one property of one node; each key gives a value at a time.
  - `Charge` uses `self_modulate`, which does not affect the children, and leaves `modulate` to `power_off`, which turns the robot grey.
]

#slide[The `RESET` animation][
  #align(center, crop("editor-robot-animation-large", (436, 525, 988, 290), width: 25cm))
  #v(0.3em)
  #set text(size: 16pt)
  #grid(
    columns: (1fr, 1fr),
    column-gutter: 24pt,
    [`RESET` sets each animated property back to its initial value. The _Animation_ panel opens when an `AnimationPlayer` is selected.],
    [With _Reset on Save_ on, the scene is saved with the `RESET` values, so previewing an animation in the editor does not change the saved scene.],
  )
]

#slide[Animations follow the states][
  #side-by-side(
    ratios: (1.5fr, 1fr),
    alignment: top,
    code(demo + "/common/state_machine/state_animator.gd", highlight: ("state_changed.connect", "player.play"), size: 11.5pt),
    [
      #set text(size: 16pt)
      `StateAnimator` listens to the `state_changed` signal of the machine. When the robot enters `Move`, the player plays `Move`; for `Idle` and `Depleted`, which have no animation, it plays `RESET`.

      #v(0.4em)
      The states contain no animation code. The same component works for any actor with a `StateMachine` and an `AnimationPlayer`.

      #v(0.4em)
      #note[The link between a state and an animation is the name. After renaming a state node, its animation must be renamed too.]
    ],
  )
]

#slide[Summary of the tools][
  #set text(size: 16pt)
  #rule-table(
    (1fr, 1fr),
    inset: (x: 10pt, y: 9pt),
    table.header([*Need*], [*In Godot*]),
    [arrange controls in rows, columns, panels], [containers and size flags],
    [attach a control to an edge or to the centre], [anchors and offsets],
    [same style everywhere, defined once], [project theme, type variations],
    [play without a mouse], [focus, `grab_focus`, the focus style],
    [stop the game behind a menu], [`paused` and _Process › Mode_],
    [a property that changes once], [`Tween`],
    [repeated or authored animations], [`AnimationPlayer`, `StateAnimator`],
  )
]
