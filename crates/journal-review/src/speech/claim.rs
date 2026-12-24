//! Finds the one statement of a speaker that evidence can contradict.

use super::{SpeechScope, only_reports, quotations};
use crate::wording::{attributed, has_assessment};
use journal_source::js::trim;
use journal_source::re;

/// The one assertion inside a speech that can be contradicted as a whole.
///
/// `text` is the passage with its quotation marks unified.
pub(crate) fn single_assertion(original: &str, text: &str, scope: &SpeechScope) -> Option<String> {
    if scope.all_nonfactual || scope.frame_fact || !attributed().test(original) {
        return None;
    }
    let quoted = text.contains(['“', '”', '"']);
    let assertion = if quoted { quoted_assertion(text) } else { reported_assertion(text) }?;
    if !is_complete(assertion, quoted) || has_assessment(assertion) || makes_another_claim(assertion) {
        return None;
    }
    Some(if quoted { assertion } else { original }.to_owned())
}

/// The words of the only quotation, when the sentence affirms them.
fn quoted_assertion(text: &str) -> Option<&str> {
    let question_or_condition = re!(r"[?？]|다면|라면|조건으로|가정해");
    let quote = quotations(text).into_iter().next()?;
    let (before, after) = (trim(&text[..quote.start()]), trim(quote.rest()));
    // The reporting tail must itself affirm this utterance. A final "밝혔다" alone
    // also matches "말한 적이 없다고 밝혔다", which reverses the inner quotation.
    let one_quotation = text.matches(['“', '”', '"']).count() == 2;
    (one_quotation && only_reports(after) && !question_or_condition.test(before))
        .then(|| trim(quote.get(1).unwrap_or_default()))
}

/// The words of an indirect report, with its speaker.
fn reported_assertion(text: &str) -> Option<&str> {
    let report = re!(r"^(.+(?:다|아니라))(고\s*[^\s]+[.!。！]?)$").exec(text)?;
    let report_inside = re!(r"(?:말|주장|밝|전|답|발언)(?:하지|하였|했|한|혔|힌|했다던)|(?:다고|라고)\s");
    let told = report.get(1)?;
    (only_reports(report.get(2)?) && !report_inside.test(told)).then_some(told)
}

/// Whether the words make a complete declarative statement.
///
/// Korean reports frequently omit the copula for a named, measured quantity.
/// A bare number, document title or noun phrase does not identify a proposition.
fn is_complete(assertion: &str, quoted: bool) -> bool {
    let named_measurement = re!(
        r"[가-힣](?:은|는|이|가)\s+(?:[약총]\s*)?\d[\d,.]*\s*(?:천|만|억|조)?\s*(?:원|명|건|석|곳|표|개|[%％]|퍼센트)[.!。！]?$"
    );
    let declarative = re!(r"(?:다|[았었였했됐]어요|이에요|예요)[.!。！]?$");
    let not_asserted = re!(
        r"[?？]|겠|(?:을|할|될|일)\s*(?:것|계획|방침|예정|전망)|약속(?:한|했|드)|(?:라면|다면|이면|경우에는)|해야\s*(?:한|합)"
    );
    let denies_a_noun = !quoted && assertion.ends_with("아니라");
    (declarative.test(assertion) || named_measurement.test(assertion) || denies_a_noun)
        && !not_asserted.test(assertion)
}

/// Whether the words hold a second claim. Commas and periods inside numbers do not divide claims.
fn makes_another_claim(assertion: &str) -> bool {
    let decimal_point = re!(r"(?<=\d)\.(?=\d)");
    let separator = re!(
        r"(?:,(?!\d)|(?<!\d),)|[，、;；]|[.!。！]\s*\S|(?:[았었였했됐이하되]고|지만|으나|이며|으며|면서|는데|은데|반면)\s"
    );
    let second_quantity = re!(
        r"\d[\d.,]*\s*(?:[%％]|억|조|원|명|건|표|석|곳)[^.!?]{0,60}\s+[가-힣]+(?:은|는|이|가)\s+\d[\d.,]*\s*(?:[%％]|억|조|원|명|건|표|석|곳)"
    );
    separator.test(&decimal_point.replace_all(assertion, |_| String::new()))
        || second_quantity.test(assertion)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(text: &str) -> Option<String> {
        single_assertion(text, text, &SpeechScope::read(text))
    }

    #[test]
    fn a_quotation_gives_its_own_words() {
        assert_eq!(claim("시장은 “참여자는 50명이다.”라고 말했다."), Some("참여자는 50명이다.".into()));
        assert_eq!(claim("시장은 “참여자는 50명”이라고 말했다."), Some("참여자는 50명".into()));
    }

    #[test]
    fn an_indirect_report_gives_the_whole_sentence() {
        let text = "시장은 참여자가 1.5배라고 말했다.";
        assert_eq!(claim(text), None);
        let text = "시장은 참여자가 50명이었다고 말했다.";
        assert_eq!(claim(text).as_deref(), Some(text));
    }

    #[test]
    fn anything_but_one_affirmed_statement_is_refused() {
        for text in [
            "시장은 “참여자는 50명이고 예산은 3억 원이다.”라고 말했다.",
            "시장은 “참여자는 50명이다.”라고 말한 적이 없다고 밝혔다.",
            "시장은 “참여자는 50명일 것이다.”라고 말했다.",
            "시장은 “참여자는 50명이다.”, “끝났다.”라고 말했다.",
            "시장은 “부당하다.”라고 말했다.",
            "참여자는 50명이다.",
        ] {
            assert_eq!(claim(text), None, "{text}");
        }
    }
}
