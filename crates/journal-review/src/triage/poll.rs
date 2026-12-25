//! Comparisons of two shares in an opinion poll.

use crate::study;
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

/// Whether the text compares by the margin of error of a poll: 민주당이 오차범위 안에서 국민의힘을 앞섰다. A
/// measurement has such a margin, too. So a word of a poll or two parties or candidates must stand beside it.
fn has_margin_of_a_poll(text: &str) -> bool {
    if !re!(r"오차\s*범위\s*(?:\([^()]*\)\s*)?(?:밖|안|이?내)").test(text) {
        return false;
    }
    if re!(r"지지율|지지도|지지층|선호도|여론\s*조사|접전").test(text) {
        return true;
    }
    // 후보물질, 후보지 and 두 후보 물질 are no candidates. 당 ends 포도당 and 헥타르당, so the parties are listed.
    const WHOLE: &str =
        r"(?=(?:[은는이가을를도의에]|[과와]의?|보다|에게)(?![가-힣])|[,.·]|\s*(?:\d|오차|간\s|$))";
    let both = re!(format!(r"(?<![가-힣])(?:(?:두|양)\s*(?:후보|정당|당){WHOLE}|여야|양당)"));
    let name = re!(format!(
        r"([가-힣A-Za-z]+)\s*후보{WHOLE}|(국민의힘|[가-힣]*(?:민주당|신당)|진보당|정의당|공화당|여당|야당){WHOLE}"
    ));
    let names = name.match_all(text);
    let names: HashSet<&str> = names.iter().filter_map(|name| name.get(1).or_else(|| name.get(2))).collect();
    both.test(text) || names.len() > 1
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
    let margin = !study::is_measured() && has_margin_of_a_poll(text);
    // Use the preceding poll for a short follow-up about its gap, never across paragraphs.
    if !margin && !has_poll_pair(text) && !(interprets && follow_up.test(text) && has_poll_pair(previous)) {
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

    #[test]
    fn a_margin_of_error_between_two_parties_is_a_comparison() {
        for text in [
            "민주당이 오차범위 안에서 국민의힘을 앞섰다.",
            "국민의힘이 오차범위 안에서 민주당을 앞섰다.",
            "두 사람은 오차 범위 내에서 접전을 벌였다.",
            "A 후보가 B 후보를 오차범위 밖에서 따돌렸다.",
            "A 후보가 오차범위 안에서 B 후보를 제쳤다.",
            "두 후보는 오차범위 안에서 박빙이다.",
            "두 후보 간 격차는 오차범위 안이다.",
            "민주당이 국민의힘보다 오차범위 밖에서 높았다.",
            "이 후보와 김 후보는 오차범위 이내에서 다퉜다.",
            "김 후보는 이 후보와의 격차를 오차범위 안으로 좁혔다.",
            // With the shares and without 에서.
            "A 후보 42%, B 후보 38%로 오차범위 내 접전이다.",
            "김 후보 42%, 이 후보 38%로 오차범위 안이다.",
            "국민의힘 35%, 민주당 38%로 오차범위 안이었다.",
            "민주당 38%, 조국혁신당 35%로 오차범위 내다.",
            "여당 40%, 야당 38%로 오차범위 안이다.",
            // One of the words of a poll is enough.
            "민주당 지지율 42%, 개혁신당 지지율 40%로 오차범위 안에서 팽팽하다.",
            "더불어민주당 지지도 41%, 진보당 지지도 39%로 오차범위 안에서 엇비슷했다.",
            "민주당 지지율이 개혁신당 지지율보다 오차범위 안에서 높았다.",
            "민주당 지지층과 조국혁신당 지지층의 찬성 비율은 오차범위 안에서 비슷했다.",
            "두 사람의 지지율 차는 오차범위 안이다.",
        ] {
            assert!(review_hint(text, "").is_some_and(|hint| hint.contains("신뢰구간")), "{text}");
        }
        // The margin itself stands in between.
        assert!(review_hint("정 후보 31%, 오 후보 29%로 오차범위(±3.1%포인트) 안이다.", "").is_some());
        crate::study::with_measured_rules(|| {
            assert!(review_hint("민주당이 오차범위 안에서 국민의힘을 앞섰다.", "").is_none());
        });
    }

    #[test]
    fn a_margin_of_error_of_a_measurement_is_no_poll() {
        for text in [
            "오차범위 밖 우세였다.",
            "표본오차는 95% 신뢰수준에서 ±3.1%p다.",
            "격차는 오차범위 안이다.",
            "두 저울의 값은 오차범위 안에서 같았다.",
            "새 모델이 기존 모델을 오차범위 안에서 앞섰다.",
            // One name is no comparison.
            "민주당의 득표율 예측은 오차범위 안이었다.",
            "계량기의 값은 오차범위 안에 있도록 하여야 한다.",
            // 후보 inside another word, and what else 후보 can stand before.
            "신약 후보물질의 순도는 99.2%로 오차범위 안이다.",
            "이전 후보지 두 곳의 측정값은 오차범위 안이었다.",
            "매립지 후보지의 소음은 52㏈로 오차범위 안이다.",
            "1차 후보군과 2차 후보군의 측정값은 오차범위 안이었다.",
            "두 후보 물질의 농도는 오차범위 안이었다.",
            // 당 ends other words, too.
            "이 차의 리터당 연비는 오차범위 안이다.",
            "시간당 강수량은 30㎜로 예보의 오차범위 안이었다.",
            "포도당 5% 용액의 농도는 오차범위 안이었다.",
            "포도당과 유당의 농도는 오차범위 안이었다.",
            "헥타르당 3% 늘어난 수확량은 오차범위 안이다.",
            "성당과 강당의 기울기는 오차범위 안이었다.",
        ] {
            assert!(review_hint(text, "").is_none(), "{text}");
        }
    }
}
