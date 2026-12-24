//! Records of verdicts, protected by checksums, and their return to a changed review.

use crate::clock::{Timestamp, is_iso_date};
use crate::decision::{DecisionInput, judge};
use crate::error::{Result, refuse};
use crate::json::{compare, digest};
use crate::loose::{self, Field};
use crate::report::{AttributionDraft, Row};
use crate::source::Catalog;
use crate::speech::{REPEATED_SPEECH_NOTE, repeats_speech};
use crate::verdict::{Judgment, RowStatus};
use journal_source::js::unique;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The version of the review rules that a receipt was made with.
pub(crate) const PROTOCOL: &str = "journal-review/1";

/// The refusal of a verdict on a row that was made with other sources.
pub const SOURCES_CHANGED: &str = "근거가 달라졌습니다. 현재 자료로 항목을 다시 열어 주세요.";

/// The part of a receipt that its checksum covers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptBody {
    pub protocol: String,
    pub row_id: String,
    /// The checksum of the article and the passage positions.
    pub article_binding: String,
    /// The checksum of the article, the catalogue and the passage positions.
    pub binding: String,
    /// The checksum of the cited sources.
    pub references: String,
    pub recorded_at: String,
    #[serde(flatten)]
    pub judgment: Judgment,
}

/// A recorded verdict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    #[serde(flatten)]
    pub body: ReceiptBody,
    pub checksum: String,
}

/// A receipt as a work file holds it, before any check.
#[derive(Clone, Debug)]
pub struct SavedReceipt {
    row_id: String,
    protocol: Field<String>,
    article_binding: Field<String>,
    binding: Field<String>,
    references: Field<String>,
    recorded_at: Field<String>,
    checksum: Field<String>,
    decision: DecisionInput,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ReceiptInput {
    row_id: Field<String>,
    protocol: Field<String>,
    article_binding: Field<String>,
    binding: Field<String>,
    references: Field<String>,
    recorded_at: Field<String>,
    checksum: Field<String>,
}

impl SavedReceipt {
    /// Read the receipts of a work file. Entries without a row are left out.
    pub fn read_all(receipts: &Value) -> Result<Vec<Self>> {
        let Some(receipts) = receipts.as_array() else {
            return refuse("기사 본문과 검토 기록의 형식을 확인하세요.");
        };
        Ok(receipts.iter().filter_map(Self::read).collect())
    }
    fn read(value: &Value) -> Option<Self> {
        let input: ReceiptInput = loose::read(value);
        let Field::Given(row_id) = input.row_id else { return None };
        Some(Self {
            row_id,
            protocol: input.protocol,
            article_binding: input.article_binding,
            binding: input.binding,
            references: input.references,
            recorded_at: input.recorded_at,
            checksum: input.checksum,
            decision: DecisionInput::read(value),
        })
    }
    pub fn row_id(&self) -> &str {
        &self.row_id
    }
}

impl Receipt {
    fn new(row: &Row, judgment: Judgment, recorded_at: String, catalog: &Catalog, binding: &str) -> Self {
        let mut linked = unique(judgment.source_ids.iter().chain(judgment.content_source_ids()));
        linked.sort_by(|a, b| compare(a, b));
        let body = ReceiptBody {
            protocol: PROTOCOL.into(),
            row_id: row.id.clone(),
            article_binding: row.article_binding.clone(),
            binding: binding.to_owned(),
            references: catalog.references(linked),
            recorded_at,
            judgment,
        };
        Self { checksum: digest(&body), body }
    }
}

/// Check a verdict and record it.
pub fn decide(row: &Row, decision: &DecisionInput, catalog: &Catalog, now: Timestamp) -> Result<Receipt> {
    if catalog.key() != row.source_key {
        return refuse(SOURCES_CHANGED);
    }
    let judgment = judge(&row.text, &row.allowed_statuses, decision, catalog)?;
    if repeats_speech(&judgment, catalog) {
        return refuse(REPEATED_SPEECH_NOTE);
    }
    Ok(Receipt::new(row, judgment, now.to_string(), catalog, &row.binding))
}

/// Return a recorded verdict to its row, as a verdict or as a draft.
pub(crate) fn restore(row: &mut Row, candidates: &[&SavedReceipt], catalog: &Catalog) {
    let [saved] = candidates else {
        if !candidates.is_empty() {
            row.review_note = "같은 구간의 판단 기록이 여러 개입니다. 다시 확인하세요.".into();
        }
        return;
    };
    if saved.protocol.text() != PROTOCOL || saved.article_binding.get() != Some(&row.article_binding) {
        row.review_note = "이전 검토 뒤 기사 또는 근거 자료가 달라졌습니다.".into();
        return;
    }
    let Some(receipt) = verified_receipt(row, saved, catalog) else {
        row.review_note = "기록의 문구·근거·판단을 대조할 수 없습니다. 다시 확인하세요.".into();
        return;
    };
    let same_catalog = saved.binding.get() == Some(&row.binding);
    let judgment = &receipt.body.judgment;
    if repeats_speech(judgment, catalog) {
        // The historical decision passed its integrity checks. Only its attribution inputs are reusable.
        row.review_note =
            format!("원발언 자료와 귀속 판단 이유만 초안으로 불러왔습니다. {REPEATED_SPEECH_NOTE}");
        if !same_catalog {
            row.review_note += " 자료 목록도 달라졌습니다. 추가·변경된 자료를 확인하세요.";
        }
        row.attribution_draft = Some(AttributionDraft {
            status: judgment.status(),
            source_ids: judgment.source_ids.clone(),
            reason: judgment.reason.clone(),
        });
    } else if !same_catalog {
        row.review_note = "이전 판단을 초안으로 불러왔습니다. 원문과 인용한 자료는 같지만 자료 목록이 달라졌습니다. 추가 근거나 반증을 확인한 뒤 다시 기록하세요.".into();
        row.prior_decision = Some(receipt);
    } else {
        row.status = RowStatus::Decided(judgment.status());
        row.receipt = Some(receipt);
    }
}

/// The receipt, when repeating its check against the current sources gives the same record.
fn verified_receipt(row: &Row, saved: &SavedReceipt, catalog: &Catalog) -> Option<Receipt> {
    let recorded_at = saved.recorded_at.get().filter(|time| is_iso_date(time))?.clone();
    let binding = match &saved.binding {
        Field::Absent => &row.binding,
        Field::Given(binding) => binding,
        Field::Null | Field::Malformed(_) => return None,
    };
    let judgment = judge(&row.text, &row.allowed_statuses, &saved.decision, catalog).ok()?;
    let receipt = Receipt::new(row, judgment, recorded_at, catalog, binding);
    let same = saved.references.get() == Some(&receipt.body.references)
        && saved.checksum.get() == Some(&receipt.checksum);
    same.then_some(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::prepare;
    use crate::verdict::Status;
    use serde_json::json;

    const ARTICLE: &str = "참여자는 50명이다.";

    fn sources(excerpt: &str) -> Catalog {
        let source = json!({"id": "a", "url": "https://a.example/", "locator": "1쪽", "version": "확정", "excerpt": excerpt});
        Catalog::read(&json!([source])).unwrap_or_else(|error| panic!("{error}"))
    }

    fn recorded(catalog: &Catalog) -> Value {
        let row = &prepare(ARTICLE, catalog, &[]).rows[0];
        let input = json!({"status": "fact", "sourceIds": ["a"], "reason": "대조했다", "acknowledged": true});
        let receipt = decide(row, &DecisionInput::read(&input), catalog, Timestamp(1_767_323_045_006));
        json!(receipt.unwrap_or_else(|error| panic!("{error}")))
    }

    fn reopened(article: &str, catalog: &Catalog, receipt: Value) -> Row {
        let saved = SavedReceipt::read_all(&json!([receipt])).unwrap_or_else(|error| panic!("{error}"));
        prepare(article, catalog, &saved).rows.remove(0)
    }

    #[test]
    fn a_receipt_returns_to_the_same_review() {
        let catalog = sources("참여자 50명");
        let receipt = recorded(&catalog);
        assert_eq!(receipt["recordedAt"], "2026-01-02T03:04:05.006Z");
        let row = reopened(ARTICLE, &catalog, receipt.clone());
        assert_eq!((row.status, row.needs_review), (RowStatus::Decided(Status::Fact), false));
        assert_eq!(json!(row.receipt), receipt);
    }

    #[test]
    fn a_changed_field_makes_a_receipt_unusable() {
        let catalog = sources("참여자 50명");
        for (field, value) in
            [("reason", "다르다"), ("checksum", "0"), ("recordedAt", "어제"), ("references", "0")]
        {
            let mut receipt = recorded(&catalog);
            receipt[field] = json!(value);
            let row = reopened(ARTICLE, &catalog, receipt);
            assert_eq!(row.status, RowStatus::Pending, "{field}");
            assert!(row.review_note.contains("대조할 수 없습니다"));
        }
    }

    #[test]
    fn a_changed_article_or_source_returns_no_verdict() {
        let receipt = recorded(&sources("참여자 50명"));
        let row = reopened("참여자는 60명이다.", &sources("참여자 50명"), receipt.clone());
        assert_eq!((row.status, row.prior_decision), (RowStatus::Pending, None));
        let row = reopened(ARTICLE, &sources("참여자 60명"), receipt);
        assert_eq!((row.status, row.prior_decision), (RowStatus::Pending, None));
    }

    #[test]
    fn a_new_source_turns_the_verdict_into_a_draft() {
        let first = json!({"id": "a", "url": "https://a.example/", "locator": "1쪽", "version": "확정", "excerpt": "참여자 50명"});
        let second = json!({"id": "b", "url": "https://b.example/", "locator": "1쪽", "version": "확정", "excerpt": "참여자 60명"});
        let catalog = |sources| Catalog::read(&sources).unwrap_or_else(|error| panic!("{error}"));
        let receipt = recorded(&catalog(json!([first])));
        let row = reopened(ARTICLE, &catalog(json!([first, second])), receipt.clone());
        assert_eq!((row.status, json!(row.prior_decision)), (RowStatus::Pending, receipt));
    }
}
