#!/usr/bin/env bash
# The gate (`mise run gate`): the fast checks, then clippy, the tests and the documentation of the workspace, and the
# fuzz targets' lints on Linux, on this machine. A tool that is absent fails the gate; nothing here reports a pass it
# did not earn. A pass on a clean tree is recorded by its tree's id (tools/gate/record.py), for a push.
set -euo pipefail
# shellcheck source=../../tools/cargo/guarded.sh
. "$(dirname "$0")/../../tools/cargo/guarded.sh" "$@"
cd "$(dirname "$0")/../.."
case "$(uname -s)" in MINGW* | MSYS*) windows=1; system=windows ;; *) windows=0; system=linux ;; esac

started=$SECONDS
keep=0
for arg in "$@"; do
  case "$arg" in --keep-going) keep=1 ;; *) echo "usage: gate.sh [--keep-going]"; exit 2 ;; esac
done
# --keep-going: each step runs though one before it failed, every failure is named at the end, and nothing is recorded.
failed=()
step() { if (( keep )); then "$@" || failed+=("$*"); else "$@"; fi; }
# shellcheck source=../../tools/find-python.sh
. tools/find-python.sh
[[ -n "${PYTHON:-}" ]] || { echo "FAIL: no Python $PYTHON_FLOOR+" >&2; exit 1; }
clean_tree() { [[ -z "$(git status --porcelain)" ]] && git rev-parse 'HEAD^{tree}'; }
tree="$(clean_tree || true)"

bash tools/gate/pinned.sh
# What this run says it did not prove (the private terms not read, a test skipped or retried) is recorded with the pass.
$PYTHON -I tools/gate/record.py begin
if (( keep )); then step mise run --continue-on-error gate:fast; else mise run gate:fast; fi
# The generated types: it builds, so it is the gate's, not gate:fast's.
step mise run gate:codegen

# The fuzz targets are built with libFuzzer's C++ runtime, which a Linux machine has and a Windows runner may not.
if (( ! windows )); then step scripts/gate/fuzz-lint.sh; else echo "gate: the fuzz targets' lints are left to a Linux machine's gate"; fi
step cargo clippy --locked -j "$GATE_CHECK_JOBS" --workspace -- -D warnings
step cargo clippy --locked -j "$GATE_CHECK_JOBS" --workspace --all-targets -- -D warnings
nextest_log="$PWD/build/gate/nextest.log"
mkdir -p build/gate
logged() { "$@" 2>&1 | tee "$nextest_log"; }
step logged cargo nextest run --locked --workspace --build-jobs "$GATE_BUILD_JOBS" --no-tests=warn \
  --tool-config-file "gate:$PWD/scripts/gate/nextest.toml"
$PYTHON -I tools/gate/record.py nextest "$nextest_log"
RUSTDOCFLAGS="-D warnings" step cargo doc --locked -j "$GATE_CHECK_JOBS" --no-deps --workspace

# Recorded only for the tree it ran on from start to end: a commit made meanwhile is not what it tested.
if (( ${#failed[@]} )); then
  echo "GATE: FAIL, ${#failed[@]} step(s), not recorded ($(( SECONDS - started )) s):" >&2
  printf '  %s\n' "${failed[@]}" >&2
  exit 1
fi
left=()
(( windows )) && left+=("the fuzz targets' lints, left to Linux")
if [[ -n "$tree" && "$(clean_tree || true)" == "$tree" ]]; then
  $PYTHON -I tools/gate/record.py write "$tree" "$system" - "${left[@]}"
  echo "GATE: pass, tree $tree, recorded${left[*]:+, leaving out: ${left[*]}} ($(( SECONDS - started )) s)"
else
  echo "GATE: pass, but the tree was not clean or moved while it ran, so not recorded for a push ($(( SECONDS - started )) s)"
fi
