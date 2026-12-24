//! Comparisons of two shares in an opinion poll.

use journal_source::re;
use std::collections::HashSet;

/// Whether the text compares two candidates or parties.
fn has_poll_pair(text: &str) -> bool {
    let support = re!(r"지지율|지지도|(?:후보|정당)\s*선호도").test(text);
    let both = re!(r"(?:두|양)\s*(?:후보|정당)|(?:후보|정당)\s*간|여야|양당");
    if support && both.test(text) {
        return true;
    }
    let poll = re!(r"여론\s*조사|출구\s*조사");
    if !support && !poll.test(text) {
        return false;
    }
    let letter_after = re!(r"후보\s+([A-Z]\d*)(?![A-Za-z\d])");
    let named = letter_after.replace_all(text, |m| format!("{} 후보", m.get(1).unwrap_or_default()));
    let option = re!(
        r"(?<![\p{L}\d])([가-힣A-Za-z\d]+\s+후보|여당|야당)(?:는|은|이|가|의|와|과|도)?(?=$|[\s.,，·])\s*(\d+(?:\.\d+)?\s*(?:[%％]|퍼센트)(?!\s*(?:[pP]|포인트)))?"
    );
    let labels: HashSet<String> = option
        .match_all(&named)
        .iter()
        .filter(|m| support || m.get(2).is_some())
        .map(|m| re!(r"\s+").replace_all(m.get(1).unwrap_or_default(), |_| String::new()))
        .collect();
    labels.len() >= 2
}

/// What to check when the text interprets or compares poll results.
pub(super) fn review_hint(text: &str, previous: &str) -> Option<String> {
    let interpretation = re!(
        r"(?:표본\s*오차(?:\s*범위)?|오차\s*범위)(?:를|의|에서)?\s*(?:밖|안|이?[내외]|벗어|넘)|통계적(?:으로)?\s*유의(?:한|하|했|미|성)"
    );
    let share = re!(r"\d\s*(?:[%％]|퍼센트)(?!\s*(?:[pP]|포인트))");
    let reported_gap = re!(
        r"(?:지지율|지지도|선호도)(?:의)?\s*(?:격차|차이)(?:는|가|은|이)?\s*\d+(?:\.\d+)?\s*(?:[%％]|퍼센트)\s*(?:[pP]|포인트)(?=\s*(?:[.,!?。]|$|이?다|였|이었|입니다|로\s*(?:집계|조사|발표|나타)))"
    );
    let follow_up =
        re!(r"^(?:(?:(?:두|양)\s*(?:후보|정당)(?:\s*간|의)?|이|그)\s*)?(?:격차|차이)|^오차\s*범위");
    let interprets = interpretation.test(text);
    if !interprets && share.match_all(text).len() < 2 && !reported_gap.test(text) {
        return None;
    }
    // Use the preceding poll for a short follow-up about its gap, never across paragraphs.
    if !has_poll_pair(text) && !(interprets && follow_up.test(text) && has_poll_pair(previous)) {
        return None;
    }
    let observed = "조사표에서 두 비율의 조사 시점·응답자 집단·문항이 같은지 확인하고, 표에 나온 값의 차이를 퍼센트포인트(%p)로 대조하세요.";
    Some(if interprets {
        format!(
            "{observed} 우열을 통계적으로 판단한 표현은 두 비율 격차의 신뢰구간이나 검정 결과를 확인하세요. 조사 전체의 표본오차만으로는 판단할 수 없습니다."
        )
    } else {
        observed.to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLL: &str = "여론조사에서 가 후보 45%, 나 후보 40%를 얻었다.";

    #[test]
    fn a_comparison_needs_two_options() {
        assert!(has_poll_pair(POLL) && has_poll_pair("후보 A와 후보 B의 지지율이다."));
        assert!(
            !has_poll_pair("여론조사에서 가 후보 45%를 얻었다.") && !has_poll_pair("찬성 45%, 반대 40%다.")
        );
    }

    #[test]
    fn a_follow_up_uses_the_poll_before_it() {
        let follow_up = "격차는 오차범위 안이다.";
        assert!(review_hint(follow_up, "").is_none());
        assert!(review_hint(follow_up, POLL).is_some_and(|hint| hint.contains("신뢰구간")));
        assert!(review_hint(POLL, "").is_some_and(|hint| !hint.contains("신뢰구간")));
    }
}
