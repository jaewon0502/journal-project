//! What an editor should check in a passage, and which verdicts fit it.

mod poll;

use crate::verdict::Status;
use crate::wording::{allegation, attributed, event_fact, has_assessment, quantitative};
use journal_source::js::Re;
use journal_source::re;
use std::ops::Range;

/// What to check in a passage, and the verdicts that it allows.
pub(crate) struct Triage {
    pub hints: Vec<String>,
    pub allowed_statuses: Vec<Status>,
}

/// A short quotation followed by a case particle. Whether it is a name, `is_title` says.
fn quoted_name() -> &'static Re {
    re!(
        r#"[“"]([^“”"\n]{1,30}[^다라요까죠\s.!?])[”"](?=(?:을|를|이|가|은|는|의|과|와|에|에서|으로|로|도)(?:[\s.,]|$))"#
    )
}

fn is_title(name: &str) -> bool {
    !has_assessment(name) && ![quantitative(), event_fact(), allegation()].iter().any(|re| re.test(name))
}

/// Where the quoted names of the text stand, with their quotation marks.
pub(crate) fn quoted_names(text: &str) -> Vec<Range<usize>> {
    let quotations = quoted_name().match_all(text).into_iter();
    quotations.filter(|m| m.get(1).is_some_and(is_title)).map(|m| m.start()..m.end()).collect()
}

/// Whether the text reports speech, after quoted names are set aside.
///
/// A short quoted name followed by a case particle (“노란봉투법”을) is a title, not speech.
/// A quotation ending like a sentence (“시장은 사퇴하라”는) or carrying an evaluation,
/// a figure, an event or an allegation is always speech.
///
/// Frozen: old receipts, the source suggestions of `suggest.rs` and the rules for a fact inside
/// speech depend on this answer. A new reporting frame (공시했다, 집계했다, 조사한 결과) can add
/// a verdict in `triage`, but it must not change this function.
pub(crate) fn reports_speech(text: &str) -> bool {
    let titled = quoted_name().replace_all(text, |found| {
        let name = found.get(1).unwrap_or_default();
        if is_title(name) { format!("「{name}」") } else { found.all().to_owned() }
    });
    attributed().test(&titled)
}

/// Read a passage. `previous` is the passage before it in the same paragraph, or empty.
pub(crate) fn triage(text: &str, previous: &str) -> Triage {
    let (speech, suspicion) = (reports_speech(text), allegation().test(text));
    let (number, evaluation) = (quantitative().test(text), has_assessment(text));
    let event = event_fact().test(text);
    let mixed = evaluation && (number || event);
    let figure_hint = poll::review_hint(text, previous)
        .or_else(|| number.then(|| "수치의 기간, 단위, 분모와 비교 기준을 확인하세요.".into()));
    let hint = |shown: bool, hint: &str| shown.then(|| hint.to_owned());
    let hints = [
        hint(
            speech,
            "누가 누구에 대해 어떤 말을 했는지 원발언과 대조하세요. 발언 내용 자체의 사실성은 별도 쟁점입니다.",
        ),
        hint(suspicion, "의혹 제기·수사·확정 판단의 단계, 당사자의 답변과 추가 근거를 확인하세요."),
        figure_hint,
        hint(evaluation, "평가·비판의 주체와 강도를 보존하고 확인할 사실이 함께 있는지 살펴보세요."),
        hint(mixed, "같은 문장에 확인할 사실과 평가 표현이 있습니다. 확인한 구절을 지정하세요."),
    ];
    use Status::*;
    let unproven = re!(r"의혹|혐의|의심|용의자");
    let proceeding = re!(
        r"기소(?:했|됐|되었|유예)|무죄.{0,8}(?:선고|판결|확정)|유죄.{0,8}(?:선고|판결|확정)|공소.{0,4}제기|수사.{0,5}(?:착수|개시)|수사\s*중|불송치|불기소|구속영장.{0,8}(?:청구|발부|기각)"
    );
    // An evaluative word must not turn a reported allegation into a checkable fact span.
    let allowed_statuses = if speech || (unproven.test(text) && !proceeding.test(text)) {
        vec![Attribution, Partial, Held, Contradicted]
    } else if mixed {
        vec![Mixed, Partial, Held, Contradicted]
    } else if number || event || suspicion {
        vec![Fact, Partial, Held, Contradicted, Mixed]
    } else if evaluation {
        vec![Opinion, Mixed, Partial, Held, Contradicted]
    } else {
        Status::ALL.to_vec()
    };
    Triage { hints: hints.into_iter().flatten().collect(), allowed_statuses }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_status(text: &str) -> Status {
        triage(text, "").allowed_statuses[0]
    }

    #[test]
    fn a_quoted_name_is_not_speech() {
        assert!(!reports_speech("국회가 “노란봉투법”을 논의했다."));
        assert!(
            reports_speech("국회가 “악법”을 논의했다.")
                && reports_speech("“시장은 사퇴하라”는 구호가 나왔다.")
        );
        let text = "의회가 “악법”을, 시장이 \"청년수당\"을 논의했다.";
        let names: Vec<_> = quoted_names(text).into_iter().map(|name| &text[name]).collect();
        assert_eq!(names, ["\"청년수당\""]);
    }

    /// Old receipts hold a fact on such rows without a second source.
    #[test]
    fn a_filing_or_a_survey_is_not_speech() {
        for text in [
            "회사는 매출 30억 원을 공시했다.",
            "연구원은 올해 성장률을 2.1%로 전망했다.",
            "통계청은 출생아를 23만 명으로 집계했다.",
            "센터가 조사한 결과 이용자는 300명이었다.",
            "시는 피해액을 5억 원으로 추산했다.",
        ] {
            assert!(!reports_speech(text) && !crate::reading::read(text).speech, "{text}");
            assert_eq!(first_status(text), Status::Fact, "{text}");
        }
    }

    #[test]
    fn the_wording_decides_the_first_verdict() {
        assert_eq!(first_status("시장은 “예산이 부족하다”고 말했다."), Status::Attribution);
        assert_eq!(first_status("시장의 횡령 의혹이 있다."), Status::Attribution);
        assert_eq!(first_status("검찰은 횡령 혐의로 시장을 기소했다."), Status::Fact);
        assert_eq!(first_status("의회는 무책임하게 예산을 삭감했다."), Status::Mixed);
        assert_eq!(first_status("무책임한 태도다."), Status::Opinion);
        assert_eq!(triage("회의가 열렸다.", "").allowed_statuses, Status::ALL);
    }

    #[test]
    fn each_kind_of_wording_has_a_hint() {
        let hints = |text| triage(text, "").hints.len();
        assert_eq!((hints("회의가 열렸다."), hints("참여자는 50명이다.")), (0, 1));
        assert_eq!(hints("의회는 무책임하게 예산 3억 원을 삭감했다."), 3);
    }
}
