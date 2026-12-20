# Roadmap

Where Quoin is today and where it is going next. The detail lives in GitHub:
every planned piece of work is an
[issue](https://github.com/The-Pixel-Scientists/Quoin/issues), grouped into a
[milestone](https://github.com/The-Pixel-Scientists/Quoin/milestones) for
each phase. This page is the summary. These are plans, and dates can move.
When one does, the milestone changes first and this page follows.

Last updated 20 December 2026.

## In one minute

- **Done:** the [plan](PLAN.md).
- **Now:** setting up the repository.
- **Next:** a four-week spike on the editing model, from 1 March 2027.
- **v1.0:** 12 May 2028.

## Phases

Each phase ends at a gate. The next phase does not start until the gate is
passed.

| Phase | Dates | What it delivers | Release | Gate |
| --- | --- | --- | --- | --- |
| Spike | 1 to 26 March 2027 | Visual edits saved as span patches, tested on a corpus of real Typst documents | v0.1, internal | Every corpus file saves byte-for-byte unchanged |
| Foundations | 18 October to 26 November 2027 | The Tauri shell with Typst in-process, live preview, folder documents and locked code blocks | v0.2, internal | Any Typst file opens and saves safely |
| Writer | 29 November 2027 to 4 February 2028 | Styles, tables, figures, maths, citations; PDF, Word, web and LaTeX export; Word and Markdown import | v0.5, beta | A 30-page report written without the source view |
| Templates | 7 February to 17 March 2028 | The template format with slots, the slot panel, the starter gallery and the template editor | v0.8 | A template made without writing code |
| Free frames and release | 20 March to 12 May 2028 | Frames dragged on the page with snapping, accessibility and security testing, guides, signed installers | v1.0 | Accessibility and security audits pass |

If the spike fails its gate, Quoin starts as a template-and-form editor
instead, and the visual editor waits for a second attempt.

## After v1.0

Linked text frames, tracked changes as a redline between git versions, EPUB
and slides, a live Zotero link and LaTeX import. These are parked until
v1.0 ships.
