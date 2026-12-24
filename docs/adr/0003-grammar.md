# 3. How Quoin checks grammar

- Status: proposed, with the code that does it (#288)
- Date: 24 December 2026

## Question

People who come from Word or Google Docs expect slips of grammar to be marked.
Quoin has no AI built in and sends no one's writing anywhere. What can check
grammar within that?

## Choices

1. **Harper**, an open source checker in Rust (`harper-core`, tried at 3.2.0).
   It would be one dependency. It brings about 330 other packages with it,
   among them a neural network library and a small trained model that finds
   the noun phrases. With its noisiest rules off it found about a third of 93
   sentences with a common slip in them, and took 85 seconds over 310,000 words.
2. **LanguageTool inside Quoin.** It knows thousands of rules. It needs Java,
   and it would add several hundred megabytes to the installers.
3. **LanguageTool beside Quoin**, installed and started by the person. The
   rules are the same, and it costs the installers nothing. Only some people
   will set it up.
4. **A short list of Quoin's own rules.** Small, quick and easy to read. It
   can only ever find common slips.

## Decision

The third and the fourth, and off until the person chooses one.

- **`crates/quoin-grammar` holds Quoin's own rules.** They are lists of words
  and what may stand beside them, with no model and nothing learnt from
  anyone's writing. A rule that underlines good writing is taken out, even if
  it finds slips too: people stop looking at underlines that are often wrong.
- **LanguageTool is asked only on this computer.** Any address that is not
  this computer's own is refused in the shell, redirects are not followed and
  no proxy is used, so a mistyped address cannot send a draft to a stranger.
- **Both answer in the same shape**: a place in a paragraph, why, and what
  could stand there. Another checker can be added without touching the page.
- **The page says it is grammar without colour.** Two straight lines, where a
  spelling has a wavy one, and the same key and click for both.
- **What a person ignores is kept with the document**, as its own words are,
  in `.quoin/grammar.txt`.

## Results

- Quoin's rules found 70 of the 93 test slips.
- On 418,000 words of finished writing (manuals, papers and guides) they took
  1.2 seconds in all. Nearly all of what they marked was in lists of code, or
  was "license" as a noun in American texts read as British.

## What it does not do

- Any language but British and American English with Quoin's own rules.
- Judge style, tone or how easy something is to read.
- Read code, equations, or words that Typst works out.
