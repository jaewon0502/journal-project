//! Readers for printed source documents: fiscal and yearly tables, reporting
//! periods, trend rows and transcripts. They locate passages for an editor to
//! compare. They never decide whether an article is right.
//!
//! Each module is a port of `docs/reader/evidence-<name>.js` and must give the
//! same answers. `tools/rust_parity/check.sh` compares the two.

pub mod columns;
pub mod fiscal;
pub mod fiscal_table;
pub mod js;
pub mod period;
pub mod source;
pub mod transcript;
pub mod trend;
