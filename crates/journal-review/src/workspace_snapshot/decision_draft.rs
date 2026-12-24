//! Open edits of verdicts.

use crate::loose::{Field, is_truthy};
use crate::verdict::{Content, ContentStatus, Judgment, ReportedFact, RowStatus, Verdict};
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
    pub reported_fact_checked: Field<bool>,
    pub content_record_checked: Field<bool>,
    /// The editor changed the article after opening the edit.
    pub after_edit: Value,
}

impl DecisionDraft {
    /// Whether a work file may hold this draft.
    pub(super) fn is_valid(&self) -> bool {
        let known =
            |status: &str| status.is_empty() || serde_json::from_value::<RowStatus>(status.into()).is_ok();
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
            && !self.reported_fact_checked.is_malformed()
            && !self.content_record_checked.is_malformed()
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

/// The ticks that another source shows the reported fact and that it is a record, as a part of
/// the key. The second one has a meaning only beside the first.
fn checked_text(checked: bool, is_record: bool) -> &'static str {
    match (checked, is_record) {
        (true, true) => "checked record",
        (true, false) => "checked",
        (false, _) => "",
    }
}

fn reported_text(reported: Option<&ReportedFact>) -> &'static str {
    checked_text(reported.is_some(), reported.is_some_and(|reported| reported.record_checked))
}

fn draft_key(draft: &DecisionDraft) -> DecisionKey<'_> {
    let status = draft.status.text();
    let content_status = match draft.content_status.text() {
        "" => "unverified",
        status => status,
    };
    let is_checked = draft.reported_fact_checked == Field::Given(true);
    let checked = checked_text(is_checked, draft.content_record_checked == Field::Given(true));
    let details = match status {
        "fact" => vec![checked],
        "partial" => vec![draft.fact_span.text()],
        "mixed" => vec![draft.fact_span.text(), draft.opinion_span.text(), checked],
        "contradicted" => vec![draft.correction.text()],
        "attribution" => vec![content_status, draft.content_reason.text()],
        _ => vec![],
    };
    // Without the tick, a fact has no content source: such ids are left over from another verdict.
    let has_content = status == "attribution" || (matches!(status, "fact" | "mixed") && is_checked);
    let content_source_ids = draft.content_source_ids.get().filter(|_| has_content);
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
        Verdict::Fact { reported } => key.details = vec![reported_text(reported.as_ref())],
        Verdict::Mixed { fact_span, opinion_span, reported } => {
            key.details = vec![fact_span, opinion_span, reported_text(reported.as_ref())];
        }
        Verdict::Contradicted { correction } => key.details = vec![correction.as_deref().unwrap_or_default()],
        Verdict::Attribution(content) => {
            key.details = match content {
                Content::Unverified => vec!["unverified", ""],
                Content::Opinion { reason } => vec!["opinion", reason],
                Content::Supported { reason, .. } => vec!["supported", reason],
                Content::Contradicted { reason, .. } => vec!["contradicted", reason],
            };
        }
        Verdict::Opinion | Verdict::Held | Verdict::NoClaim => {}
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
    fn the_other_source_of_a_reported_fact_is_part_of_the_verdict() {
        let reported =
            || Some(ReportedFact { content_source_ids: vec!["table".into()], record_checked: false });
        let (fact_span, opinion_span) = ("가".to_owned(), "나".to_owned());
        for (status, verdict) in [
            ("fact", Verdict::Fact { reported: reported() }),
            ("mixed", Verdict::Mixed { fact_span, opinion_span, reported: reported() }),
        ] {
            let recorded =
                Judgment { verdict, source_ids: vec!["speech".into()], reason: "대조했다".into() };
            let mut edit = json!(recorded);
            assert_eq!(edit["status"], status);
            assert!(!draft_changes_record(&draft(edit.clone()), Some(&recorded)));
            for (field, value) in [
                ("contentSourceIds", json!([])),
                ("contentSourceIds", json!(["other"])),
                ("reportedFactChecked", json!(false)),
                ("contentRecordChecked", json!(true)),
            ] {
                let before = std::mem::replace(&mut edit[field], value);
                assert!(draft_changes_record(&draft(edit.clone()), Some(&recorded)), "{field}");
                edit[field] = before;
            }
        }
    }

    #[test]
    fn content_sources_left_from_another_verdict_do_not_change_a_plain_fact() {
        let verdict = Verdict::Fact { reported: None };
        let recorded = Judgment { verdict, source_ids: vec!["table".into()], reason: "대조했다".into() };
        let mut edit = json!(recorded);
        edit["contentSourceIds"] = json!(["speech"]);
        assert!(!draft_changes_record(&draft(edit), Some(&recorded)));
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
        let mut no_claim = valid.clone();
        no_claim["status"] = json!("no-claim");
        assert!(draft(no_claim).is_valid());
        for (key, value) in [
            ("status", json!("unknown")),
            ("reportedFactChecked", json!("true")),
            ("contentRecordChecked", json!(1)),
            ("sourceIds", json!([1])),
            ("contentStatus", json!("")),
        ] {
            let mut changed = valid.clone();
            changed[key] = value;
            assert!(!draft(changed).is_valid(), "{key}");
        }
    }
}
