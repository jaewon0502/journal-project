//! Units and reasons that a question asks for and a table does not print.

use crate::js::{Re, nfkc};
use crate::re;
use crate::source::lines;

struct Measure {
    unit: &'static str,
    ask: fn() -> &'static Re,
    in_source: fn() -> &'static Re,
}

const MEASURES: [Measure; 10] = [
    Measure {
        unit: "명",
        ask: || re!(r"몇\s*(?:명|사람)|인원(?:수|은|이)?\s*(?:얼마|몇)"),
        in_source: || re!(r"(?:^|[\s\d천만억(（:：／/,])명(?:[)）\s,/.·]|당|$)|인원|인구|사람\s*수|명수"),
    },
    Measure {
        unit: "가구", ask: || re!(r"몇\s*(?:가구|세대)"), in_source: || re!(r"가구|세대\s*수|세대수")
    },
    Measure { unit: "시간", ask: || re!(r"몇\s*시간"), in_source: || re!(r"시간|시수") },
    Measure {
        unit: "분",
        ask: || re!(r"(?:시간|소요|걸린|걸리|걸렸).{0,18}몇\s*분|몇\s*분(?:간|이?\s*걸)"),
        in_source: || {
            re!(r"(?:시간|소요)\s*[(（]\s*분|(?:단위\s*[:：]\s*|\d\s*)분(?:\s|간|씩|$)|분\s*\/\s*일")
        },
    },
    Measure {
        unit: "거리",
        ask: || re!(r"몇\s*(?:킬로미터|키로미터|미터|km\b)", "iu"),
        in_source: || {
            re!(r"(?:\d|단위|[(:（／/])\s*(?:[k㎞]?m\b|㎞|km\b|미터)|킬로미터|이동거리|거리\s*[(（]", "iu")
        },
    },
    Measure {
        unit: "중량",
        ask: || re!(r"몇\s*(?:톤|킬로그램|그램|[km]?g\b|t\b)", "iu"),
        in_source: || {
            re!(
                r"(?:^|[\s\d(:／/·,\[|])(?:[십백천만억]\s*)?(?:톤|킬로그램|그램|tonnes?|tons?|[km]?g|t)(?=$|[\s)／/.,\]|]|당|씩)|톤수",
                "iu"
            )
        },
    },
    Measure {
        unit: "%",
        ask: || re!(r"몇\s*(?:퍼센트|프로|%)"),
        in_source: || re!(r"%|퍼센트|백분율|백명당"),
    },
    Measure {
        unit: "일수",
        ask: || re!(r"며칠|몇\s*일(?:간|이|을|인가|이나|$)"),
        in_source: || re!(r"일수|기간\s*[(（]\s*일|\d\s*일(?:간|\s*소요)|소요일"),
    },
    Measure {
        unit: "건",
        ask: || re!(r"몇\s*건"),
        in_source: || re!(r"(?:[\d천만억(（:：／/,]|단위\s*)\s*건(?:[)）\s,/.·]|당|$)|건수|횟수"),
    },
    Measure {
        unit: "원",
        ask: || re!(r"몇\s*원|금액[이은을]?\s*얼마"),
        in_source: || re!(r"(?:[\d천만억조(（:：／/,]|단위\s*)\s*원(?:[)）\s,/.·]|당|$)|금액|금전"),
    },
];

pub fn coverage_notice(text: &str, query: &str) -> Option<String> {
    let measure = MEASURES.iter().find(|item| (item.ask)().test(query));
    let asks_reason =
        re!(r"(?:원인|이유|사유).{0,25}(?:무엇|뭐|가장|어떤|왜)|왜.{0,30}(?:했|하는|줄|늘|증가|감소)")
            .test(query);
    if measure.is_none() && !asks_reason {
        return None;
    }
    // Require visible tabular structure. Narrative can convey an amount without a unit label.
    let normalized = nfkc(text);
    let tabular = |line: &&str| re!(r"\d").test(line) && re!(r"[^\s](?:\t+| {2,}|\s*\|\s*)[^\s]").test(line);
    if lines(&normalized).iter().filter(|line| tabular(line)).count() < 2 {
        return None;
    }
    if let Some(measure) = measure.filter(|measure| !(measure.in_source)().test(&normalized)) {
        return Some(format!(
            "질문에서 묻는 단위 ‘{}’에 해당하는 표기를 찾지 못했습니다. 원표의 단위와 주석을 확인하세요.",
            measure.unit
        ));
    }
    if asks_reason && !re!(r"원인|이유|사유|때문|응답\s*(?:내용|항목)|동기").test(text) {
        return Some("질문은 이유를 묻고 있습니다. 붙여 넣은 표에서 이유를 설명하는 항목을 확인하지 못했습니다. 조사 문항이나 원문 해설을 확인하세요.".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "연도  이용자  시설\n2022  120  30\n2023  140  35";

    #[test]
    fn a_unit_the_table_never_prints_is_a_gap() {
        assert!(coverage_notice(TABLE, "이용자는 몇 명인가?").unwrap().contains("‘명’"));
        assert!(coverage_notice(TABLE, "이용자는 몇 가구인가?").unwrap().contains("‘가구’"));
        assert_eq!(coverage_notice(&format!("(단위: 명)\n{TABLE}"), "이용자는 몇 명인가?"), None);
        assert_eq!(coverage_notice(TABLE, "이용자는 얼마인가?"), None);
    }

    #[test]
    fn a_reason_needs_an_item_that_explains() {
        let question = "이용자가 줄어든 이유는 무엇인가?";
        assert!(coverage_notice(TABLE, question).is_some());
        assert_eq!(coverage_notice(&format!("{TABLE}\n응답 항목: 거리"), question), None);
    }

    #[test]
    fn prose_has_no_gap() {
        assert_eq!(coverage_notice("이용자가 2022년 120, 2023년 140이다.", "이용자는 몇 명인가?"), None);
    }
}
