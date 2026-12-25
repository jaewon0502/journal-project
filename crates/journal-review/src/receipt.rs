//! Records of verdicts, protected by checksums, and their return to a changed review.

use crate::clock::{Timestamp, is_iso_date};
use crate::decision::{
    DecisionInput, Refusal, RefusalKind, judge, require_independent, require_other_evidence,
};
use crate::error::{Result, refuse};
use crate::json::{compare, digest};
use crate::loose::{self, Field};
use crate::report::{AttributionDraft, Row};
use crate::source::Catalog;
use crate::speech::{REPEATED_SPEECH_NOTE, repeats_speech};
use crate::study::under_earlier_rules;
use crate::verdict::{Judgment, RowStatus, Status};
use journal_source::js::unique;
use journal_source::re;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The version of the review rules that a receipt was made with.
pub(crate) const PROTOCOL: &str = "journal-review/1";

/// The note of a verdict that holds although the source list changed.
const SOURCE_LIST_NOTE: &str = "자료가 추가되거나 바뀌었습니다. 이 판단에 영향을 주는지 다시 보세요.";

/// The note of a verdict that today's rules refuse.
const RULES_NOTE: &str =
    "판정 기준이 바뀌어 전에 고른 판단을 그대로 기록할 수 없습니다. 이전 판단을 확인하고 다시 기록하세요.";

/// What a note adds when the verdict comes back as a draft and the source list changed, too.
const LIST_CHANGED_TOO: &str = " 자료 목록도 달라졌습니다. 추가·변경된 자료를 확인하세요.";

/// The note of a verdict that a change of the source list has undone.
const LINKED_NOTE: &str = "자료가 추가되거나 바뀌면서 원발언과 내용 근거가 같은 문서임이 드러났습니다. 독립된 원자료로 다시 확인하세요.";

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
    /// The verdict exactly as the file holds it. `None` when no receipt can hold it.
    judgment: Option<Judgment>,
}

/// What a saved receipt is worth for a row today.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Repeating the check gives the same record. The source list may have changed:
    /// compare the bindings.
    Verified(Receipt),
    /// The receipt and its cited sources are unaltered, but today's rules refuse the verdict or
    /// derive other words from the passage. It can be a prior decision with a note of its own,
    /// and never the verdict of the row.
    RulesChanged(Receipt),
    /// The receipt is unaltered, but the source list changed and now shows that a source for
    /// the content is the speech record again.
    Linked,
    /// An altered receipt, changed sources, or a refusal that does not rest on the word rules.
    Invalid,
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
            judgment: Judgment::read_exact(value),
        })
    }
    /// The receipt with this judgment, when the saved checksums are those of the row,
    /// the judgment and its sources.
    fn receipt(&self, row: &Row, judgment: Judgment, catalog: &Catalog) -> Option<Receipt> {
        let recorded_at = self.recorded_at.get().filter(|time| is_iso_date(time))?.clone();
        let binding = match &self.binding {
            Field::Absent => &row.binding,
            // The binding of another list is still a SHA-256 checksum.
            Field::Given(binding) if binding == &row.binding || re!(r"^[\da-f]{64}$").test(binding) => {
                binding
            }
            Field::Given(_) => return None,
            Field::Null | Field::Malformed(_) => return None,
        };
        let receipt = Receipt::new(row, judgment, recorded_at, catalog, binding);
        let same = self.references.get() == Some(&receipt.body.references)
            && self.checksum.get() == Some(&receipt.checksum);
        same.then_some(receipt)
    }
    /// The receipt exactly as saved, when it was made for this row and its content sources are
    /// still independent of the speech. The source list may have changed.
    ///
    /// It does not ask whether the word rules still allow the verdict. It repeats the check of
    /// the sources, because `judge` stops at its first refusal. That a copy in a web archive is the
    /// page itself is a later rule, and the editor could not know it.
    fn intact(&self, row: &Row, catalog: &Catalog) -> Option<Receipt> {
        let same_row = self.row_id == row.id
            && self.protocol.text() == PROTOCOL
            && self.article_binding.get() == Some(&row.article_binding);
        let judgment = self.judgment.as_ref().filter(|_| same_row)?;
        let (content_ids, speech_ids) = (judgment.content_source_ids(), &judgment.source_ids);
        let is_attribution = judgment.status() == Status::Attribution;
        let check = if is_attribution { require_independent } else { require_other_evidence };
        under_earlier_rules(|| check(content_ids, speech_ids, catalog)).ok()?;
        self.receipt(row, judgment.clone(), catalog)
            .filter(|_| !repeats_speech(content_ids, speech_ids, catalog))
    }
    /// Whether the unaltered receipt was made with another source list.
    fn is_older_list(&self, row: &Row, catalog: &Catalog) -> bool {
        let receipt = self.judgment.clone().and_then(|judgment| self.receipt(row, judgment, catalog));
        receipt.is_some_and(|receipt| receipt.body.binding != row.binding)
    }
    /// Check the receipt again. The caller has compared the protocol and the article binding,
    /// and still asks a verified receipt whether its content sources only repeat the speech.
    pub fn standing(&self, row: &Row, catalog: &Catalog) -> Standing {
        let judgment = match judge(&row.text, &row.allowed_statuses, &self.decision, catalog) {
            Ok(judgment) => Some(judgment),
            Err(refusal) if refusal.kind == RefusalKind::WordRule => None,
            Err(refusal) if refusal.kind == RefusalKind::Independence => {
                return match self.intact(row, catalog) {
                    Some(receipt) => Standing::RulesChanged(receipt),
                    None if self.is_older_list(row, catalog) => Standing::Linked,
                    None => Standing::Invalid,
                };
            }
            Err(_) => return Standing::Invalid,
        };
        if let Some(receipt) = judgment.and_then(|judgment| self.receipt(row, judgment, catalog)) {
            return Standing::Verified(receipt);
        }
        self.intact(row, catalog).map_or(Standing::Invalid, Standing::RulesChanged)
    }
    pub fn row_id(&self) -> &str {
        &self.row_id
    }
}

impl Receipt {
    /// Whether both record the same judgment on the same passage and cited sources. Signing a
    /// verdict again for another source list changes only its time, binding and checksum.
    pub fn same_record(&self, other: &Self) -> bool {
        let record = |receipt: &Self| ReceiptBody {
            binding: String::new(),
            recorded_at: String::new(),
            ..receipt.body.clone()
        };
        record(self) == record(other)
    }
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
    let judgment = check(row, decision, catalog)?;
    Ok(Receipt::new(row, judgment, now.to_string(), catalog, &row.binding))
}

fn check(row: &Row, decision: &DecisionInput, catalog: &Catalog) -> std::result::Result<Judgment, Refusal> {
    let judgment = judge(&row.text, &row.allowed_statuses, decision, catalog)?;
    if repeats_speech(judgment.content_source_ids(), &judgment.source_ids, catalog) {
        return RefusalKind::RepeatedSpeech.refuse(REPEATED_SPEECH_NOTE);
    }
    Ok(judgment)
}

/// The field to look at when `decide` refuses the verdict, by its name in the page.
pub fn refused_field(row: &Row, decision: &DecisionInput, catalog: &Catalog) -> Option<&'static str> {
    // Only the check after `judge` names no field. It is about the sources of the content.
    check(row, decision, catalog).err().map(|refusal| refusal.field.unwrap_or("contentSourceIds"))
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
    let receipt = match saved.standing(row, catalog) {
        Standing::Verified(receipt) => receipt,
        Standing::Linked => {
            row.review_note = LINKED_NOTE.into();
            return;
        }
        Standing::RulesChanged(receipt) => {
            row.review_note = RULES_NOTE.into();
            if receipt.body.binding != row.binding {
                row.review_note += LIST_CHANGED_TOO;
            }
            row.prior_decision = Some(receipt);
            return;
        }
        Standing::Invalid => {
            row.review_note = "기록의 문구·근거·판단을 대조할 수 없습니다. 다시 확인하세요.".into();
            return;
        }
    };
    let same_catalog = receipt.body.binding == row.binding;
    let judgment = &receipt.body.judgment;
    if repeats_speech(judgment.content_source_ids(), &judgment.source_ids, catalog) {
        // Only an attribution gets here: `judge` refuses such a source for a fact. The historical
        // decision passed its integrity checks. Only its attribution inputs are reusable.
        row.review_note =
            format!("원발언 자료와 귀속 판단 이유만 초안으로 불러왔습니다. {REPEATED_SPEECH_NOTE}");
        if !same_catalog {
            row.review_note += LIST_CHANGED_TOO;
        }
        row.attribution_draft = Some(AttributionDraft {
            status: judgment.status(),
            source_ids: judgment.source_ids.clone(),
            reason: judgment.reason.clone(),
        });
    } else {
        if !same_catalog {
            row.sources_changed = true;
            row.review_note = SOURCE_LIST_NOTE.into();
        }
        row.status = RowStatus::Decided(judgment.status());
        row.receipt = Some(receipt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::prepare;
    use crate::verdict::{Content, ReportedFact, Verdict};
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
    fn a_new_source_marks_the_verdict() {
        let first = json!({"id": "a", "url": "https://a.example/", "locator": "1쪽", "version": "확정", "excerpt": "참여자 50명"});
        let second = json!({"id": "b", "url": "https://b.example/", "locator": "1쪽", "version": "확정", "excerpt": "참여자 60명"});
        let catalog = |sources| Catalog::read(&sources).unwrap_or_else(|error| panic!("{error}"));
        let receipt = recorded(&catalog(json!([first])));
        let row = reopened(ARTICLE, &catalog(json!([first, second])), receipt.clone());
        assert_eq!((row.status, row.sources_changed), (RowStatus::Decided(Status::Fact), true));
        assert_eq!((json!(row.receipt), row.prior_decision, row.needs_review), (receipt, None, false));
        assert_ne!(row.receipt.map(|receipt| receipt.body.binding), Some(row.binding));
    }

    #[test]
    fn a_verdict_signed_again_is_the_same_record() {
        let catalog = sources("참여자 50명");
        let first = Receipt::deserialize(&recorded(&catalog)).unwrap_or_else(|error| panic!("{error}"));
        let mut again = first.clone();
        (again.body.recorded_at, again.body.binding, again.checksum) =
            ("나중".into(), "0".into(), "0".into());
        assert!(first.same_record(&again) && first != again);
        for change in [
            |receipt: &mut Receipt| receipt.body.judgment.reason += ".",
            |receipt: &mut Receipt| receipt.body.judgment.verdict = Verdict::Opinion,
            |receipt: &mut Receipt| receipt.body.judgment.source_ids.push("b".into()),
            |receipt: &mut Receipt| receipt.body.references = "0".into(),
            |receipt: &mut Receipt| receipt.body.row_id = "unit-9".into(),
        ] {
            let mut other = first.clone();
            change(&mut other);
            assert!(!first.same_record(&other));
        }
    }

    fn saved(receipt: &Value) -> SavedReceipt {
        SavedReceipt::read(receipt).unwrap_or_else(|| panic!("{receipt}"))
    }

    #[test]
    fn a_verdict_that_only_the_word_rules_refuse_is_told_apart() {
        let catalog = sources("참여자 50명");
        let receipt = recorded(&catalog);
        let mut row = prepare(ARTICLE, &catalog, &[]).rows.remove(0);
        let expected = Receipt::deserialize(&receipt).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(saved(&receipt).standing(&row, &catalog), Standing::Verified(expected.clone()));
        row.allowed_statuses = vec![Status::Held];
        assert_eq!(saved(&receipt).standing(&row, &catalog), Standing::RulesChanged(expected));
        // It fills the form again, and is no verdict.
        restore(&mut row, &[&saved(&receipt)], &catalog);
        assert_eq!((row.status, &row.receipt, &*row.review_note), (RowStatus::Pending, &None, RULES_NOTE));
        assert_eq!((json!(row.prior_decision.take()), row.sources_changed), (receipt.clone(), false));
        // An altered record fills nothing.
        let mut altered = receipt.clone();
        altered["reason"] = json!("다르다");
        restore(&mut row, &[&saved(&altered)], &catalog);
        assert_eq!((row.status, &row.receipt, &row.prior_decision), (RowStatus::Pending, &None, &None));

        assert_eq!(saved(&receipt).standing(&row, &sources("참여자 51명")), Standing::Invalid);
        for (field, value) in [
            ("reason", json!("다르다")),
            ("status", json!("opinion")),
            ("acknowledged", json!(false)),
            ("contentSourceIds", json!(["a"])),
            ("factSpan", json!("참여자는")),
            ("correction", json!("참여자는 49명이다.")),
            ("recordedAt", json!("어제")),
            ("protocol", json!("journal-review/2")),
            ("articleBinding", json!("0")),
            ("binding", json!("0")),
            ("rowId", json!("unit-9")),
        ] {
            let mut changed = receipt.clone();
            changed[field] = value;
            assert_eq!(saved(&changed).standing(&row, &catalog), Standing::Invalid, "{field}");
        }
        // Another source changes the binding, and not what the editor judged.
        let more = json!([
            {"id": "a", "url": "https://a.example/", "locator": "1쪽", "version": "확정", "excerpt": "참여자 50명"},
            {"id": "b", "url": "https://b.example/", "locator": "1쪽", "version": "확정", "excerpt": "참여자 60명"},
        ]);
        let more = Catalog::read(&more).unwrap_or_else(|error| panic!("{error}"));
        let mut row = prepare(ARTICLE, &more, &[]).rows.remove(0);
        assert!(matches!(saved(&receipt).standing(&row, &more), Standing::Verified(_)));
        row.allowed_statuses = vec![Status::Held];
        assert!(matches!(saved(&receipt).standing(&row, &more), Standing::RulesChanged(_)));
        restore(&mut row, &[&saved(&receipt)], &more);
        assert_eq!(row.review_note, format!("{RULES_NOTE}{LIST_CHANGED_TOO}"));
        assert_eq!((json!(row.prior_decision), row.sources_changed), (receipt, false));
    }

    /// A hand-made binding with a fitting checksum is no trace of another source list.
    #[test]
    fn the_binding_of_another_list_is_a_checksum() {
        let catalog = sources("참여자 50명");
        let row = prepare(ARTICLE, &catalog, &[]).rows.remove(0);
        let receipt = Receipt::deserialize(&recorded(&catalog)).unwrap_or_else(|error| panic!("{error}"));
        let bound = |binding: &str| {
            let body = ReceiptBody { binding: binding.into(), ..receipt.body.clone() };
            saved(&json!(Receipt { checksum: digest(&body), body })).standing(&row, &catalog)
        };
        assert!(matches!(bound(&"0f".repeat(32)), Standing::Verified(_)));
        for binding in ["", "x", "0f", &"0F".repeat(32), &"0g".repeat(32), &"0".repeat(65)] {
            assert_eq!(bound(binding), Standing::Invalid, "{binding}");
        }
    }

    /// The tick belongs to the receipt, and an excerpt that names a speaker needs it.
    #[test]
    fn a_record_that_names_a_speaker_comes_back_with_its_tick() {
        let source = |id: &str, excerpt: &str| json!({"id": id, "title": id, "url": format!("https://{id}.example/"), "locator": "1쪽", "version": "확정", "excerpt": excerpt});
        let sources = json!([
            source("minutes", "대변인: 신청자는 420명이다."),
            source("ledger", "접수 대장에 따르면 신청자는 420명이다.")
        ]);
        let catalog = Catalog::read(&sources).unwrap_or_else(|error| panic!("{error}"));
        let mut row = prepare("대변인은 신청자가 420명이었다고 말했다.", &catalog, &[]).rows.remove(0);
        row.allowed_statuses.push(Status::Fact);
        let mut input = json!({"status": "fact", "sourceIds": ["minutes"], "contentSourceIds": ["ledger"], "reason": "대장과 같다", "acknowledged": true, "reportedFactChecked": true});
        let refused = decide(&row, &DecisionInput::read(&input), &catalog, Timestamp(0));
        assert!(refused.is_err_and(|error| error.to_string().contains("‘ledger 1쪽’")));
        input["contentRecordChecked"] = json!(true);
        let receipt = decide(&row, &DecisionInput::read(&input), &catalog, Timestamp(0));
        let receipt = json!(receipt.unwrap_or_else(|error| panic!("{error}")));
        assert_eq!(receipt["contentRecordChecked"], true);
        assert!(matches!(saved(&receipt).standing(&row, &catalog), Standing::Verified(_)));
        for value in [json!(false), Value::Null] {
            let mut altered = receipt.clone();
            altered["contentRecordChecked"] = value;
            assert_eq!(saved(&altered).standing(&row, &catalog), Standing::Invalid);
        }
    }

    /// Before the rule on web archives such a copy could be the second source.
    #[test]
    fn a_record_with_an_archived_copy_comes_back_as_an_earlier_decision() {
        let source = |id: &str, url: &str, excerpt: &str| json!({"id": id, "url": url, "locator": "1쪽", "version": "확정", "excerpt": excerpt});
        let page = "https://a.example/brief/9";
        let speech = source("speech", page, "시장: 참여자는 50명이다.");
        let copy = source("copy", &format!("https://web.archive.org/web/2026/{page}"), "명부 · 참여자 50명");
        let list =
            |sources: &[&Value]| Catalog::read(&json!(sources)).unwrap_or_else(|error| panic!("{error}"));
        let catalog = list(&[&speech, &copy]);
        let row = |catalog: &Catalog| {
            prepare("시장은 “참여자는 50명이다.”라고 말했다.", catalog, &[]).rows.remove(0)
        };
        let input = json!({"status": "attribution", "sourceIds": ["speech"], "reason": "대조했다", "acknowledged": true, "contentStatus": "supported", "contentChecked": true, "contentReason": "명부와 같다", "contentSourceIds": ["copy"]});
        let decided = || decide(&row(&catalog), &DecisionInput::read(&input), &catalog, Timestamp(0));
        assert!(decided().is_err_and(|error| error.to_string().contains("다른 원자료")));
        let receipt = under_earlier_rules(decided).unwrap_or_else(|error| panic!("{error}"));
        let other = source("plan", "https://b.example/", "다음 모집은 6월");
        for (catalog, note) in [
            (list(&[&speech, &copy]), RULES_NOTE.to_owned()),
            (list(&[&speech, &copy, &other]), format!("{RULES_NOTE}{LIST_CHANGED_TOO}")),
        ] {
            let mut row = row(&catalog);
            restore(&mut row, &[&saved(&json!(receipt))], &catalog);
            assert_eq!((row.status, row.receipt, row.review_note), (RowStatus::Pending, None, note));
            assert_eq!(row.prior_decision.as_ref(), Some(&receipt));
        }
        // An altered record fills nothing, and neither does a copy that names its origin itself.
        let mut altered = json!(receipt);
        altered["contentReason"] = json!("다르다");
        assert_eq!(saved(&altered).standing(&row(&catalog), &catalog), Standing::Invalid);
        let mut named = copy.clone();
        named["originUrl"] = json!(page);
        let catalog = list(&[&speech, &named]);
        assert_eq!(saved(&json!(receipt)).standing(&row(&catalog), &catalog), Standing::Invalid);
    }

    #[test]
    fn a_check_of_the_content_is_never_filled_in() {
        let source = |id: &str, excerpt: &str| json!({"id": id, "url": format!("https://{id}.example/"), "locator": "1쪽", "version": "확정", "excerpt": excerpt});
        let sources = json!([source("speech", "시장: 참여자는 50명이다."), source("list", "참여자 47명")]);
        let catalog = Catalog::read(&sources).unwrap_or_else(|error| panic!("{error}"));
        let row = &mut prepare("시장은 “참여자는 50명이다.”라고 말했다.", &catalog, &[]).rows[0];
        let offered = row.allowed_statuses.clone();
        let input = json!({"status": "attribution", "sourceIds": ["speech"], "reason": "대조했다", "acknowledged": true, "contentStatus": "contradicted", "contentChecked": true, "contentReason": "명부와 다르다", "contentSourceIds": ["list"]});
        let receipt = decide(row, &DecisionInput::read(&input), &catalog, Timestamp(0));
        let receipt = receipt.unwrap_or_else(|error| panic!("{error}"));
        for allowed_statuses in [offered, vec![Status::Held]] {
            row.allowed_statuses = allowed_statuses;
            assert_ne!(saved(&json!(receipt)).standing(row, &catalog), Standing::Invalid);
            for value in [json!(false), Value::Null, json!("예")] {
                let mut changed = json!(receipt);
                changed["contentChecked"] = value;
                assert_eq!(saved(&changed).standing(row, &catalog), Standing::Invalid);
            }
            let mut changed = json!(receipt);
            changed.as_object_mut().and_then(|fields| fields.remove("contentChecked"));
            assert_eq!(saved(&changed).standing(row, &catalog), Standing::Invalid);
        }
        // Other words from the same passage, as an earlier rule could have derived them.
        let mut judgment = receipt.body.judgment.clone();
        let Verdict::Attribution(Content::Contradicted { claim, .. }) = &mut judgment.verdict else {
            panic!()
        };
        *claim = "참여자는 50명".into();
        let earlier = Receipt::new(row, judgment, receipt.body.recorded_at.clone(), &catalog, &row.binding);
        row.allowed_statuses = vec![Status::Attribution];
        assert_eq!(saved(&json!(earlier)).standing(row, &catalog), Standing::RulesChanged(earlier));
    }

    #[test]
    fn the_content_sources_of_a_reported_fact_belong_to_the_receipt() {
        let catalog = |origin: &str, excerpt: &str| {
            let source = |id: &str, excerpt: &str| json!({"id": id, "url": format!("https://{id}.example/"), "locator": "1쪽", "version": "확정", "excerpt": excerpt});
            let mut table = source("table", excerpt);
            table["originUrl"] = json!(origin);
            let sources = json!([source("speech", "대변인: 신청자는 420명이다."), table]);
            Catalog::read(&sources).unwrap_or_else(|error| panic!("{error}"))
        };
        let checked = catalog("", "신청자 420명");
        let row = &prepare("대변인은 신청자가 420명이었다고 말했다.", &checked, &[]).rows[0];
        let judgment =
            |verdict| Judgment { verdict, source_ids: vec!["speech".into()], reason: "대조했다".into() };
        let reported =
            || Some(ReportedFact { content_source_ids: vec!["table".into()], record_checked: false });
        let (fact_span, opinion_span) = ("가".to_owned(), "나".to_owned());
        for verdict in [
            Verdict::Fact { reported: reported() },
            Verdict::Mixed { fact_span, opinion_span, reported: reported() },
        ] {
            let judgment = judgment(verdict);
            let time = "2026-01-02T03:04:05.006Z".to_owned();
            let receipt = Receipt::new(row, judgment.clone(), time, &checked, &row.binding);
            let saved = SavedReceipt::read(&json!(receipt)).unwrap_or_else(|| panic!("no row"));
            assert_eq!(saved.intact(row, &checked), Some(receipt));
            // One letter of the source, the source itself, or its independence is gone.
            assert_eq!(saved.intact(row, &catalog("", "신청자 421명")), None);
            assert_eq!(saved.intact(row, &sources("참여자 50명")), None);
            assert_eq!(saved.intact(row, &catalog("https://speech.example/", "신청자 420명")), None);
            let repeats =
                |catalog| repeats_speech(judgment.content_source_ids(), &judgment.source_ids, catalog);
            assert!(!repeats(&checked));
            assert!(repeats(&catalog("", "대변인은 “신청자는 420명이다”라고 말했다.")));
        }
    }

    /// Such a row offers the verdict only when `triage` says so. Here it does.
    #[test]
    fn a_reported_fact_comes_back_until_its_own_source_changes() {
        let source = |id: &str, excerpt: &str| json!({"id": id, "url": format!("https://{id}.example/"), "locator": "1쪽", "version": "확정", "excerpt": excerpt});
        let list =
            |sources: &[Value]| Catalog::read(&json!(sources)).unwrap_or_else(|error| panic!("{error}"));
        let (minutes, table) =
            (source("minutes", "대변인: 신청자는 420명이다."), source("table", "신청자 420명"));
        let first = list(&[minutes.clone(), table.clone()]);
        let speech = "대변인은 신청자가 420명이었고 앞으로도 늘어날 것이라고 말했다.";
        for (text, input) in [
            ("대변인은 신청자가 420명이었다고 말했다.", json!({"status": "fact"})),
            (
                speech,
                json!({"status": "mixed", "factSpan": "대변인은 신청자가 420명이었고", "opinionSpan": "앞으로도 늘어날 것이라고 말했다."}),
            ),
        ] {
            let row = |catalog: &Catalog| {
                let mut row = prepare(text, catalog, &[]).rows.remove(0);
                row.allowed_statuses.extend([Status::Fact, Status::Mixed]);
                row
            };
            let mut input = input;
            input["sourceIds"] = json!(["minutes"]);
            input["contentSourceIds"] = json!(["table"]);
            input["reason"] = json!("접수 대장과 같다");
            (input["acknowledged"], input["reportedFactChecked"]) = (json!(true), json!(true));
            let receipt = decide(&row(&first), &DecisionInput::read(&input), &first, Timestamp(0));
            let receipt = receipt.unwrap_or_else(|error| panic!("{error}"));
            let open = |sources: &[Value]| {
                let catalog = list(sources);
                let mut row = row(&catalog);
                restore(&mut row, &[&saved(&json!(receipt))], &catalog);
                row
            };
            let same = open(&[minutes.clone(), table.clone()]);
            assert_eq!((same.receipt.as_ref(), same.sources_changed), (Some(&receipt), false));
            let marked = open(&[minutes.clone(), table.clone(), source("plan", "다음 접수는 6월")]);
            assert_eq!((marked.receipt.as_ref(), marked.sources_changed), (Some(&receipt), true));
            let mut linked = table.clone();
            linked["originUrl"] = json!("https://minutes.example/");
            for sources in [
                vec![minutes.clone(), source("table", "신청자 421명")],
                vec![minutes.clone()],
                vec![source("minutes", "대변인: 신청자는 421명이다."), table.clone()],
                vec![minutes.clone(), linked],
            ] {
                let row = open(&sources);
                assert_eq!((row.status, row.receipt, row.prior_decision), (RowStatus::Pending, None, None));
                assert_eq!((row.attribution_draft, row.sources_changed), (None, false));
            }
            // The tick is part of the record.
            let mut altered = json!(receipt);
            altered["reportedFactChecked"] = json!(false);
            assert_eq!(saved(&altered).standing(&row(&first), &first), Standing::Invalid);
        }
    }
}
