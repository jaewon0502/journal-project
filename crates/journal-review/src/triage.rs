//! What an editor should check in a passage, and which verdicts fit it.

mod claims;
mod policy;
mod poll;
mod record;

use crate::decision::{divides_reported_words, is_byline_or_credit, require_reported_fact};
use crate::numbers::measures;
use crate::reading;
use crate::segments::subjects_of;
use crate::study;
use crate::verdict::Status;
use crate::wording::{
    accuses, allegation, alleges, amount, attributed, duty, event_fact, has_assessment, is_office, judges,
    names_somebody, quantitative,
};
use journal_source::js::Re;
use journal_source::re;
pub(crate) use record::cites_a_record;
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

/// How the line begins that names the words of a record in what may be an opinion.
const CHECKABLE: &str = "확인할 사실일 수 있는 말";

impl Triage {
    /// Mark a passage inside a quotation that an earlier passage opens. The words are those of the
    /// speaker, so the verdict on the speech is possible, too.
    pub fn mark_as_quoted(&mut self) {
        self.hints.insert(0, "앞에서 열린 인용문 안의 문장입니다. 누가 한 말인지 확인하세요.".into());
        if !self.allowed_statuses.contains(&Status::Attribution) {
            self.allowed_statuses.push(Status::Attribution);
        }
    }
}

/// Read a passage. `previous` is the passage before it in the same paragraph, or empty.
pub(crate) fn triage(text: &str, previous: &str) -> Triage {
    let (speech, suspicion) = (reports_speech(text), allegation().test(text));
    let (number, evaluation) = (quantitative().test(text), has_assessment(text));
    let event = event_fact().test(text);
    let opinion = (number || event) && may_be_an_opinion(text, speech || suspicion);
    let (record, later) = (speech && cites_a_record(text), !study::is_measured());
    // A rule of a law is no judgment: …은 10일 전까지 의결해야 한다.
    let (judgment, passed_on) = (judges(text) || (duty(text) && !record), !speech && passes_on(text));
    let own_claims = if later { claims::hints(text, speech && !record) } else { vec![] };
    // The studies had this line beside dates too.
    let measured = if later { measures(text) } else { amount(text) };
    let figure_hint = poll::review_hint(text, previous)
        .or_else(|| measured.then(|| "수치의 기간, 단위, 분모와 비교 기준을 확인하세요.".into()));
    let hint = |shown: bool, hint: &str| shown.then(|| hint.to_owned());
    let mut hints: Vec<_> = [
        hint(
            record,
            "문장에 적힌 통계나 법령, 기록을 직접 찾아 대조하세요.",
        ),
        hint(
            speech && !record,
            "누가 누구에 대해 어떤 말을 했는지 원발언과 대조하세요. 발언 내용 자체의 사실성은 별도 쟁점입니다.",
        ),
        hint(
            passed_on,
            "누가 언제 낸 입장·조사·추산인지 그 원자료와 대조하세요. 내용이 사실인지는 별도로 확인해야 합니다.",
        ),
        hint(
            suspicion || later && claims::tells_of_a_crime(text),
            "의혹 제기·수사·확정 판단의 단계, 당사자의 답변과 추가 근거를 확인하세요.",
        ),
        figure_hint,
        hint(judgment, "평가·비판의 주체와 강도를 보존하고 확인할 사실이 함께 있는지 살펴보세요."),
        hint(
            judgment && (amount(text) || event),
            "같은 문장에 확인할 사실과 평가 표현이 있습니다. 확인한 구절을 지정하세요.",
        ),
    ]
    .into_iter()
    .flatten()
    .chain(own_claims)
    .collect();
    let mut allowed_statuses = by_words(text, speech, suspicion, evaluation, number || event);
    let mut offer = |status, first: bool| {
        if !allowed_statuses.contains(&status) {
            allowed_statuses.insert(if first { 0 } else { allowed_statuses.len() }, status);
        }
    };
    // A cited record states the fact itself. What its row offers as speech stays, because older
    // verdicts rest on it.
    if (!speech || record) && !alleges(text) && !judges(text) {
        offer(Status::Fact, !duty(text));
    }
    if speech && !accuses(text) && !reading::tells_on_others(text) {
        // `decide` refuses more than the reading sees, so no row offers what it would refuse.
        if reading::states_a_fact(text) && require_reported_fact(text).is_ok() {
            offer(Status::Fact, false);
        }
        if divides_reported_words(text) {
            offer(Status::Mixed, false);
        }
    }
    if passed_on {
        offer(Status::Attribution, false);
    } else if !speech && !duty(text) && reading::only_nonfactual(text) {
        offer(Status::Opinion, false);
    } else if opinion {
        offer(Status::Opinion, false);
        hints.push(format!(
            "{CHECKABLE}: {}. 문장 전체가 의견일 때만 ‘의견·가치판단’을 고르세요.",
            words_of_a_record(text)
        ));
    }
    if is_byline_or_credit(text) {
        offer(Status::NoClaim, false);
    }
    Triage { hints, allowed_statuses }
}

/// Whether a sentence with a figure or a word such as 인상 can still be an opinion of the article. An
/// allegation never is one.
fn may_be_an_opinion(text: &str, reported: bool) -> bool {
    !(study::is_measured() || reported || accuses(text)) && policy::is_weighed(text)
}

/// The first event and the first figure, as the text writes them: ‘인상’, ‘1,200억’.
fn words_of_a_record(text: &str) -> String {
    let event = event_fact().exec(text).map(|event| format!("‘{}’", event.all()));
    let figure = quantitative().exec(text).map(|unit| {
        // The pattern begins at the last digit.
        let whole = |c: char| c.is_ascii_digit() || c == ',' || c == '.';
        let start = text[..unit.start()].trim_end_matches(whole).len();
        format!("‘{}’", &text[start..unit.end()])
    });
    event.into_iter().chain(figure).collect::<Vec<_>>().join(", ")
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

    /// A word such as 인상 or an amount does not make a fact of a plain opinion on a policy. The editor
    /// learns which word may be one.
    #[test]
    fn a_plain_opinion_on_a_policy_can_hold_a_word_of_a_record() {
        for (text, words) in [
            ("요금 인상은 너무 성급했다.", "‘인상’"),
            ("요금 인상은 부당하다.", "‘인상’"),
            ("버스 요금 인상 시기는 적절하지 않다.", "‘인상’"),
            ("예산 삭감은 어리석은 선택이다.", "‘삭감’"),
            ("정부의 연금 삭감은 지나친 처사였다.", "‘삭감’"),
            ("보조금 폐지는 아쉽다.", "‘폐지’"),
            ("이번 감액은 납득하기 어렵다.", "‘감액’"),
            ("예산 1,200억 원이 아깝다.", "‘1,200억’"),
            ("인상 폭 5%는 너무 크다.", "‘인상’, ‘5%’"),
            ("늘어난 예산 300억 원은 지나치다.", "‘300억’"),
            ("5% 오른 요금은 너무 비싸다.", "‘5%’"),
            ("요금 인상은 서민에게 너무 가혹하다.", "‘인상’"),
            ("예산 300억 원은 턱없이 부족하다.", "‘300억’"),
            ("의대 정원 200명 증원은 무리한 정책이다.", "‘200명’"),
            ("정부는 요금 인상을 철회해야 한다.", "‘인상’"),
            ("해솔시는 요금 인상을 당장 철회해야 한다.", "‘인상’"),
            ("구의회는 5% 인상안을 다시 줄여야 합니다.", "‘인상’, ‘5%’"),
        ] {
            let Triage { hints, allowed_statuses } = triage(text, "");
            assert!(allowed_statuses.contains(&Status::Opinion), "{text}");
            let line = format!("{CHECKABLE}: {words}. ");
            assert!(hints.iter().any(|hint| hint.starts_with(&line)), "{text} {hints:?}");
        }
    }

    /// The same words in a fact offer no opinion, and so the line about it does not appear.
    #[test]
    fn a_record_is_no_opinion() {
        for text in [
            "요금을 5% 인상했다.",
            "구는 요금을 5% 인상했다.",
            "의회는 예산 3억 원을 삭감했다.",
            "조례안은 표결에서 부결됐다.",
            "참여자는 50명이다.",
            "난방비가 3만 원 더 들었다.",
            "구는 도로 3곳을 고칠 예정이다.",
            "해솔읍은 누리읍보다 신청자가 22명 많다.",
            "인구가 3만 명으로 적다.",
            "사업자는 3월까지 다시 등록해야 한다.",
            "요금이 5% 올랐고 서비스는 형편없다.",
            // Rules and thresholds.
            "법안 통과에는 180석이 필요하다.",
            "의결에는 과반이 필요하다.",
            "합격하려면 60점이 필요하다.",
            "이 약은 하루 2회 먹어야 한다.",
            "이 시설은 2년마다 점검을 받아야 한다.",
            "신청자는 소득이 200만 원보다 적어야 한다.",
            "표결은 무기명으로 해야 한다.",
            "이번 인상분은 9월 고지서에 반영돼야 한다.",
            "항소는 선고 뒤 7일 안에 해야 한다.",
            "시는 3월까지 요금을 5% 인하해야 한다.",
            "회사는 배출량 5%를 줄여야 한다.",
            "부결된 안건은 다음 회기에 다시 올릴 수 없다.",
            // Facts that are compared or measured.
            "이번 인상 폭은 역대 가장 크다.",
            "요금 인상 폭은 크다.",
            "올해 예산 300억 원은 지난해보다 많다.",
            "출산율 감소는 농촌에서 더 심각하다.",
            "이 병은 감염자의 3%만 숨질 만큼 치명률이 낮다.",
            "통과 기준은 60점이다.",
        ] {
            let Triage { hints, allowed_statuses } = triage(text, "");
            assert!(!allowed_statuses.contains(&Status::Opinion), "{text}");
            assert!(!hints.iter().any(|hint| hint.starts_with(CHECKABLE)), "{text}");
        }
        assert_eq!(first_status("구는 요금을 5% 인상했다."), Status::Fact);
    }

    /// An allegation, and what the article says that a person did, is never only an opinion.
    #[test]
    fn an_accusation_is_not_closed_as_an_opinion() {
        for text in [
            "시장의 횡령 의혹이 있다.",
            "이사장은 기금 2억 원을 빼돌렸다.",
            "구청장은 업자에게서 3억 원을 받았다.",
            "군수가 조카를 군청에 앉히고 3억 원을 줬다.",
            "김 의원은 표결에 불참했다.",
            "이 의원(가온구)이 표결 직전 자리를 떴다.",
            "점장은 수당 200만 원을 안 줬다.",
            "코치는 선수 3명을 때렸다.",
            "군수가 업자에게 준 3억 원은 부끄러운 돈이다.",
            "회사는 수당 2억 원을 주지 않고 문을 닫았다.",
            "교장은 5년째 결과를 감추고 있다.",
            "회사는 5년째 수당을 주지 않는다.",
            "직원 2명이 사장에게 맞았다.",
            "회식비 300만 원을 업체에 떠넘겼다.",
            "직원 2명을 이유 없이 내보냈다.",
            "코치에게 5년간 맞았다.",
            "김 의원도 표결에 불참했다.",
            "위원장 측이 표결을 막았다.",
            "경찰은 3일 김 씨를 체포했다.",
            "김 씨는 3일 구속됐다.",
            "노조가 낸 3억 원을 위원장이 썼다.",
            "검찰은 횡령 혐의로 시장을 기소했다.",
            // Nobody acts here, and still the sentence points at a person or at missing money.
            "이 5억 원은 군수의 주머니로 갔다.",
            "공금 3억 원이 사라졌다.",
            "기금 2억 원이 이사장 계좌에서 나왔다.",
            "업자의 돈 3억 원이 시장 측근에게 흘러갔다.",
            "회사 돈 3억 원은 대표의 빚을 갚는 데 쓰였다.",
            "표결 전날 업자의 봉투가 돌았다.",
            "인상안 뒤에는 업자의 돈이 있다.",
            "시장 부인의 땅은 도입 직전 두 배로 올랐다.",
            "이 계약 3건은 모두 시장 친척의 것이다.",
            "2024년 인사는 돈으로 산 자리였다.",
            "박 의원의 3억 원 땅은 부끄러운 투기다.",
            "박 의원은 3억 원 투기꾼이다.",
            "시장은 5년째 업자의 하수인이다.",
            "김 의원의 표결 불참은 다섯 번째다.",
            // The judgment holds the act, or is a guess about it.
            "조카 3명을 채용한 이사장은 뻔뻔하다.",
            "3억 원을 챙긴 시장의 행동은 부끄럽다.",
            "시장은 업자에게 받은 3억 원을 돌려줘야 한다.",
            "시장이 3억 원을 쓴 게 분명하다.",
            "시장의 3억 원은 수상하다.",
            // The list of persons does not hold these.
            "점주는 알바생 시급 3만 원을 깎았다.",
            "목사가 헌금 7억 원으로 집을 샀다.",
            "점주는 알바 시급 3만 원을 떼고도 당당하다.",
            "유튜버는 3년째 가짜 뉴스를 퍼뜨린다.",
            // The act stands inside a demand, and 가깝다 or 핵심 tells of ties.
            "시장은 표결에 불참한 이유를 밝혀야 한다.",
            "구청은 3년간 숨겨 온 사실을 밝혀야 한다.",
            "시장과 업자는 5년째 가깝다.",
            "체포된 김 씨는 조직의 핵심이다.",
            "그 3억 원은 김 의원의 것이 아니다.",
            // A name of one syllable, or a label.
            "체포된 김 씨는 상습범이다.",
            "표결에서 드러났듯 그는 배신자다.",
            "사망자 3명은 병원의 잘못이다.",
            // Nobody is named, or an office acts.
            "채용 3건은 모두 짜고 친 판이다.",
            "선고 전날 판결문이 새어 나갔다.",
            "2024년 입찰은 처음부터 각본대로였다.",
            "3년치 장부가 비어 있다.",
            "유해 물질이 기준치의 3배였다.",
            "봉투를 돌린 2024년 선거는 부끄러운 과거다.",
            "돈으로 산 표결은 부끄러운 일이다.",
            "경찰은 신고 3건을 접수하지 않았다.",
            "교육청은 폭력 신고 5건을 덮었다.",
            "시의회는 표결 결과를 바꿔 적었다.",
            "구청은 인상분 2억 원을 회식비로 썼다.",
            // 집행부 is somebody, too.
            "집행부가 투표함을 바꿔치기했다.",
            "노조 집행부는 조합비로 술을 마셨다.",
            "집행부 간부가 조합원을 밀쳤다.",
            "집행부는 회의록을 없앴다.",
            "집행부가 서류를 태웠다.",
            "집행부는 조합비 3억 원을 쓴 이유를 밝혀야 한다.",
            "조합비로 술을 마신 집행부는 부끄럽다.",
            "집행부가 명단을 업자에게 넘긴 것은 부끄러운 일이다.",
            // The act stands before the judgment, as a verb or as a noun.
            "구조 요청 3건을 무시한 해경은 무능하다.",
            "신고 11건을 무시한 경찰은 부끄러워해야 한다.",
            "협회가 심판 2명을 매수한 것은 스포츠에 대한 모독이다.",
            "원전 부품 7건의 성적서가 가짜인 것은 심각하다.",
            "공사비 12억 원을 부풀린 책임을 져야 한다.",
            "성금 6억 원의 행방이 묘연하다.",
            "성금 6억 원의 행방을 밝혀야 한다.",
            "본사의 횡포로 가맹점 50곳이 문을 닫은 것은 비극이다.",
            "측근 잔치에 쏟아부은 예산 40억 원이 아깝다.",
            "요금 인상 뒤에 숨은 리베이트를 밝혀야 한다.",
            "이 사업가의 10억 원 기부는 표를 사려는 꼼수다.",
            "적자 300억 원에 성과급 잔치라니 한심하다.",
            "측근에게 준 보조금 3억 원은 부당하다.",
            "시장 친척 회사 보조금 3억 원은 지나치다.",
            "업자를 위한 요금 인상은 부당하다.",
            "친구의 보조금 3억 원은 부당하다.",
            "사장의 수당 3억 원은 지나치다.",
            "지원금 3명은 너무 많다.",
        ] {
            assert!(!triage(text, "").allowed_statuses.contains(&Status::Opinion), "{text}");
        }
    }

    #[test]
    fn a_study_keeps_the_offers_that_it_was_measured_with() {
        study::with_measured_rules(|| {
            for text in [
                "요금 인상은 너무 성급했다.",
                "정부는 요금 인상을 철회해야 한다.",
                "예산 삭감은 어리석은 선택이다.",
            ] {
                let Triage { hints, allowed_statuses } = triage(text, "");
                assert!(!allowed_statuses.contains(&Status::Opinion), "{text}");
                assert!(!hints.iter().any(|hint| hint.starts_with(CHECKABLE)), "{text}");
            }
            let text = "이번 추위로 난방비가 3만 원 더 들겠다.";
            assert!(triage(text, "").allowed_statuses.contains(&Status::Opinion));
        });
    }

    /// A pasted table can hold thousands of digits in a row.
    #[test]
    fn a_long_figure_takes_no_quadratic_time() {
        let digits = "1".repeat(16_000);
        let start = std::time::Instant::now();
        for text in [
            format!("예산 {digits}억 원은 너무 크다."),
            format!("예산 {}3억 원은 너무 크다.", "1,".repeat(8_000)),
        ] {
            let hints = triage(&text, "").hints;
            assert!(hints.iter().any(|hint| hint.starts_with(CHECKABLE) && hint.contains("억’")));
        }
        assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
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
