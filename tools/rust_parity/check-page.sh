#!/bin/bash
# Compare the page modules, which ask Rust through docs/reader/journal-core.js,
# with the JavaScript originals. Run check.sh and check-review.sh first: they
# leave the calls in PARITY_DIR.
#   tools/rust_parity/check-page.sh [module]
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/rust_parity/common.sh
cargo xtask core --check
record
status=0
rm -f "$out"/page-*-paths.tsv
# ask <name> <calls.jsonl> [module]
ask() {
  echo "== $1"
  if [ "$1" = changed ]; then export UNTYPED_OK=1; else unset UNTYPED_OK; fi
  PATHS="$out/page-$1-paths.tsv" node $here/bridge.cjs "${@:2}" || status=1
}
ask recorded "$out/recorded-input.jsonl" "$@"
ask extra $here/extra-calls.jsonl "$@"
for set in varied documents review changed sessions addresses saved; do ask $set "$out/$set-input.jsonl" "$@"; done
# The calls with half of a surrogate pair that the generators made.
for calls in "$out"/*-halves.jsonl; do
  if [ -s "$calls" ]; then ask "$(basename "$calls" .jsonl)" "$calls" "$@"; fi
done
exit $status
