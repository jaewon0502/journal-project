//! The page's entry to the Rust modules: a module, a function and JSON arguments
//! in, JSON out. README.md says how to add a module.
//!
//! JSON has no `undefined`, `Set`, `Map` or function. Answers write them as
//! `{"$undefined": true}`, `{"$set": […]}`, `{"$map": [[key, value], …]}` and
//! `{"$function": true}`. A name that ends in `()` calls the function that the
//! plain name returned.

use journal_review::error::Error;
use journal_review::with_halves;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wasm_bindgen::prelude::wasm_bindgen;

mod article_rubric;
mod columns;
mod factcheck_engine;
mod field_citation;
mod finder;
mod fiscal;
mod fiscal_table;
mod period;
mod revision_draft;
mod search;
mod transcript;
mod trend;
mod workspace_snapshot;

/// Why a call to a review module has no result.
enum Failure {
    /// The original throws this message, too.
    Refused(Error),
    /// The Rust types cannot hold these arguments.
    Untyped(String),
    /// There is no such function.
    Unported,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Refused(error)
    }
}

type Answer = Result<Value, Failure>;

fn value(result: impl Serialize) -> Answer {
    serde_json::to_value(result).map_err(|error| Failure::Untyped(error.to_string()))
}

/// The arguments of a call to a review module.
struct Args<'a>(&'a [Value]);

impl<'a> Args<'a> {
    /// `None` when the call left the argument out.
    fn get(&self, i: usize) -> Option<&'a Value> {
        self.0.get(i).filter(|value| value.get("$undefined").is_none())
    }
    /// The argument, or `null`.
    fn value(&self, i: usize) -> &'a Value {
        self.get(i).unwrap_or(&Value::Null)
    }
    fn typed<T: DeserializeOwned>(&self, i: usize) -> Result<T, Failure> {
        T::deserialize(self.value(i)).map_err(|error| Failure::Untyped(format!("argument {i}: {error}")))
    }
}

/// Answer one call as `{"result": …}`, or as `{"throws": message}` when the original
/// throws that message. Two answers are a `TypeError` on the page: `{"unported": true}`,
/// for an unknown function and for arguments that make JavaScript fail, and
/// `{"untyped": reason}`, for arguments of a review module that the Rust types cannot hold.
pub fn answer(module: &str, function: &str, args: &[Value]) -> Value {
    let found = |result: Option<Value>| result.ok_or(Failure::Unported);
    let answer = match module {
        "article-rubric" => article_rubric::call(function, Args(args)),
        "columns" => found(columns::call(function, args)),
        "factcheck-engine" => factcheck_engine::call(function, Args(args)),
        "field-citation" => field_citation::call(function, Args(args)),
        "finder" => found(finder::call(function, args)),
        "fiscal" => found(fiscal::call(function, args)),
        "fiscal-table" => found(fiscal_table::call(function, args)),
        "period" => found(period::call(function, args)),
        "revision-draft" => revision_draft::call(function, Args(args)),
        "search" => found(search::call(function, args)),
        "transcript" => found(transcript::call(function, args)),
        "trend" => found(trend::call(function, args)),
        "workspace-snapshot" => workspace_snapshot::call(function, Args(args)),
        _ => Err(Failure::Unported),
    };
    match answer {
        Ok(result) => json!({"result": result}),
        Err(Failure::Refused(error)) => json!({"throws": error.to_string()}),
        Err(Failure::Untyped(reason)) => json!({"untyped": reason}),
        Err(Failure::Unported) => json!({"unported": true}),
    }
}

/// `answer` for the page. `args` is a JSON array. `halves` is a JSON array of
/// `[character, half]`: the characters that stand in for halves of surrogate pairs.
#[wasm_bindgen]
pub fn call(module: &str, function: &str, args: &str, halves: &str) -> String {
    let args: serde_json::Result<Vec<Value>> = serde_json::from_str(args);
    let halves: serde_json::Result<Vec<(char, u16)>> = serde_json::from_str(halves);
    match (args, halves) {
        (Ok(args), Ok(halves)) => with_halves(&halves, || answer(module, function, &args)),
        (Err(error), _) | (_, Err(error)) => json!({"throws": error.to_string()}),
    }
    .to_string()
}
