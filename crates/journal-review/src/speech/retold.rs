//! Tells whether the excerpt of a source is a record, or tells again what somebody said.
//!
//! `reading::retells_speech` belongs to the word rules and is wider and narrower than this: it
//! takes a record for speech (접수 대장에 따르면 …) and misses short forms (420명 - 대변인). Here
//! only a clear retelling by a person or an office is refused. The editor decides the rest.

use super::telling::SAID;
use crate::reading::retells_speech;
use journal_source::re;

/// A word that ends in the name of an office or a role that speaks.
const SPEAKER: &str = r"(?:대변인|(?<!전통|재래|수산|도매|주식|부동산|노동|농산물|축산물|증권|금융)시장|구청장|군수|지사|장관|차관|국장|과장|팀장|실장|부장|청장|처장|원장|위원장|의장|의원|위원|총리|대통령|대표|회장|(?<!공)사장|이사장|본부장|단장|소장|센터장|관장|교장|총장|서장|교수|변호사|관계자|담당자|책임자|당국자|전문가|보좌관|비서관|수석|주무관|사무관|기자|목격자|제보자|(?<=\s)측|(?<=[가-힣]\s)씨)(?:들)?(?:\s측)?";

/// What an excerpt can show about words that somebody said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retelling {
    /// Nothing in it names a speaker.
    No,
    /// It may tell the words again, or be a record that names a person or an announcement.
    Unclear,
    /// It tells what a person or an office said.
    Yes,
}

/// Whether an excerpt tells again what somebody said.
pub fn retelling(excerpt: &str) -> Retelling {
    // An editor may put the whole excerpt in quotation marks.
    let whole = re!(r#"^\s*[“"]([^“”"]+)[”"]\s*$"#).exec(excerpt);
    let excerpt = whole.as_ref().and_then(|quote| quote.get(1)).unwrap_or(excerpt);
    if tells_speech(excerpt) {
        Retelling::Yes
    } else if retells_speech(excerpt) || names_a_speaker(excerpt) {
        Retelling::Unclear
    } else {
        Retelling::No
    }
}

fn tells_speech(excerpt: &str) -> bool {
    // 늘었다고 …, 420명이라며 …, “…”고 …. A written entry (…라고 적혀 있다) and a name (…라고
    // 불리는) are no speech.
    let quoting = re!(
        r#"(?:[가-힣][다라냐자]|[”"’'」』](?:이?라)?)(?:고|며|면서)[,\s]\s*(?!(?:[^\s.]+\s+){0,3}?(?:적[혀힌었]|쓰여|쓰인|씌어|기재|기록|표기|표시|명시|규정|나와\s있|돼\s있|되어\s있|불리|불린|부르|부른))[^\s\d]|[다라]고[.…]?\s*$"#,
        "mu"
    );
    // 늘었다는 대변인의 말, 420명이라는 게 대변인의 설명
    let statement = re!(format!(
        r"[가-힣][다라냐자]는\s+(?:[^\s.]+\s+){{0,3}}?(?<!\d월\s|\d년\s){SAID}(?![가-힣])|[가-힣][다라냐자]는\s+(?:[^\s.]+\s+){{0,3}}?{SAID}(?:이|을|를|은|도|에|대로|로)|[가-힣][다라]는\s+(?:[^\s.]+\s+)?{SPEAKER}"
    ));
    // 대변인 말대로, 대변인의 설명에 따르면; at the end of a line 대변인 주장, [대변인 설명], - 대변인
    let credit = re!(
        format!(
            r"{SPEAKER}(?:의)?\s*{SAID}(?:대로|처럼|에\s*(?:따르면|의하면)|으?로는)|{SPEAKER}(?:의)?\s*{SAID}\s*[\])）】.]*\s*$|(?:[-–—―/]|[\[(（【])\s*(?!담당|작성|확인|결재|서명|승인|검토|문의)(?:[^\s,]+\s+){{0,2}}?[^\s,\d]*{SPEAKER}\s*[\])）】.]*\s*$"
        ),
        "mu"
    );
    // 대변인이 밝힌 신청자는 …, 대변인은 신청자 420명을 발표했다
    let told = re!(format!(
        r"{SPEAKER}(?:은|는|이|가|께서|도)\s+(?:[^\r\n.]*?\s)?(?:밝[힌혔]|말[한했]|전[한했]|설명[한했]|주장[한했]|언급[한했]|답[한했]|강조[한했]|공개[한했]|발표[한했]|발언[한했]|해명[한했]|증언[한했]|진술[한했]|덧붙[인였]|알[린렸])"
    ));
    // 대변인 ‘신청자 420명’, 대변인: 신청자는 420명이다.
    let turn = re!(
        format!(
            r#"{SPEAKER}(?:은|는|이|가|도)?\s*[:：,]?\s*[“"‘'「『]|^[^\r\n:：\d]{{0,20}}{SPEAKER}\s*[:：][^\r\n]*[다요죠네까][.!?。！？]?\s*$"#
        ),
        "mu"
    );
    // 대변인에 따르면, but not 접수 대장에 따르면 and 통계에 따르면.
    let record = re!(
        r"(?:대장|자료|통계|보고서|명부|집계|결산서?|(?<!대)표|기록|기록부|공시|문서|장부|현황|연감|백서|목록|원장|등기부|고시|공고|공보|관보|판결문|예산서|계약서|영수증|명세서|데이터|수치|지표|지수|조사|설문|연구|논문|규정|법|조례|일지|도면|사본|원본|내역서?|신고서|신청서|증명서|확인서)$"
    );
    let according = re!(r"(\S+)에\s*(?:따르면|의하면)").match_all(excerpt);
    [quoting, statement, credit, told, turn].iter().any(|re| re.test(excerpt))
        || according.iter().filter_map(|found| found.get(1)).any(|name| !record.test(name))
}

/// Whether the excerpt names somebody who can speak, or a statement. A counted group (의원 12명)
/// and the end of a month (3월 말) are neither.
fn names_a_speaker(excerpt: &str) -> bool {
    let speaker = re!(format!(r"{SPEAKER}(?:은|는|이|가|께서|의|에게|도|을|를|과|와)?(?![가-힣])(?!\s*\d)"));
    let statement = re!(
        r"(?<![가-힣]|[월년달해주기]\s)(?:말|말씀|설명|주장|발언|해명|답변|전언|진술|증언|언급|얘기|이야기|코멘트)(?:이|을|를|은|에|대로|로)?(?![가-힣])"
    );
    // 420명으로 알려졌다: somebody said it, and the excerpt does not tell who.
    let hearsay = re!(r"(?:알려|전해)[졌진]");
    [speaker, statement, hearsay].iter().any(|re| re.test(excerpt))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_to_tell_a_speech_again_is_known() {
        for excerpt in [
            "대변인은 신청자가 지난달 420명이었다고 말했다.",
            "대변인은 신청자가 지난달 420명이었다고 했다.",
            "지난달 신청자는 420명이라고 대변인은 덧붙였다.",
            "대변인은 지난달 신청자가 420명이라고 답했다.",
            "대변인은 지난달 신청자가 420명이라고 언급했다.",
            "대변인은 지난달 신청자가 420명이라고 알렸다.",
            "지난달 신청자는 420명이라는 게 대변인의 설명이다.",
            "대변인 측은 지난달 신청자가 420명이라고 했다.",
            "지난달 신청자는 420명이라고 대변인은 강조한 바 있다.",
            "신청자가 지난달 420명이었다는 대변인의 말",
            "신청자 420명, 대변인 주장",
            "대변인 ‘신청자 420명’",
            "대변인 '신청자 420명'",
            "대변인은 “신청자는 지난달 420명이었다”라고 말했다.",
            "대변인은 신청자가 지난달 420명이었다고 공개했다.",
            "대변인이 밝힌 지난달 신청자는 420명이다.",
            "대변인 말대로 신청자는 420명이다.",
            "신청자 420명[대변인 설명]",
            "신청자 420명(김하나 대변인)",
            "김하나 시장 “신청자 420명”",
            "구청 측 설명으로는 신청자가 420명이다.",
            "대변인은 신청자 420명을 발표했다.",
            "신청자 420명(대변인 설명)",
            "신청자 420명 - 대변인",
            "신청자 420명이라는 대변인",
            "대변인에 따르면 신청자는 420명이다.",
            "가상당 대표에 따르면 신청자는 420명이다.",
            "대변인: 신청자는 420명이다.",
            "회의록에 따르면 신청자는 420명이다.",
            "“신청자가 420명이었다고 시장이 말했다.”",
        ] {
            assert_eq!(retelling(excerpt), Retelling::Yes, "{excerpt}");
        }
    }

    #[test]
    fn a_record_that_looks_like_speech_is_left_to_the_editor() {
        for excerpt in [
            "접수 대장에 따르면 지난달 신청자는 420명이다.",
            "“청년수당” 신청자 420명",
            "2월 말 기준 신청자 420명. 통계청이 3월 5일 발표했다.",
            "표 3. \"신규\" 420명 \"기존\" 80명",
            "구분: 신청자 수는 420명이다.",
            "접수 대장에 신청자가 420명이라고 적혀 있다. 담당자가 서명했다.",
            "담당자: 김하나\n신청자 420명",
            "신청자 420명(담당 과장)",
            "신청자 420명으로 대변인 확인",
            "신청자는 420명으로 알려졌다.",
            "대변인, 신청자 420명",
            "김하나 “신청자 420명”",
        ] {
            assert_eq!(retelling(excerpt), Retelling::Unclear, "{excerpt}");
        }
        for excerpt in [
            "신청자 420명",
            "“신청자 420명”",
            "지난달 신청자는 420명이다.",
            "신청 현황(3월 말)\n합계: 420명\n(단위: 명)\n주: 잠정치이다.",
            "3월 말 신청자 420명",
            "지난달 말 입장 420명",
            "의원 12명 출석, 전통시장 30곳",
        ] {
            assert_eq!(retelling(excerpt), Retelling::No, "{excerpt}");
        }
    }
}
