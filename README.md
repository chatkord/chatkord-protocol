# Chatkord protocol

What the Chatkord client and server share, and nothing else: the wire schema both generate from, the Rust types and
rules both ends read, and what a log line or a debug report may hold.

| Path | What |
|---|---|
| `wire/` | The schema: `chatkord/v1/*.proto`, its version (`PROTOCOL`) and the ledger of majors (`MAJORS`); [its rules](wire/README.md) |
| `proto/` | The generated wire types (`gen/`, checked in, never hand-edited) and the rules both ends read: envelope, names and grants, SFU parameters (and the one `mediasoup-types` release, re-exported), files |
| `report/` | `Public` facts, the typed log, the recent notes and the report; `report/derive` is its one derive |
| `fuzz/` | The fuzz targets of the server's frame as a client reads it and of a body's links, and their seeds |
| `scripts/` | The gate's own stages: the schema, the generated types, the fuzz targets |
| `tools/` | The submodule of `chatkord-tools`: the privacy guard, the build budget, the gate's record and the shared stages, run on this tree as on an app's |

## How an app takes it

Each app adds this repository as a git submodule at `protocol/`, pinned to a commit, and depends on the crates by
path (`protocol/proto`, `protocol/report`). A protocol change lands here first, gated; an app moves its pin when it
adopts the change. An additive change is a `minor`, which a peer on another minor tolerates, and a feature that needs
it is a member of `Feature`, offered in `ServerHello.features` and used only when offered; a removal, renumbering or
rename is a `major`, which ends the session of a peer on another ([versions](wire/README.md#versions)).

The shared build and gate tools are not here: they are `chatkord-tools`, which this repository and each app take as the
submodule `tools/`, pinned the same way. The lint table, `clippy.toml`, `rustfmt.toml` and `rust-toolchain.toml` are
its too, restated at each root, and each gate holds the copies equal; so are the tasks every repository runs
(`tools/gate/tasks.toml`, included by `mise.toml`), and `scripts/gate/tasks.toml` holds only this repository's own.

Each repository keeps its own pin of `chatkord-tools` and moves it on its own. An app initialises its submodules by
path, never recursively (`git submodule update --init -- protocol tools`, CI's `submodules: true`), so this
repository's `tools/` is never checked out inside an app, and nothing in an app reads a path under `protocol/tools/`.

## The gate

`mise install` installs every tool at the version `mise.toml` pins; the Rust toolchain is `rust-toolchain.toml`'s, and
`mise run hooks` installs the git hooks.

- `mise run gate:fast` before every commit: the pins, the hooks, the privacy guard, formatting, the schema (`buf lint`, and
  `buf breaking` against the commit that opened the current major and the latest `v*` release tag, a break passing only
  with a new major listed in `wire/MAJORS`), the generated types compared with `wire/`, links, the lint table
  and `cargo deny` over the lock.
- `mise run gate` on demand, and before anything reaches `main`: those, then clippy, `cargo nextest run`, `cargo doc`
  with warnings denied, and the lints of the fuzz targets (Linux). A pass on a clean tree is recorded
  (`build/gate/passed/`, `tools/gate/record.py`), and the pre-push hook refuses a push to `main` whose tip has none;
  `develop` and other branches are pushed without one.
- `mise run fuzz [TARGET] [SECONDS]` fuzzes `frame_from_server`, `body_links` and `channel_url` on Linux, under
  AddressSanitizer with `CHATKORD_FUZZ_SANITIZER=address`; the gate replays their seeds in `proto`'s tests, and
  `.github/workflows/fuzz.yml` runs each target in both builds once a month.

CI runs `mise run gate` on Linux and Windows for every pull request. `.github/rulesets/` is what GitHub enforces
(`gh api -X POST repos/<owner>/<repo>/rulesets --input <file>`): `main` changes only by a merge commit of a pull
request both gate jobs passed, and neither `main` nor `develop` is ever rewritten or deleted.

## Privacy guard

This repository reads the same to anyone running any Chatkord server, and the guard that checks it is
`chatkord-tools`' (`tools/privacy/run.sh`, [its README](https://github.com/chatkord/chatkord-tools#privacy-guard)). Its
own allowances are `scripts/privacy/allow.txt`, each with its one-line reason.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. A contribution is made under the same terms.
