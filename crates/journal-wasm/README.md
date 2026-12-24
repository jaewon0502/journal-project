# journal-wasm

The page's only entry to the Rust modules: the source readers of `journal-source`
and the review engine of `journal-review`. `call(module, function, args, halves)`
takes a module name, a function name and a JSON array, and returns JSON. `halves`
is described below.

- `src/lib.rs` holds the entry. Each module has one dispatch file beside it. The
  parity check (`examples/parity/`) uses the same dispatch.
- `core.js` is the page side: start, calls, special values, Korean notices.
- `cargo xtask core` builds `docs/reader/journal-core.js`, one classic script with the
  WebAssembly inside, and `docs/reader/third-party-licenses.txt`, the licences of the packages
  and of the standard library in it. Commit both. `cargo xtask core --check` fails when one of
  them is out of date.

## Add a module

1. Write `src/<module>.rs`. A source reader has
   `pub fn call(name: &str, args: &[Value]) -> Option<Value>` and returns `None` for an
   unknown function and for arguments that make JavaScript throw a `TypeError`. A module
   that refuses input with a message has `pub fn call(name: &str, args: Args) -> Answer`.
   Add the module to `answer` in `src/lib.rs`.
2. Copy the original to `tools/rust_parity/reference/`. Replace `docs/reader/<file>.js`
   with a wrapper that has the same exports; `docs/reader/evidence-trend.js` is the
   shortest example.
3. Load `journal-core.js` before the wrapper in each page that uses it.
4. Add the name to `evidence` or `review` in `tools/rust_parity/codec.cjs`, and calls that
   the tests do not make to `extra-calls.jsonl` or `edge-calls.cjs`.
5. Run `cargo xtask core`, then `check.sh`, `check-review.sh` and `check-page.sh` in
   `tools/rust_parity`, then `npm test`. Use the cargo of rustup: a Homebrew cargo ignores
   `rust-toolchain.toml` and has no WebAssembly target. `rustup run 1.100.1 cargo xtask core`
   and `rustup run 1.100.1 tools/rust_parity/check.sh` work from any shell.

## Compare with the originals

The checks ask Rust and the JavaScript originals the same calls.

- The originals are frozen in `tools/rust_parity/reference/`. They cannot pass a test that
  later work adds or reverses. So `record` in `common.sh` unpacks one fixed commit with
  `git archive` into `PARITY_DIR` (`target/parity`), runs the tests and pages of that commit
  on the originals, keeps the calls and deletes the copy. `PARITY_BASE` names another commit.
  The default is e123889. The calls are recorded again when the commit, the recorder, an
  original or the recording itself changes.
- The recorded calls hold the time of the recording. So a seed gives the same variations and
  sessions only with the same recording. Keep `recorded-input.jsonl` and `recorded-key.txt`
  together with a seed that fails.
- An improvement changes answers on purpose. `tools/rust_parity/intended.json` lists where:
  `{"item": 3, "module": "factcheck-engine", "path": "result.rows.*.allowedStatuses.*",
  "reason": "…"}`. `intended.cjs` explains the paths. A call passes only when every place where
  it differs has an entry. With an empty list, every difference fails.
- An entry accepts any value in its place. Read the values in the `…-paths.tsv` file that each
  check names in its output: it lists every place of every call that differs, with both values.
  Two long strings are shown from the first to the last character that differs. `+340` is the
  number of equal characters left out before or after.
- New arguments and functions are not in the recording and not in the originals. They need
  tests of their own.
- `node --test tools/rust_parity/test_checks.cjs` plants faults and expects the checks to fail.

## Rules of the bridge

- `undefined`, `Set`, `Map` and functions are written as `{"$undefined": true}`,
  `{"$set": […]}`, `{"$map": [[key, value], …]}` and `{"$function": true}`. The page turns
  back the first three. A wrapper builds the functions; it calls a returned one with the
  name `<function>()` and the arguments `[first arguments], [second arguments]`.
- A function in the arguments cannot cross. `evidence-finder.js` runs `passageFilter` on
  each row itself and sends the texts of the rows that it accepts.
- `{"throws": message}` makes the page throw `Error(message)`, or a `TypeError` for
  `Invalid URL`, as the originals do. `{"unported": true}` and `{"untyped": reason}`
  make it throw a `TypeError`.
- Rust has no clock in the page. `factcheck-engine.js` sends the time to `decide` as a
  fourth argument.
- `JSON.stringify` writes `undefined`, `NaN` and functions in an argument list as `null`,
  and drops such keys from objects. A wrapper sends only the fields that Rust reads.
- A Rust string cannot hold half of a surrogate pair. `core.js` sends an unused private
  character in its place and lists the pairs in `halves`, so that checksums cover the
  original escape. One difference remains: a quote that starts or ends in the middle of
  an emoji is not found in the text. `bridge.cjs` counts these calls as `cut`. The page must
  then answer as the original does for a quote that is not in the text.
- Constants, such as `schema` of `workspace-snapshot.js`, are read when the page loads.
  A browser without WebAssembly stops there and shows the notice of `core.js`.
- Positions are UTF-16 offsets. Convert byte offsets with `journal_source::js::length`.
- One call costs about 1 µs, plus the time to copy its text. Move a loop over many rows
  into Rust instead of calling once for each row.
- Chrome compiles at most 8 MB on the main thread at once; `xtask` refuses more.
- Scripts in `experiments/` that hash one file of `docs/reader` now hash a wrapper. For a
  new run, also record `shasum -a 256 docs/reader/journal-core.js`.
- Replacing one `evidence-*.js` file, as `experiments/evidence-retrieval-pilot/README.md`
  does with `initial-period.cjs`, no longer changes the search. Use a checkout of commit
  aac6b3d or older for that.
- A panic stops the instance. The page shows a notice, the call throws, and the next call
  starts a new instance.
