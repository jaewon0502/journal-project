//! Claims that need a source of their own kind: a crime, hearsay, a cause, a superlative, and that
//! something never happened.
//!
//! These rules only add a hint. A wrong one teaches an editor to skip them all, so each reads the verb
//! or the comparison and not a word anywhere: 폭행 예방 교육 tells of no crime, 단풍 명소로 알려졌다 is
//! no hearsay, and 가장 중요한 것 compares nothing that can be counted.

use crate::wording::PAST;
use journal_source::js::Caps;
use journal_source::re;

/// Whether the text tells of a crime as done. The word before the verb must name a crime by itself, so
/// 조작, 개입, 위반 or 협박 stay out. Those have other uses: 드론을 조작했다, 시장에 개입했다, 관세를
/// 물리겠다고 협박했다. What is stolen must be named, because tears, hearts and second bases are 훔쳤다,
/// too, and so is a ball that a player 빼돌렸다. 위문금품 and 기부금품 are gifts.
///
/// 아동을 학대한 부모 tells of a deed only in a sentence about the past. 학대한 부모를 처벌한다 is a rule.
pub(super) fn tells_of_a_crime(text: &str) -> bool {
    const CRIME: &str = r"(?:성?추행|성폭행|성희롱|폭행|갈취|살해|학대|횡령|착복|탈세|날조|표절|도용|사칭|밀수|성매매|음주\s?운전|불법\s?촬영)(?:[을를]\s*)?";
    const LOOT: &str = r"(?:원|현금|금품|지갑|가방|차량|승용차|자전거|휴대전화|귀금속)[을를]\s+(?:\S+\s+)?";
    const MONEY: &str = r"(?:원|돈|금)[을를]\s+(?:\S+\s+)?";
    const BRIBE: &str = r"(?<![가-힣])(?<!(?:위문|구호|기부|후원|경조|의연)\s)(?:돈봉투|뒷돈|비자금|금품|향응)[을를]\s+(?:\S+\s+){0,2}?";
    // Only the ball itself: 공을 뒤로 빼돌렸다, 빼돌린 공이. Not 공을 세운 임원이 회삿돈을 빼돌렸다 or 빼돌린 공금.
    const HIDE: &str =
        r"빼돌(?<!(?<![가-힣])[공볼](?:[을은도만]|까지)?\s+(?:(?!\S*(?:[을를][,，]?|[.!?])\s)\S+\s+)*빼돌)";
    const BALL: &str = r"\s[공볼](?:[을이은의에도만과]|으?로|까지)?(?![가-힣])";
    const DRUG: &str = r"마약류?[을를]\s+(?:\S+\s+){0,2}?(?:투약|흡입|복용|밀수|유통|판매)";
    let done = re!(format!(
        r"(?:{CRIME}(?:했|저질렀|일삼았)|{HIDE}렸|{LOOT}훔쳤|{MONEY}가로챘|{BRIBE}(?:받았|챙겼|건넸|조성했)|{DRUG}했)(?!다면|더라도|을)"
    ));
    // 학대를 한 번 이상 겪은 노인 counts, and 학대한 적이 없다 denies.
    let described = re!(format!(
        r"(?:{CRIME}(?:한|하고|해|하며|저지른|일삼은)|{HIDE}(?:린(?!{BALL})|려)|{LOOT}훔(?:친|쳐)|{MONEY}가로(?:챈|채)|{BRIBE}(?:받(?:은|아|고)|챙(?:긴|겨)|건(?:넨|네고)|조성한)|{DRUG}(?:한|하고|해))(?![가-힣]|\s+(?:번|차례|건|명|적))"
    ));
    let past = re!(format!(r"[{}](?:다|습니다)[^가-힣]*$", *PAST));
    // 음주운전을 한 40명을 적발했다 counts what an office found.
    let counted = re!(r"(?:적발|단속)(?:했|됐|하|되)");
    // 개정안은 금품을 받은 조합장의 직무를 정지하도록 했다: a law names a kind of deed and accuses nobody.
    let of_a_law = re!(
        r"(?:(?<![불위방편])법안?|법률|개정안|제정안|조례안?|시행령|규칙)(?:[은는이가을를에]|에는|에서는)?(?![가-힣])|도록\s?(?:했|하였|한다|규정)"
    );
    let told = described.test(text) && past.test(text) && !of_a_law.test(text);
    !counted.test(text) && (done.test(text) || told)
}

/// The hints on claims of the article. `reports` tells that the claim is somebody's speech: then the
/// editor looks for the words of the speaker first, and only hearsay needs a word more.
pub(super) fn hints(text: &str, reports: bool) -> Vec<String> {
    let mut hints = vec![];
    if is_hearsay(text) {
        hints.push("전해 들은 말로 적은 문장입니다. 누가 어떻게 알게 된 내용인지 확인하세요.".to_owned());
    }
    if reports {
        return hints;
    }
    if gives_a_cause(text) {
        hints.push(
            "원인을 말하는 문장입니다. 수치가 달라졌다는 자료만으로는 원인까지 확인할 수 없습니다.".into(),
        );
    }
    if let Some(word) = superlative(text) {
        hints.push(format!(
            "비교한 결과를 말하는 문장입니다. ‘{word}’의 비교 대상이 모두 나온 자료와 기준 시점을 확인하세요."
        ));
    }
    if denies_every_case(text) {
        hints.push("하나도 없다고 말하는 문장입니다. 빠진 것이 없는 전체 목록이나 집계로 확인하세요.".into());
    }
    hints
}

/// 합의한 것으로 알려졌다, 그만뒀다는 소문이 돈다. Not 명소로 알려졌다 or 소식이 알려지자, and not where
/// the text says who told it.
fn is_hearsay(text: &str) -> bool {
    let heard = re!(
        r"것으로\s+(?:알려졌|전해졌|알려진(?![가-힣])|전해진(?:다|\s))|[다라]는\s+(?:후문|전언)|소문이\s+(?:\S+\s+)?(?:돈다|돌았|돌고|퍼졌|퍼지고|나돌)"
    );
    heard.test(text) && !re!(r"에\s*(?:따르면|의하면)|조사\s*결과|취재").test(text)
}

/// A measured change with its cause: 새 제도 덕분에 취업률이 올랐다. 비 때문에 경기가 취소됐다 needs no
/// such hint, because the record of the event mostly gives its reason.
fn gives_a_cause(text: &str) -> bool {
    let cause = re!(r"(?:덕분에|덕에|때문에|탓에|영향으로|여파로|힘입어)[,\s]").exec(text);
    let changed = re!(
        r"(?:올랐|늘었|늘어났|줄었|줄어들었|높아졌|낮아졌|떨어졌|개선됐|(?:감소|증가|급증|급감|상승|하락)했)(?:다|습니다|고|으며|지만)"
    );
    let reversed = re!(
        r"(?:오른|늘어난|줄어든|높아진|낮아진|떨어진|개선된|감소한|증가한|급증한|급감한|상승한|하락한)\s+것은\s"
    );
    let reason = re!(r"(?:덕분|때문|탓)이(?:다|었다)");
    cause.is_some_and(|cause| changed.test(cause.rest()))
        || reversed.exec(text).is_some_and(|change| reason.test(change.rest()))
}

/// The word of a comparison with all others: 전국에서 가장 높다, 국내 최초로, 최저치를 경신했다. Without
/// the others (최고 기온, 최대 300만 원) or without a measure (가장 중요한) there is nothing to compare.
fn superlative(text: &str) -> Option<String> {
    const MEASURE: &str = r"(?:높|낮|많|적(?!절|합|극|당)|짧|좁|넓|길|긴(?![가-힣])|빠르|빠른|빨[랐리]|늦|느[리린]|비싸|비싼|비쌌|더[운웠]|추[운웠]|덥|춥|(?:큰|작은)\s*(?:폭|규모))";
    const EVERYWHERE: &str = "(?:전국|세계|국내|아시아|도내|업계|한국|우리나라)";
    const EVER: &str = r"(?:역대|사상|(?:창사|관측|개관|개교|통계\s*작성)\s*이래)";
    // The word ends here, so 최고기온, 최저임금 and 최대주주 stay out. They are names of things.
    const END: &str = r"(?=(?:[이였][가-힣]*|[로의인다을를은는])?(?:[^가-힣]|$))";
    let most = re!(format!(
        r"(?:에서|중에?|가운데|이래|이후|만에|사이|동안|들어|역대)\s+(?:\S+\s+)?(가장)\s+{MEASURE}|(?<![가-힣])(가장)\s+(?:(?:높|많|적|짧|좁|넓|낮|늦)(?:다|[았었](?:다|고|으며|습니다|던)|은\s+\S+[은는]\s)|(?:길었|빨랐|비쌌|더웠|추웠)(?:다|고|으며|습니다|던)|(?:길|빠르|비싸|덥|춥)다(?![가-힣])|(?:크게|많이|적게|높게|낮게)\s+(?:나타|늘|줄|올|떨어|내려|팔|오르|상승|하락|증가|감소)[가-힣]*[{}](?:다|고|으며|습니다|던))",
        *PAST
    ));
    // 집에서 가장 넓은 방을 내줬다 only says which room. 가장 낮은 출산율을 기록했다 compares.
    let which =
        re!(r"^은?\s+(?!수준|수치|폭|규모)\S+(?:[을를에]|에게|에서|으?로|[과와])\s+(?!기록|보였|보인|나타)");
    let first = re!(format!(
        r"(?:{EVERYWHERE}|{EVER})\s*(?:에서\s+)?(최초|최고령|최연소|최장|최다|유일(?:하게|한)?){END}|{EVER}\s*(최[고저대소]치?){END}(?!의|\s*(?:수준|권위))|{EVERYWHERE}\s*(최[저대소](?=의)|최[고저대소]치?(?=(?:[이였][가-힣]*|[로인다을를])(?:[^가-힣]|$)|\s+(?:규모|기록)))|(?:가운데|중)\s+(최초로|유일하게|유일한)(?![가-힣])|[가-힣][시군구도]에서\s+(유일하게|유일한)(?![가-힣])|(최[고저]치)를\s+(?:\S+\s+)?(?:기록|경신|갈아)|만의\s+(최[고저]치)"
    ));
    let word = |found: Caps| (1..=7).find_map(|group| found.get(group)).map(str::to_owned);
    let compared = most.exec(text).filter(|found| !which.test(found.rest())).or_else(|| first.exec(text));
    compared.and_then(word)
}

/// 지난해 사고는 한 건도 없었다, 신고는 한 건도 접수되지 않았다. Only 없다 and verbs for what happens
/// count, because no list shows that somebody never raised his head or never gave up. Not 한 번도 본 적
/// 없는 풍경 either, where the words only describe, and not 하나도 없다: 버릴 게 하나도 없다, 재미가 하나도
/// 없다.
fn denies_every_case(text: &str) -> bool {
    re!(
        r"(?<![가-힣])(?:한\s*(?:건|명|곳|개|대|사람|가구|표)도\s+(?:\S+\s+){0,2}?|한\s*(?:번|차례)도\s+)(?:(?<!수\s)없(?:었)?(?:다|습니다|고|으며)|(?:\S*(?:발생하|되|다치)|나오|생기|일어나|숨지|오)지\s(?:않았|못했)(?:다|습니다|고|으며))(?![가-힣])"
    )
    .test(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crime_is_a_verb_and_no_topic() {
        for text in [
            "코치는 제자를 성추행했다.",
            "아동을 학대한 부모가 붙잡혔다.",
            "그는 음주운전을 했다.",
            "이사장이 기금을 빼돌린 것으로 알려졌다.",
            "직원은 고객 정보를 몰래 빼돌렸다.",
            "그는 빼돌린 돈으로 집을 샀다.",
            "직원은 빼돌린 공금으로 차를 샀다.",
            "업체는 빼돌린 공사비로 별장을 지었다.",
            "그는 빼돌린 공적자금 3억 원으로 땅을 샀다.",
            "회사 성장에 공을 세운 임원이 회삿돈 5억 원을 빼돌렸다.",
            "일당은 노인에게서 3억 원을 가로챘다.",
            "군의원은 업자에게 돈봉투를 두 번 받았다.",
            "배우는 마약류를 상습 투약했다.",
        ] {
            assert!(tells_of_a_crime(text), "{text}");
        }
        for text in [
            "학교는 폭행 예방 교육을 했다.",
            "학대받은 아동을 돕는 센터가 문을 열었다.",
            "수비수가 공을 가로챘다.",
            "환자에게 항생제를 투약했다.",
            "유족은 눈물을 훔쳤다.",
            "주자는 2루를 훔쳤다.",
            "복지관은 성금품을 받았다.",
            "경찰은 음주운전을 한 운전자 40명을 적발했다.",
            "마약류관리법이 바뀌었다.",
            "구는 성폭력 상담소를 열었다.",
            "정부는 외환 시장에 개입했다.",
            "군은 복지시설에 위문금품을 건넸다.",
            "군은 복지시설에 위문 금품을 건넸다.",
            "적십자사는 이웃돕기 기부금품을 받았다.",
            "회사는 경조금품을 받지 않기로 했다.",
            "공직자는 금품을 받을 수 없다.",
            "이 법은 금품을 받은 공직자를 처벌한다.",
            "시는 음주운전을 한 직원을 승진에서 뺀다.",
            "학대를 한 번이라도 겪은 노인은 12%였다.",
            "성희롱을 한 차례 이상 겪은 직원은 9명이었다.",
            "음주운전을 한 번도 하지 않은 기사가 상을 받았다.",
            "그는 직원을 폭행한 적이 없다고 말했다.",
            "승객을 폭행했다면 처벌된다.",
            "선수는 감각적인 터치로 공을 빼돌린 뒤 골을 넣었다.",
            "선수는 볼을 가슴으로 받아 뒤로 살짝 빼돌렸다.",
            "그가 빼돌린 공이 골문으로 들어갔다.",
            "선수가 뒤로 빼돌린 볼을 동료가 찼다.",
            "가드는 수비수 앞에서 공만 살짝 빼돌렸다.",
            "개정안은 금품을 받은 조합장의 직무를 정지하도록 했다.",
            "시의회는 성추행한 의원을 제명할 수 있도록 조례를 고쳤다.",
            "국회는 아동을 성폭행한 범죄자의 형량을 높이는 법안을 통과시켰다.",
            "대통령은 관세 25%를 물리겠다고 협박했다.",
            "그 나라는 핵무기로 이웃 나라를 협박했다.",
        ] {
            assert!(!tells_of_a_crime(text), "{text}");
        }
    }

    #[test]
    fn a_superlative_needs_a_measure_and_the_others() {
        for (text, word) in [
            ("출산율은 전국에서 가장 높다.", "가장"),
            ("거래량은 10년 사이 가장 적었다.", "가장"),
            ("올해 들어 가장 더운 날이었다.", "가장"),
            ("이 다리가 가장 길었다.", "가장"),
            ("구는 전국 최초로 버스를 도입했다.", "최초"),
            ("역대 최고령 수상자가 나왔다.", "최고령"),
            ("국내 유일의 박물관이다.", "유일"),
            ("서명자가 가장 많은 대학은 하늬대였다.", "가장"),
            ("낙폭은 60대에서 가장 크게 나타났다.", "가장"),
            ("의원 가운데 유일하게 반대했다.", "유일하게"),
            ("지지율은 29.3%로 또 최저치를 경신했다.", "최저치"),
            ("물가는 10년 만의 최저치다.", "최저치"),
            ("이 공장은 세계 최대 규모다.", "최대"),
            ("국내 최대의 항만이다.", "최대"),
            ("집값이 역대 최고를 기록했다.", "최고"),
            ("역대 최저 투표율을 기록했다.", "최저"),
            ("실질소득 감소 폭은 통계 작성 이래 최대였다.", "최대"),
            ("광역시 가운데 최초로 조례를 만들었다.", "최초로"),
            ("군은 도내에서 유일하게 분만실이 없다.", "유일하게"),
            ("하늬군에서 유일한 극장이다.", "유일한"),
            ("전국에서 가장 낮은 출산율을 기록했다.", "가장"),
            ("실업률이 5년 만에 가장 낮은 수준으로 떨어졌다.", "가장"),
        ] {
            assert_eq!(superlative(text).as_deref(), Some(word), "{text}");
        }
        for text in [
            "가장 중요한 것은 안전이다.",
            "가장 큰 문제는 예산이다.",
            "가장 적절한 시기다.",
            "어제 최고 기온은 31도였다.",
            "지원금은 최대 300만 원이다.",
            "최초 신고자는 이웃이었다.",
            "그는 가장으로서 책임을 다했다.",
            "가장 많은 사랑을 받은 노래다.",
            "아이는 그의 유일한 희망이다.",
            "최고위원회의가 열렸다.",
            "시장의 책임이 가장 크다.",
            "그는 가장 크게 웃었다.",
            "세계 최고의 선수가 왔다.",
            "우리나라 최저임금은 1만320원이다.",
            "한국 최저임금위원회는 회의를 열었다.",
            "전국 최고기온은 37.2도였다.",
            "전국 최고 기온은 37.2도였다.",
            "국내 최대주주는 하늬홀딩스다.",
            "세계 최고경영자들이 모였다.",
            "국내 최소 주문량은 100개다.",
            "불을 최초로 신고한 주민은 이웃이다.",
            "이 법 시행 후 최초로 설치되는 화장실부터 적용한다.",
            "집에서 가장 넓은 방을 아이에게 내줬다.",
            "그는 시상식에서 가장 높은 단상에 섰다.",
            "이름은 원문에서 유일하게 확인되어야 한다.",
        ] {
            assert_eq!(superlative(text), None, "{text}");
        }
    }

    #[test]
    fn a_cause_is_that_of_a_measured_change() {
        for text in [
            "단속 덕분에 사고가 12% 줄었다.",
            "가뭄 여파로 쌀값이 올랐다.",
            "손님이 줄어든 것은 공사 때문이다.",
        ] {
            assert!(gives_a_cause(text), "{text}");
        }
        for text in
            ["비 때문에 경기가 취소됐다.", "여러분 덕분에 행사를 마쳤다.", "쌀값이 오른 뒤 손님이 줄었다."]
        {
            assert!(!gives_a_cause(text), "{text}");
        }
    }

    #[test]
    fn hearsay_and_none_at_all_are_read_at_the_verb() {
        for text in ["두 회사는 합병을 논의한 것으로 알려졌다.", "대표가 그만뒀다는 소문이 돈다."]
        {
            assert!(is_hearsay(text) && hints(text, true).len() == 1, "{text}");
        }
        for text in [
            "이 마을은 단풍 명소로 알려졌다.",
            "소식이 알려지자 주민들이 모였다.",
            "소방서에 따르면 불은 창고에서 시작된 것으로 알려졌다.",
            "경찰 조사 결과 이들은 친구인 것으로 알려졌다.",
        ] {
            assert!(!is_hearsay(text), "{text}");
        }
        for text in [
            "사고는 한 건도 없었다.",
            "주민은 한 명도 다치지 않았다.",
            "신고한 곳은 한 곳도 없다.",
            "사고는 한 건도 발생하지 않았다.",
            "신고는 한 건도 접수되지 않았다.",
            "회의는 한 번도 없었다.",
        ] {
            assert!(denies_every_case(text), "{text}");
        }
        for text in [
            "한 건도 가볍게 볼 수 없다.",
            "한 번도 본 적 없는 풍경이다.",
            "사고는 한 건 있었다.",
            "또한 건도 없다.",
            "그는 한 번도 고개를 들지 않았다.",
            "학교는 한 명도 포기하지 않는다.",
            "센터는 민원을 한 건도 소홀히 하지 않는다.",
            "구급대는 신고를 한 건도 놓치지 않았다.",
            "선수는 한 번도 결석한 적이 없다.",
            "그 말은 하나도 틀린 데가 없다.",
            "명태는 버릴 게 하나도 없다.",
            "흠잡을 데가 하나도 없다.",
            "그 영화는 재미가 하나도 없었다.",
            "설명이 하나도 이해되지 않았다.",
        ] {
            assert!(!denies_every_case(text), "{text}");
        }
    }
}
