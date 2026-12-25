//! Reads a sentence that only gives what a record holds: 군 통계에 따르면 …, 지방재정법 제36조에 따르면 ….

use super::{passes_on, reports_speech};
use crate::segments::subjects_of;
use crate::study;
use crate::wording::keeps_records;
use journal_source::re;

/// Whether the record that the text names is the source of the fact itself, so that the fact needs no
/// second source. What a person, a spokesman or an agency says does need one (통계청에 따르면), and so
/// do figures that anybody else than an office puts out (시장 측 통계, 상인회 통계), and a survey of
/// which nobody is named as the maker (여론조사에 따르면). The rest of the text must report no speech
/// of its own.
pub(crate) fn cites_a_record(text: &str) -> bool {
    // The figures and minutes that anybody can put out, and the texts that only an authority can
    // make or that a firm must file.
    const ISSUED: &str = r"통계|동향|(?:실태|여론|설문|통계|인식|만족도|전수|총|사회|동향|인구|복지|노동력|영양)\s?조사|결산서|회의록";
    // 전자공시시스템(DART), 전자공시 시스템, 국가통계포털(코시스). Not 조례(안).
    const SYSTEM: &str = r"(?:\s?(?:정보)?(?:시스템|포털))?(?:\((?:[A-Za-z]+|다트|코시스)\))?";
    const OFFICIAL: &str = r"법률?|시행령|시행규칙|조례|판결문|공시";
    if study::is_measured() {
        return false;
    }
    let opening = re!(format!(
        r#"^((?:[^\s“”",，]+\s+){{0,7}}?)([^\s“”",，]*?)(?:({ISSUED})|({OFFICIAL})){SYSTEM}(?:\s?(?:자료|결과))?(?:[’'」』]?\s*제?\d+조(?:의\s*\d+)?(?:\s*제?\d+항)?)?[’'」』]?에\s*(?:따르면|의하면)[,，]?\s+"#
    ));
    let Some(found) = opening.exec(text) else { return false };
    let [before, name] = [1, 2].map(|group| found.get(group).unwrap_or_default());
    // 통계청이 발표한 고용동향: an office can publish the record, and a person only cites it.
    let published = |subject: &String| {
        let office = without_particle(subject);
        keeps_records(office) || is_agency(office)
    };
    // Anybody can make such a survey. 가계동향조사 and 총조사 are names of public ones.
    let survey = re!(r"^(?:실태|여론|설문|인식|만족도|전수)");
    let known = match found.get(4) {
        Some(record) => {
            !names_no_record(&format!("{before}{name}{record}"))
                && !re!(r"(?:측|의원실|캠프)(?:의|\s|$)").test(before)
        }
        None => comes_from_an_office(before, name, found.get(3).is_some_and(|record| survey.test(record))),
    };
    known
        && subjects_of(before).iter().all(published)
        && !reports_speech(found.rest())
        && !passes_on(found.rest())
}

fn without_particle(word: &str) -> &str {
    word.trim_end_matches(['은', '는', '이', '가', '의'])
}

/// 서울중앙지법 and 대법 are courts, and 방법, 조리법 or 공법 are no laws.
fn names_no_record(words: &str) -> bool {
    re!(
        r"(?:^|\s|서울|중앙|[동남북서]부|의정부|인천|수원|춘천|대전|청주|대구|부산|울산|창원|광주|전주|제주)[대고지행]법$|(?:방|[조요]리|계산|제조|(?<!고)용)법$|(?:^|\s|신)공법$"
    )
    .test(words)
}

/// The offices whose name ends in 처. The word is also a place: 거래처, 접수처.
fn is_agency(noun: &str) -> bool {
    re!(r"^(?:(?:국가)?데이터처|식품의약품안전처|식약처|지식재산처|인사혁신처|법제처|(?:국회)?예산정책처)$")
        .test(noun)
}

/// Whether a noun names a public body whose figures are a record. Most banks, associations and
/// institutes are private or belong to a party or a firm.
fn is_public(noun: &str) -> bool {
    is_agency(noun)
        || keeps_records(noun) && !re!("(?:(?<!^한국)은행|협회|협의회|중앙회|연구원|연구소|재단)$").test(noun)
}

/// Whether the words before a statistic leave no doubt that an office made it. `name` is the first
/// part of the last word: 소비자물가 in 소비자물가동향.
///
/// Without any name (통계에 따르면, 지난 1일 나온 고용동향에 따르면) it is taken for a public one, but not
/// a `survey`. After the office only words for a side or a group count, because the others tell what
/// was measured: 하늬시 주민 만족도 조사, 금융감독원 저축은행 통계. Any other first word can be a body of
/// its own: 하늬포럼 설문조사.
fn comes_from_an_office(before: &str, name: &str, survey: bool) -> bool {
    let when = re!(
        r"^(?:제?\d.*|지난|지난해|올해|작년|지난달|이달|최근|이번|[연월주]간|국가|전국|공식|본회의|임시회|정례회|나온|(?:실시|발표|공개|집계|작성)(?:한|된))$"
    );
    let side = re!(
        r"(?:(?<![관예계실])측|의원실|캠프|(?<!^사)회|노조|(?<!사)업체|회사|단체|조합|연대|연합|모임|포럼|자체|내부|의원|위원장|장관|군수|구청장|교육감|대표|후보)$|^시장$"
    );
    let mut words = before.split_whitespace().filter(|word| !when.test(word)).map(without_particle);
    let of_a_side = |word: &str| !is_public(word) && side.test(word);
    let Some(office) = words.next() else {
        // 하늬은행통계 is that of a bank.
        return !survey && !of_a_side(name) && (is_public(name) || !keeps_records(name));
    };
    is_public(office) && !words.chain([name]).any(of_a_side)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_of_an_office_or_an_authority_stands_for_itself() {
        for words in [
            "통계",
            "군 통계",
            "9월 소비자물가동향",
            "통계청이 지난 4일 발표한 고용동향",
            "지난 1일 나온 고용동향",
            "하늬군이 지난해 실시한 실태조사",
            "하늬시 설문조사",
            "국가통계포털",
            "통계청 국가통계포털(KOSIS)",
            "한국은행 경제통계시스템(ECOS)",
            "금융감독원 전자공시시스템",
            "금융감독원 전자공시시스템(DART)",
            "한국은행 통계",
            "기상청 관측 통계",
            "금융감독원 저축은행 통계",
            "금융감독원 국내은행 통계",
            "한국은행 예금은행 통계",
            "통계청이 발표한 연구소 통계",
            "금융감독원 전자공시시스템(다트)",
            "금융감독원 전자공시 시스템",
            "통계청 국가통계포털(코시스)",
            "통계청 가계동향조사",
            "국가데이터처 고용동향",
            "국가데이터처가 2일 발표한 11월 소비자물가동향",
            "국회예산정책처가 낸 통계",
            "통계청 경제활동인구조사",
            "가계금융복지조사",
            "고용노동부 사업체노동력조사",
            "한국부동산원 주간 아파트가격 동향",
            "2025년 하늬시 주민 만족도 조사",
            "통계청 사회조사",
            "보건복지부 장애인 실태조사",
            "하늬군의회 본회의 회의록",
            "하늬군이 지난달 공개한 결산서",
            "지방재정법 제36조",
            "개정 도로교통법",
            "하늬군 청년 기본 조례",
            "1심 판결문",
            "회사 공시",
        ] {
            assert!(cites_a_record(&format!("{words}에 따르면 폐업은 231건이다.")), "{words}");
        }
    }

    #[test]
    fn the_figures_of_a_side_and_words_of_a_person_do_not() {
        for words in [
            "통계청",
            "대변인",
            "서울중앙지법",
            "경찰 조사",
            "검찰 조사",
            "자체 조사",
            "하늬군 진상조사",
            "김 의원이 낸 통계",
            "시장 측이 배포한 통계",
            "시장 측 통계",
            "하늬시 한서진 시장 측 통계",
            "박 의원실 통계",
            "한서진 군수 캠프 여론조사",
            "더미당 자체 여론조사",
            "자체 여론조사",
            "당 여론조사",
            "상인회 통계",
            "하늬시 상인회 통계",
            "상인회통계",
            "회사 통계",
            "업체 만족도 조사",
            "업체가 지난해 실시한 만족도 조사",
            "상인회에서 발표한 통계",
            "한 통계",
            "노조 설문조사",
            "여론조사",
            "최근 여론조사",
            "지난달 실시된 설문조사",
            "지난해 실시한 실태조사",
            "하늬연구원 여론조사",
            "하늬은행 주택가격동향",
            "하늬은행통계",
            "하늬은행 예금 통계",
            "조례(안)",
            "하늬경제연구소 통계",
            "하늬프랜차이즈산업협회 통계",
            "하늬시 의사협회 통계",
            "하늬소비자단체협의회 통계",
            "하늬복지재단이 공개한 실태조사",
            "상인회 통계시스템",
            "하늬포럼 설문조사",
            "이사회 회의록",
            "변호인 측 판결문",
            "이 조리법",
            "새 공법",
            "이 계산법",
        ] {
            assert!(!cites_a_record(&format!("{words}에 따르면 폐업은 231건이다.")), "{words}");
        }
        for text in [
            "군 통계에 따르면 폐업이 231건이라고 군수가 말했다.",
            "회의록에 따르면 이 과장은 공사를 미루겠다고 답했다.",
        ] {
            assert!(!cites_a_record(text), "{text}");
        }
    }
}
