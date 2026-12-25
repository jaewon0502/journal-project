//! Keeps an editor's review of an article: passages, evidence, verdicts,
//! ratings and work files. It checks what the editor records. It never decides
//! whether an article is right.
//!
//! `field_citation`, `workspace_snapshot`, `article_rubric` and `revision_draft`
//! are ports of the files with those names in `tools/rust_parity/reference`. The
//! other public modules are a port of `factcheck-engine.js` there. All must give the
//! same answers and the same checksums. `tools/rust_parity/check-review.sh` compares them.
//! `numbers`, `reading`, `study` and `other_speakers` are new and have no original.

pub mod address;
pub mod article_rubric;
pub mod clock;
pub mod decision;
pub mod error;
pub mod field_citation;
pub mod filing;
mod json;
mod loose;
pub mod numbers;
mod period;
mod phase;
pub mod reading;
pub mod receipt;
pub mod report;
pub mod revision_draft;
mod segments;
pub mod source;
mod spans;
mod speech;
pub mod study;
mod suggest;
mod terms;
mod triage;
pub mod verdict;
mod wording;
pub mod workspace_snapshot;

pub use json::{digest_value, with_halves};
pub use loose::Field;
pub use speech::{OtherSpeaker, other_speakers};
pub use suggest::SourceMatch;
