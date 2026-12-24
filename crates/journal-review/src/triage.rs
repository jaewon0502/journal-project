//! What an editor should check in a passage, and which verdicts fit it.

mod poll;

use crate::reading::{self, Kind};
use crate::segments::subjects_of;
use crate::source::nonblank;
use crate::verdict::Status;
use crate::wording::{
    accuses, allegation, alleges, amount, attributed, duty, event_fact, has_assessment, is_office, judges,
    names_somebody, quantitative,
};
use journal_source::js::{Re, trim};
use journal_source::re;
use std::ops::Range;

/// What to check in a passage, and the verdicts that it allows.
pub(crate) struct Triage {
    pub hints: Vec<String>,
    pub allowed_statuses: Vec<Status>,
}

/// A short quotation followed by a case particle. Whether it is a name, `is_title` says.
fn quoted_name() -> &'static Re {
    re!(
        r#"[“"]([^“”"\n]{1,30}[^다라요까죠\s.!?])[”"](?=(?:을|를|이|가|은|는|의|과|와|에|에서|으로|로|도)(?:[\s.,]|$))"#
    )
}

fn is_title(name: &str) -> bool {
    !has_assessment(name) && ![quantitative(), event_fact(), allegation()].iter().any(|re| re.test(name))
}

/// Where the quoted names of the text stand, with their quotation marks.
pub(crate) fn quoted_names(text: &str) -> Vec<Range<usize>> {
    let quotations = quoted_name().match_all(text).into_iter();
    quotations.filter(|m| m.get(1).is_some_and(is_title)).map(|m| m.start()..m.end()).collect()
}

/// Whether the text reports speech, after quoted names are set aside.
///
/// A short quoted name followed by a case particle (“노란봉투법”을) is a title, not speech.
/// A quotation ending like a sentence (“시장은 사퇴하라”는) or carrying an evaluation,
/// a figure, an event or an allegation is always speech.
///
/// Frozen: old receipts, the source suggestions of `suggest.rs` and the rules for a fact inside
/// speech depend on this answer. A new reporting frame (공시했다, 집계했다, 조사한 결과) can add
/// a verdict in `triage` (see `passes_on`), but it must not change this function.
pub(crate) fn reports_speech(text: &str) -> bool {
    let titled = quoted_name().replace_all(text, |found| {
        let name = found.get(1).unwrap_or_default();
        if is_title(name) { format!("「{name}」") } else { found.all().to_owned() }
    });
    attributed().test(&titled)
}

/// Whether the speaker made a thing known and not a statement: 위치를 밝혔다, 명단을 발표했다.
/// That is an event. A feeling or a stance (심정을 밝혔다, 결백을 주장했다) and a statement in a
/// noun (고쳤음을 알렸다, 폭발 사실을 밝혔다) are not.
pub(crate) fn makes_a_thing_known(text: &str) -> bool {
    let known = re!(
        r"(?<![가-힣A-Za-z])([가-힣A-Za-z]+)[을를]\s+(?:(?!\S*[을를]\s)\S+\s+){0,2}?(?:밝혔|발표했|설명했|전했|알렸|공개했)(?:다|습니다|고|으며|지만)"
    );
    let stance = re!(
        r"(?:심정|심경|소회|소감|유감|감사|사과|사죄|위로|애도|조의|축하|각오|포부|불만|불쾌감|우려|기대|뜻|입장|의견|생각|의지|결의|결백|무죄|소신|견해|신념|다짐|약속|희망|확신|지지|반대|찬성|환영|격려|응원|인사|안부|주장|논리|당위|필요|사실|점|것|정황|소식|이유|까닭|사정|문제|한계|방침|전망|비판|평가|가능성|중요성|필요성|당위성|심각성|절박함)$|(?<!안|점|중|관)심$|(?<!소|교|독|유|대)감$|(?<![게처시포채모])[함움음됨]$"
    );
    let statement = re!(r#"[“”"]|[다라냐자까][고며는]\s|면서\s|에\s*(?:따르면|의하면)"#);
    // 단체는 시장이 산 땅의 위치를 밝혔다 also states what the mayor did.
    let another = |subject: &String| {
        let noun = subject.trim_end_matches(['은', '는', '이', '가']);
        names_somebody(noun) || is_office(noun)
    };
    !statement.test(text)
        && !subjects_of(text).iter().skip(1).any(another)
        && known.exec(text).and_then(|m| m.get(1)).is_some_and(|thing| !stance.test(thing))
}

/// Whether the text passes on what somebody stated, asked for, surveyed or estimated, also where
/// `reports_speech` finds no speech. The record of that statement can then close the row.
fn passes_on(text: &str) -> bool {
    // -다고 and -다는 always report words. -라는 also names a thing (‘청년수당’이라는 제도).
    let clause = re!(
        r"[가-힣][다냐자]는\s*(?:입장|취지|이유|뜻|의견|주장|설명|지적|방침|분석|평가|소식|말|계획|얘기|이야기|보도|전망)|[가-힣][다라냐자](?:고|며|면서)\s+(?!있|하면|해도|해서|판결|선고|결정|의결|확정)|라는\s*(?:입장|취지|이유|뜻|의견|주장|설명|지적|방침|분석|평가)|에\s*(?:따르면|의하면)"
    );
    let stance = re!(
        r"(?:[을를]|입장|뜻|의견|의사)\s*(?:\S+\s+){0,3}?(?:비판|비난|규탄|촉구|요구|요청|제안|건의|호소|지지|반박|부인|환영|지적|주장|강조|제기)(?:했|한\s*바|하고\s*있|해\s*왔)|(?:입장|뜻|의견|성명|논평)[을를]\s*(?:냈|내놨|내놓았|밝혔|표했|전했|발표했)"
    );
    let survey = re!(
        r"조사(?:한)?\s*결과|추산으로|(?:추산|추정|전망|예측|예상|분석|진단|관측)(?:했|한)다|(?:집계|공시|추계)했다"
    );
    [clause, stance, survey].iter().any(|re| re.test(text))
}

/// Whether the text is a byline, a credit or a contact line, so that there is nothing to check.
/// A caption, a label or a name with a title can hold a claim without a verb (사진=끊긴 도로, 해임
/// 감독). So a credit counts only with a writer or a source, and a source only by its ending.
fn states_nothing(text: &str) -> bool {
    // 구속 기자 and 한심한 기자 are no names.
    const NAME: &str = r"(?:[김이박최정강조윤장임한오서신권황안송전홍유고문양손배백허남심노하곽성차주우구민류나진지엄채원천방공현함변염여추도소석선설마길연위표명기반왕금옥육인맹제모탁국어은편용][가-힣]{2}|(?:남궁|황보|제갈|선우|독고)[가-힣]{1,2})(?<![한된던는긴친킨의를적])";
    const WRITER: &str =
        r"(?:(?:인턴|수습|객원|선임|전문|사진|영상)\s*)?(?:기자|특파원|PD|피디|앵커|논설위원|편집위원)";
    const CREDIT: &str = r"(?:사진|그래픽|영상|일러스트|삽화|촬영|글|자료|출처|취재|편집|번역)";
    const AGENCY: &str = r"(?:[가-힣A-Za-z]*(?:뉴스|통신|일보|신문|방송|[시군구도]청|교육청|경찰청|소방청|기상청)|AP|AFP|로이터|EPA|KBS|MBC|SBS|YTN)";
    const GIVER: &str = r"(?:[가-힣A-Za-z]+\s)?[가-힣A-Za-z]*(?:(?<!도)시|군|구|도|의회|소방서|경찰서|본부|재단|공단|공사|협회|위원회|박물관|미술관|도서관|구단|연맹|대학교|연구원|연구소)|독자|시민|유족|경찰|검찰|제보자|본인";
    let line = re!(format!(
        r"^(?:\([^()=]{{2,20}}=[^()=]{{2,20}}\)\s*)?{NAME}(?:\s*[·,]\s*{NAME})*\s*{WRITER}(?:\s*=|\s+\S+@\S+)?$|^{CREDIT}\s*[=:]\s*(?:{AGENCY}|{NAME}\s*(?:{WRITER}|작가))$|^{CREDIT}\s*[=:]\s*(?:{AGENCY}|{GIVER})\s*제공$|^(?:{CREDIT}\s*[=:]\s*)?(?:{AGENCY}|{GIVER})\s*(?:자료\s*사진|캡처|갈무리)$|^(?:(?:제보|문의|이메일|전화|연락처)\s*[=:]?\s*)?(?:\S+@\S+|https?://\S+|0\d{{1,2}}-\d{{3,4}}-\d{{4}})$|^무단\s*전재(?:\s*및|,|·)?\s*재배포\s*금지$"
    ));
    let marks = re!(r"^[\[(<〈]([^\[\]()<>〈〉]*)[\])>〉]$");
    let bare = marks.replace_first(trim(text), |m| m.get(1).unwrap_or_default().to_owned());
    let mut parts = re!(r"[/|]").split(&bare).into_iter().filter(|part| nonblank(part)).peekable();
    let claims = [quantitative(), event_fact(), allegation()].iter().any(|re| re.test(text));
    parts.peek().is_some()
        && parts.all(|part| line.test(trim(part)))
        && !claims
        && !accuses(text)
        && !reports_speech(text)
}

/// Read a passage. `previous` is the passage before it in the same paragraph, or empty.
pub(crate) fn triage(text: &str, previous: &str) -> Triage {
    let (speech, suspicion) = (reports_speech(text), allegation().test(text));
    let (number, evaluation) = (quantitative().test(text), has_assessment(text));
    let event = event_fact().test(text);
    let (judgment, passed_on) = (judges(text) || duty(text), !speech && passes_on(text));
    let figure_hint = poll::review_hint(text, previous)
        .or_else(|| amount(text).then(|| "수치의 기간, 단위, 분모와 비교 기준을 확인하세요.".into()));
    let hint = |shown: bool, hint: &str| shown.then(|| hint.to_owned());
    let hints = [
        hint(
            speech,
            "누가 누구에 대해 어떤 말을 했는지 원발언과 대조하세요. 발언 내용 자체의 사실성은 별도 쟁점입니다.",
        ),
        hint(
            passed_on,
            "누가 언제 낸 입장·조사·추산인지 그 원자료와 대조하세요. 내용이 사실인지는 별도로 확인해야 합니다.",
        ),
        hint(suspicion, "의혹 제기·수사·확정 판단의 단계, 당사자의 답변과 추가 근거를 확인하세요."),
        figure_hint,
        hint(judgment, "평가·비판의 주체와 강도를 보존하고 확인할 사실이 함께 있는지 살펴보세요."),
        hint(
            judgment && (amount(text) || event),
            "같은 문장에 확인할 사실과 평가 표현이 있습니다. 확인한 구절을 지정하세요.",
        ),
    ];
    let mut allowed_statuses = by_words(text, speech, suspicion, evaluation, number || event);
    let mut offer = |status, first: bool| {
        if !allowed_statuses.contains(&status) {
            allowed_statuses.insert(if first { 0 } else { allowed_statuses.len() }, status);
        }
    };
    if !speech {
        if !alleges(text) && !judges(text) {
            offer(Status::Fact, !duty(text));
        }
    } else if !accuses(text) && !reading::tells_on_others(text) {
        let reading = reading::read(text);
        if reading::states_a_fact(text) {
            offer(Status::Fact, false);
        }
        if reading.has(Kind::Factual) && reading.has(Kind::Nonfactual) {
            offer(Status::Mixed, false);
        }
    }
    if passed_on {
        offer(Status::Attribution, false);
    } else if !speech && !duty(text) && reading::only_nonfactual(text) {
        offer(Status::Opinion, false);
    }
    if states_nothing(text) {
        offer(Status::NoClaim, false);
    }
    Triage { hints: hints.into_iter().flatten().collect(), allowed_statuses }
}

/// The verdicts by the listed words alone. `triage` only adds to them: a verdict that an editor
/// could give stays possible.
fn by_words(text: &str, speech: bool, suspicion: bool, evaluation: bool, record: bool) -> Vec<Status> {
    use Status::*;
    let unproven = re!(r"의혹|혐의|의심|용의자");
    let proceeding = re!(
        r"기소(?:했|됐|되었|유예)|무죄.{0,8}(?:선고|판결|확정)|유죄.{0,8}(?:선고|판결|확정)|공소.{0,4}제기|수사.{0,5}(?:착수|개시)|수사\s*중|불송치|불기소|구속영장.{0,8}(?:청구|발부|기각)"
    );
    // An evaluative word must not turn a reported allegation into a checkable fact span.
    if speech || (unproven.test(text) && !proceeding.test(text)) {
        vec![Attribution, Partial, Held, Contradicted]
    } else if evaluation && record {
        vec![Mixed, Partial, Held, Contradicted]
    } else if record || suspicion {
        vec![Fact, Partial, Held, Contradicted, Mixed]
    } else if evaluation {
        vec![Opinion, Mixed, Partial, Held, Contradicted]
    } else {
        Status::ALL.to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_status(text: &str) -> Status {
        triage(text, "").allowed_statuses[0]
    }

    #[test]
    fn a_quoted_name_is_not_speech() {
        assert!(!reports_speech("국회가 “노란봉투법”을 논의했다."));
        assert!(
            reports_speech("국회가 “악법”을 논의했다.")
                && reports_speech("“시장은 사퇴하라”는 구호가 나왔다.")
        );
        let text = "의회가 “악법”을, 시장이 \"청년수당\"을 논의했다.";
        let names: Vec<_> = quoted_names(text).into_iter().map(|name| &text[name]).collect();
        assert_eq!(names, ["\"청년수당\""]);
    }

    /// Old receipts hold a fact on such rows without a second source.
    #[test]
    fn a_filing_or_a_survey_is_not_speech() {
        for text in [
            "회사는 매출 30억 원을 공시했다.",
            "연구원은 올해 성장률을 2.1%로 전망했다.",
            "통계청은 출생아를 23만 명으로 집계했다.",
            "센터가 조사한 결과 이용자는 300명이었다.",
            "시는 피해액을 5억 원으로 추산했다.",
        ] {
            assert!(!reports_speech(text) && !crate::reading::read(text).speech, "{text}");
            assert_eq!(first_status(text), Status::Fact, "{text}");
        }
    }

    #[test]
    fn the_wording_decides_the_first_verdict() {
        assert_eq!(first_status("시장은 “예산이 부족하다”고 말했다."), Status::Attribution);
        assert_eq!(first_status("시장의 횡령 의혹이 있다."), Status::Attribution);
        assert_eq!(first_status("검찰은 횡령 혐의로 시장을 기소했다."), Status::Fact);
        assert_eq!(first_status("의회는 무책임하게 예산을 삭감했다."), Status::Mixed);
        assert_eq!(first_status("무책임한 태도다."), Status::Opinion);
        assert_eq!(triage("회의가 열렸다.", "").allowed_statuses, Status::ALL);
    }

    #[test]
    fn to_make_a_thing_known_is_an_event() {
        for text in [
            "구는 새 청사의 위치를 밝혔다.",
            "협회는 수상자 명단을 발표했다.",
            "세 업체가 입찰 뜻이 담긴 서류를 공개했다.",
            "구단은 선수 두 명의 이적을 알렸다.",
            "학교는 시험 일정을 누리집에 공개했다.",
            "교육청은 감사 결과를 공개했다.",
            "연구소는 새 백신의 효능 자료를 발표했다.",
            "시는 공사 기간을 주민에게 설명했다.",
            "회사는 신제품을 공개했고 주문을 받았다.",
            "재단은 장학생 선발 기준을 밝혔다.",
        ] {
            assert!(makes_a_thing_known(text), "{text}");
        }
        for text in [
            "그는 착잡한 심정을 밝혔다.",
            "위원장은 반대 입장을 밝혔다.",
            "주민들은 고마운 뜻을 전했다.",
            "대표는 유감을 표하며 사과를 전했다.",
            "구는 공사가 늦어진다고 밝혔다.",
            "구는 “공사가 늦어진다”고 밝혔다.",
            "구에 따르면 공사는 다음 달 끝난다.",
            "협회는 명단이 틀렸다며 정정 자료를 발표했다.",
            "선수는 우승 소감을 밝혔다.",
            "도서관이 문을 열었다.",
        ] {
            assert!(!makes_a_thing_known(text), "{text}");
        }
    }

    /// A listed word inside another word, a legal term or a modifier takes no verdict away.
    #[test]
    fn a_word_beside_the_statement_leaves_the_fact() {
        for text in [
            "노동위는 부당노동행위 신고 12건을 접수했다.",
            "학교는 지역 실정에 맞게 시간표를 고쳤다.",
            "보건소는 의심 증상을 보인 학생 28명을 검사했다.",
            "감사관은 배임 혐의로 전 이사를 고발했다.",
        ] {
            assert_eq!(first_status(text), Status::Fact, "{text}");
        }
        // A rule is a fact, and a duty can still be an opinion.
        let duty = triage("신청자는 서류를 모두 제출해야 한다.", "").allowed_statuses;
        assert!(duty[0] == Status::Opinion && duty.contains(&Status::Fact));
        // The person whom an allegation describes does the alleged thing.
        for text in [
            "배임 의혹 이사장이 기금을 옮겼다.",
            "폭행 의혹 코치가 선수 네 명을 때렸다.",
            "비리 의혹 군수가 업자에게 봉투를 받았다.",
            "보이스피싱 혐의 일당이 상인 20명에게서 3억 원을 가로챘다.",
            "절도 의심 남성이 자전거를 끌고 갔다.",
        ] {
            let allowed = triage(text, "").allowed_statuses;
            assert!(allowed[0] == Status::Attribution && !allowed.contains(&Status::Fact), "{text}");
        }
        // The words that stay outside the statement still count in the statement itself.
        for text in ["조합장의 배임 의혹이 나왔다.", "특혜 의혹 속에 공사가 시작됐다."]
        {
            let allowed = triage(text, "").allowed_statuses;
            assert!(allowed[0] == Status::Attribution && !allowed.contains(&Status::Fact), "{text}");
        }
        for text in ["독선적인 예산안이 통과됐다.", "퍼주기식 지원금 3억 원이 나갔다."]
        {
            let Triage { hints, allowed_statuses } = triage(text, "");
            assert!(allowed_statuses[0] != Status::Fact, "{text}");
            assert!(hints.iter().any(|hint| hint.starts_with("평가·비판의 주체")), "{text}");
        }
    }

    /// The words that a speech row adds to attribution, partial, held and contradicted.
    fn added(text: &str) -> Vec<Status> {
        let allowed = triage(text, "").allowed_statuses;
        assert_eq!(allowed[..4], [Status::Attribution, Status::Partial, Status::Held, Status::Contradicted]);
        allowed[4..].to_vec()
    }

    #[test]
    fn a_speech_can_state_a_fact_or_a_fact_and_a_judgment() {
        for text in [
            "시장은 “도서관 이용자가 3만 명을 넘었다”고 말했다.",
            "구는 새 주차장이 지난달 문을 열었다고 밝혔다.",
            "소방서에 따르면 화재로 창고 두 동이 탔다.",
            "기상청은 어제 최고 기온이 31도였다고 발표했다.",
            "어민회는 그물이 하루 12kg씩 버려진다고 말했다.",
            "“정류장 네 곳을 옮겼다”고 버스조합은 말했다.",
            "구는 새 청사의 위치를 밝혔다.",
            "검찰은 전 이사를 배임 혐의로 기소했다고 밝혔다.",
        ] {
            assert_eq!(added(text), [Status::Fact], "{text}");
        }
        for text in [
            "시장은 “방문객이 120만 명을 넘었다. 내년에도 늘어날 것”이라고 말했다.",
            "위원회는 심사를 마쳤고 “결과가 실망스럽다”고 평가했다.",
            "의회가 예산을 줄이자 시장은 “무책임하다”고 했다.",
            "상인회장은 “손님이 하루 300명 줄었는데 구는 보고만 있느냐”고 말했다.",
            "어촌계장은 “어획량이 9톤으로 줄었다”며 군에 도움을 요청했다.",
            "대표는 주문이 17% 줄었지만 봄에는 회복할 것이라고 말했다.",
        ] {
            assert_eq!(added(text), [Status::Mixed], "{text}");
        }
    }

    /// What another person did can always be an accusation, whatever the words are, so it stays
    /// with the verdict on the speech.
    #[test]
    fn another_persons_act_offers_nothing_more() {
        for text in [
            // Violence, theft, money, favours, records.
            "그는 “삼촌이 이웃을 밀쳤다”고 말했다.",
            "검사는 피고인이 가게를 털었다고 말했다.",
            "동네 상인은 “저 사람이 간판에 불을 붙였다”고 말했다.",
            "학생들은 코치가 후배를 걷어찼다고 말했다.",
            "종업원들은 점장이 수당 200만 원을 안 주고 가게를 닫았다고 말했다.",
            "낚시 모임은 농장이 오수 9톤을 하천에 흘려보냈다고 밝혔다.",
            "주민들은 군수가 조카를 군청에 앉혔다고 주장했다.",
            "가족은 요양원이 투약 일지를 바꿔 썼다고 주장했다.",
            "경찰은 이들이 빈집 열두 곳에서 6천만 원을 가져갔다고 밝혔다.",
            "야당 대표는 여당이 표결에 불참했다고 말했다.",
            "여당 대표는 야당이 표결에 불참했다고 말했다.",
            // With a judgment beside it.
            "신입 사원은 “팀장이 회식에서 저를 밀쳤다. 너무 억울하다”고 말했다.",
            "군의원은 “군수가 동창 회사에 공사를 줬다. 물러나야 한다”고 말했다.",
            "야당 대표는 “여당이 표결에 불참했다. 매우 유감”이라고 말했다.",
            "여당 대표는 “야당이 표결에 불참했다. 매우 유감”이라고 말했다.",
            // The act stands beside the quotation, or the speaker behind it.
            "노조는 점장이 수당 200만 원을 깎았다며 “부당하다”고 말했다.",
            "“부당하다”며 점장이 수당 200만 원을 깎았다고 노조는 말했다.",
            "이사는 장부를 고쳤고 직원은 이를 도왔다고 검찰은 밝혔다.",
            // Nobody is named, but the speaker is a victim or a witness.
            "유족은 “투약 일지를 바꿔 썼다”고 말했다.",
            "피해자는 돈을 다 가져갔다고 말했다.",
            // The act stands before the last verb.
            "주민은 “이장이 점검을 건너뛰어 둑이 무너졌다”고 말했다.",
            "단체는 “군수가 산 땅이 3만 평이었다”고 말했다.",
            "직원은 “부장에게 세 번 맞았다”고 말했다.",
            // Another person with the same title, or with another particle.
            "군수는 전임 군수가 빚 40억 원을 남겼다고 말했다.",
            "전임 군수는 군수가 빚 40억 원을 남겼다고 말했다.",
            "단체는 “군수도 땅을 샀다”고 말했다.",
            "단체는 “봉투 40개가 공무원에게 전달됐다”고 말했다.",
        ] {
            assert_eq!(added(text), [], "{text}");
        }
        // The speaker's own act, the act of an office, and what nobody did.
        for text in [
            "구는 헌책 2,000권을 나눠 줬다고 밝혔다.",
            "대표는 “우리 회사는 공장을 새로 지었다”고 말했다.",
            "주민은 “저는 민원을 세 번 냈다”고 말했다.",
            "야당은 의회가 조례를 폐지했다고 말했다.",
            "여당은 의회가 조례를 폐지했다고 말했다.",
            "변호인은 법원이 영장을 기각했다고 말했다.",
            "은행은 예금이 2조 원을 돌파했다고 밝혔다.",
            "주민은 “강풍이 지붕을 날렸다”고 말했다.",
            "의장은 조례안이 본회의를 통과했다고 말했다.",
            "경찰은 운전자가 현장에서 숨졌다고 밝혔다.",
        ] {
            assert_eq!(added(text), [Status::Fact], "{text}");
        }
    }

    /// The verb of saying has an object and no statement.
    #[test]
    fn a_feeling_or_a_stance_is_no_fact() {
        for text in [
            "감독은 벅찬 심경을 밝혔다.",
            "교장은 30년 교직 생활의 소감을 밝혔다.",
            "협회는 유감을 밝혔다.",
            "이사는 결백을 주장했다.",
            "교사는 무죄를 주장했다.",
            "학회는 개정안의 허점을 지적했다.",
            "총장은 연대의 가치를 강조했다.",
            "군은 상인 주장을 반박했다.",
            "유족은 고마움을 전했다.",
            "회사는 기계를 고쳤음을 밝혔다.",
            "단체는 군수가 산 땅의 위치를 밝혔다.",
        ] {
            assert_eq!(added(text), [], "{text}");
        }
        for text in
            ["후보는 불출마 의사를 밝혔다.", "군은 축제 일정을 발표했다.", "협회는 심사 결과를 전했다."]
        {
            assert_eq!(added(text), [Status::Fact], "{text}");
        }
    }

    /// An accusation, a denial, a condition, an estimate and a plan stay with the verdict on the
    /// speech, whoever speaks about whom.
    #[test]
    fn a_doubtful_speech_offers_nothing_more() {
        for text in [
            "야당은 구청장이 기금 2억 원을 횡령했다고 주장했다.",
            "여당은 구청장이 기금 2억 원을 횡령했다고 주장했다.",
            "노조는 “회사가 규정을 어겼다. 매우 유감”이라고 말했다.",
            "검찰은 이사가 서류를 두 번 고쳤다고 밝혔다.",
            "경찰은 김 씨가 창문을 깨고 들어갔다고 밝혔다.",
            "시장은 “돈을 받은 적이 없다”고 말했다.",
            "그는 “그날 회의에 가지 않았다”고 말했다.",
            "교수는 “금리가 내리면 집값이 오른다”고 말했다.",
            "구는 피해액이 5억 원으로 추산된다고 밝혔다.",
            "시는 내년에 공원을 열 계획이라고 밝혔다.",
            "시장은 “무책임하다”고 말했다.",
            "한 위원은 “회칙 5조를 그렇게 푸는 것은 억지”라고 비판했다.",
            // Possible, estimated, nearly so, or only under a condition.
            "소방당국은 이재민이 최대 80명에 이를 수 있다고 밝혔다.",
            "방송은 최소 9명이 갇혔을 수 있다고 전했다.",
            "축제 측은 손님이 2만 명쯤으로 짐작된다고 말했다.",
            "군은 피해액이 9억 원에 달할 거로 내다봤다고 밝혔다.",
            "공장은 하마터면 작업자 5명이 다칠 뻔했다고 밝혔다.",
            "군수는 “돈만 있었어도 다리 2개를 놓았다”고 말했다.",
            // Denied or unknown.
            "병원은 오류를 몰랐다고 밝혔다.",
            "비서관은 “협상이 끝났다는 기사는 오보였다”고 밝혔다.",
            "구단은 이적설이 사실과 다르다고 밝혔다.",
            // Planned, with a verb in the present.
            "군은 도비가 들어오는 대로 9억 원을 푼다고 밝혔다.",
            "교육부는 2031년까지 교실 4천 개를 짓는다고 밝혔다.",
            "군은 오는 5월 쉼터 3곳을 연다고 밝혔다.",
            "회사는 연말까지 매장 12곳을 늘린다고 발표했다.",
            "단장은 목표가 관객 5만 명이라고 말했다.",
        ] {
            assert_eq!(added(text), [], "{text}");
        }
    }

    #[test]
    fn a_survey_or_a_stance_can_be_attributed() {
        let attributed = |text| {
            let Triage { hints, allowed_statuses } = triage(text, "");
            let offered =
                allowed_statuses[0] != Status::Attribution && allowed_statuses.contains(&Status::Attribution);
            assert_eq!(offered, hints.iter().any(|hint| hint.starts_with("누가 언제 낸")), "{text}");
            offered
        };
        for text in [
            "연구원은 올해 성장률을 2.1%로 전망했다.",
            "회사는 매출 30억 원을 공시했다.",
            "센터가 조사한 결과 이용자는 300명이었다.",
            "조합은 행진에 650명이 나온 것으로 추산했다.",
            "입주민들은 승강기 4대의 교체를 관리소에 요구했다.",
            "협회는 이번 합의 12건에 지지 입장을 냈다.",
            "구는 도로 3곳을 고친다는 방침 아래 예산을 짰다.",
            "회사는 공장 2곳을 닫았다고 공시했다.",
        ] {
            assert!(attributed(text), "{text}");
        }
        for text in [
            "도로 3곳이 막혔다.",
            "의회는 예산 3억 원을 삭감했다.",
            "법원은 해고 3건이 무효라고 판결했다.",
            "‘청년수당’이라는 제도로 300명이 돈을 받았다.",
            "비가 온다고 해서 행사 3건을 미뤘다.",
            "전망대에 300명이 올랐다.",
            "구는 조사원 30명을 뽑았다.",
            "주민 40명이 공사를 지켜봤다.",
        ] {
            assert!(!attributed(text), "{text}");
        }
    }

    #[test]
    fn only_a_line_that_states_nothing_offers_no_claim() {
        for text in [
            "윤서리 기자",
            "윤서리 기자 desk@press.example",
            "(해솔=물빛뉴스) 윤서리 기자 =",
            "윤서리·한도윤 기자",
            "사진=해솔구 제공",
            "사진 = 윤서리 기자 / 그래픽 = 한도윤 기자",
            "[사진=해솔구 제공]",
            "해솔구 자료사진",
            "desk@press.example",
            "제보: 02-123-4567",
            "무단 전재 및 재배포 금지",
            "[사진=물빛뉴스]",
            "한도윤 특파원",
            "사진=독자 제공",
        ] {
            let allowed = triage(text, "").allowed_statuses;
            assert_eq!(allowed.last(), Some(&Status::NoClaim), "{text}");
            assert_ne!(allowed[0], Status::NoClaim);
        }
        for text in [
            "회의가 열렸다.",
            "해솔구 인구 3만 명 감소",
            "윤서리 구청장 사퇴",
            "윤서리 구청장 구속",
            "해솔구, 도서관 새로 연다",
            "윤서리 기자는 회의에 참석했다.",
            "사진 속 인물은 윤서리 기자다.",
            "“사진=해솔구 제공”이라고 적혀 있었다.",
            "사진=횡령 의혹을 받는 구청장",
            "자료: 해솔구 예산 3억 원",
            "행사 안내",
            "해솔구 도서관 폐쇄",
            // A caption or a label can hold a claim without a verb.
            "사진: 군수가 업자와 악수하는 모습",
            "영상: 제방 붕괴 장면",
            "사진=폭설로 막힌 고갯길",
            "자료=박물관 관람객 급증",
            "촬영: 요양원 폭행 현장",
            "글: 군수는 왜 물러났나",
            "허위 영상 캡처",
            "사진=무료 급식 제공",
            "출처=가짜 뉴스 화면",
            // So can a title, and some titles are also other words.
            "윤서리 전 구청장.",
            "파면 대통령",
            "경질 감독",
            "뺑소니 의원",
            "약물 복용 선수",
            "대필 교수",
            "채권 시장",
            "벼룩 시장",
            "해직 기자",
            "한심한 기자",
        ] {
            assert!(!triage(text, "").allowed_statuses.contains(&Status::NoClaim), "{text}");
        }
    }

    #[test]
    fn an_expectation_of_the_article_can_be_an_opinion() {
        for (text, opinion) in [
            ("이번 추위로 난방비가 3만 원 더 들겠다.", true),
            ("길이 막히면 운송비 40만 원이 더 들 것으로 보인다.", true),
            ("난방비가 3만 원 더 들었다.", false),
            ("구는 도로 3곳을 고칠 예정이다.", false),
        ] {
            assert_eq!(triage(text, "").allowed_statuses.contains(&Status::Opinion), opinion, "{text}");
        }
    }

    /// Whatever the wording, no verdict of the listed words is lost.
    #[test]
    fn nothing_that_was_offered_is_taken_away() {
        for text in [
            "시장은 “예산이 부족하다”고 말했다.",
            "시장의 횡령 의혹이 있다.",
            "의회는 무책임하게 예산을 삭감했다.",
            "무책임한 태도다.",
            "보건소는 의심 증상을 보인 학생 28명을 검사했다.",
            "신청자는 서류를 모두 제출해야 한다.",
            "구는 새 청사의 위치를 밝혔다.",
            "회의가 열렸다.",
        ] {
            let (speech, suspicion) = (reports_speech(text), allegation().test(text));
            let record = quantitative().test(text) || event_fact().test(text);
            let before = by_words(text, speech, suspicion, has_assessment(text), record);
            let allowed = triage(text, "").allowed_statuses;
            assert!(before.iter().all(|status| allowed.contains(status)), "{text}");
        }
    }

    #[test]
    fn each_kind_of_wording_has_a_hint() {
        let hints = |text| triage(text, "").hints.len();
        assert_eq!((hints("회의가 열렸다."), hints("참여자는 50명이다.")), (0, 1));
        assert_eq!(hints("의회는 무책임하게 예산 3억 원을 삭감했다."), 3);
        assert_eq!((hints("조례 제7조가 바뀌었다."), hints("제7조에 따라 3억 원을 썼다.")), (0, 1));
    }
}
