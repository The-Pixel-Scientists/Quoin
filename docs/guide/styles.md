# Styles of your own

A style is a look with a name, such as **Key finding** or **Term**. Give the
same style to every paragraph of one kind, and you can change how all of them
look in one go.

## Make one

1. Put the cursor in a paragraph, or select some words.
2. Press Ctrl+K and type `styles`. In Expert there is a **Styles** button under
   **More** too.
3. Type a name, and choose whether it is for **A whole paragraph** or **Some
   words**.
4. Choose how it looks: font, size, bold, colour and so on. A paragraph can also
   have shading behind it, a line down its left side, a place of its own from the
   left, and its lines after the first further in than that. The words at the
   bottom show the result.
5. Choose **Make it and use it here**.

## Use it again

Put the cursor in another paragraph, or select several, and pick the style from
the list on the toolbar. If there is no room for the list, it is under **More**. For a style for
some words, select the words first. **Plain paragraph** takes a paragraph's
style away.

You can also press Ctrl+K and type the style's name.

Return at the end of a paragraph with a style starts another in the same one.
Return again, with nothing written in it, goes back to a plain paragraph, as it
does after a list.

## One style after another

Some styles come in turn: a question and its answer, or a name in a play and what
that person says. Open **Styles of your own**, pick the first style, and under
**Return at its end starts** choose the second. Do the same the other way round,
and you can write a whole interview with nothing but Return between them. Choose
**A plain paragraph** for one that stands alone, such as a key message.

## A list of references

A list of references that you type yourself often has a hanging indent, with the
lines after the first set in. Select the references, press Ctrl+K and type
`hanging`. It is a style called **Hanging indent**, so you can change how far in
the lines are for all of them. References that Quoin writes from your sources
look as their citation style says, and need none of this.

## Change it everywhere

Open **Styles** again, pick the style at the top, change what you like, and
choose **Change it everywhere**. Every paragraph or word in that style changes,
in every chapter. Ctrl+Z does not take this back, so to undo it, open the style
and set it as it was.

## In other programs

In a Word document each one is a real Word style with the same name, in Word's
own list of styles, and goes on with the same one after it. Web pages, EPUB books, slides and LaTeX keep the look. Styles
from a Word document you import become styles of this kind too, so you can change
them in the same way.

## Where they are kept

Styles are in `quoin-styles.typ`, a small Typst file in the document's folder. If
you know Typst you can change a style there, and do more than the window offers.
Quoin still uses such a style, but leaves changing it to you. To remove a style,
take it off everything that uses it. Then delete its line from this file, and
its name from the `#import` line at the top of each file that has it.

A template's own styles are part of the template, so they are not in this
window.
