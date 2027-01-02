# AI-assisted contributions

Claude, Anthropic's AI model, writes most of the code in this project. The
maintainer decides what gets built and is responsible for the result.

- AI-assisted code is welcome and held to exactly the same standards as any
  other contribution.
- Every commit carries a Developer Certificate of Origin sign-off from a named
  person, who certifies they have the right to submit it.
- A change merges once the automated checks pass. They include opening and
  saving a set of sample documents to prove that nothing in them is lost.
- A person does not review every change. That includes changes to how Typst
  source is read or written, and to pinned libraries.
- A second run of Claude, and Gemini, Google's AI model, each review pull
  requests that change the most sensitive code, in GitHub Actions. Their
  reviews are advice and block nothing. Each workflow holds one secret, the API
  key that pays for its runs.
- Apart from those keys, agents never have access to secrets, signing keys or
  anyone's private documents.
- Other agent configuration is kept outside the repository. The standards
  agents work to are the same ones in this repository's contributing guide and
  definition of done.

Quoin itself has no AI features.
