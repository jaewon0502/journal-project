#!/bin/sh
# Compare the page modules, which ask Rust through docs/reader/journal-core.js,
# with the JavaScript originals. Run check.sh and check-review.sh first: they
# leave the calls in PARITY_DIR.
#   tools/rust_parity/check-page.sh [module]
set -eu
cd "$(dirname "$0")/../.."
. tools/rust_parity/common.sh
cargo xtask core --check
status=0
# Only the recorded calls have halves of surrogate pairs.
for calls in "$out/recorded-input.jsonl" $here/extra-calls.jsonl "$out/varied-input.jsonl" "$out/review-input.jsonl" \
  "$out/changed-input.jsonl" "$out/sessions-input.jsonl" "$out/addresses-input.jsonl" "$out/saved-input.jsonl"; do
  echo "== $calls"
  node $here/bridge.cjs "$calls" "$@" || status=1
done
exit $status
