# Shared by check.sh, check-review.sh and check-page.sh, which run from the repository root.
here=tools/rust_parity
out=${PARITY_DIR:-target/parity}
mkdir -p "$out"
out=$(cd "$out" && pwd)
# Calls are recorded from the tests and pages of this commit. The JavaScript originals pass
# those tests. They cannot pass a test that a later commit adds or reverses.
base=${PARITY_BASE:-e1238897a786f471371a4e9cfa26343e435716f3}

fail() { echo "$*" >&2; exit 1; }

# The program that answers calls with the dispatch of crates/journal-wasm.
build() { cargo build -q --release -j "${CARGO_BUILD_JOBS:-3}" -p journal-wasm --example parity; }

# The checksum of the recorded calls.
whole() { git hash-object --stdin < "$out/recorded-input.jsonl"; }

# Record the calls that the tests of the base commit make to the ported modules.
# A recording is used again while the commit, the recorder, the originals and the recorded
# calls themselves stay the same. So a run that was stopped or a file that was cut is noticed.
record() {
  [ -d node_modules/jsdom ] || fail 'Run npm ci first. The tests of the pages need jsdom.'
  commit=$(git rev-parse --verify "$base^{commit}") || fail "PARITY_BASE: this repository has no commit $base"
  key="$commit $(cat $here/record.cjs $here/codec.cjs $here/reference/*.js | git hash-object --stdin)"
  if [ -s "$out/recorded-input.jsonl" ] && [ "$(cat "$out/recorded-key.txt" 2> /dev/null)" = "$key $(whole)" ]; then return 0; fi
  echo "recording the tests of $commit"
  rm -f "$out/recorded-key.txt" "$out/recorded-input.jsonl"
  tree="$out/base"
  rm -rf "$tree" "$out/calls"
  mkdir -p "$tree" "$out/calls"
  git archive "$commit" | tar -x -C "$tree"
  mkdir -p "$tree/$here"
  cp -R $here/record.cjs $here/codec.cjs $here/reference "$tree/$here"
  ln -s "$PWD/node_modules" "$tree/node_modules"
  tests=$(cd "$tree" && grep -lE 'evidence-|factcheck|workspace-snapshot|article-rubric|revision-draft|field-citation' tools/test_*.cjs)
  (cd "$tree" && PARITY_OUT="$out/calls" NODE_OPTIONS="--require \"$tree/$here/record.cjs\"" \
    node --test --test-concurrency=3 $tests) > "$out/tests.log" || fail "The recorded tests failed. See $out/tests.log"
  # Other locales take different Korean lines for the same line.
  cat "$out"/calls/*.jsonl | LC_ALL=C sort -u > "$out/recorded-input.tmp"
  mv "$out/recorded-input.tmp" "$out/recorded-input.jsonl"
  echo "$key $(whole)" > "$out/recorded-key.txt"
  rm -rf "$tree" "$out/calls"
}

# recorded <evidence|review>: the recorded calls to the modules of one crate
recorded() {
  names=$(node -p "require('./$here/codec.cjs').$1.join('|')")
  grep -E "^\{\"module\":\"($names)\"" "$out/recorded-input.jsonl" || fail "no recorded calls to the $1 modules"
}

# keep <set> <command>: write the calls that the command prints to <set>-input.jsonl. A Rust
# string cannot hold half of a surrogate pair, so those calls go to <set>-halves.jsonl, which
# check-page.sh asks. The files appear only when the command has finished without an error.
keep() {
  rm -f "$out/$1-input.jsonl" "$out/$1-halves.jsonl"
  "${@:2}" > "$out/$1.tmp"
  grep -iE '\\ud[89a-f]' "$out/$1.tmp" > "$out/$1-halves.tmp" || [ $? = 1 ]
  grep -viE '\\ud[89a-f]' "$out/$1.tmp" > "$out/$1-input.tmp" || fail "the set $1 has no calls"
  mv "$out/$1-halves.tmp" "$out/$1-halves.jsonl"
  mv "$out/$1-input.tmp" "$out/$1-input.jsonl"
  rm "$out/$1.tmp"
}

# compare <set> [module]: answer <set>-input.jsonl on both sides and print the differences.
# The answers of a set stay only when it fails.
compare() {
  echo "== $1"
  rm -f "$out/$1-paths.tsv"
  # Random changes also make values that the Rust types cannot hold.
  if [ "$1" = changed ]; then export UNTYPED_OK=1; else unset UNTYPED_OK; fi
  node $here/oracle.cjs < "$out/$1-input.jsonl" > "$out/$1-oracle.jsonl" &
  oracle=$!
  target/release/examples/parity < "$out/$1-input.jsonl" > "$out/$1-rust.jsonl" || { echo 'Rust stopped early' >&2; wait; return 1; }
  wait $oracle || { echo 'the originals stopped early' >&2; return 1; }
  node $here/answers.cjs "$out/$1-input.jsonl" "$out/$1-oracle.jsonl" > "$out/$1.jsonl" || return 1
  PATHS="$out/$1-paths.tsv" node $here/compare.cjs "$out/$1.jsonl" "$out/$1-rust.jsonl" ${2:-} || return 1
  rm "$out/$1.jsonl" "$out/$1-oracle.jsonl" "$out/$1-rust.jsonl"
}
