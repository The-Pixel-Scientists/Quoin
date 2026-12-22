# Roadmap

Where Quoin is today and where it is going next. The detail lives in GitHub:
every planned piece of work is an
[issue](https://github.com/The-Pixel-Scientists/Quoin/issues), grouped into a
[milestone](https://github.com/The-Pixel-Scientists/Quoin/milestones) for
each phase. This page is the summary. These are plans, and dates can move.
When one does, the milestone changes first and this page follows.

Last updated 22 December 2026.

## In one minute

- **Done:** the [plan](PLAN.md), and most of the features planned up to v1.0,
  built ahead of the dates below.
- **Now:** using the app on real documents and fixing what that finds.
- **Next:** signed installers and updates, then the independent accessibility
  and security audits.
- **Beta:** 14 May 2027, with v0.5.
- **v1.0:** 10 September 2027.

## Phases

Each phase ends at a gate, and its release waits until the gate is passed.
Features have been built early. The gates, the releases and their dates have
not moved, and nothing has been released yet.

| Phase | Dates | What it delivers | Release | Gate |
| --- | --- | --- | --- | --- |
| Spike | 4 January to 5 February 2027 | Visual edits saved as span patches, tested on a corpus of real Typst documents | v0.1, internal | Every corpus file saves byte-for-byte unchanged |
| Foundations | 8 February to 26 March 2027 | The Tauri shell with Typst in-process, live preview, folder documents and locked code blocks | v0.2, internal | Any Typst file opens and saves safely |
| Writer | 29 March to 14 May 2027 | Styles, tables, figures, maths, citations; PDF, Word, web and LaTeX export; Word and Markdown import | v0.5, beta | A 30-page report written without the source view |
| Templates | 17 May to 18 June 2027 | The template format with slots, the slot panel, the starter gallery and the template editor | v0.8 | A template made without writing code |
| Free frames and release | 21 June to 10 September 2027 | Frames dragged on the page with snapping, accessibility and security testing, guides, signed installers | v1.0 | Accessibility and security audits pass |

The dates leave room for what does not speed up with the code: a beta of
about eight weeks, booking and fixing after the independent accessibility and
security tests, and identity checks for the signing certificates.

## After v1.0

Three things were parked until after v1.0 and came early instead: tracked
changes as a redline between versions, citing from Zotero, and LaTeX import.
Text that wraps round shapes is still parked until v1.0 ships.
