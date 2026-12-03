# Contributing to OrganCraft

A hobby repo with one maintainer. These rules exist so your contribution gets merged instead of
stalled.

## Ground rules

- **Not for piracy.** OrganCraft plays and makes sample sets their users have the right to use.
  No decrypting or converting of protected commercial sets (Hauptwerk encrypted sets included),
  no downloads from unauthorised sources, no links to piracy or torrent sites. PRs that go there
  are closed.
- **No GrandOrgue code.** GrandOrgue is GPL-2.0-or-later; OrganCraft is MIT OR Apache-2.0. The
  ODF reader is written from real sample sets and the published format description. Do not copy
  or translate GrandOrgue (or Hauptwerk, or any other closed or copyleft) source.
- **Never commit sample sets or recordings.** They are large and carry their makers' licences.
  Tests use tiny generated fixtures.
- **Recording a real organ** happens only with the written consent of its owner.
- **No stubs presented as features.** Unfinished work says so (`NotImplemented`, "Planned" in the
  README feature matrix), never pretends to work.

## Issues first

- Search before you file; duplicates get closed. One issue, one request.
- Bug reports need the OrganCraft version (Help > About or `organcraft-mcp --version`), Windows
  version, the sample set (name and maker, never the files) and steps to reproduce. A log or a
  screenshot helps.
- Feature requests need a use case: what are you playing, recording or building, and what should
  happen?

## Pull requests

- File the issue first, unless it is a typo, a broken link or a lint fix.
- Keep diffs small: one concern per PR, at most about ten files per commit.
- `just ci` must pass: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`,
  `cargo test --workspace`, the app smoke and the MCP stdio probe. New behaviour comes with a test.
- Window changes: high contrast in every skin (no light grey on white), Ctrl+wheel zoom keeps
  working, every control has an accessible name (the egui_kittest tests check that).
- Text: LF line endings only, UTF-8, and no em dash character anywhere (code, docs, commit
  messages). Use a plain hyphen.
- One trunk (`main`). Rebase on it; no long-lived branches.
- Update `CHANGELOG.md` under `[Unreleased]`, and the README feature matrix when a feature's
  state changes. New assets (images, icons, fonts) go into `ATTRIBUTION.md` with author, source
  and licence; a new dependency means `just notices`.
- The maintainer merges. Do not merge your own PR.

## AI-assisted contributions

Welcome, on the same terms as any other: you are responsible for the change, it is tested, and it
says what it does not do. Credit the assistant with a `Co-Authored-By:` trailer.

## Licence of contributions

Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in
OrganCraft, as defined in the Apache-2.0 licence, is dual licensed under the MIT licence and the
Apache License 2.0, without any additional terms or conditions. Add yourself to
`CONTRIBUTORS.md` in your first PR if you like.

## Conduct

Be kind, be specific, assume good faith. Criticise code, not people. Harassment, discrimination
and personal attacks get you removed from the project. Report problems to the maintainer
privately (see `SECURITY.md` for how to reach her without a public issue).
