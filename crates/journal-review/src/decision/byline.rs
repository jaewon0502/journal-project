//! Knows the lines that make no claim.

use crate::study;
use crate::triage::reports_speech;
use crate::wording::{accuses, allegation, event_fact, keeps_records, quantitative};
use journal_source::js::trim;
use journal_source::re;
use journal_source::transcript::FULL_NAME as NAME;

/// Whether the text is only a byline, a credit or a contact line.
///
/// A positive match. A caption, a label, a headline or a name with a title can state something
/// without a verb (국장 해임, 사진=끊긴 도로, 해임 감독), so it does not count. A credit counts only
/// with a writer or a source, and a source only by its ending. `triage` and `decide` both ask here.
pub(crate) fn is_byline_or_credit(text: &str) -> bool {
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
        && (url
            || (!parts.is_empty() && parts.iter().all(|part| line.test(part)))
            || (!study::is_measured() && is_credit_of_an_agency(trim(text))))
}

/// Whether the whole line is one of the usual credits without a word such as 사진 or 제공: a news or
/// photo agency, a designer, the offices after 자료, or a copyright line. The agencies are a closed
/// list, because any other word alone (하늬구청, 정보통신) can be a heading. After ⓒ any short name
/// counts when the line also forbids copies. The article is cut after the full stop of ⓒ 하늬경제.
/// 무단 전재 금지, and there the word 저작권자 shows what the first part is.
fn is_credit_of_an_agency(line: &str) -> bool {
    const AGENCY: &str = r"(?:연합뉴스(?:TV)?|뉴시스|뉴스1|News1|뉴스핌|AP|AFP|UPI|EPA|로이터|신화(?:통신)?|(?:사진)?공동취재단|교도(?:통신)?|타스(?:통신)?|게티이미지(?:뱅크|코리아|스)?|셔터스톡)";
    const CREDIT: &str = "(?:사진|그래픽|영상|일러스트|삽화|자료|출처)";
    const BAN: &str = r"무단\s*전재(?:\s*(?:및|,|·|-|재?배포|복사|이용|활용|AI\s*학습))+\s*금지";
    let credit = re!({
        let agencies = format!(r"{AGENCY}(?:\s*[=·,/]?\s*{AGENCY}){{0,2}}");
        format!(
            r"^/?\s*(?:{CREDIT}\s*[=:]\s*)?(?:\d{{4}}\.\s?\d{{1,2}}\.\s?\d{{1,2}}\.?\s*/?\s*)?{agencies}(?:\s제공)?(?:\s*[ⓒ©]\s*{agencies})?(?:\s{NAME}\s?기자)?$|^[가-힣]{{2,5}}\s?=\s?{agencies}$|^{CREDIT}\s*[=:]\s*(?:{NAME}|[가-힣]모)\s디자이너$|^(?:저작권자\s*)?(?:Copyright\s*)?(?:ⓒ|©|\([cC]\))\s*(?:{agencies}|[가-힣A-Za-z]+(?:뉴스|통신|일보|신문|방송))[.,]?(?:\s*{BAN})?(?:\s*All rights reserved)?\.?$|^All rights reserved\.?$|^{BAN}\.?$"
        )
    });
    let owned = re!({
        const MARK: &str = r"(?:ⓒ|©|\([cC]\))\s*";
        const NAME: &str = "[가-힣A-Za-z0-9&·]+";
        const RESERVED: &str = r"All\s+[Rr]ights\s+[Rr]eserved[.,]?";
        const COPIES: &str = r"무단\s*전재[^.]{0,40}금지";
        format!(
            r"^(?:저작권자\s*)?(?:Copyright\s*)?{MARK}[가-힣A-Za-z0-9.,&·()\s]{{2,45}}?(?:{RESERVED}|\s*(?:{RESERVED}\s*)?{COPIES}\.?)$|^(?:저작권자|Copyright)\s*{MARK}{NAME}(?:\s{NAME})?\.$"
        )
    });
    let offices = re!(r"^(?:자료|출처)(?:\s*제공)?\s*[=:]\s*([가-힣]+(?:\s*[,·]\s*[가-힣]+)*)$").exec(line);
    let bare = line.trim_start_matches(['<', '[', '(']).trim_end_matches(['>', ']', ')']);
    credit.test(bare)
        || owned.test(bare)
        || offices
            .and_then(|found| found.get(1))
            .is_some_and(|names| names.split([',', '·']).map(trim).all(keeps_records))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_study_keeps_the_credits_that_it_was_measured_with() {
        study::with_measured_rules(|| {
            assert!(is_byline_or_credit("사진=연합뉴스") && !is_byline_or_credit("연합뉴스"));
        });
    }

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
            "/연합뉴스",
            "연합뉴스",
            "AP 연합뉴스",
            "(로이터=연합뉴스)",
            "그래픽=김모 디자이너",
            "게티이미지뱅크",
            "자료: 통계청",
            "자료=고용노동부·한국은행",
            "2023.12.4/뉴스1",
            "2023.12.4/뉴스1 ⓒ News1 김하나 기자",
            "ⓒ 하늬신문, 무단전재 및 재배포 금지",
            "<저작권자(c) 연합뉴스, 무단 전재-재배포, AI 학습 및 활용 금지>",
            "<저작권자 ⓒ 하늬1코리아, 무단전재 및 재배포 금지>",
            "저작권자 © 하늬신문사, 무단 전재 및 재배포 금지",
            "[ⓒ 하늬경제 & hanui.example, 무단 전재, 재배포 및 AI학습 이용 금지]",
            "<ⓒ세상을 보는 눈, 하늬경제(www.hanui.example) 무단전재 배포금지>",
            "ⓒ 하늬경제, All Rights Reserved. 무단 전재, 재배포 금지",
            "<저작권자ⓒ 믿음직한 하늬통신사.",
            "Copyright ⓒ 하늬데일리.",
            "All rights reserved.",
            "무단 전재 및 재배포 금지.",
            "무단 전재, 재배포 및 AI학습 이용 금지",
            "하늬=뉴스1",
            "워싱턴=AP/뉴시스",
            "사진공동취재단",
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
            "연합뉴스 매각 확정",
            "연합뉴스 파업",
            "뉴스1 김하나 기자 해임",
            "뉴스1 해임 기자",
            "연합뉴스 사장 구속",
            "AP 통신망 마비",
            "게티이미지뱅크 해킹",
            "그래픽=무너진 디자이너",
            "김하나 디자이너",
            "자료: 통계청 발표 실업률 3%",
            "자료: 통계청 폐지",
            "자료: 도로 침수",
            "2023.12.4",
            "ⓒ 하늬신문 폐간",
            "ⓒ 파산한 하늬일보",
            "ⓒ 하늬경제",
            "무단 전재 금지 소송",
            "무단 전재 업체에 배포 금지",
            "하늬경제, 무단 전재 및 재배포 금지",
            "ⓒ 하늬경제, 무단 전재 및 재배포 금지 어긴 업체 고발",
            "저작권자 ⓒ 하늬경제 사장 구속",
            "시장 사퇴=뉴스1",
            "사진공동취재단 철수",
            "무단 전재 및 재배포 금지 위반.",
            "하늬구청",
            "",
        ] {
            assert!(!is_byline_or_credit(line), "{line}");
        }
    }
}
