//! Ties ratings to the verdicts that an editor saw when rating.

use super::VERSION;
use crate::json::stringify;
use crate::loose::Field;
use crate::receipt::Receipt;
use crate::report::{Report, Row};
use crate::verdict::Judgment;
use serde::Serialize;

/// A receipt without its time and checksum.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecordedJudgment<'a> {
    protocol: &'a str,
    row_id: &'a str,
    article_binding: &'a str,
    binding: &'a str,
    references: &'a str,
    #[serde(flatten)]
    judgment: &'a Judgment,
}

impl<'a> From<&'a Receipt> for RecordedJudgment<'a> {
    fn from(Receipt { body, .. }: &'a Receipt) -> Self {
        Self {
            protocol: &body.protocol,
            row_id: &body.row_id,
            article_binding: &body.article_binding,
            binding: &body.binding,
            references: &body.references,
            judgment: &body.judgment,
        }
    }
}

fn draft_record(row: &Row) -> Option<&Receipt> {
    row.draft_record.as_ref().and_then(Option::as_ref)
}

/// The text that ties ratings to the verdicts of a report.
///
/// A row binding already covers the complete article and the versioned source
/// catalogue. Bind to the content of each decision, not to its timestamp or checksum:
/// re-recording the same judgment, or typing on a row that was never recorded, changes
/// no verdict. A draft only counts while it hides a recorded decision.
pub fn bind(report: &Report) -> String {
    let rows: Vec<_> = report
        .rows
        .iter()
        .map(|row| {
            let record = row.receipt.as_ref().or(draft_record(row));
            let hidden = row.draft_pending == Some(true) && record.is_some();
            (&row.id, &row.binding, row.status, record.map(RecordedJudgment::from), hidden)
        })
        .collect();
    stringify(&(VERSION, rows))
}

/// Work files written before the content binding used receipt checksums. Such a binding
/// still identifies the same decisions when it matches the current report exactly.
fn legacy_bind(report: &Report) -> String {
    let rows: Vec<_> = report
        .rows
        .iter()
        .map(|row| {
            let checksum = row.receipt.as_ref().map(|receipt| &receipt.checksum);
            (&row.id, &row.binding, row.status, checksum, row.draft_pending == Some(true))
        })
        .collect();
    stringify(&(VERSION, rows))
}

/// Whether ratings with this binding still apply to the report.
pub fn matches(binding: &str, report: &Report) -> bool {
    binding == bind(report)
        || (!report.rows.iter().any(|row| draft_record(row).is_some()) && binding == legacy_bind(report))
}

pub(super) fn matches_field(binding: &Field<String>, report: &Report) -> bool {
    binding.get().is_some_and(|binding| matches(binding, report))
}

/// The text that ties the choice of core rows to the article alone.
pub(super) fn bind_core(report: &Report) -> String {
    let rows: Vec<_> = report.rows.iter().map(|row| (&row.id, &row.article_binding)).collect();
    stringify(&(VERSION, rows))
}
