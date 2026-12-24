#!/bin/sh
# Compare the Rust source readers with the JavaScript originals.
#   tools/rust_parity/check.sh [variations] [seed] [module]
# Three sets of calls: those of the tests and extra-calls.jsonl (fixed), random
# variations of them (varied) and questions about whole documents (documents).
# PARITY_DIR keeps the recorded calls; delete it to record them again.
# At most three heavy processes run at once. check-review.sh compares
# crates/journal-review. check-page.sh then compares the page modules.
set -eu
cd "$(dirname "$0")/../.."
. tools/rust_parity/common.sh
count=${1:-20000} seed=${2:-1} only=${3:-}
build
record
{ recorded evidence; cat $here/extra-calls.jsonl; } | whole_text > "$out/fixed-input.jsonl"
node $here/mutate.cjs "$out/fixed-input.jsonl" "$count" "$seed" $only | whole_text > "$out/varied-input.jsonl"
node $here/documents.cjs "$out/fixed-input.jsonl" | whole_text > "$out/documents-input.jsonl"
status=0
for set in fixed varied documents; do
  echo "== $set"
  compare $set $only || status=1
  cat "$out/$set-report.txt"
done
exit $status
