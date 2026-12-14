#!/usr/bin/env bash
# The fuzz targets linted, never run, as cargo-fuzz builds them (`--cfg fuzzing`, which the entries they call need),
# in a tree of its own.
set -euo pipefail
# shellcheck source=../../tools/cargo/guarded.sh
. "$(dirname "$0")/../../tools/cargo/guarded.sh" "$@"
cd "$(dirname "$0")/../.."
CARGO_TARGET_DIR="$PWD/build/target/fuzz-lint" RUSTFLAGS="--cfg fuzzing" \
  cargo clippy --locked --manifest-path fuzz/Cargo.toml --all-targets -- -D warnings
