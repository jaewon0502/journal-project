//! Records that can be mistaken for the date of a final filing.

use crate::loose::Field;
use crate::source::{Source, nonblank};
use crate::wording::{attributed, has_assessment};
use journal_source::js::{Re, trim};
use journal_source::re;
use serde::Deserialize;

/// A preliminary receipt or a review copy.
fn review_copy() -> &'static Re {
    re!(r"사전\s*(?:검토|심사|제출|접수)|예비\s*(?:접수|심사|제출)|가접수|검토용|초안")
}

/// The texts of a source that [`filing_source_caution`] reads.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct FilingSource {
    pub title: Field<String>,
    pub locator: Field<String>,
    pub version: Field<String>,
    pub excerpt: Field<String>,
}

impl From<&Source> for FilingSource {
    fn from(source: &Source) -> Self {
        Self {
            title: source.title.clone().into(),
            locator: Field::Given(source.locator.clone()),
            version: Field::Given(source.version.clone()),
            excerpt: Field::Given(source.excerpt.clone()),
        }
    }
}

/// Whether an article states that a document was filed, by a deadline or in final form.
fn claims_filing(claim: &str) -> bool {
    let filed = re!(r"(?:제출|접수)(?:을|를|이|가)?\s*(?:완료)?(?:했|하였|됐|되었)(?:다|습니다)[.!。]?$");
    let handed_in = re!(r"(?:자료|서류|보고서|신청서|정산서|최종본)[^.!?\n]{0,50}\s냈(?:다|습니다)[.!。]?$");
    let final_or_dated = re!(r"최종|정식|실제|기한|마감|늦게|지연|\d\s*(?:월|일)");
    let conditional_or_long = re!(r"[‘’「『]|라면|다면|경우|아니라|않았|(?:[!?。！？]|(?<!\d)\.)\s*\S");
    (filed.test(claim) || handed_in.test(claim))
        && final_or_dated.test(claim)
        && !review_copy().test(claim)
        && !attributed().test(claim)
        && !has_assessment(claim)
        && !conditional_or_long.test(claim)
}

/// Whether a clause records an actual filing. In a ledger of final filings, the clause itself need not say so.
fn records_final_filing(clause: &str, final_ledger: bool) -> bool {
    let marker = re!(r"최종|실제|정식|본접수").exec(clause).map(|m| m.start());
    if marker.is_none() && !final_ledger {
        return false;
    }
    let entry = &clause[marker.unwrap_or(0)..];
    let recorded = re!(
        r"(?:제출|접수)(?:했|하였|됐|되었|됨|[이가을를]?\s*(?:완료|마쳤)|한\s*사실을\s*확인)|(?:자료|서류|보고서|신청서|최종본)[^.!?\n]{0,50}\s냈(?:다|습니다)"
    );
    let dated = re!(
        r"(?:제출|접수)\s*(?:일(?:자|시)?|날짜)?\s*(?:\(확정\)\s*)?[:：]?\s*\d{1,4}(?:\s*(?:년|월|일)|[-./]\s*\d)"
    );
    let unsettled = re!(
        r"예정|계획|예고|여부|확인\s*중|미접수|미제출|아직|않|주장|부인|사실무근|오류|취소|(?:접수|제출)\s*전"
    );
    (recorded.test(entry) || dated.test(entry))
        && !review_copy().test(entry)
        && !attributed().test(entry)
        && !unsettled.test(entry)
}

/// A caution when a source records only a preliminary receipt or a publication date.
pub fn filing_source_caution(article_text: &str, source: &FilingSource) -> Option<&'static str> {
    if !claims_filing(trim(article_text)) {
        return None;
    }
    let disputed_role = re!(r"아님|아닌|아니다|아니었|해당\s*없|일정\s*없|등재\s*오류");
    let clause_end = re!(r"[,\n。;]|(?:[!?]|(?<!\d)\.)(?:\s|$)");
    let filing_record = re!(r"접수|제출|요약본|파일|사본|냈다");
    let publication = re!(r"(?:공개|공시|게시|공표)(?:할|될|가|를)?\s*(?:예정|일정|계획)");
    let final_record = re!(r"(?:최종|정식|실제)[^.!?\n]{0,18}(?:접수|제출)\s*(?:대장|기록|확인증)");
    let metadata: Vec<&str> = [&source.title, &source.locator, &source.version]
        .into_iter()
        .map(Field::text)
        .filter(|value| nonblank(value) && !disputed_role.test(value))
        .collect();
    let excerpt = source.excerpt.text();
    let clauses = clause_end.split(excerpt);
    let pieces: Vec<&str> =
        metadata.iter().chain(clauses.iter().filter(|text| !disputed_role.test(text))).copied().collect();
    let early = pieces.iter().any(|text| review_copy().test(text) && filing_record.test(text))
        || (metadata.iter().any(|text| review_copy().test(text)) && filing_record.test(excerpt));
    if !early && !pieces.iter().any(|text| publication.test(text)) {
        return None;
    }
    // A ledger may give preliminary and final receipts together. A reference to a
    // separate future filing is not an entry recording an actual filing.
    let final_ledger = metadata.iter().any(|text| final_record.test(text));
    if clauses.iter().any(|clause| records_final_filing(clause, final_ledger)) {
        return None;
    }
    Some(if early {
        "사전 검토용 제출·접수에 관한 기록이 있습니다. 기사에서 다룬 자료의 제출 기한과 최종 접수일을 대조하세요."
    } else {
        "자료 공개 일정이 적혀 있습니다. 기사에서 다룬 자료의 제출 기한과 실제 접수일을 대조하세요."
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caution(claim: &str, excerpt: &str) -> Option<&'static str> {
        filing_source_caution(
            claim,
            &FilingSource { excerpt: Field::Given(excerpt.into()), ..Default::default() },
        )
    }

    #[test]
    fn a_preliminary_receipt_is_not_a_final_one() {
        let claim = "가나당은 회계 보고서를 기한보다 늦게 제출했다.";
        assert!(caution(claim, "2월 1일 가접수").is_some_and(|text| text.contains("사전 검토용")));
        assert!(caution(claim, "2월 9일 공개 예정").is_some_and(|text| text.contains("공개 일정")));
        assert_eq!(caution(claim, "2월 1일 가접수, 최종 접수일 2월 9일"), None);
        assert_eq!(caution(claim, "2월 9일 접수"), None);
    }

    #[test]
    fn only_a_plain_claim_of_a_filing_is_checked() {
        for claim in ["", "가나당은 예산을 늦게 썼다.", "기한 안에 제출했다면 보고서를 제출했다."]
        {
            assert_eq!(caution(claim, "2월 1일 가접수"), None);
        }
    }
}
