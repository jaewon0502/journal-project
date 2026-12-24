//! Separates the words of a speaker from the sentence that quotes them.

use super::quotations;
use crate::source::nonblank;
use crate::wording::{allegation, event_fact, forecast, has_assessment, quantitative, reporting_verb};
use journal_source::re;

/// What a quoting sentence covers.
pub(crate) struct SpeechScope {
    pub has_forecast: bool,
    /// Every clause is a judgment or an expectation.
    pub all_nonfactual: bool,
    pub quotes: Vec<String>,
    /// The words outside the quotations state a fact of their own.
    pub frame_fact: bool,
}

/// The words outside the quotations that can make a claim of their own.
///
/// A date places a speech in time. An outside amount, allegation or event
/// ("의회가 3억 원을 삭감하자 시장은 …") can instead make an independent claim.
/// Remove the speaker's bare name and the final speech verb, not everything
/// after the quote: a second action or reported figure can follow it.
fn frame_words(text: &str) -> String {
    let speaker = re!(r#"(?<!\S)[가-힣]+(?:은|는|이|가)\s+(?=[“"])"#);
    let quotation = re!(r#"[“"][^“”"]+[”"]"#);
    let vote = re!(r"[가-힣]+에(?:도|는)?\s+(?:찬성|반대)했다[.!?]?$");
    let frame = speaker.replace_all(text, |_| String::new());
    let frame = quotation.replace_all(&frame, |_| " ".into());
    let frame = vote.replace_first(&frame, |_| String::new());
    reporting_verb().replace_first(&frame, |_| String::new())
}

fn states_fact(frame: &str) -> bool {
    let relative_quantity = re!(
        r"절반|반값|반액|과반|(?:\d+|[일이삼사오육칠팔구십백천만]+)분의\s*(?:\d+|[일이삼사오육칠팔구십백천만]+)|(?<![가-힣])(?:한|두|세|네|다섯|여섯|일곱|여덟|아홉|열|[일이삼사오육칠팔구십백천만]+)\s*배(?=$|[\s\p{P}]|가|나|는|를|만|로|라|인|였|이|에|씩|다|일|임|입|의|보다|와)"
    );
    let amount = re!(r"\d\s*(?:[%％]|퍼센트|명|건|만|억|조|원|배|표|석|점|곳)");
    [allegation(), event_fact(), relative_quantity, amount].iter().any(|re| re.test(frame))
}

impl SpeechScope {
    pub fn read(text: &str) -> Self {
        // Without quotation marks, a calendar date right after the speaker belongs to the frame,
        // not the claim. A duration (3일 만에, 10일 넘게) is part of what is reported.
        let date_of_speech = re!(
            r"^(\S+(?:\s\S+)?(?:은|는)\s+)(?:지난\s*)?(?:\d{4}년\s*)?(?:\d{1,2}월\s*)?\d{1,2}일(?!\s*(?:만|넘게|째|간|동안|이상|연속|가량|여|사이|내내|남짓|이내|안|뒤|후))\s+"
        );
        let clause_end = re!(r"[,;]|(?:였고|했고|됐고|었고|았고|이며|지만|으나|으며|이고)\s+");
        let quotes: Vec<String> =
            quotations(text).iter().filter_map(|m| m.get(1)).map(str::to_owned).collect();
        let content = if quotes.is_empty() {
            date_of_speech.replace_first(text, |m| m.get(1).unwrap_or_default().to_owned())
        } else {
            quotes.join(", ")
        };
        let clauses: Vec<_> = clause_end.split(&content).into_iter().filter(|part| nonblank(part)).collect();
        // A projection may contain numbers. An observed fact in the same quote still needs evidence.
        let nonfactual = |part: &&str| {
            let judgment = has_assessment(part) && !quantitative().test(part) && !event_fact().test(part);
            !allegation().test(part) && (forecast().test(part) || judgment)
        };
        let frame_fact = !quotes.is_empty() && states_fact(&frame_words(text));
        Self {
            has_forecast: clauses.iter().any(|part| forecast().test(part)),
            all_nonfactual: !frame_fact && !clauses.is_empty() && clauses.iter().all(nonfactual),
            quotes,
            frame_fact,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fact_outside_the_quotation_is_a_claim_of_its_own() {
        assert!(!SpeechScope::read("시장은 3일 “예산이 부족하다”고 말했다.").frame_fact);
        assert!(SpeechScope::read("의회가 3억 원을 삭감하자 시장은 “부당하다”고 말했다.").frame_fact);
        assert!(!SpeechScope::read("시장은 예산 3억 원이 부족하다고 말했다.").frame_fact);
    }

    #[test]
    fn judgments_and_expectations_are_not_facts() {
        let scope = SpeechScope::read("시장은 “무책임하다, 이용자는 50명으로 늘어날 것이다”라고 말했다.");
        assert!(scope.has_forecast && scope.all_nonfactual);
        let scope = SpeechScope::read("시장은 “무책임하다, 이용자는 50명이다”라고 말했다.");
        assert!(!scope.has_forecast && !scope.all_nonfactual);
    }
}
