#!/bin/bash
# Compare the Rust source readers with the JavaScript originals.
#   tools/rust_parity/check.sh [variations] [seed] [module]
# Three sets of calls: those of the tests and extra-calls.jsonl (fixed), random
# variations of them (varied) and questions about whole documents (documents).
# PARITY_DIR keeps the calls, PARITY_BASE names the commit whose tests are recorded, and
# intended.json lists the differences that are meant. See crates/journal-wasm/README.md.
# At most three heavy processes run at once. check-review.sh compares
# crates/journal-review. check-page.sh then compares the page modules.
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/rust_parity/common.sh
count=${1:-20000} seed=${2:-1} only=${3:-}
build
record
fixed() { recorded evidence; cat $here/extra-calls.jsonl; }
keep fixed fixed
keep varied node $here/mutate.cjs "$out/fixed-input.jsonl" "$count" "$seed" $only
keep documents node $here/documents.cjs "$out/fixed-input.jsonl"
status=0
for set in fixed varied documents; do compare $set $only || status=1; done
exit $status
