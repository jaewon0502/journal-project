//! Checks the parts of a passage that an editor marks as fact or judgment.

use crate::error::{Result, refuse};
use crate::loose::Field;
use crate::source::nonblank;
use crate::wording::{PAST, attributed};
use journal_source::js::{is_space, trim, trim_end, trim_start};
use journal_source::re;
use std::ops::Range;

/// The byte range of a phrase that occurs once in the passage and is not all of it.
pub(crate) fn strict_span(text: &str, span: &Field<String>, name: &str) -> Result<Range<usize>> {
    let span = span.text();
    let found = text.find(span).filter(|_| nonblank(span) && span == trim(span) && span != text);
    let Some(start) = found else {
        return refuse(format!("{name}을 원문 안에서 그대로 선택하세요."));
    };
    if text.rfind(span) != Some(start) {
        return refuse(format!("{name}이 두 번 나옵니다. 구분할 수 있게 앞뒤 문구를 포함하세요."));
    }
    Ok(start..start + span.len())
}

/// The parts of the text between the sorted spans.
pub(crate) fn outside(text: &str, spans: &[&Range<usize>]) -> Vec<String> {
    let (mut remainder, mut position) = (vec![], 0);
    for span in spans {
        if position < span.start {
            remainder.push(text[position..span.start].to_owned());
        }
        position = span.end;
    }
    if position < text.len() {
        remainder.push(text[position..].to_owned());
    }
    remainder
}

/// Whether the text divides into two clauses here.
fn clause_boundary(left: &str, right: &str) -> bool {
    if !nonblank(left) || !nonblank(right) {
        return true;
    }
    const SEPARATORS: [char; 7] = [',', ';', ':', '，', '；', '：', '·'];
    if trim_end(left).ends_with(SEPARATORS) || trim_start(right).starts_with(SEPARATORS) {
        return true;
    }
    if !left.ends_with(is_space) && !right.starts_with(is_space) {
        return false;
    }
    // Clause ends accepted for a separately checked span, incl. any past-tense syllable + 고 (통과시켰고).
    let clause_end =
        re!(format!(r"(?:[{}]고|으며|하며|지만|으나|는데|한데|반면|이고|되고|것은|것이)$", *PAST));
    let conjunction = re!(r"^(?:하지만|그러나|반면|그리고|한편|반대로)\s");
    clause_end.test(trim_end(left)) || conjunction.test(trim_start(right))
}

/// A substring of a quote, conditional, or denial can reverse its meaning.
/// Partial checks are for independently readable clauses separated in the original.
pub(crate) fn checked_clause(text: &str, range: &Range<usize>) -> Result<()> {
    let (left, right, span) = (&text[..range.start], &text[range.end..], &text[range.clone()]);
    if !re!(r"\p{L}").test(span) || !clause_boundary(left, span) || !clause_boundary(span, right) {
        return refuse("주체와 부정·조건을 포함해 독립적으로 대조할 절 전체를 선택하세요.");
    }
    let reported_before = re!(r"(?:에\s*(?:따르면|의하면)|(?:다는|라고|다고)\s*)[,:\s]*$");
    let reported_after = re!(r#"^(?:라고|다고|라며|다며|[”’」』"])"#);
    let condition_or_denial = re!(r"(?:라면|다면|경우|때에만|때만|전제로|조건으로|않고|아니라)[,\s]*$");
    if attributed().test(span)
        || reported_before.test(left)
        || reported_after.test(trim_start(right))
        || condition_or_denial.test(left)
    {
        return refuse("발언·조건·부정에 속한 표현은 독립된 사실 구절로 저장할 수 없습니다.");
    }
    // If speech is present, a partial fact can only be a separate clause outside it.
    if attributed().test(text) {
        let separate_end = re!(format!(r"(?:[{}]고|지만|으나|으며|하고|하며|인데|는데|했다)[,;\s]*$", *PAST));
        let separate = (attributed().test(left) && separate_end.test(left))
            || (attributed().test(right) && separate_end.test(span));
        if !separate {
            return refuse("원발언 속 주장은 발언 확인에서 내용의 별도 근거와 함께 검토하세요.");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "예산은 3억 원이고 의회는 무책임하다.";

    fn checked(text: &str, phrase: &str) -> bool {
        let range = strict_span(text, &Field::Given(phrase.into()), "확인한 사실 구절");
        range.is_ok_and(|range| checked_clause(text, &range).is_ok())
    }

    #[test]
    fn a_phrase_must_occur_once_as_written() {
        let span =
            |phrase: &str| strict_span(TEXT, &Field::Given(phrase.into()), "구절").map_err(|e| e.to_string());
        assert_eq!(span("예산은"), Ok(0..9));
        assert!(
            span(" 예산은").is_err() && span(TEXT).is_err() && span("").is_err() && span("없다").is_err()
        );
        assert!(span("은").is_ok() && span("의").is_ok_and(|range| &TEXT[range] == "의"));
        assert!(span("이").is_ok() && strict_span("가 나 가", &Field::Given("가".into()), "구절").is_err());
    }

    #[test]
    fn what_remains_keeps_its_order() {
        assert_eq!(outside("가나다라", &[&(3..6)]), ["가", "다라"]);
        assert!(outside("가나", &[&(0..3), &(3..6)]).is_empty());
    }

    #[test]
    fn a_checked_clause_is_independent() {
        assert!(checked(TEXT, "예산은 3억 원이고") && !checked(TEXT, "예산은 3억"));
        assert!(!checked("비가 오면 좋다면, 예산은 3억 원이다.", "예산은 3억 원이다."));
        assert!(!checked("시장은 “예산은 3억 원, 끝”이라고 말했다.", "예산은 3억 원"));
    }
}
