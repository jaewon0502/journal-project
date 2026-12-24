//! Open edits of verdicts.

use crate::loose::{Field, is_truthy};
use crate::verdict::{Content, ContentStatus, Judgment, RowStatus, Status, Verdict};
use journal_source::js::compare;
use serde::Deserialize;
use serde_json::Value;

/// An open edit of a verdict. Absent fields read as empty.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DecisionDraft {
    pub status: Field<String>,
    pub reason: Field<String>,
    pub source_ids: Field<Vec<String>>,
    pub fact_span: Field<String>,
    pub opinion_span: Field<String>,
    pub content_status: Field<String>,
    pub content_reason: Field<String>,
    pub content_source_ids: Field<Vec<String>>,
    pub correction: Field<String>,
    /// The editor changed the article after opening the edit.
    pub after_edit: Value,
}

impl DecisionDraft {
    /// Whether a work file may hold this draft.
    pub(super) fn is_valid(&self) -> bool {
        let known = |status: &str| {
            // No passage offers `no-claim` yet.
            let read = serde_json::from_value::<RowStatus>(status.into());
            status.is_empty() || read.is_ok_and(|status| status != RowStatus::Decided(Status::NoClaim))
        };
        let known_content = |status: &str| serde_json::from_value::<ContentStatus>(status.into()).is_ok();
        self.status.get().is_some_and(|status| known(status))
            && self.reason.get().is_some()
            && self.source_ids.get().is_some()
            && self.fact_span.get().is_some()
            && self.opinion_span.get().is_some()
            && (self.content_status.is_nullish() || known_content(self.content_status.text()))
            && !self.content_source_ids.is_malformed()
            && !self.content_reason.is_malformed()
            && !self.correction.is_malformed()
    }
}

/// The parts of a verdict that an editor writes, for comparison.
#[derive(Default, PartialEq)]
struct DecisionKey<'a> {
    status: String,
    reason: &'a str,
    source_ids: Vec<&'a str>,
    /// The fields that apply to the status.
    details: Vec<&'a str>,
    content_source_ids: Vec<&'a str>,
}

fn sorted(ids: &[String]) -> Vec<&str> {
    let mut ids: Vec<_> = ids.iter().map(String::as_str).collect();
    ids.sort_by(|a, b| compare(a, b));
    ids
}

fn draft_key(draft: &DecisionDraft) -> DecisionKey<'_> {
    let status = draft.status.text();
    let content_status = match draft.content_status.text() {
        "" => "unverified",
        status => status,
    };
    let details = match status {
        "partial" => vec![draft.fact_span.text()],
        "mixed" => vec![draft.fact_span.text(), draft.opinion_span.text()],
        "contradicted" => vec![draft.correction.text()],
        "attribution" => vec![content_status, draft.content_reason.text()],
        _ => vec![],
    };
    let content_source_ids = draft.content_source_ids.get().filter(|_| status == "attribution");
    DecisionKey {
        status: status.to_owned(),
        reason: draft.reason.text(),
        source_ids: draft.source_ids.get().map(|ids| sorted(ids)).unwrap_or_default(),
        details,
        content_source_ids: content_source_ids.map(|ids| sorted(ids)).unwrap_or_default(),
    }
}

fn receipt_key(judgment: &Judgment) -> DecisionKey<'_> {
    let status = serde_json::to_value(judgment.status()).ok();
    let mut key = DecisionKey {
        status: status.as_ref().and_then(Value::as_str).unwrap_or_default().to_owned(),
        reason: &judgment.reason,
        source_ids: sorted(&judgment.source_ids),
        content_source_ids: sorted(judgment.content_source_ids()),
        ..DecisionKey::default()
    };
    match &judgment.verdict {
        Verdict::Partial { fact_span, .. } => key.details = vec![fact_span],
        Verdict::Mixed { fact_span, opinion_span, .. } => key.details = vec![fact_span, opinion_span],
        Verdict::Contradicted { correction } => key.details = vec![correction.as_deref().unwrap_or_default()],
        Verdict::Attribution(content) => {
            key.details = match content {
                Content::Unverified => vec!["unverified", ""],
                Content::Opinion { reason } => vec!["opinion", reason],
                Content::Supported { reason, .. } => vec!["supported", reason],
                Content::Contradicted { reason, .. } => vec!["contradicted", reason],
            };
        }
        Verdict::Fact { .. } | Verdict::Opinion | Verdict::Held | Verdict::NoClaim => {}
    }
    key
}

/// Whether an open edit differs from an earlier one, or from a receipt of a work
/// file, which nobody checked.
pub fn draft_changes_saved(draft: &DecisionDraft, previous: &DecisionDraft) -> bool {
    is_truthy(&draft.after_edit) || draft_key(draft) != draft_key(previous)
}

/// Whether an open edit differs from the recorded verdict.
pub fn draft_changes_record(draft: &DecisionDraft, previous: Option<&Judgment>) -> bool {
    is_truthy(&draft.after_edit) || draft_key(draft) != previous.map(receipt_key).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn draft(fields: Value) -> DecisionDraft {
        crate::loose::read(&fields)
    }

    #[test]
    fn an_edit_that_restores_the_verdict_changes_nothing() {
        let recorded = Judgment {
            verdict: Verdict::Partial { fact_span: "가".into(), remaining_spans: vec!["나".into()] },
            source_ids: vec!["a".into(), "b".into()],
            reason: "대조했다".into(),
        };
        let same =
            json!({"status": "partial", "reason": "대조했다", "sourceIds": ["b", "a"], "factSpan": "가"});
        assert!(!draft_changes_record(&draft(same.clone()), Some(&recorded)));
        assert!(draft_changes_record(&draft(same), None));
        let other = json!({"status": "partial", "reason": "대조했다", "sourceIds": ["a"], "factSpan": "가"});
        assert!(draft_changes_record(&draft(other), Some(&recorded)));
    }

    #[test]
    fn an_empty_edit_changes_nothing_until_the_article_changes() {
        assert!(!draft_changes_record(&draft(json!({})), None));
        assert!(draft_changes_record(&draft(json!({"afterEdit": true})), None));
    }

    #[test]
    fn a_draft_needs_all_text_fields() {
        let valid = json!({"status": "", "reason": "", "sourceIds": [], "factSpan": "", "opinionSpan": ""});
        assert!(draft(valid.clone()).is_valid());
        for (key, value) in [
            ("status", json!("unknown")),
            ("status", json!("no-claim")),
            ("sourceIds", json!([1])),
            ("contentStatus", json!("")),
        ] {
            let mut changed = valid.clone();
            changed[key] = value;
            assert!(!draft(changed).is_valid(), "{key}");
        }
    }
}
