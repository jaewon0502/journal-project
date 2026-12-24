//! Answer JSONL calls from stdin, for comparison with the JavaScript modules.
//! See `tools/rust_parity/check.sh` and `tools/rust_parity/check-review.sh`.

use serde_json::{Value, json};
use std::io::{BufRead, Write};

mod url;

/// The time of call number `line` in milliseconds, as in `clockAt` of `codec.cjs`.
fn clock_at(line: usize) -> i64 {
    1_767_323_045_006 + line as i64 * 86_399_001
}

fn answer(module: &str, function: &str, args: &[Value], line: usize) -> Value {
    match (module, function) {
        ("url", _) => url::answer(function, args),
        // The page adds the time to the arguments of the original.
        ("factcheck-engine", "decide") => {
            let mut args = args.to_vec();
            args.resize(3, json!({"$undefined": true}));
            args.push(clock_at(line).into());
            journal_wasm::answer(module, function, &args)
        }
        _ => journal_wasm::answer(module, function, args),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for (i, line) in std::io::stdin().lock().lines().enumerate() {
        let call: Value = serde_json::from_str(&line?)?;
        let text = |key: &str| call[key].as_str().unwrap_or_default();
        let args = call["args"].as_array().map_or(&[][..], Vec::as_slice);
        writeln!(out, "{}", answer(text("module"), text("fn"), args, i))?;
    }
    Ok(())
}
