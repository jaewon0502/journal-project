//! Counts how much of an article the evidence supports.

use crate::report::{Report, Row, is_unset};
use crate::verdict::{Content, RowStatus, Verdict};
use serde::Serialize;

/// What a reviewed row counts as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Supported,
    Contradicted,
    /// The quotation is real and its content conflicts with the evidence.
    QuotedConflict,
    Unresolved,
    Excluded,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassifiedRow {
    pub row_id: String,
    pub category: Category,
    pub label: &'static str,
    /// The part of the article that the category covers.
    pub scope: String,
}

/// Read the recorded verdict of a row. A receipt for another state of the row does not count.
fn classify(row: &Row) -> ClassifiedRow {
    let result = |category, label, scope: &str| ClassifiedRow {
        row_id: row.id.clone(),
        category,
        label,
        scope: scope.to_owned(),
    };
    let pending = row.draft_pending == Some(true);
    let current = row.receipt.as_ref().filter(|receipt| {
        !pending
            && receipt.body.row_id == row.id
            && (receipt.body.binding == row.binding || row.sources_changed)
            && row.status == RowStatus::Decided(receipt.body.judgment.status())
    });
    let Some(receipt) = current else {
        return result(Category::Unresolved, if pending { "판단 작성 중" } else { "미확인" }, &row.text);
    };
    use Category::*;
    match &receipt.body.judgment.verdict {
        Verdict::Fact { .. } => result(Supported, "원자료 지지", &row.text),
        Verdict::Contradicted { .. } => result(Contradicted, "원문이 근거와 충돌", &row.text),
        Verdict::Opinion => result(Excluded, "의견·평가", &row.text),
        Verdict::NoClaim => result(Excluded, "확인할 주장 없음", &row.text),
        Verdict::Mixed { fact_span, .. } => result(Supported, "사실 구절만 지지", fact_span),
        Verdict::Partial { fact_span, .. } => result(Unresolved, "부분 확인 · 나머지 미확인", fact_span),
        Verdict::Attribution(Content::Contradicted { claim, .. }) => {
            result(QuotedConflict, "발언 귀속 확인 · 인용 속 사실 주장 충돌", claim)
        }
        Verdict::Attribution(Content::Supported { .. }) => {
            result(Supported, "발언과 내용의 근거 확인", &row.text)
        }
        Verdict::Attribution(Content::Opinion { .. }) => {
            result(Supported, "발언 사실 확인 · 내용은 의견이나 전망", &row.text)
        }
        Verdict::Attribution(Content::Unverified) => {
            result(Unresolved, "발언 사실 확인 · 담긴 주장 미확인", &row.text)
        }
        Verdict::Held => result(Unresolved, "원자료 판단 보류", &row.text),
    }
}

/// How much of the article the evidence supports.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accuracy {
    pub supported: usize,
    pub contradicted: usize,
    pub quoted_conflict: usize,
    pub unresolved: usize,
    pub excluded: usize,
    pub adjudicated: usize,
    pub reviewed: usize,
    pub total: usize,
    pub accuracy_pct: Option<f64>,
    pub coverage_pct: Option<f64>,
    pub partial_count: usize,
    pub attribution_only_count: usize,
    pub core_row_ids: Vec<String>,
    pub core_contradicted: Vec<String>,
    pub core_quoted_conflict: Vec<String>,
    pub core_unresolved: Vec<String>,
    pub core_excluded: Vec<String>,
    /// Core rows where only a factual clause or the act of speaking was checked.
    pub core_limited: Vec<String>,
    pub rows: Vec<ClassifiedRow>,
    pub summary: String,
    /// The excluded rows that make no claim. The others are judgments.
    #[serde(skip_serializing_if = "is_unset")]
    pub no_claim_count: usize,
}

/// The supported rows where only a part was checked.
struct Limited<'r> {
    rows: Vec<&'r Row>,
    /// Rows where only the factual clause was checked. In the others, only the act of speaking was.
    mixed: usize,
}

fn recorded_verdict(row: &Row) -> Option<&Verdict> {
    row.receipt.as_ref().map(|receipt| &receipt.body.judgment.verdict)
}

impl<'r> Limited<'r> {
    fn new(report: &'r Report, classes: &[ClassifiedRow]) -> Self {
        let is_mixed = |row: &&Row| matches!(recorded_verdict(row), Some(Verdict::Mixed { .. }));
        let is_quoted_opinion =
            |row: &&Row| matches!(recorded_verdict(row), Some(Verdict::Attribution(Content::Opinion { .. })));
        let supported =
            report.rows.iter().zip(classes).filter(|(_, class)| class.category == Category::Supported);
        let rows: Vec<_> =
            supported.map(|(row, _)| row).filter(|row| is_mixed(row) || is_quoted_opinion(row)).collect();
        Self { mixed: rows.iter().filter(|row| is_mixed(row)).count(), rows }
    }
}

pub(super) fn accuracy_for(report: &Report, core_rows: &[String]) -> Accuracy {
    let rows: Vec<_> = report.rows.iter().map(classify).collect();
    let limited = Limited::new(report, &rows);
    let count = |category| rows.iter().filter(|row| row.category == category).count();
    let core = |category| {
        let core = rows.iter().filter(|row| core_rows.contains(&row.row_id) && row.category == category);
        core.map(|row| row.row_id.clone()).collect::<Vec<_>>()
    };
    let percent = |part: usize, whole: usize| (whole > 0).then(|| 100.0 * part as f64 / whole as f64);
    let recorded = |wanted: fn(&Verdict) -> bool| {
        let visible = report.rows.iter().filter(|row| row.draft_pending != Some(true));
        visible.filter_map(recorded_verdict).filter(|verdict| wanted(verdict)).count()
    };
    let (supported, contradicted) = (count(Category::Supported), count(Category::Contradicted));
    let (quoted_conflict, unresolved) = (count(Category::QuotedConflict), count(Category::Unresolved));
    let adjudicated = supported + contradicted;
    let reviewed = adjudicated + quoted_conflict;
    let total = reviewed + unresolved;
    let core_limited = limited.rows.iter().map(|row| &row.id).filter(|id| core_rows.contains(id));
    let mut accuracy = Accuracy {
        supported,
        contradicted,
        quoted_conflict,
        unresolved,
        excluded: count(Category::Excluded),
        adjudicated,
        reviewed,
        total,
        accuracy_pct: percent(supported, adjudicated),
        coverage_pct: percent(reviewed, total),
        partial_count: recorded(|verdict| matches!(verdict, Verdict::Partial { .. })),
        attribution_only_count: recorded(|verdict| {
            matches!(verdict, Verdict::Attribution(Content::Unverified))
        }),
        core_row_ids: core_rows.to_vec(),
        core_contradicted: core(Category::Contradicted),
        core_quoted_conflict: core(Category::QuotedConflict),
        core_unresolved: core(Category::Unresolved),
        core_excluded: core(Category::Excluded),
        core_limited: core_limited.cloned().collect(),
        rows,
        summary: String::new(),
        no_claim_count: recorded(|verdict| matches!(verdict, Verdict::NoClaim)),
    };
    let core_no_claim = report.rows.iter().any(|row| {
        accuracy.core_excluded.contains(&row.id) && recorded_verdict(row) == Some(&Verdict::NoClaim)
    });
    accuracy.summary = summarize(&accuracy, &limited, core_no_claim);
    accuracy
}

/// The counts in words, core rows first.
fn summarize(accuracy: &Accuracy, limited: &Limited, core_no_claim: bool) -> String {
    let &Accuracy { supported, adjudicated, unresolved, quoted_conflict, total, .. } = accuracy;
    let mut summary = vec![];
    let mut add = |ids: &[String], text: fn(usize) -> String| {
        if !ids.is_empty() {
            summary.push(text(ids.len()));
        }
    };
    add(&accuracy.core_contradicted, |n| format!("지정한 핵심 항목 {n}개가 원자료와 충돌합니다."));
    add(&accuracy.core_quoted_conflict, |n| {
        format!(
            "지정한 핵심 항목 중 {n}개에서 발언 귀속을 확인했고, 인용 속 사실 주장은 독립 원자료와 충돌했습니다."
        )
    });
    add(&accuracy.core_unresolved, |n| format!("지정한 핵심 항목 {n}개는 판단이 남아 있습니다."));
    let excluded: fn(usize) -> String = if core_no_claim {
        |n| {
            format!(
                "지정한 핵심 항목 {n}개는 의견·평가이거나 확인할 주장이 없어 두 비율의 분모에서 제외했습니다."
            )
        }
    } else {
        |n| format!("지정한 핵심 항목 {n}개는 의견·평가로 두 비율의 분모에서 제외했습니다.")
    };
    add(&accuracy.core_excluded, excluded);
    add(&accuracy.core_limited, |n| {
        format!("지정한 핵심 항목 {n}개는 사실 구절 또는 발언 사실만 근거로 확인했습니다.")
    });
    summary.push(if total == 0 {
        "지금 집계할 사실 확인 항목이 없습니다.".into()
    } else if adjudicated == 0 {
        "기사 서술에 대해 지지·충돌 판정을 마친 항목이 없어 근거 지지율을 계산할 수 없습니다.".into()
    } else if unresolved > 0 {
        format!("미확인 {unresolved}개가 남아 있습니다. 지지율은 판정을 마친 {adjudicated}개에만 적용됩니다.")
    } else {
        format!("판정을 마친 {adjudicated}개 중 원자료가 지지한 항목은 {supported}개입니다.")
    });
    let (all, mixed) = (limited.rows.len(), limited.mixed);
    if all > 0 {
        let mut scopes = vec![format!("구간 전체의 사실 확인 {}개", supported - all)];
        if mixed > 0 {
            scopes.push(format!("사실과 평가가 섞여 사실 구절만 확인 {mixed}개"));
        }
        if all > mixed {
            scopes.push(format!("의견·전망을 인용해 발언 사실만 확인 {}개", all - mixed));
        }
        summary.push(format!("근거가 지지한 {supported}개 구간의 확인 범위는 {}입니다.", scopes.join(", ")));
    }
    if quoted_conflict > 0 {
        summary.push(format!(
            "인용 속 사실 주장 충돌 {quoted_conflict}건은 근거 지지율의 분모에서 제외하고 판정 완료율에 포함했습니다."
        ));
    }
    if total > 0 && accuracy.core_row_ids.is_empty() {
        summary.push("제목·핵심 결론으로 지정한 항목은 없습니다.".into());
    }
    summary.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Timestamp;
    use crate::decision::DecisionInput;
    use crate::receipt::{SavedReceipt, decide, restore};
    use crate::report::prepare;
    use crate::source::Catalog;
    use crate::verdict::Status;
    use serde_json::json;

    #[test]
    fn a_row_without_a_claim_is_reviewed_and_left_out() {
        let source = json!({"id": "a", "url": "https://a.example/", "locator": "1쪽", "version": "확정", "excerpt": "참여자 50명"});
        let catalog = Catalog::read(&json!([source])).unwrap_or_else(|error| panic!("{error}"));
        let text = "참여자는 50명이다.\n\n사진=해솔도서관 제공";
        let mut report = prepare(text, &catalog, &[]);
        report.rows[1].allowed_statuses.push(Status::NoClaim);
        let mut receipts = vec![];
        for (row, input) in report.rows.iter_mut().zip([
            json!({"status": "fact", "sourceIds": ["a"], "reason": "대조했다", "acknowledged": true}),
            json!({"status": "no-claim", "sourceIds": [], "reason": "사진 출처 표시다", "acknowledged": true}),
        ]) {
            let receipt = decide(row, &DecisionInput::read(&input), &catalog, Timestamp(0));
            receipts.push(json!(receipt.unwrap_or_else(|error| panic!("{error}"))));
        }
        let saved = SavedReceipt::read_all(&json!(receipts)).unwrap_or_else(|error| panic!("{error}"));
        for (row, receipt) in report.rows.iter_mut().zip(&saved) {
            restore(row, &[receipt], &catalog);
            row.needs_review = row.is_unfinished();
        }
        let report = crate::report::Report::new(text, report.rows);
        assert_eq!((report.no_claim_count, report.pending_count, report.complete), (1, 0, true));
        let accuracy = accuracy_for(&report, &[report.rows[1].id.clone()]);
        assert_eq!((accuracy.supported, accuracy.total, accuracy.accuracy_pct), (1, 1, Some(100.0)));
        assert_eq!((accuracy.excluded, accuracy.no_claim_count), (1, 1));
        assert!(accuracy.summary.contains("확인할 주장이 없어"));
        assert!(
            !json!(accuracy_for(&prepare("끝났다.", &catalog, &[]), &[])).to_string().contains("noClaim")
        );
    }

    #[test]
    fn a_new_review_has_no_rates_to_report() {
        let catalog = Catalog::read(&json!([])).unwrap_or_else(|error| panic!("{error}"));
        let accuracy = accuracy_for(&prepare("끝났다. 시작했다.", &catalog, &[]), &["unit-0".into()]);
        assert_eq!((accuracy.unresolved, accuracy.total, accuracy.adjudicated), (2, 2, 0));
        assert_eq!((accuracy.accuracy_pct, accuracy.coverage_pct), (None, Some(0.0)));
        assert_eq!(accuracy.core_unresolved, ["unit-0"]);
        assert!(accuracy.summary.starts_with("지정한 핵심 항목 1개는 판단이 남아 있습니다."));
    }
}
