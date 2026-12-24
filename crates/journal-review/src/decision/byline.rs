//! Knows the lines that make no claim.

use crate::triage::reports_speech;
use crate::wording::{accuses, allegation, event_fact, quantitative};
use journal_source::js::trim;
use journal_source::re;

/// Whether the text is only a byline, a credit or a contact line.
///
/// A positive match. A caption, a label, a headline or a name with a title can state something
/// without a verb (국장 해임, 사진=끊긴 도로, 해임 감독), so it does not count. A credit counts only
/// with a writer or a source, and a source only by its ending. `triage` and `decide` both ask here.
pub(crate) fn is_byline_or_credit(text: &str) -> bool {
    // 구속 기자 and 한심한 기자 are no names.
    const NAME: &str = r"(?:[김이박최정강조윤장임한오서신권황안송전홍유고문양손배백허남심노하곽성차주우구민류나진지엄채원천방공현함변염여추도소석선설마길연위표명기반왕금옥육인맹제모탁국어은편용][가-힣]{2}|(?:남궁|황보|제갈|선우|독고)[가-힣]{1,2})(?<![한된던는긴친킨의를적])";
    const WRITER: &str =
        r"(?:(?:인턴|수습|객원|선임|전문|사진|영상)\s*)?(?:기자|특파원|PD|피디|앵커|논설위원|편집위원)";
    const CREDIT: &str = r"(?:사진|그래픽|영상|일러스트|삽화|촬영|글|자료|출처|취재|편집|번역)";
    const AGENCY: &str = r"(?:[가-힣A-Za-z]*(?:뉴스|통신|일보|신문|방송|[시군구도]청|교육청|경찰청|소방청|기상청)|AP|AFP|로이터|EPA|KBS|MBC|SBS|YTN)";
    const GIVER: &str = r"(?:[가-힣A-Za-z]+\s)?[가-힣A-Za-z]*(?:(?<!도)시|군|구|도|의회|소방서|경찰서|본부|재단|공단|공사|협회|위원회|박물관|미술관|도서관|구단|연맹|대학교|연구원|연구소)|독자|시민|유족|경찰|검찰|제보자|본인";
    // One word: a caption such as 침수된 지하도 has more, and 출입구 is no district.
    const OFFICE: &str = r"(?!(?:출입|비상|배수|하수|분화|개찰|돌파|탈출|대피)구$|[가-힣]*도시$)(?:[가-힣]{2,}시|[가-힣]+[군구]|(?:경기|강원|충청[남북]|전라[남북]|경상[남북]|제주)도|[가-힣]+(?:[시군구도]청|의회|소방서|경찰서|본부|재단|공단|공사|협회|위원회|박물관|미술관|도서관|대학교|연구원|연구소|교육부|환경부|국방부|국토부|복지부))";
    const DRAWN: &str = r"(?:그래픽|일러스트|삽화|영상|촬영|글|취재|편집|번역)";
    let line = re!(format!(
        r"^(?:\([^()=]{{2,20}}=[^()=]{{2,20}}\)\s*)?(?:(?:{CREDIT}(?:\s*[·,]\s*{CREDIT})*\s*[=:]?|{AGENCY})\s+)?{NAME}(?:\s*[·,]\s*{NAME})*\s*(?:[가-힣]{{2,4}}부\s+)?{WRITER}(?:\s*=|\s+\S+@\S+)?$|^{DRAWN}\s*[=:]\s*{NAME}$|^{CREDIT}\s*(?:제공\s*)?[=:]\s*(?:{AGENCY}|{OFFICE})$|^(?:{AGENCY}|{OFFICE})\s*제공$|^{CREDIT}\s*[=:]\s*(?:{AGENCY}|{NAME}\s*(?:{WRITER}|작가))$|^{CREDIT}\s*[=:]\s*(?:{AGENCY}|{GIVER})\s*제공$|^(?:{CREDIT}\s*[=:]\s*)?(?:{AGENCY}|{GIVER})\s*(?:자료\s*사진|캡처|갈무리)$|^(?:(?:제보|문의|이메일|전화|연락처)\s*[=:]?\s*)?(?:\S+@\S+|https?://\S+|0\d{{1,2}}-\d{{3,4}}-\d{{4}})$|^무단\s*전재(?:\s*및|,|·)?\s*재배포\s*금지$"
    ));
    let marks = re!(r"^[\[(<〈]([^\[\]()<>〈〉]*)[\])>〉]$");
    let bare = marks.replace_first(trim(text), |m| m.get(1).unwrap_or_default().to_owned());
    let parts: Vec<_> = bare.split(['/', '|']).map(trim).filter(|part| !part.is_empty()).collect();
    let claims = [quantitative(), event_fact(), allegation()].iter().any(|sign| sign.test(text));
    let url = re!(r"^https?://\S+$").test(&bare);
    !claims
        && !accuses(text)
        && !reports_speech(text)
        && (url || (!parts.is_empty() && parts.iter().all(|part| line.test(part))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_line_about_the_article_itself_makes_no_claim() {
        for line in [
            "김하나 기자",
            "김하나 기자 hana@press.example",
            "(해솔=가상뉴스) 김하나·박두리 기자 =",
            "사진=가상 도서관 제공",
            "[사진=해솔구 제공]",
            "제보 hana@press.example",
            "https://press.example/a/b",
            "무단 전재 및 재배포 금지",
            "글·사진 김하나 기자",
            "하늬신문 김하나 기자",
            "김하나 문화부 기자",
            "사진 제공=하늬구",
            "[사진=하늬구]",
            "[사진=서울시]",
            "그래픽=이수지",
            "일러스트=김하나",
            "하늬구 제공",
            "서울시 제공",
        ] {
            assert!(is_byline_or_credit(line), "{line}");
        }
        for line in [
            "해솔구, 청사 이전 확정",
            "회의가 열렸다.",
            "화재가 발생했다.",
            "국장이 사임했다.",
            "국장 해임",
            "시장 전격 사퇴",
            "차량 7대 파손",
            "사망자 열두 명",
            "기온 31도",
            "참가비 5달러",
            "공사가 두 달 늦어졌다.",
            "시장, 뒷돈 받아",
            "법원, 신청 기각",
            "의회는 무책임하다.",
            "사진=끊긴 도로",
            "사진=침수된 지하도",
            "사진=무너진 출입구",
            "사진=출입구",
            "사진=김하나",
            "김하나 해임부 기자 구속",
            "하늬구 예산 제공",
            "무너진 하늬구 제공",
            "김하나 기자 해임",
            "“예산이 부족하다”",
            "급식 해솔구 제공",
            "구속 기자",
            "한심한 기자",
            "",
        ] {
            assert!(!is_byline_or_credit(line), "{line}");
        }
    }
}
