# Frames

A frame is a box at a fixed place on a page. Use one for a pull quote, a panel
beside the text, or a picture that has to sit exactly where you put it.

Placing frames needs Expert, which you can turn on in **Preferences** (Ctrl+,).
In Basic you can still edit the words in a frame that is already there.

## Add a frame

1. Show the pages, and choose **Arrange frames** above them.
2. Choose **Add frame**, or drag on an empty part of a page to draw one.
3. Choose **Edit words** and write.

## Move, size and turn it

Drag the frame to move it, and drag its handles to size or turn it. Its edges
snap to the margins, the middle of the page, other frames and the grid. Untick
**Snap to grid** to place it freely.

From the keyboard, the arrow keys move the chosen frame by 1 mm. Hold Shift for
10 mm, or Alt for 0.1 mm. The boxes above the pages take exact numbers.

**To front**, **Forward**, **Backward** and **To back** set which frame is drawn
over which.

One press of Ctrl+Z takes back one move.

## Put a picture in

Choose an empty frame, then **Colour and shape** above the pages, then **Add
picture**. Say what the picture shows, for people who cannot see it. The
picture keeps to the frame when you size it. **Show all of it** leaves space where the shapes differ, and
**Fill the frame** cuts off what is outside. **Change picture** opens the same
questions again.

## Colours, lines and shapes

With a frame chosen, **Colour and shape** above the pages opens a second row,
which sets how the frame is drawn:

- **Shape** makes it a rectangle or an ellipse.
- **Fill** and **Line** take a colour such as `#12263a`. Empty the box for none.
- **Line width** is in points. **Round corners** is in millimetres. A line that
  the Typst says more about, such as dashes, is changed in the Typst view.
- **Space inside** keeps the words off the edge. A frame with a colour or a line
  starts with 3 mm.

A frame with no words in it is a plain shape. It is decoration, so screen
readers pass over it.

## Run text from one frame to the next

When a frame holds more than fits, Quoin says so. Make it larger, or choose
another frame under **Text runs on into**. The words fill the first frame, then
carry on in the second. **Unlink** takes a frame out of the run and leaves its
words with the others.

Tables, pictures and equations move whole. They are never cut in two.

## Things to know

- A frame stays on the page its place in the text falls on. If you write a lot
  before it, it can move to a later page.
- Screen readers reach a frame's words at that place in the text.
- PDF, PNG and SVG keep frames where they are. Word, PowerPoint, EPUB, web page
  and LaTeX have no fixed pages, so the words and pictures go in line with the
  rest, and plain shapes are left out.
