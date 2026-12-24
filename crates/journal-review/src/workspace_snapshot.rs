//! Port of `tools/rust_parity/reference/workspace-snapshot.js`: the state of a
//! saved work file.
//!
//! Both the editor and file comparison replay the same committed decisions and
//! in-progress edits.

mod decision_draft;
mod source_form;

use crate::address::is_mock;
use crate::article_rubric::{self as rubric, DraftInput, Evaluation, RatingDraft, SavedAssessment};
use crate::error::{Result, refuse};
use crate::json::stringify;
use crate::loose;
use crate::receipt::SavedReceipt;
use crate::report::{Report, Row, prepare};
use crate::source::{Catalog, Source, SourceInput, nonblank, validate_pdf_binding};
pub use decision_draft::{DecisionDraft, draft_changes_record, draft_changes_saved};
use journal_source::re;
use serde::Serialize;
use serde_json::Value;
use source_form::SourceDraft;
pub use source_form::{
    SOURCE_FIELDS, SourceDefaults, SourceFields, source_defaults, source_identities, source_identity,
};
use std::collections::HashMap;

/// The format of a work file.
pub const SCHEMA: &str = "journal-local-factcheck-v1";

/// A saved edit and the place that it was written for.
#[derive(Clone, Debug)]
struct RowDraft {
    row_id: String,
    /// Absent in older files.
    article_binding: Value,
    draft: DecisionDraft,
}

/// A work file whose layout was checked. Its sources and receipts were not.
#[derive(Clone, Debug)]
pub struct WorkFile {
    pub article: String,
    pub article_draft: String,
    pub demo: bool,
    sources: Value,
    receipts: Vec<SavedReceipt>,
    row_drafts: Vec<RowDraft>,
    source_draft: SourceDraft,
    fields: SourceInput,
    assessment: Value,
    assessment_draft: Value,
}

impl WorkFile {
    pub fn read(work: &Value) -> Result<Self> {
        let Some(work) = Self::read_layout(work) else {
            return refuse("이 화면에서 저장한 형식의 작업 파일이 필요합니다.");
        };
        if !nonblank(&work.article) && !nonblank(&work.article_draft) {
            return refuse("작업 파일에 기사 본문이 없습니다.");
        }
        validate_pdf_binding(&work.source_draft.pdf_sha256, &work.fields.pdf_page)?;
        Ok(work)
    }

    fn read_layout(work: &Value) -> Option<Self> {
        let text = |key: &str| work[key].as_str().map(str::to_owned);
        let row_drafts = work["rowDrafts"].as_array()?.iter().map(|entry| {
            let draft: DecisionDraft = loose::read(&entry["data"]);
            Some(RowDraft {
                row_id: entry["rowId"].as_str()?.to_owned(),
                article_binding: entry["articleBinding"].clone(),
                draft: Some(draft).filter(DecisionDraft::is_valid)?,
            })
        });
        let source_draft: SourceDraft = loose::read(&work["sourceDraft"]);
        let fields = SourceInput::read(&source_draft.fields);
        let required = [&fields.title, &fields.url, &fields.locator, &fields.excerpt, &fields.version];
        let optional = [&fields.origin_url, &fields.pdf_page];
        if work["format"] != SCHEMA
            || !work["sources"].is_array()
            || required.iter().any(|field| field.get().is_none())
            || optional.iter().any(|field| field.is_malformed())
        {
            return None;
        }
        Some(Self {
            article: text("article")?,
            article_draft: text("articleDraft")?,
            demo: work["demo"].as_bool()?,
            sources: work["sources"].clone(),
            receipts: work["receipts"]
                .is_array()
                .then(|| SavedReceipt::read_all(&work["receipts"]).ok())??,
            row_drafts: row_drafts.collect::<Option<_>>()?,
            source_draft,
            fields,
            assessment: work["articleAssessment"].clone(),
            assessment_draft: work["articleAssessmentDraft"].clone(),
        })
    }

    /// The edits by row, without those of another sentence. A row id is a place in the article,
    /// so after another cut the same id can be another sentence.
    fn drafts(&self, catalog: &Catalog) -> HashMap<String, DecisionDraft> {
        let mut drafts = self.row_drafts.clone();
        if drafts.iter().any(|saved| !saved.article_binding.is_null()) {
            let rows = prepare(&self.article, catalog, &[]).rows;
            let binding: HashMap<_, _> = rows.iter().map(|row| (&row.id, &row.article_binding)).collect();
            drafts.retain(|saved| {
                saved.article_binding.is_null()
                    || binding.get(&saved.row_id).is_some_and(|now| saved.article_binding == **now)
            });
        }
        drafts.into_iter().map(|saved| (saved.row_id, saved.draft)).collect()
    }
}

/// The report with open edits in place of the verdicts that they change.
pub fn active_report(
    article: &str,
    catalog: &Catalog,
    receipts: &[SavedReceipt],
    drafts: &HashMap<String, DecisionDraft>,
) -> Report {
    let mut report = prepare(article, catalog, receipts);
    let edited = |row: &Row| {
        let previous = row.receipt.as_ref().map(|receipt| &receipt.body.judgment);
        drafts.get(&row.id).is_some_and(|draft| draft_changes_record(draft, previous))
    };
    let mut pending: HashMap<_, _> = report
        .rows
        .iter()
        .filter(|row| edited(row))
        .map(|row| (row.id.clone(), row.receipt.clone()))
        .collect();
    // Only a receipt validated against this article and catalogue can become the
    // prior judgment for an edit. Keep the engine's counts based on visible decisions.
    if pending.values().any(Option::is_some) {
        let kept: Vec<_> =
            receipts.iter().filter(|receipt| !pending.contains_key(receipt.row_id())).cloned().collect();
        report = prepare(article, catalog, &kept);
    }
    for row in &mut report.rows {
        let record = pending.remove(&row.id);
        row.draft_pending = Some(record.is_some());
        if record.is_some() {
            row.draft_record = record;
            row.review_note = "판단을 작성하고 있습니다. 기록하기 전까지 확인한 결과에서 제외합니다.".into();
        }
    }
    report
}

/// The article ratings that still hold, and the open edits of them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AssessmentReview {
    pub assessment: Evaluation,
    pub draft: Option<RatingDraft>,
    /// Part of the saved ratings or edits no longer fits the article.
    pub dropped: bool,
}

/// Check the saved ratings of a work file against its report.
pub fn review(report: &Report, sources: &[Source], saved: &Value, raw_draft: &Value) -> AssessmentReview {
    let saved = SavedAssessment::read(saved);
    let mut assessment = rubric::evaluate(report, sources, saved.as_ref());
    let draft = rubric::restore_draft(report, sources, &DraftInput::read(raw_draft), saved.as_ref());
    let dropped = assessment.stale || (!raw_draft.is_null() && draft.is_none());
    if let (Some(saved), Some(draft)) = (&assessment.saved, &draft) {
        // A workspace can contain an open edit as well as an older rating for the same dimension.
        let mut kept = saved.clone();
        kept.ratings.retain(|(dimension, _)| !draft.entries.iter().any(|(edited, _)| edited == dimension));
        assessment = rubric::evaluate(report, sources, Some(&SavedAssessment::from(&kept)));
    }
    AssessmentReview { assessment, draft, dropped }
}

/// Whether the source form holds text that was not registered.
pub fn has_source_draft(work: &WorkFile) -> Result<bool> {
    work.source_draft.is_open(&work.fields, &work.sources)
}

/// The recorded state of a work file, for comparison with another one.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub article: String,
    pub rows: Vec<Row>,
    pub sources: Vec<Source>,
    pub source_key: String,
    pub demo: bool,
    pub assessment: Evaluation,
    pub stale: bool,
    pub source_draft_pending: bool,
}

/// Check a work file and replay its verdicts and edits.
pub fn read(work: &Value) -> Result<Snapshot> {
    let work = WorkFile::read(work)?;
    if !nonblank(&work.article) || work.article_draft != work.article {
        return refuse(
            "기사를 수정 중인 작업 파일입니다. 팩트체크 화면에서 기사 입력을 확정하고 다시 저장하세요.",
        );
    }
    let catalog = Catalog::read(&work.sources)?;
    let report = active_report(&work.article, &catalog, &work.receipts, &work.drafts(&catalog));
    if report.rows.is_empty() {
        return refuse("비교할 기사 구간이 없습니다.");
    }
    let sources = catalog.sources();
    let checked = review(&report, sources, &work.assessment, &work.assessment_draft);
    Ok(Snapshot {
        source_key: stringify(&source_identities(sources)?),
        demo: work.demo || sources.iter().any(|s| is_mock(Some(&s.url), s.origin_url())),
        assessment: checked.assessment,
        stale: checked.dropped,
        source_draft_pending: has_source_draft(&work)?,
        article: report.article,
        rows: report.rows,
        sources: sources.to_vec(),
    })
}

/// A work file with only the article and the registered sources.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndependentInput {
    format: &'static str,
    article: String,
    article_draft: String,
    demo: bool,
    sources: Vec<Source>,
    receipts: [(); 0],
    row_drafts: [(); 0],
    article_assessment: (),
    article_assessment_draft: (),
    current_id: (),
    source_draft: EmptySourceDraft,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct EmptySourceDraft {
    id: (),
    fields: SourceFields,
}

/// The work file to hand to an independent reviewer.
pub fn independent_input(work: &Value) -> Result<IndependentInput> {
    let Snapshot { article, sources, demo, .. } = read(work)?;
    Ok(IndependentInput {
        format: SCHEMA,
        article_draft: article.clone(),
        article,
        demo,
        sources,
        receipts: [],
        row_drafts: [],
        article_assessment: (),
        article_assessment_draft: (),
        current_id: (),
        source_draft: EmptySourceDraft::default(),
    })
}

/// The mark of a copy handed out for an independent review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlindTag {
    pub pair_id: String,
    pub slot: String,
}

/// `None` when the value is not exactly such a mark.
pub fn blind_tag(value: &Value) -> Option<BlindTag> {
    let fields = value.as_object().filter(|fields| fields.len() == 2)?;
    let (pair_id, slot) = (fields.get("pairId")?.as_str()?, fields.get("slot")?.as_str()?);
    (re!(r"^[a-f0-9]{32}$").test(pair_id) && matches!(slot, "A" | "B"))
        .then(|| BlindTag { pair_id: pair_id.to_owned(), slot: slot.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn work() -> Value {
        let fields = json!({"title": "", "url": "", "locator": "", "excerpt": "", "version": ""});
        json!({
            "format": SCHEMA, "article": "참여자는 50명이다.", "articleDraft": "참여자는 50명이다.", "demo": false,
            "sources": [{"id": "a", "url": "https://a.example/", "locator": "1쪽", "excerpt": "참여자 50명", "version": "확정"}],
            "receipts": [], "rowDrafts": [], "sourceDraft": {"id": null, "fields": fields},
        })
    }

    fn message(change: impl FnOnce(&mut Value)) -> Option<String> {
        let mut work = work();
        change(&mut work);
        read(&work).err().map(|error| error.to_string())
    }

    #[test]
    fn a_work_file_gives_its_review() {
        let snapshot = read(&work()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((snapshot.rows.len(), snapshot.sources.len()), (1, 1));
        assert!(!snapshot.stale && !snapshot.source_draft_pending && !snapshot.demo);
    }

    #[test]
    fn an_unfinished_or_foreign_file_is_refused() {
        assert_eq!(message(|_| {}), None);
        assert!(message(|work| work["format"] = json!("other")).is_some_and(|text| text.contains("형식")));
        assert!(
            message(|work| work["articleDraft"] = json!("바뀐 기사"))
                .is_some_and(|text| text.contains("수정 중"))
        );
        assert!(message(|work| work["article"] = json!(" ")).is_some());
        assert!(
            message(|work| work["sources"][0]["url"] = json!("없음"))
                .is_some_and(|text| text.contains("주소"))
        );
    }

    #[test]
    fn an_open_edit_hides_the_verdict() {
        let data =
            json!({"status": "fact", "reason": "", "sourceIds": [], "factSpan": "", "opinionSpan": ""});
        let mut work = work();
        work["rowDrafts"] = json!([{"rowId": "unit-0", "data": data}]);
        let snapshot = read(&work).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            (snapshot.rows[0].draft_pending, &snapshot.rows[0].draft_record),
            (Some(true), &Some(None))
        );
    }

    #[test]
    fn an_edit_of_another_sentence_hides_nothing() {
        let data =
            json!({"status": "fact", "reason": "", "sourceIds": [], "factSpan": "", "opinionSpan": ""});
        let mut work = work();
        let own = read(&work).unwrap_or_else(|error| panic!("{error}")).rows[0].article_binding.clone();
        for (binding, pending) in [(json!(own), true), (json!("another cut"), false), (json!(7), false)] {
            work["rowDrafts"] = json!([{"rowId": "unit-0", "articleBinding": binding, "data": data}]);
            let snapshot = read(&work).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(snapshot.rows[0].draft_pending, Some(pending), "{binding}");
        }
    }

    #[test]
    fn a_blind_copy_has_exactly_two_fields() {
        let pair = "0123456789abcdef0123456789abcdef";
        assert!(blind_tag(&json!({"pairId": pair, "slot": "A"})).is_some());
        for value in
            [json!({"pairId": pair, "slot": "C"}), json!({"pairId": pair, "slot": "A", "x": 1}), json!(null)]
        {
            assert_eq!(blind_tag(&value), None);
        }
    }
}
