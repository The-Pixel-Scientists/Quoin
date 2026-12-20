# Interface principles

These principles guide the interfaces of every product The Pixel Scientists
build. Each one rests on published research rather than fashion, and each
lists the study behind it.

1. **You arrange it; it never rearranges itself.** People can set the
   interface up for the way they work and save that set-up. Menus and
   toolbars never reorder themselves behind your back. People prefer
   interfaces they control to ones that adapt on their own, and are often
   faster with them (Findlater and McGrenere, CHI 2004).
2. **Things stay where you left them.** Commands and panels keep fixed
   places, so you find them by memory rather than by searching. Layouts that
   use spatial memory beat ribbons and menus for experienced users (Scarr,
   Cockburn and colleagues, CHI 2012).
3. **Shortcuts you learn as you go.** Every command can be reached from the
   keyboard, the command palette shows each shortcut, and a gentle hint
   follows a slower route. Showing shortcuts and nudging people towards them
   makes them much faster to learn (Grossman, Dragicevic and Balakrishnan,
   CHI 2007).
4. **Simple first, depth when you want it.** The common path comes first;
   expert controls arrive as a layer, such as an Expert mode, without moving
   the ones you already know. Layered interfaces let newcomers start safely
   and experts work fully (Shneiderman, 2003).
5. **Fast enough not to notice.** Typing, selecting and previews respond
   straight away, with a target of 100 ms. Half a second of added delay makes
   people explore less and find less (Liu and Heer, IEEE VIS 2014).
6. **Dark text on a light page for reading.** Dark mode covers the
   surroundings, but the text you read and check stays dark on light unless
   you change it. People proofread more accurately with dark-on-light text
   at every age (Piepenbrock, Mayr and Buchner, Ergonomics 2013 and 2014).
7. **Your reading, your font.** Text size and the reading font are yours to
   set, separately from any document's own styling. No single font is
   fastest for everyone, and the gap between a person's best and worst font
   is large (Wallace and colleagues, ACM TOCHI 2022).
8. **We don't interrupt.** No pop-ups while you type or work; messages wait
   for a pause and stay out of the way. Interrupted people catch up by
   working faster, at the cost of more stress and frustration (Mark, Gudith
   and Klocke, CHI 2008).
9. **No AI built in: bring your own, or none at all.** None of our products
   embeds an AI assistant. Each one offers an MCP server (the Model Context
   Protocol, an open standard for connecting assistants), so you can bring
   the assistant you already use and choose what it may see and do. It is
   off until you switch it on, and every product works fully without it. The
   gains are often smaller than they feel: experienced developers in a
   randomised trial were 19% slower with AI tools while believing they were
   faster (METR, 2025).

## Sources

- Findlater, L. and McGrenere, J. (2004). A comparison of static, adaptive,
  and adaptable menus. CHI 2004. https://www.cs.ubc.ca/labs/edapt/papers/findlater2004.pdf
- Scarr, J., Cockburn, A., Gutwin, C. and colleagues (2012). Improving command
  selection with CommandMaps. CHI 2012. https://doi.org/10.1145/2207676.2207713
- Grossman, T., Dragicevic, P. and Balakrishnan, R. (2007). Strategies for
  accelerating on-line learning of hotkeys. CHI 2007. https://doi.org/10.1145/1240624.1240865
- Shneiderman, B. (2003). Promoting universal usability with multi-layer
  interface design. CUU 2003. https://www.cs.umd.edu/~ben/ACM-CUU2003.pdf
- Liu, Z. and Heer, J. (2014). The effects of interactive latency on
  exploratory visual analysis. IEEE TVCG. https://idl.uw.edu/papers/latency
- Piepenbrock, C., Mayr, S. and Buchner, A. (2013, 2014). Positive display
  polarity is advantageous for both younger and older adults. Ergonomics.
  https://doi.org/10.1080/00140139.2013.790485
- Wallace, S. and colleagues (2022). Towards individuated reading
  experiences: different fonts increase reading speed for different
  individuals. ACM TOCHI. https://jeffhuang.com/papers/Readability_TOCHI22.pdf
- Mark, G., Gudith, D. and Klocke, U. (2008). The cost of interrupted work:
  more speed and stress. CHI 2008. https://interruptions.net/literature/Mark-CHI08.pdf
- Model Context Protocol specification. https://modelcontextprotocol.io
- METR (2025). Measuring the impact of early-2025 AI on experienced
  open-source developer productivity. https://metr.org/blog/2025-07-10-early-2025-ai-experienced-os-dev-study/
