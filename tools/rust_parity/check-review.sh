#!/bin/sh
# Compare crates/journal-review with the JavaScript originals.
#   tools/rust_parity/check-review.sh [seed] [variations] [sessions]
# Other seeds give other variations, sessions and addresses. The sets:
#   review     calls recorded from the existing tests, and hand-written refusals
#   changed    small random changes to those calls
#   sessions   random editing sessions: record, edit, save, reopen
#   addresses  awkward web addresses, also through the url crate alone
#   saved      every receipt, work file and JSON document in the repository
# PARITY_DIR keeps the recorded calls; delete it to record them again.
set -eu
cd "$(dirname "$0")/../.."
. tools/rust_parity/common.sh
seed=${1:-1} count=${2:-20000} rounds=${3:-300}
build
record
recorded review | whole_text > "$out/review-calls.jsonl"
{ cat "$out/review-calls.jsonl"; node $here/edge-calls.cjs; } | whole_text > "$out/review-input.jsonl"
node $here/mutate.cjs "$out/review-input.jsonl" "$count" "$seed" | whole_text > "$out/changed-input.jsonl" &
changed=$!
node $here/workflows.cjs "$out/review-calls.jsonl" "$rounds" "$seed" | whole_text > "$out/sessions-input.jsonl"
wait $changed
node $here/address-calls.cjs 4000 "$seed" | whole_text > "$out/addresses-input.jsonl"
node $here/saved-files.cjs | whole_text > "$out/saved-input.jsonl"
status=0
for set in review changed sessions addresses saved; do
  echo "== $set"
  compare $set || status=1
  cat "$out/$set-report.txt"
done
exit $status
