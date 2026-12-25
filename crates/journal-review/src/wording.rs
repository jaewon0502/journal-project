//! Words that show what kind of statement a passage makes.
//!
//! `attributed`, `allegation`, `has_assessment`, `quantitative`, `event_fact` and `forecast` find
//! a word anywhere in the text. Cutting, grouping, old receipts and `decision::judge` rest on
//! their answers, so they stay as they are. `judges`, `duty`, `amount`, `alleges`, `accuses` and
//! `came_about` read whole words. Only `triage` and `reading` use them.

use journal_source::js::{Re, trim};
use journal_source::re;
use std::sync::LazyLock;

/// Past-tense syllables (final ㅆ: 했 · 였 · 켰 · 렸 …).
pub(crate) static PAST: LazyLock<String> = LazyLock::new(|| ('가'..='힣').skip(20).step_by(28).collect());

/// Syllables with a final ㄴ (한 · 는 · 준 …). Before 다 they end a verb in the present tense.
pub(crate) static PRESENT: LazyLock<String> = LazyLock::new(|| ('가'..='힣').skip(4).step_by(28).collect());

/// Syllables with a final ㄹ (할 · 될 · 늘어날 …). Before 것 or 전망 they state an expectation.
pub(crate) static FUTURE: LazyLock<String> = LazyLock::new(|| ('가'..='힣').skip(8).step_by(28).collect());

/// Words that attribute a statement to a speaker or a document.
pub(crate) fn attributed() -> &'static Re {
    re!(
        r#"[“”"]|(?:라고|다고|다며|라며)\s*(?:말|전|주장|밝|비판|강조|지적|설명|반박|촉구|발표|덧붙|평가|해명)|(?:주장|해명|발언|반박|비판|강조|발표|지적|설명|촉구|비난|평가)(?:했|했다|한다|하며|했다는)|(?:말했다|말한다|밝혔다|전했다|에\s*(?:따르면|의하면)|에\s*따른\s*주장)"#
    )
}

pub(crate) fn allegation() -> &'static Re {
    re!(r"의혹|혐의|고발|의심|용의자|비리|횡령|뇌물")
}

/// Whether the sentence, or the clause that it reports, ends in what an office does. The record
/// of such an act confirms it, whatever its ground (횡령 혐의로 송치했다).
pub(crate) fn ends_in_an_official_act(text: &str) -> bool {
    re!(
        r"(?:고발|고소|입건|체포|검거|구속|송치|기소|구형|선고|정지|의결|가결|부결|확정|기각|각하|인용|파면|해임|징계|제명|처분|취소|압수|수색|소환|회부|통보|적발|단속|명령|판결|결정|접수|신고|조사|심사|점검|차단|철거|환수)(?:[을를이가]\s*(?:내렸|내려졌|받았))?(?:했|됐|하였|되었)?(?:다|습니다)(?:[.!]?$|[고며]\s)"
    )
    .test(text)
}

/// Whether a word such as 의심 or 불법 only describes the noun after it, when that noun is
/// counted or is a part of an ordinary statement: 의심 증상을 보였다, 표절 의혹 논문 5편. It does
/// not in 의혹 제기가 이어졌다, where the noun speaks of the allegation itself.
fn describes_a_noun(rest: &str) -> bool {
    let counted = re!(
        r"^(?:\s+[가-힣A-Za-z]+(?<![은는이가을를에])){1,3}\s*(?:\d|(?:한|두|세|네|다섯|여섯|일곱|여덟|아홉|열|여러|몇|수십|수백)\s)"
    );
    let ordinary = re!(
        r"^\s+(?!(?:제기|확산|증폭|폭로|보도|해소|해명|부인|주장|규명|입증|사실|내용|논란|공방|추궁|추적|수사|조사|진상|속|때문|탓|등|관련|여부|전반|일부|하|되|받)[가-힣]*)[가-힣A-Za-z]+"
    );
    counted.test(rest) || ordinary.test(rest)
}

/// The last word without the marks after it. A pattern for the end of a text would otherwise be
/// tried at every place in it.
pub(crate) fn last_word(words: &str) -> &str {
    let bare = words.trim_end_matches(|c: char| !c.is_alphanumeric());
    bare.rsplit(char::is_whitespace).next().unwrap_or(bare)
}

/// Whether the last word of a statement tells what came about or was measured, and not what
/// somebody did: 무너졌다, 줄었다, 개통됐다, 부족했다.
pub(crate) fn came_about(words: &str) -> bool {
    // 던졌다, 가졌다, 만났다 and 떠났다 only look alike.
    re!(
        r"(?:됐|되었|(?<![던가만다임])졌|(?<!만|떠|달아|물러|뛰쳐)났|(?:열|걸|팔|풀|밀|잘|몰|쏠|뚫|깔|실|갈|내|흔들|휩쓸)렸|(?:막|잡|닫|묻|뽑|꼽|갇|집|박)혔|(?:잠|끊|생|담|쫓)겼|(?:쌓|꺾|섞|놓|쓰|모|파|꼬)였|남았|올랐|줄었|늘었|넘었|넘어섰|떴|탔|얼었|녹았|말랐|썩었|죽었|다쳤|흘렀|샜|솟았|멎었|멈췄|바뀌었|바뀠|들었|들어왔|나왔|돌아왔|올라갔|내려갔|늘어갔|울렸|그쳤|머물렀|이르렀|웃돌았|밑돌았|지났|지나갔|겹쳤|컸|(?:많|적|작|높|낮|길|짧|늦|같)[았었]|모자랐|달랐|(?:성장|상승|하락|증가|감소|급증|급감|급등|급락|폭등|폭락|발생|사망|실종|붕괴|침몰|추락|폭발|도착|입항|출항|이륙|착륙|입원|퇴원|개통|개장|개관|개교|개막|폐막|완공|완료|종료|마감|회복|도달|일치|유행|확산|고갈|만료|부족|충분|비슷|심|달)했)(?:다|습니다|어요|고도?|으며|지만|으나|는데도?|으니|다며|다면서)?$"
    )
    .test(last_word(words))
}

/// Whether a noun names a person, a group or a firm, by its last syllables: 조합장, 직원들, 김 씨.
pub(crate) fn names_somebody(noun: &str) -> bool {
    re!(
        r"(?:씨|군|양|님|들|명|[장원인자관당측남녀]|남성|여성|일당|조직|[의교검판강기이지]사|군수|교수|감독|코치|선수|후보|대표|총리|대통령|학생|부부|가족|부인|아들|딸|아버지|어머니|형|친구|회사|업체|업주|기업|병원|학교|단체|노조|그|그녀|누군가|기사|간부|임원|총장|검찰|경찰)$"
    )
    .test(noun)
        && !re!(
            r"(?:공장|시장가|광장|현장|주장|운동장|수영장|경기장|주차장|정류장|농장|극장|통장|병원비|공원|예산안|법인|원인|요인|박물관|도서관|미술관|수족관|전시관|기념관|체육관|영화관|배관|투자|적자|흑자|숫자|글자|상자|의자|과자|모자|이자|외관|기관지|식당|성당|강당|사당|측|양)$"
        )
        .test(noun)
}

/// Whether a noun names a public office: 검찰, 구의회, 교육청, 해솔시, 위원회.
pub(crate) fn is_office(noun: &str) -> bool {
    re!(
        r"(?:검찰|경찰|특검|공수처|법원|재판부|헌재|헌법재판소|의회|국회|상임위|위원회|노동위|공정위|선관위|인권위|방통위|금감원|감사원|정부|당국|청와대|대통령실|교육청|[가-힣]청|경찰서|소방서|세무서|보건소|본부|기상대|백악관|법무부|국방부|외교부|통일부|환경부|교육부|복지부|노동부|국토부|행안부|기재부|산업부|문체부|과기부|여가부|농식품부|해수부|중기부)$|^(?:시|도|군|구)$|[가-힣]{2}(?:특별시|광역시|시|군|구|도)$"
    )
    .test(noun)
        && !re!(r"(?:다시|임시|친구|가구|도구|입구|출구|야구|축구|농구|배구|지도|속도|정도|태도|제도|인도|철도|보도|한도|온도|파도|포도|각도|강도|빈도|밀도|차도|기구|연구|요구|지구|항구|욕구|공군|해군|육군|미군)$")
            .test(noun)
}

/// Whether a noun names an office or another body that keeps records: 국토교통부, 한국은행, 통계청.
pub(crate) fn keeps_records(noun: &str) -> bool {
    is_office(noun)
        || re!(
            r"(?:(?:재정|교통|안전|자원|통신|관광|식품|수산|기업|가족)부|은행|감독원|거래소|부동산원|연구원|연구소|개발원|진흥원|정보원|공단|공사|재단|협회|중앙회)$"
        )
        .test(noun)
}

/// Whether an unproven allegation is what the text states, and not a word beside the statement:
/// 의심 신고 11건을 접수했다, 횡령 혐의로 송치했다.
pub(crate) fn alleges(text: &str) -> bool {
    let raised = re!(
        r"^[이가을를은는도]?\s*(?:제기|나오|나와|나왔|불거|커지|커졌|일었|있다)\S*(?<![된한진온던은는])(?:\s|$)"
    );
    let act = ends_in_an_official_act(text);
    // 횡령 의혹 조합장이 돈을 빼돌렸다: the person whom the word describes acts. That is the alleged
    // act again. An event (숨졌다) or a farewell (물러났다) is not.
    let suspect =
        re!(r"^(?:\s+[가-힣A-Za-z\d]+(?<![은는이가을를에])){0,3}?\s+([가-힣A-Za-z\d]+)[이가은는]\s");
    let farewell = re!(r"(?:물러났|떠났|(?:사퇴|사임|사직|퇴임|출석|귀국|출국|복귀)했)(?:다|습니다)$");
    let last_object = re!(r"[을를]\s").match_all(text).last().map_or(0, |object| object.start());
    let (left, happened) = (farewell.test(last_word(text)), came_about(text));
    let suspect_acts = |rest: &str| {
        let object = text.len() - rest.len() <= last_object;
        !(act || left || happened && !object)
            && suspect.exec(rest).and_then(|found| found.get(1).map(names_somebody)).unwrap_or(false)
    };
    let words = re!(r"의혹|(?<!무)혐의|의심|용의자").match_all(text);
    words.iter().any(|word| {
        let rest = word.rest();
        if describes_a_noun(rest) { suspect_acts(rest) } else { !act || raised.test(rest) }
    })
}

/// Whether reported words accuse somebody of a crime or of misconduct. Nobody can settle that
/// from one record, so such a row keeps only the verdict on the speech.
pub(crate) fn accuses(text: &str) -> bool {
    let misconduct = re!(
        r"횡령|배임|뇌물|금품|뒷돈|돈봉투|비자금|차명|몰래|멋대로|은폐|묵인|묵살|방조|조작|날조|위조|변조|왜곡|허위|거짓|유착|비리|부정(?:행위|부패|선거|채용|수급|하게|한\s)|불법|위법|탈법|편법|위반|어[기겼긴]|빼돌|유용(?!한)|착복|가로[채챘챈]|갈취|협박|폭행|폭언|욕설|추행|성폭|성희롱|갑질|학대|탈세|탈루|사기[를꾼극쳤]|담합|특혜|청탁|로비[를했]|직권남용|직무유기|외압|사찰|유출|누설|침입|침해|흉기|살해|살인|방화|절도|숨[기겼긴]|속[였인이]|짬짜미|표절|베[꼈끼낀]|도용|눈감|개입|범죄|범행|위증|뒷거래|야합|보복|강요|협잡|투기(?=[를로가\s]|$)|성매매|도박|마약|무단(?!\s*(?:전재|복제|배포))|무허가|낭비|방치|체불|기피자|전과|죽[였인이]|때[렸린리]|훔[쳤친치]|떼먹|빼먹|빼앗|뺏|뜯[었은어]|질렀|저질|챙[겼긴]|도둑|엉뚱한\s"
    );
    let prosecutor = re!(r"(?:검찰|특검|공수처|공소장|영장|고소장|고발장)(?:[은는이가도]|에)\s");
    // What the police say that a person did is a suspicion, also without a word such as 혐의.
    // 경찰은 | 김 씨가 | 창문을, or 김 씨가 | 창문을 | 경찰은.
    let person = |text| Some(re!(r"(?:씨|피의자|남성|여성|일당|운전자)[가이은는]\s").exec(text)?.rest());
    let object = |text| Some(re!(r"[을를]\s").exec(text)?.rest());
    let police = re!(r"경찰(?:[은는이가]|에)\s").exec(text);
    let suspect = police.and_then(|police| object(person(police.rest())?)).is_some()
        || person(text).and_then(object).is_some_and(|rest| re!(r"경찰[은는이가]\s").test(rest));
    // 업자에게서 | 3억 원을 | 받았다. One pattern for three parts in a row takes cubic time.
    let passes_money = re!(r"(?:에게|에게서|한테|한테서|로부터)\s").exec(text).is_some_and(|giver| {
        let money = re!(r"(?:원|돈|향응)\S*\s").exec(giver.rest());
        money.is_some_and(|money| re!(r"받|챙[기겼긴]|건[네넸넨]|요구").test(money.rest()))
    });
    // 의원에게 3억 원을 줬다, 봉투가 공무원에게 전달됐다, 3억 원이 시장 계좌로 들어왔다: no giver is named.
    let official = re!(
        r"(?:시장|군수|구청장|지사|의원|장관|차관|공무원|경찰관|검사|판사|후보|대통령|심판|이사장|조합장|임원|간부|교수)\s*(?:에게|한테|측에)\s"
    );
    let taken = re!(
        r"(?:원|돈|현금)\S*\s+(?:\S+\s+)?(?:줬|주었|건넸|보냈|전달)|^(?:\S+\s+){0,2}(?:전달됐|건네졌|흘러|넘어갔|들어갔)"
    );
    let account = re!(r"(?:계좌|통장|주머니|지갑)(?:으)?로");
    let bribe = official.exec(text).is_some_and(|official| taken.test(official.rest()))
        || re!(r"(?:원|돈|현금)이\s").exec(text).is_some_and(|money| account.test(money.rest()));
    let act = ends_in_an_official_act(text);
    let accused = |rest: &str| !re!(r"^\s*(?:혐의|의혹|의심)").test(rest) && !(act && describes_a_noun(rest));
    alleges(text)
        || (!act && (prosecutor.test(text) || suspect))
        || passes_money
        || bribe
        || misconduct.match_all(text).iter().any(|word| accused(word.rest()))
}

fn assessment() -> &'static Re {
    re!(
        r"무책임|무능|참담|포퓰리즘|실정|졸속|폭거|망국|독선|탁월|치적|훌륭|위대|쾌거|현명|어리석|정쟁|기만|최악|최선|폭주|선동|굴욕|퍼주기|악법|잘못된|바람직|정당한|부당|해야\s*한다"
    )
}

/// Whether the text judges somebody or something.
pub(crate) fn has_assessment(text: &str) -> bool {
    assessment_word(text).is_some()
}

/// The first word that judges somebody or something.
pub(crate) fn assessment_word(text: &str) -> Option<String> {
    // 정치+적, 상반기+만 and the legal term 부당이득금 each contain a different evaluative word.
    // Mask only that occurrence so a separate judgment in the same sentence still needs review.
    let other_words = re!(
        r"(?:정치|수치|가치|위치|자치|통치)적|(?:상반기|하반기|분기|학기|회기|임기|하기)만|부당이득|부당\s+이득(?:금|\s*반환)|시위대|실정법"
    );
    assessment().exec(&other_words.replace_all(text, |_| " ".into())).map(|word| word.all().to_owned())
}

/// Whether a whole word judges somebody or something. A listed word before another noun is a term
/// of its own (부당노동행위, 부당해고), and so is one inside a word (순위대로, 신청하기만). With a
/// particle, an ending or a suffix it counts: 독선적인, 퍼주기식, 선동꾼, 현명치, 무책임하게도.
pub(crate) fn judges(text: &str) -> bool {
    // 지역 실정에 맞게 and 어려운 실정이다 speak of circumstances, not of misrule. 최선 can begin
    // a person's name, which has three syllables and stands before a title.
    let other_words = re!(
        r"실정(?=에\s*(?:맞|따라|비춰|어두)|을\s*(?:감안|고려|반영)|상\s|이다)|(?<![가-힣])(?:실정법|폭주족|(?:최선|선동|현명|위대)(?![한함인의적을은이가꾼책극성식치용질화당])[가-힣](?=\s(?:(?:전|현)\s)?[가-힣]{0,4}(?:대통령|총리|장관|차관|외무상|의원|시장|군수|구청장|지사|대표|위원장|회장|사장|총장|교수|감독|선수|기자|씨)))"
    );
    const PARTICLE: &str = r"(?:[이가을를은는의에도만로과와]|으로|에서|보다)?(?![가-힣])";
    let judgment = re!(format!(
        r"(?<![가-힣])(?:대국민\s*)?(?:어리석|잘못된|정당한|(?:포퓰리즘|졸속|폭거|독선|정쟁|굴욕|퍼주기)|(?:무책임|무능|참담|탁월|훌륭|위대|현명|부당|바람직|실정|망국|치적|쾌거|기만|최악|최선|악법|폭주|선동)(?:[적식성력하한했함히]|[화당][된되됐하한했]|거리|스[러런럽]|해(?![가-힣])|이[다었라며]|입니|였|(?!죄)[가-힣]?들?{PARTICLE}))"
    ));
    judgment.test(&other_words.replace_all(text, |_| " ".into()))
}

/// Whether the text says what ought to be done. A rule says it too (서류를 모두 제출해야 한다), so a
/// duty can be a fact.
pub(crate) fn duty(text: &str) -> bool {
    re!(r"(?<!이제)야\s*(?:한다|합니다)").test(text)
}

/// Whether the quotation itself ends in a verdict.
///
/// A direct verdict such as "부당하다" or "치적이다" differs from a report that
/// somebody reached that verdict ("부당하다고 판결했다").
pub(crate) fn ends_in_value_judgment(quote: &str) -> bool {
    let last_word = re!(r"(?:^|\s)([가-힣]+)[.!。！]?$");
    let evaluative_verb =
        re!(r"^(?:무책임|무능|참담|탁월|훌륭|위대|현명|부당|바람직)(?:하다|합니다|했다|했습니다)$");
    let copula = re!(r"(?:이다|입니다|이었다|이었습니다|였다|였습니다|이에요|예요)$");
    let Some(predicate) = last_word.exec(trim(quote)).and_then(|m| m.get(1)) else { return false };
    let noun = copula.replace_first(predicate, |_| String::new());
    evaluative_verb.test(predicate) || assessment().exec(&noun).is_some_and(|m| m.all() == noun)
}

/// The last digit of a figure with its unit. Matching the whole figure takes quadratic time.
pub(crate) fn quantitative() -> &'static Re {
    re!(r"\d\s*(?:[%％]|퍼센트|명|건|만|억|조|원|배|년|월|일|표|석|점|회|곳)")
}

/// Whether the text states an amount. The number of an article of law (제5조, 도로법 40조)
/// is none.
pub(crate) fn amount(text: &str) -> bool {
    let article = re!(r"제\s*\d+\s*[조항호](?:의\s*\d+)?|(?:법|조례|규칙|시행령)\s*\d+조(?!\s*원)");
    quantitative().test(&article.replace_all(text, |_| " ".into()))
}

/// An official act or a change that a record can confirm.
pub(crate) fn event_fact() -> &'static Re {
    re!(
        r"의결|가결|부결|표결|집행|통과|인상|인하|삭감|증액|감액|폐지|도입|인정했|선고|(?:판결|판시)(?:했|하였)|기소|체포|구속|증가|감소|늘렸|늘린|늘었|줄였|줄인|줄었|찬성했|반대했"
    )
}

/// An expected event.
pub(crate) fn forecast() -> &'static Re {
    re!(
        r"(?:될|할|늘|오를|내릴|줄|높아질|낮아질|늘어날|감소할|증가할|이길|패할|거둘|받을|넘을|이어질|커질)\s*(?:것|전망|예정|계획|가능성)|예상(?:된|한|했)|전망(?:된|한|했)"
    )
}

/// A final verb that attributes a quotation to its speaker.
pub(crate) fn reporting_verb() -> &'static Re {
    re!(
        r"(?:말|밝|전|주장|강조|설명|반박|비판|지적|촉구|반대|찬성|답|물|되물|덧붙|비난|평가|해명|요구|호소|우려|반발|질타|꼬집|반문|토로|외)(?:했|혔|었|였|쳤)다[.!?]?$"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn past_tense_syllables_end_in_a_double_s() {
        assert_eq!(PAST.chars().count(), 399);
        assert!("했였켰렸".chars().all(|c| PAST.contains(c)) && !PAST.contains('하'));
    }

    #[test]
    fn a_word_inside_another_word_is_not_a_judgment() {
        assert!(has_assessment("무책임한 결정이다") && has_assessment("부당한 처분이다"));
        assert!(!has_assessment("정치적 중립") && !has_assessment("부당이득금을 돌려줬다"));
        assert!(has_assessment("부당이득금을 돌려준 것은 부당하다"));
    }

    #[test]
    fn an_allegation_beside_the_statement_is_not_the_statement() {
        for text in [
            "보건소는 의심 증상을 보인 학생 28명을 검사했다.",
            "경찰은 도난 의심 차량 9대를 견인했다.",
            "플랫폼은 불법 의심 광고 70건을 지웠다.",
            "학회는 표절 의혹 논문 6편을 다시 심사했다.",
            "농장에서 감염 의심 닭 세 마리가 나왔다.",
            "횡령 의혹 조합장이 물러났다.",
            "감사관은 배임 혐의로 전 이사를 고발했다.",
            "법원은 배임 혐의를 받는 전 이사의 항소를 기각했다.",
            "의회는 특혜 의혹과 관련해 조사단 구성을 의결했다.",
            "검찰은 무혐의 결론을 냈다.",
        ] {
            assert!(!alleges(text), "{text}");
        }
        for text in [
            "조합장의 배임 의혹이 나왔다.",
            "감염 의심 환자가 숨졌다는 의혹이 일었다.",
            "전 이사는 배임 혐의를 받고 있다.",
            "배임 의혹 제기가 이어졌다.",
            "특혜 의혹 속에 공사가 시작됐다.",
            "주민들은 구청을 의심했다.",
            "배임 의혹이 불거지자 의회는 조사단 구성을 의결했다.",
            "용의자가 달아났다.",
            "그는 배임 혐의를 부인했다.",
            "특혜 의혹을 해명했다.",
            // The person whom the allegation describes acts.
            "횡령 의혹 이사장이 기금을 옮겼다.",
            "갑질 의혹 코치가 선수 네 명을 때렸다.",
            "비리 의혹 군수가 업자에게 봉투를 받았다.",
            "사기 혐의 조직이 노인 20명에게서 3억 원을 가로챘다.",
            "절도 의심 여성이 가방을 들고 나갔다.",
        ] {
            assert!(alleges(text), "{text}");
        }
    }

    #[test]
    fn an_accusation_is_not_an_official_act() {
        for text in [
            "노조는 회사가 기금 2억 원을 빼돌렸다고 주장했다.",
            "야당은 구청장이 업자에게 2억 원을 받았다고 밝혔다.",
            "여당은 구청장이 업자에게 2억 원을 받았다고 밝혔다.",
            "검찰은 이사가 계약서를 두 번 썼다고 밝혔다.",
            "공소장에 따르면 이사는 계약서를 두 번 썼다.",
            "단체는 구청이 불법 자금 2억 원을 썼다고 폭로했다.",
            "주민들은 구청이 조례를 어기고 허가를 내줬다고 말했다.",
            "그는 이사가 배임 의혹을 받는다고 전했다.",
            "이사는 “직원이 서류를 조작했다”고 말했다.",
            "단체는 구청이 특혜를 줬다고 주장했다.",
            "경찰은 김 씨가 창문을 깨고 들어갔다고 밝혔다.",
            "단체는 군수가 땅을 몰래 사들였다고 주장했다.",
            "이사는 직원이 자전거를 훔쳤다고 말했다.",
            "환경단체는 농장이 오수를 무단 방류했다고 밝혔다.",
            "노조는 회사가 수당을 떼먹었다고 말했다.",
            "업자는 “의원에게 현금 3억 원을 건넸다”고 말했다.",
            "단체는 3억 원이 군수 통장으로 들어갔다고 말했다.",
        ] {
            assert!(accuses(text), "{text}");
        }
        for text in [
            "구는 불법 주차 차량 40대를 단속했다고 밝혔다.",
            "검찰은 전 이사를 배임 혐의로 기소했다고 밝혔다.",
            "구는 감염 의심 신고 12건을 접수했다고 밝혔다.",
            "구는 도서관 이용자가 3만 명이었다고 밝혔다.",
            "위원장은 “정치적 중립 서약서가 접수됐다”고 말했다.",
            "연구원은 유용한 정보 40건을 모았다고 말했다.",
            "학교는 급식 단가를 200원 올렸다고 설명했다.",
            "구는 주민에게 쿠폰 3만 장을 나눠 줬다고 밝혔다.",
            "협회는 로비에서 전시를 열었다고 전했다.",
            "센터는 상담이 하루 40건씩 들어온다고 했다.",
            "경찰은 운전자가 현장에서 숨졌다고 밝혔다.",
            "경찰은 도로 두 곳을 막았다고 전했다.",
            "무단 전재 및 재배포 금지",
        ] {
            assert!(!accuses(text), "{text}");
        }
    }

    /// With one pattern for the police, the person and the thing this takes minutes.
    #[test]
    fn a_long_passage_is_read_in_a_short_time() {
        let start = std::time::Instant::now();
        for repeated in ["경찰은 김 씨가 ", "김 씨가 물을 ", "업자에게 돈을 ", "횡령 의혹 조합장이 돈을 "]
        {
            let text = format!("{}말했다.", repeated.repeat(3_000));
            let _ = (accuses(&text), alleges(&text), judges(&text));
        }
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn a_judgment_is_a_whole_word() {
        for text in [
            "독선적인 예산안이다.",
            "퍼주기식 지원금이다.",
            "기만적인 계약이다.",
            "선동성 광고를 냈다.",
            "정쟁거리 안건이다.",
            "무책임하게도 도로를 막았다.",
            "졸속행정이 문제다.",
            "정권의 실정을 비판했다.",
            "이는 대국민기만이다.",
            "최악의 가뭄이다.",
            "훌륭했다.",
            "부당노동행위를 부추긴 것은 부당하다.",
            // Other endings and suffixes.
            "바람직하지 못하고 현명치 못한 처사다.",
            "훌륭치 않은 결과가 나왔다.",
            "치적용 행사에 9억 원이 들었다.",
            "선동꾼 20명이 도로를 막았다.",
            "기만책 2건이 드러났다.",
            "기만극에 주민 20명이 속았다.",
            "무능화된 조직이 예산을 썼다.",
            "기만당한 회원이 20명이다.",
        ] {
            assert!(judges(text), "{text}");
        }
        for text in [
            "노동위는 부당노동행위 여부를 심리했다.",
            "직원은 부당해고 구제를 신청했다.",
            "법원은 부당이득 반환을 명령했다.",
            "실정법에 없는 조항이다.",
            "학교는 지역 실정에 맞게 시간표를 고쳤다.",
            "농가는 일손이 부족한 실정이다.",
            "시위대가 광장에 모였다.",
            "선수들은 순위대로 입장했다.",
            "구는 신청하기만 하면 심사한다고 안내했다.",
            "협회는 감독선임 절차를 시작했다.",
            "구단은 우선동의 규정을 지웠다.",
            "순찰대는 폭주족 단속을 마쳤다.",
            "내란선동죄 조항이 바뀌었다.",
            "최선호 의원이 귀국했다.",
            "정치적 중립",
        ] {
            assert!(!judges(text), "{text}");
        }
    }

    #[test]
    fn an_article_of_law_is_no_amount() {
        for text in ["조례안 제7조는 삭제됐다.", "제3조의2 제1항을 고쳤다.", "도로법 40조에 따라 막았다."]
        {
            assert!(quantitative().test(text) && !amount(text), "{text}");
        }
        assert!(amount("제7조에 따라 3조 원을 썼다.") && amount("예산은 7조 원이다."));
    }

    #[test]
    fn a_figure_needs_a_unit() {
        assert!(quantitative().test("1,234.5 억") && !quantitative().test("제3자는 1, 2"));
        assert!(!quantitative().test(&"1,".repeat(50_000)));
    }

    #[test]
    fn a_reported_judgment_is_not_the_speakers_own() {
        assert!(ends_in_value_judgment("이번 처분은 부당하다.") && ends_in_value_judgment("그것은 치적이다"));
        assert!(!ends_in_value_judgment("법원은 부당하다고 판결했다") && !ends_in_value_judgment("50명이다"));
    }
}
