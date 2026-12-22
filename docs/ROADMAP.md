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
- **Now:** the repository is set up and the issues are filed.
- **Next:** a five-week spike on the editing model, from 4 January 2027.
- **Beta:** 14 May 2027, with v0.5.
- **v1.0:** 10 September 2027.

## Phases

Each phase ends at a gate. The next phase does not start until the gate is
passed.

| Phase | Dates | What it delivers | Release | Gate |
| --- | --- | --- | --- | --- |
| Spike | 4 January to 5 February 2027 | Visual edits saved as span patches, tested on a corpus of real Typst documents | v0.1, internal | Every corpus file saves byte-for-byte unchanged |
| Foundations | 8 February to 26 March 2027 | The Tauri shell with Typst in-process, live preview, folder documents and locked code blocks | v0.2, internal | Any Typst file opens and saves safely |
| Writer | 29 March to 14 May 2027 | Styles, tables, figures, maths, citations; PDF, Word, web and LaTeX export; Word and Markdown import | v0.5, beta | A 30-page report written without the source view |
| Templates | 17 May to 18 June 2027 | The template format with slots, the slot panel, the starter gallery and the template editor | v0.8 | A template made without writing code |
| Free frames and release | 21 June to 10 September 2027 | Frames dragged on the page with snapping, accessibility and security testing, guides, signed installers | v1.0 | Accessibility and security audits pass |

If the spike fails its gate, Quoin starts as a template-and-form editor
instead, the visual editor waits for a second attempt, and the dates after
the spike move.

The dates leave room for what does not speed up with the code: the spike's
answer itself, a beta of about eight weeks, booking and fixing after the
independent accessibility and security tests, and identity checks for the
signing certificates.

## After v1.0

Tracked changes as a redline between git versions, EPUB and slides, and a
live Zotero link. These are parked until v1.0 ships. LaTeX import was on
this list and came early.
