//! Whether a text speaks of a plan or its outcome.

use crate::source::Source;
use journal_source::js::Re;
use journal_source::re;

/// One of two opposed readings of a document or a claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// A plan, a draft or a budget.
    Before,
    /// An outcome, a final version or spending.
    After,
}

impl Phase {
    /// `None` when neither or both readings apply.
    fn of(text: &str, before: &Re, after: &Re) -> Option<Self> {
        match (before.test(text), after.test(text)) {
            (true, false) => Some(Self::Before),
            (false, true) => Some(Self::After),
            _ => None,
        }
    }
}

/// 1 when both texts are in the same phase, -1 when in opposed ones, 0 when one has none.
pub(crate) fn agreement(a: Option<Phase>, b: Option<Phase>) -> i32 {
    match (a, b) {
        (Some(a), Some(b)) if a == b => 1,
        (Some(_), Some(_)) => -1,
        _ => 0,
    }
}

fn preliminary() -> &'static Re {
    re!(
        r"초안|시안|가안|(?:요구|요청|신청)(?:서|안|액|량|하|한|했)|제안서|건의서|사전\s*검토|심의안|계획|예정|일정|전망|예측|목표|잠정"
    )
}
fn observed() -> &'static Re {
    re!(
        r"확정|최종|승인|의결|가결|부결|실제|실적|결산|집계|관측|측정|결과|접수|제출했|준공|검수|마감|줄었다|늘었다|감소했다|증가했다"
    )
}

/// Whether a claim is about a plan or an observed outcome.
pub(crate) fn claim_phase(text: &str) -> Option<Phase> {
    Phase::of(text, preliminary(), observed())
}

/// The same for a source. A finalized plan still describes a plan, so its
/// title and location come before its version.
pub(crate) fn source_phase(source: &Source) -> Option<Phase> {
    let heading = source.heading();
    if preliminary().test(&heading) {
        Some(Phase::Before)
    } else if observed().test(&heading) {
        Some(Phase::After)
    } else {
        claim_phase(&source.version)
    }
}

/// Whether a text is about a draft or a final version.
pub(crate) fn revision_phase(text: &str) -> Option<Phase> {
    Phase::of(text, re!(r"초안|초고|잠정|가안|초기본"), re!(r"확정|최종|결정본"))
}

/// Whether a text about public money is about a budget or its spending.
pub(crate) fn budget_phase(text: &str) -> Option<Phase> {
    if !re!(r"예산|회계|편성액|지출|집행액|사업비|결산").test(text) {
        return None;
    }
    Phase::of(text, re!(r"예산안|편성|(?:요구|제출|정부|부처)안"), re!(r"집행|지출|결산"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_with_both_readings_has_no_phase() {
        assert_eq!(claim_phase("공사 계획"), Some(Phase::Before));
        assert_eq!(claim_phase("공사가 준공됐다"), Some(Phase::After));
        assert_eq!((claim_phase("계획을 승인했다"), claim_phase("도서관")), (None, None));
    }

    #[test]
    fn a_final_version_of_a_plan_is_a_plan() {
        let source =
            Source { locator: "사업 계획 1쪽".into(), version: "최종".into(), ..Source::default() };
        assert_eq!(source_phase(&source), Some(Phase::Before));
        assert_eq!(revision_phase(&source.version), Some(Phase::After));
    }

    #[test]
    fn only_public_money_has_a_budget_phase() {
        assert_eq!(
            (budget_phase("예산안"), budget_phase("예산 집행")),
            (Some(Phase::Before), Some(Phase::After))
        );
        assert_eq!(budget_phase("교육 과정 편성"), None);
    }

    #[test]
    fn opposed_phases_count_against_a_source() {
        use Phase::*;
        assert_eq!(agreement(Some(Before), Some(Before)), 1);
        assert_eq!((agreement(Some(Before), Some(After)), agreement(None, Some(After))), (-1, 0));
    }
}
