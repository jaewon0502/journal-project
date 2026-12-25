//! Readers for printed source documents: fiscal and yearly tables, reporting
//! periods, trend rows, transcripts and plain passages. They locate passages
//! for an editor to compare. They never decide whether an article is right.
//!
//! Each reader is a port of `tools/rust_parity/reference/evidence-<name>.js` and
//! must give the same answers. `tools/rust_parity/check.sh` compares the two.
//!
//! `search` is the entry point: it tries the readers of one kind of source and
//! falls back to `finder`, which ranks passages by shared words.

pub mod columns;
pub mod digest;
pub mod finder;
pub mod fiscal;
pub mod fiscal_table;
pub mod js;
pub mod names;
pub mod period;
pub mod search;
pub mod source;
pub mod study;
pub mod transcript;
pub mod trend;
