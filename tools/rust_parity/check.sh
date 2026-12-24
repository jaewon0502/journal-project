#!/bin/sh
# Compare the Rust source readers with the JavaScript originals.
#   tools/rust_parity/check.sh [variations] [seed] [module]
# PARITY_DIR keeps the recorded calls; delete it to record them again.
set -eu
cd "$(dirname "$0")/../.."
here=tools/rust_parity
out=${PARITY_DIR:-target/parity}
count=${1:-20000} seed=${2:-1} only=${3:-}
mkdir -p "$out"
cargo build -q --release -p journal-source --example parity &
build=$!
if [ ! -s "$out/recorded-input.jsonl" ]; then
  rm -rf "$out/calls" && mkdir -p "$out/calls"
  tests=$(grep -lE 'evidence-|factcheck' tools/test_*.cjs)
  # Tests that need jsdom run only after `npm ci`.
  [ -d node_modules/jsdom ] || tests=$(grep -L jsdom $tests)
  PARITY_OUT="$PWD/$out/calls" NODE_OPTIONS="--require $PWD/$here/record.cjs" node --test $tests >"$out/tests.log"
  # Rust strings cannot hold half of a surrogate pair.
  cat "$out"/calls/*.jsonl | grep -viE '\\ud[89a-f]' | sort -u > "$out/recorded-input.tmp"
  mv "$out/recorded-input.tmp" "$out/recorded-input.jsonl"
fi
cat "$out/recorded-input.jsonl" $here/extra-calls.jsonl > "$out/fixed-input.jsonl"
node $here/mutate.cjs "$out/fixed-input.jsonl" "$count" "$seed" $only | grep -viE '\\ud[89a-f]' > "$out/varied-input.jsonl"
wait $build
compare() {
  node $here/oracle.cjs < "$out/$1-input.jsonl" > "$out/$1-oracle.jsonl" &
  oracle=$!
  target/release/examples/parity < "$out/$1-input.jsonl" > "$out/$1-rust.jsonl"
  wait $oracle
  node $here/answers.cjs "$out/$1-input.jsonl" "$out/$1-oracle.jsonl" > "$out/$1.jsonl"
  node $here/compare.cjs "$out/$1.jsonl" "$out/$1-rust.jsonl" $only > "$out/$1-report.txt"
}
rm -f "$out"/fixed-report.txt "$out"/varied-report.txt
status=0
compare fixed & fixed=$!
compare varied & varied=$!
wait $fixed || status=1
wait $varied || status=1
for set in fixed varied; do echo "== $set"; cat "$out/$set-report.txt"; done
exit $status
