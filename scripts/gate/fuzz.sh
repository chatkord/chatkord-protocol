#!/usr/bin/env bash
# The parser an untrusted peer feeds, fuzzed: `mise run fuzz [TARGET] [SECONDS]` runs TARGET, or every target the fuzz
# workspace lists, for SECONDS each (60 unless given), from its tracked seeds, the frames the schema makes for every op
# (`proto::fuzz::made`) and this machine's working corpus (fuzz/corpus, ignored), then minimises that corpus.
# Never a gate stage: the gate lints the target and replays the seeds in proto's tests. Linux only (libFuzzer).
# CHATKORD_FUZZ_SANITIZER is `none` (the default) or `address`, which the monthly run (.github/workflows/fuzz.yml) also
# runs: the parser and what it uses are safe Rust, so AddressSanitizer here checks the safe-Rust claim itself.
set -euo pipefail
# shellcheck source=../../tools/cargo/guarded.sh
. "$(dirname "$0")/../../tools/cargo/guarded.sh" "$@"
cd "$(dirname "$0")/../.."
[[ "$(uname -s)" == Linux ]] || { echo "FAIL: fuzzing runs on Linux" >&2; exit 1; }
seconds="${2:-60}"
sanitizer="${CHATKORD_FUZZ_SANITIZER:-none}"
# A sanitizer is an unstable rustc flag: the pinned stable toolchain takes it, here and in no other build.
[[ "$sanitizer" == none ]] || export RUSTC_BOOTSTRAP=1
# Built for an explicit target with coverage flags, in a tree per sanitizer: neither the gate's nor the other run's is
# rebuilt by this one.
export CARGO_TARGET_DIR="$PWD/build/target/fuzz-$sanitizer"
if [[ -n "${1:-}" ]]; then targets=("$1"); else mapfile -t targets < <(cargo fuzz list --fuzz-dir fuzz); fi
for target in "${targets[@]}"; do
  # An input over 10 s is a finding.
  mkdir -p "fuzz/corpus/$target"
  # One frame for every op a peer sends, made from the schema and so never kept as files.
  cargo run --quiet --manifest-path proto/Cargo.toml --features testing --example seeds -- "$target" "fuzz/corpus/$target"
  cargo fuzz run --fuzz-dir fuzz --sanitizer "$sanitizer" "$target" "fuzz/corpus/$target" "fuzz/seeds/$target" -- \
    -max_total_time="$seconds" -timeout=10
  # Merge into a corpus of its own and copy back: libFuzzer's merge swaps the folder it is given.
  kept="$CARGO_TARGET_DIR/kept/$target"
  rm -rf "$kept" && mkdir -p "$kept"
  cargo fuzz run --fuzz-dir fuzz --sanitizer "$sanitizer" "$target" "$kept" "fuzz/corpus/$target" -- -merge=1
  find "fuzz/corpus/$target" -type f -delete
  cp "$kept"/* "fuzz/corpus/$target/"
done
