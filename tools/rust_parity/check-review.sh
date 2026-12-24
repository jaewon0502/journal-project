#!/bin/bash
# Compare crates/journal-review with the JavaScript originals.
#   tools/rust_parity/check-review.sh [seed] [variations] [sessions]
# Other seeds give other variations, sessions and addresses. The sets:
#   review     calls recorded from the tests, and hand-written refusals
#   changed    small random changes to those calls
#   sessions   random editing sessions: record, edit, save, reopen
#   addresses  awkward web addresses, also through the url crate alone
#   saved      every receipt, work file and JSON document in the repository
# PARITY_DIR, PARITY_BASE and intended.json work as in check.sh.
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/rust_parity/common.sh
seed=${1:-1} count=${2:-20000} rounds=${3:-300}
build
record
keep tests recorded review
review() { cat "$out/tests-input.jsonl"; node $here/edge-calls.cjs; }
keep review review
keep changed node $here/mutate.cjs "$out/review-input.jsonl" "$count" "$seed" &
changed=$!
keep sessions node $here/workflows.cjs "$out/tests-input.jsonl" "$rounds" "$seed"
wait $changed
keep addresses node $here/address-calls.cjs 4000 "$seed"
keep saved node $here/saved-files.cjs
status=0
for set in review changed sessions addresses saved; do compare $set || status=1; done
exit $status
