# Contributing to Quoin

Thanks for helping. Quoin is an open source writer and page layout app.
Everything is open: there is no paid tier and no feature is held back.

## Before you start

- Read the [plan](docs/PLAN.md) for what is in scope for v1.0. Work outside
  it is parked until after v1.0.
- Report bugs and request features through the
  [issue forms](https://github.com/The-Pixel-Scientists/Quoin/issues/new/choose).
- For anything bigger than a small fix, open an issue first so we can agree
  the approach before you spend time on it.
- Report security problems through [SECURITY.md](SECURITY.md), never in a
  public issue.
- Never put someone's private document in code, tests, fixtures, screenshots
  or issues. Test documents are written for the purpose or come from public
  sources with a compatible licence.

## Build and run Quoin

You need [Rust](https://rustup.rs/) 1.88 or later,
[Node.js](https://nodejs.org/) 22.12 or later with
[pnpm](https://pnpm.io/installation), and what
[Tauri needs on your system](https://v2.tauri.app/start/prerequisites/). Then:

```bash
cargo install tauri-cli --version "^2" --locked
git clone https://github.com/The-Pixel-Scientists/Quoin.git
cd Quoin/app
pnpm install --frozen-lockfile
cd ../src-tauri
cargo tauri dev
```

The first build takes a while. `cargo tauri build` makes an installer, which
is not signed.

Before you open a pull request, run the tests from the top folder:

```bash
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all --check
cd app && pnpm typecheck && pnpm test
```

## Pull requests

- Keep each pull request to one logical change.
- `main` is protected. Changes reach it through a pull request with a green
  pipeline.
- A change to how the editor reads or writes Typst source must keep the
  round-trip corpus test green.
- A person does not review every change.
  [AI-assisted contributions](docs/AI-CONTRIBUTIONS.md) says what checks a
  change does go through.

## Sign your commits (DCO)

Every commit needs a sign-off certifying the
[Developer Certificate of Origin 1.1](https://developercertificate.org/):

```bash
git commit -s
```

The sign-off confirms you wrote the change, or otherwise have the right to
submit it under the project licence. Read it through before you sign it.

## Definition of done

A change is ready to merge when:

- its acceptance criteria pass
- every file in the round-trip corpus opens and saves byte-for-byte
  unchanged
- an edit changes only the span of source it is about
- no document text, file name or path is written to a log
- screens work with a keyboard and a screen reader, with no axe violations,
  in the light and the dark scheme
- interface text follows the [content style guide](docs/CONTENT-STYLE.md)
- the pipeline is green on Windows, macOS and Linux: no new high or critical
  vulnerabilities, secrets or licence conflicts
- user guides are updated where behaviour changed

## Dependencies

Only open source dependencies, under the licences
[licence-policy.json](licence-policy.json) allows. Bundled fonts are under
the SIL Open Font License and listed in [NOTICE](NOTICE).

## AI-assisted contributions

See [AI-assisted contributions](docs/AI-CONTRIBUTIONS.md). The same standards
apply to every change, however it was written.

## Licensing

By contributing you agree that your code is licensed under the
[GNU Affero General Public License v3.0 or later](LICENSE) and your
documentation under [CC BY 4.0](LICENSE-docs).
