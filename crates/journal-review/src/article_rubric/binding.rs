//! Ties ratings to the verdicts that an editor saw when rating.

use super::VERSION;
use crate::json::stringify;
use crate::loose::Field;
use crate::receipt::Receipt;
use crate::report::{Report, Row};
use crate::verdict::{Judgment, RowStatus};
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

/// What a binding covers of a row.
struct Seen<'a> {
    row: &'a Row,
    status: RowStatus,
    receipt: Option<&'a Receipt>,
    /// The verdict that an open edit hides.
    draft_record: Option<&'a Receipt>,
}

impl<'a> Seen<'a> {
    fn now(row: &'a Row) -> Self {
        let draft_record = row.draft_record.as_ref().and_then(Option::as_ref);
        Self { row, status: row.status, receipt: row.receipt.as_ref(), draft_record }
    }
    /// The row as earlier versions showed it: a verdict with another source list was only a draft.
    fn earlier(row: &'a Row) -> Self {
        let now = Self::now(row);
        let is_marked = now.record().is_some_and(|receipt| receipt.body.binding != row.binding);
        if row.sources_changed || is_marked {
            Self { row, status: RowStatus::Pending, receipt: None, draft_record: None }
        } else {
            now
        }
    }
    fn record(&self) -> Option<&'a Receipt> {
        self.receipt.or(self.draft_record)
    }
    /// A draft only counts while it hides a recorded decision.
    fn is_hidden(&self) -> bool {
        self.row.draft_pending == Some(true) && self.record().is_some()
    }
}

fn content_binding(rows: &[Seen]) -> String {
    let rows: Vec<_> = rows
        .iter()
        .map(|seen| {
            let record = seen.record().map(RecordedJudgment::from);
            (&seen.row.id, &seen.row.binding, seen.status, record, seen.is_hidden())
        })
        .collect();
    stringify(&(VERSION, rows))
}

/// Work files written before the content binding used receipt checksums. Such a binding
/// still identifies the same decisions when it matches the current report exactly.
fn checksum_binding(rows: &[Seen]) -> String {
    let rows: Vec<_> = rows
        .iter()
        .map(|seen| {
            let checksum = seen.receipt.map(|receipt| &receipt.checksum);
            (&seen.row.id, &seen.row.binding, seen.status, checksum, seen.row.draft_pending == Some(true))
        })
        .collect();
    stringify(&(VERSION, rows))
}

/// The text that ties ratings to the verdicts of a report.
///
/// A row binding already covers the complete article and the versioned source
/// catalogue. Bind to the content of each decision, not to its timestamp or checksum:
/// re-recording the same judgment, or typing on a row that was never recorded, changes
/// no verdict.
pub fn bind(report: &Report) -> String {
    content_binding(&report.rows.iter().map(Seen::now).collect::<Vec<_>>())
}

/// Whether ratings with this binding still apply to the report, also when an earlier version
/// bound them while a new source had opened a row again.
pub fn matches(binding: &str, report: &Report) -> bool {
    [Seen::now, Seen::earlier].into_iter().any(|seen| {
        let rows: Vec<_> = report.rows.iter().map(seen).collect();
        binding == content_binding(&rows)
            || (rows.iter().all(|row| row.draft_record.is_none()) && binding == checksum_binding(&rows))
    })
}

/// Whether two reports hold the same verdicts on the same article. Their source lists may differ.
pub(super) fn same_verdicts(a: &Report, b: &Report) -> bool {
    let same = |(a, b): (&Row, &Row)| {
        let (a, b) = (Seen::now(a), Seen::now(b));
        let same_record = match (a.record(), b.record()) {
            (Some(a), Some(b)) => a.same_record(b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_record && a.status == b.status && a.is_hidden() == b.is_hidden()
    };
    bind_core(a) == bind_core(b) && a.rows.iter().zip(&b.rows).all(same)
}

pub(super) fn matches_field(binding: &Field<String>, report: &Report) -> bool {
    binding.get().is_some_and(|binding| matches(binding, report))
}

/// The text that ties the choice of core rows to the article alone.
pub(super) fn bind_core(report: &Report) -> String {
    let rows: Vec<_> = report.rows.iter().map(|row| (&row.id, &row.article_binding)).collect();
    stringify(&(VERSION, rows))
}
