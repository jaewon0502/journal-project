//! Answer JSONL calls from stdin, for comparison with the JavaScript modules.
//! See `tools/rust_parity/check.sh`.

use serde_json::{Value, json};
use std::io::{BufRead, Write};

mod columns;
mod fiscal;
mod fiscal_table;
mod period;
mod transcript;
mod trend;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for line in std::io::stdin().lock().lines() {
        let call: Value = serde_json::from_str(&line?)?;
        let name = call["fn"].as_str().unwrap_or_default();
        let args = call["args"].as_array().map_or(&[][..], Vec::as_slice);
        let answer = match call["module"].as_str().unwrap_or_default() {
            "columns" => columns::call(name, args),
            "fiscal" => fiscal::call(name, args),
            "fiscal-table" => fiscal_table::call(name, args),
            "period" => period::call(name, args),
            "transcript" => transcript::call(name, args),
            "trend" => trend::call(name, args),
            _ => None,
        };
        let answer = answer.map_or(json!({"unported": true}), |result| json!({"result": result}));
        writeln!(out, "{answer}")?;
    }
    Ok(())
}
