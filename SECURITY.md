# Security policy

People write their own documents in Quoin, and those may be private. We
take every report seriously and aim to respond quickly.

## Reporting a vulnerability

Report privately through GitHub: open this repository's **Security** tab and
choose **Report a vulnerability**. Please do not open a public issue, pull
request or discussion about it.

Include:

- what you found and where (file, screen or installer)
- steps to reproduce, using a made-up document only
- the impact you think it has

## What to expect

| Step | Target |
| --- | --- |
| Acknowledge your report | 3 working days |
| Initial assessment and severity | 10 working days |
| Fix for a critical issue | 14 days |
| Fix for a high issue | 30 days |

We will keep you updated, agree a disclosure date with you, and credit you in
the release notes unless you would rather not be named.

## Supported versions

Quoin is pre-release. Only the latest release and the `main` branch are
supported.

## Scope

In scope: the code in this repository, the installers and the update
mechanism.

Out of scope: social engineering, denial of service, and anything that needs
an attacker to already control the user's account on their computer.

## A document from somebody else

A Quoin document is a folder with a small program in it, so opening one runs
what its writer wrote. This is what it can and cannot do.

- **It reads its own folder.** That, Typst's packages and Quoin's own
  templates are all it can read. A link in the folder that leads to a hidden
  file or folder elsewhere, or to a device, is not followed, and is not sent
  on in a document saved as one file. A link to an ordinary file elsewhere
  does work, because people keep their data and pictures that way.
- **It writes nothing and sends nothing.** Typst has no way to do either. A
  package is only fetched once you say so.
- **It runs no scripts on the page.** The page allows no code but Quoin's
  own, inside a picture as well. The window cannot be led away to a website.
- **It can waste your time.** A document with a loop that has no end never
  shows its pages. Quoin says so, you can still type and save, and the pages
  come back once the loop is gone. If you wrote on for a while with it there,
  you may have to close the document and open it again. A document that asks for more memory than
  the computer has ends Quoin. Your unsaved changes are offered back when you
  open it again.

## Safe harbour

We will not take action against good-faith research that follows this
policy, avoids privacy violations and uses only documents you own or made-up
documents.
