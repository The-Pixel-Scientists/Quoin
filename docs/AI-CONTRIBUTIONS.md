# AI-assisted contributions

This project uses AI coding agents alongside human engineers.

- AI-assisted code is welcome and held to exactly the same standards as any
  other contribution.
- Every commit carries a Developer Certificate of Origin sign-off from a named
  human, who certifies they have reviewed the change and have the right to
  submit it.
- A human reviews and merges every pull request. Changes to how Typst source is
  read or written, and to pinned libraries, always get line-by-line human
  review.
- Claude also reviews pull requests that change the most sensitive code, in
  GitHub Actions. Its reviews are advice and never count as the human review.
  The workflow holds one secret, the API key that pays for the runs.
- Apart from that key, agents never have access to secrets, signing keys or
  anyone's private documents.
- Other agent configuration is kept outside the repository. The standards
  agents work to are the same ones in this repository's contributing guide and
  definition of done.

Quoin itself has no AI features.
