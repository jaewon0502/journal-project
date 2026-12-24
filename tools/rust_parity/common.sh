# Shared by check.sh, check-review.sh and check-page.sh, which run from the repository root.
here=tools/rust_parity
out=${PARITY_DIR:-target/parity}
mkdir -p "$out"

# The program that answers calls with the dispatch of crates/journal-wasm.
build() { cargo build -q --release -j "${CARGO_BUILD_JOBS:-3}" -p journal-wasm --example parity; }

# Record the calls that the existing tests make to the ported modules.
record() {
  [ ! -s "$out/recorded-input.jsonl" ] || return 0
  rm -rf "$out/calls" && mkdir -p "$out/calls"
  tests=$(grep -lE 'evidence-|factcheck|workspace-snapshot|article-rubric|revision-draft|field-citation' tools/test_*.cjs)
  # Tests that need jsdom run only after `npm ci`.
  [ -d node_modules/jsdom ] || tests=$(grep -L jsdom $tests)
  PARITY_OUT="$PWD/$out/calls" NODE_OPTIONS="--require $PWD/$here/record.cjs" \
    node --test --test-concurrency=3 $tests > "$out/tests.log"
  cat "$out"/calls/*.jsonl | sort -u > "$out/recorded-input.tmp"
  mv "$out/recorded-input.tmp" "$out/recorded-input.jsonl"
}

# Rust strings cannot hold half of a surrogate pair. check-page.sh asks those calls, too.
whole_text() { grep -viE '\\ud[89a-f]'; }

# recorded <evidence|review>: the recorded calls to the modules of one crate
recorded() {
  names=$(node -p "require('./$here/codec.cjs').$1.join('|')")
  grep -E "^\{\"module\":\"($names)\"" "$out/recorded-input.jsonl"
}

# compare <set> [module]: answer <set>-input.jsonl on both sides
compare() {
  node $here/oracle.cjs < "$out/$1-input.jsonl" > "$out/$1-oracle.jsonl" &
  oracle=$!
  target/release/examples/parity < "$out/$1-input.jsonl" > "$out/$1-rust.jsonl"
  wait $oracle
  node $here/answers.cjs "$out/$1-input.jsonl" "$out/$1-oracle.jsonl" > "$out/$1.jsonl"
  node $here/compare.cjs "$out/$1.jsonl" "$out/$1-rust.jsonl" ${2:-} > "$out/$1-report.txt"
}
