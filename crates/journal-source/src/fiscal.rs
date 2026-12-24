//! Port of `tools/rust_parity/reference/evidence-fiscal.js`.
//!
//! A stage is a search constraint. It says nothing about whether an amount is correct.

use crate::js::{Caps, Re, before, nfkc, trim, unique};
use crate::names::Name;
use crate::re;
use serde::{Deserialize, Serialize};

/// 정부안, but not the first letters of 정부 안전, 정부 안보 and the like.
pub(crate) const GOVERNMENT_BILL: &str = r"정부\s*안(?!전|보(?!다)|내|건|팎|정|심)";

/// The step of the budget process, or the measure, that an amount belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Request,
    Proposal,
    Approved,
    Spent,
    Budget,
    Difference,
    ExecutionRate,
}

/// Part of a sentence with the project, years and stage that apply to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Clause {
    pub text: String,
    pub project: Option<String>,
    pub years: Vec<String>,
    pub stage: Option<Stage>,
}

/// The name of a stage as an editor reads it.
pub fn label(stage: Stage) -> &'static str {
    match stage {
        Stage::Request => "부처·기관 요구액",
        Stage::Proposal => "정부 제출안",
        Stage::Approved => "의회 의결·확정 예산",
        Stage::Spent => "결산·실제 집행액",
        Stage::Budget => "예산",
        Stage::Difference => "예산 대비 증감액",
        Stage::ExecutionRate => "집행률",
    }
}

/// The notice for a claim whose stage has no matching source passage.
pub fn gap(stage: Stage) -> String {
    let label = label(stage);
    format!(
        "질문의 사업·기간에 해당하는 {label} 근거를 특정하기 어렵습니다. 그 단계의 원문과 금액을 확인하세요."
    )
}

/// Whether the text names an execution measure other than the amount spent.
///
/// A settlement document can report the available budget, expenditure, and
/// unused balance together.
pub fn other_execution_measure(text: &str) -> bool {
    re!(
        r"예산\s*현액|(?:미집행|미지출|불용|이월|반납|환수|배정|징수|수납|세입)\s*(?:금?액|금|예산)|(?:집행|불용|이월)[률율]|잔액|잔여액|세계잉여금|(?:세입|수입|세수)\s*결산|결산\s*(?:세입|총수입)"
    )
    .test(text)
}

/// The stages that the text states as facts, in the order found.
pub fn stages(text: &str) -> Vec<Stage> {
    let text = nfkc(text);
    if !concerns_budget(&text) {
        return vec![];
    }
    // Contrastive clauses can report a proposal and its later adoption together.
    let clauses = re!(r"[;!?\n]|[.](?!\d)|[,](?!\d)|(?:였|했|됐|했었|이었)지만\s*|반면|그러나").split(&text);
    unique(clauses.into_iter().filter(|clause| !trim(clause).is_empty()).flat_map(clause_stages))
}

fn concerns_budget(text: &str) -> bool {
    let money =
        re!(r"예산|회계|결산|총지출|세출|사업비|구매비|요구액|확정액|편성액|집행액|지출액|[\d천만억조]\s*원");
    // A fine or a damages award may also have a confirmed amount and an execution date.
    let non_budget = re!(r"배상금|손해배상|벌금|사형|형집행|판결|형사소송|민사소송");
    let budget_domain = re!(r"예산|재정|세출|결산|사업비");
    money.test(text) && (!non_budget.test(text) || budget_domain.test(text))
}

fn clause_stages(clause: &str) -> impl Iterator<Item = Stage> + use<> {
    let requested = re!(r"(?:요구|요청)(?:액|서|안|하[였는]|했|한|해|받은)|부처\s*요구");
    let proposal = re!(format!(r"{GOVERNMENT_BILL}|정부\s*(?:제출|편성)안|국회\s*제출안|제출안"));
    let approval = re!(
        r"확정\s*(?:액|예산)|본예산(?!안)|(?:국회|본회의|의회).{0,45}?(?:의결|가결|통과|승인|확정)|(?:의결|가결|통과|확정)(?:된|한|했|됐|되었|하였|액)|예산(?:안|액)?(?:을|를|이|가)?\s*확정"
    );
    let spending = re!(
        r"집행액|지출액|지급액|결산액|(?:총지출|세출)\s*(?:[은는의]\s*)?결산\s*(?:기준|결과|액|은)|결산\s*(?:기준\s*)?(?:총지출|세출)(?!\s*(?:자료|보고서|분석))|실(?:제|제로)\s*(?:집행|지출|지급)|(?:집행|지출|지급)(?:한|했|됐|되었|하였)|집행\s*실적"
    );

    let asks = requested.test(clause) && stated(clause, re!(r"요구|요청"));
    let adoption_mention = approval.test(clause);
    // A cabinet adoption or committee resolution can precede the final vote.
    let intermediate = re!(r"(?:상임위|위원회|예결위|소위|국무회의|정부가|정부는).{0,22}(?:의결|통과|확정)")
        .test(clause)
        && !re!(r"(?:본회의|지방의회|국회가|국회는).{0,32}(?:통과|확정|의결)").test(clause);
    let adopted = adoption_mention
        && !intermediate
        && stated(clause, re!(r"의결|가결|통과|확정|승인|본예산"))
        && !re!(r"본예산안|잠정\s*확정").test(clause);
    let plain_bill = re!(r"예산안").test(clause)
        && !asks
        && !adoption_mention
        && !intermediate
        && !re!(r"수정안|의원안|표결|부결").test(clause);
    let proposed = (proposal.test(clause) || plain_bill)
        && stated(clause, re!(format!("{GOVERNMENT_BILL}|제출안|예산안")));
    let spent = !other_execution_measure(clause)
        && spending.test(clause)
        && stated(clause, re!(r"집행|지출|지급|결산"));

    [
        asks.then_some(Stage::Request),
        adopted.then_some(Stage::Approved),
        proposed.then_some(Stage::Proposal),
        spent.then_some(Stage::Spent),
    ]
    .into_iter()
    .flatten()
}

/// Whether the clause mentions the stage and no mention is forward-looking or
/// negated. An explicit denial applies to the amount even when the same clause
/// previously called it a '본예산' or '결산액'.
fn stated(clause: &str, stage_words: &Re) -> bool {
    let mentions = stage_words.match_all(clause);
    !mentions.is_empty() && !mentions.iter().any(|mention| is_unsettled(clause, mention))
}

fn is_unsettled(clause: &str, mention: &Caps) -> bool {
    let uncertain = re!(
        r"(?:할|될)\s*(?:예정|계획|전망|가능|것)|(?:[하지되]\s*)?지\s*(?:않|못)|하지\s*못|되지\s*못|여부|예정|전망|목표|예측|보류|부결|무산|계획|기대|전(?:에|이다|$)|아직|예상|미공개|미발표"
    );
    let mut following = opening(mention.rest(), 12);
    // The limit can cut 전국 or 전체 after 전.
    if re!(r"^(?!까지|이|에|의|은|인)[가-힣]").test(&mention.rest()[following.len()..]) {
        following = following.strip_suffix('전').unwrap_or(following);
    }
    let tail = re!(r"[,;.!?]|\s(?:이후|뒤|반면|다만|그러나|하지만)\s")
        .exec(following)
        .map_or(following, |end| &following[..end.start()]);
    re!(r"(?:미|미리\s*|예상\s*|예정\s*|잠정\s*)$").test(before(clause, mention.start(), 10))
        || uncertain.test(tail)
}

/// The first UTF-16 units of the text. A character that the limit splits is
/// kept whole, because `전$` must not match when half a character follows.
fn opening(text: &str, units: usize) -> &str {
    let mut used = 0;
    let end = text.char_indices().find(|(_, c)| {
        let full = used >= units;
        used += c.len_utf16();
        full
    });
    &text[..end.map_or(text.len(), |(at, _)| at)]
}

/// The one stage that a question asks about.
pub fn request(text: &str) -> Option<Stage> {
    // Questions about votes, publication dates and personnel also mention budget stages.
    if re!(r"몇\s*(?:명|표|건|일)|어느\s*(?:날|의원)|(?:의결|제출|발표|확정)(?:일|\s*날짜)|언제|누가")
        .test(text)
    {
        return None;
    }
    only(&stages(text))
}

fn only(stages: &[Stage]) -> Option<Stage> {
    match stages {
        [stage] => Some(*stage),
        _ => None,
    }
}

/// The years in the text, as digits or as '올해', '지난해' and '내년'.
///
/// Prefers a stated fiscal year over an adoption or publication date.
pub fn years(text: &str) -> Vec<String> {
    let mut found = re!(r"(?<!\d)(?:19|20)\d{2}(?=\s*(?:회계\s*연도|년도))").match_all(text);
    if found.is_empty() {
        found = re!(
            r"(?<!\d)(?:19|20)\d{2}(?=\s*년)|올해|금년|당해연도|지난해|(?<![시제])작년|전년도?|내년|차년도|다음\s*해"
        )
        .match_all(text);
    }
    unique(found.iter().map(|year| match year.all() {
        "금년" | "당해연도" => "올해",
        "작년" | "전년" | "전년도" => "지난해",
        next if next == "차년도" || next.starts_with("다음") => "내년",
        other => other,
    }))
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// The project, or the spending authority and line item, that the text names.
pub fn project(text: &str) -> Option<String> {
    let parts: Vec<_> = project_words(text).iter().map(|words| words.concat()).collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The project of a question as [`project`] gives it, and then as a source can print it: the
/// 돌봄 사업 of 복지부 is also that of 보건복지부. `name` reads the names of the question.
pub fn project_forms(text: &str, name: impl Fn(&str) -> Option<Name>) -> Vec<String> {
    let name = |word: &str| name(&word.to_lowercase());
    let mut forms = vec![];
    for words in project_words(text) {
        // 개인정보 보호위원회 is one name.
        let mut parts: Vec<String> = vec![];
        for word in words {
            match parts.last_mut() {
                Some(last) if name(&format!("{last}{word}")).is_some() => last.push_str(&word),
                _ => parts.push(word),
            }
        }
        let mut space = if forms.is_empty() { "" } else { " " };
        for part in parts {
            let others = name(&part).map_or(&[][..], |name| name.others());
            let others = others.iter().map(|form| form.to_uppercase());
            let ends: Vec<String> = std::iter::once(part).chain(others).collect();
            let starts = if forms.is_empty() { vec![String::new()] } else { forms };
            let joined =
                |start: &String| ends.iter().map(|end| format!("{start}{space}{end}")).collect::<Vec<_>>();
            forms = starts.iter().flat_map(joined).collect();
            space = "";
        }
    }
    forms
}

/// The words of each part of a project name.
fn project_words(text: &str) -> Vec<Vec<String>> {
    // Common suffixes such as '주거 지원' occur in otherwise different program names.
    let named =
        re!(r"(?<![가-힣A-Za-z0-9-])((?:[가-힣A-Za-z0-9-]{1,32}\s+){1,5})사업(?:[은는이가의을에]|\s|$)");
    if let Some(words) = named.exec(text).and_then(|found| found.get(1)) {
        let words = re!(r"\s+").split(trim(words));
        let start = words.iter().rposition(|word| ends_before_name(word)).map_or(0, |at| at + 1);
        let name = &words[start..];
        if name.iter().any(|word| !word.is_empty()) {
            return vec![name.iter().map(|word| (*word).to_owned()).collect()];
        }
    }
    // A fiscal total can identify its spending authority or line item without
    // calling it a 사업. A bare '정부안' denotes a stage, not an authority here.
    let authority = re!(r"중앙정부|지방정부|시[·ㆍ・]?도교육청|[가-힣]{2,8}교육청|지방자치단체")
        .exec(text)
        .map(|found| found.all().replace(['·', 'ㆍ', '・'], ""));
    let item = re!(r"의료비|교육비|인건비|운영비|연구비|시설비|홍보비|재료비|복지비|교통비|총수입|세입")
        .exec(text)
        .map(|found| found.all().to_owned());
    authority.into_iter().chain(item).map(|part| vec![part]).collect()
}

/// Whether a word before a project name belongs to the sentence, not the name.
fn ends_before_name(word: &str) -> bool {
    // Nouns whose last letter looks like a particle.
    if re!(r"마을$|^(?:가을|고을|회의|협의|합의|논의|심의|강의|문의|건의|동의|정의|주의|편의|창의)$")
        .test(word)
    {
        return false;
    }
    re!(r"^(?:(?:19|20)\d{2}(?:회계연도|년도|년)|올해|지난해|작년|내년|해당|대한|위한|그|이)$").test(word)
        || re!(r"(?:에서|으로|관한|제안한|발의한|추진한|시행한|\S[은는을를의])$").test(word)
}

/// Split the text into clauses with the context that applies to each.
///
/// Within a sentence, a second printed amount can carry forward the project,
/// year or stage. Never carry a stage into an unqualified narrative assertion.
pub fn clauses(text: &str) -> Vec<Clause> {
    let text = nfkc(text);
    let sentences = re!(r"[!?。\n\r]|\.(?!\d)").split(&text);
    sentences.into_iter().flat_map(sentence_clauses).collect()
}

fn sentence_clauses(sentence: &str) -> Vec<Clause> {
    // `(?<!\s)` is not in the original. It changes no match, but keeps a long run
    // of spaces from being scanned again at each of its characters.
    let boundary = re!(
        r"[,，](?!\d)|[;；]|(?<=이고|이며|[었였했]으며|[었였했]고|지만)\s+|(?<!\s)\s+반면(?:에)?\s+|(?<!\s)\s+(?:중(?:에서)?|가운데)\s+(?=[^,;]{0,40}(?:집행액|지출액|지급액|집행했|지출했|지급했))"
    );
    let next_amount = re!(
        r"^\s*(?:(?:(?:19|20)\d{2}\s*(?:회계연도|년도|년)|올해|금년|지난해|작년|전년도|내년)(?:에는|은|는|에)?\s+)?[+−-]?\d[\d,.]*\s*[십백천만억조]*\s*원(?:이다|이었다|이었다고|이었음|입니다|이었습니다)?\s*$"
    );
    let (mut name, mut period, mut stage) = (None, vec![], None);
    let parts = boundary.split(sentence).into_iter().map(trim).filter(|part| !part.is_empty());
    parts
        .map(|text| {
            let (named, dated, explicit) = (project(text), years(text), stages(text));
            if named.is_some() {
                if name.is_some() && named != name {
                    stage = None;
                }
                name = named;
            }
            if !dated.is_empty() {
                period = dated;
            }
            if !explicit.is_empty() || !next_amount.test(text) {
                stage = only(&explicit);
            }
            Clause { text: text.to_owned(), project: name.clone(), years: period.clone(), stage }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_follow_the_financial_event_in_a_claim() {
        for (stage, claim) in [
            (Some(Stage::Request), "시의 보건소 예산 요구액은 2억 원이다."),
            (Some(Stage::Proposal), "2024년도 예산안의 총지출은 얼마인가?"),
            (Some(Stage::Approved), "교육비 예산안이 의회 본회의를 통과했다."),
            (Some(Stage::Approved), "시의회가 확정한 교육비 예산은 얼마인가?"),
            (Some(Stage::Spent), "총지출 결산액은 10조 원이었다."),
            (Some(Stage::Spent), "학교 시설비로 실제 집행한 금액은 10억 원이었다."),
            (None, "예산안 표결에서 찬성한 의원은 몇 명인가?"),
            (None, "정부안에 시설 관리 조항이 추가됐다."),
            (None, "사업비가 12억 원 늘었다."),
            (None, "법원이 확정한 손해배상금은 10억 원이다."),
            (None, "예산안에 대한 야당 수정안은 3억 원을 줄인다."),
            (None, "국무회의에서 확정한 새 예산 규모는 얼마인가?"),
            (None, "2024년 예산안 표결 날짜는 언제인가?"),
        ] {
            assert_eq!(request(claim), stage, "{claim}");
        }
    }

    #[test]
    fn planned_or_denied_stages_do_not_count() {
        for claim in [
            "예산 집행계획은 12억 원이다.",
            "12억 원을 집행할 예정이다.",
            "사업비 12억 원은 아직 확정되지 않았다.",
            "2024년 청년 주거 지원 사업의 본예산은 130억 원으로 최종 확정되지 않았다.",
            "교육비 예산의 집행액은 2억 원으로 잡았지만 집행되지 않았다.",
            "국회가 예산안을 의결할 예정이다.",
            "시의회는 예산안을 부결했다.",
        ] {
            assert_eq!(request(claim), None, "{claim}");
        }
    }

    #[test]
    fn mixed_stages_remain_available_for_manual_comparison() {
        let text = "시설비 정부안은 5억 원이었지만 국회가 확정한 금액은 4억 원이었다.";
        assert_eq!(stages(text), [Stage::Proposal, Stage::Approved]);
        assert_eq!(request(text), None);
        assert_eq!(stages("정부안 12억 원은 국회 의결 전이다."), [Stage::Proposal]);
    }

    #[test]
    fn a_character_cut_by_the_window_still_follows_the_last_word() {
        assert_eq!(opening("가나😀다", 3), "가나😀");
        assert_eq!(opening("가나다", 2), "가나");
        // '전' counts as the last word when the window or the text ends right after it.
        assert_eq!(stages("예산 집행액 1234567 전"), []);
        assert_eq!(stages("예산 집행액 12345678 전😀"), []);
        assert_eq!(stages("예산 집행액 1234567 전😀"), [Stage::Spent]);
    }

    #[test]
    fn fiscal_years_take_priority_over_other_dates() {
        assert_eq!(years("2023년 12월 의결한 2024 회계연도 예산"), ["2024"]);
        assert_eq!(years("작년과 전년도, 다음 해와 금년"), ["지난해", "내년", "올해"]);
    }

    #[test]
    fn project_names_drop_the_words_before_them() {
        assert_eq!(project("2024년 청년 주거 지원 사업의 예산").as_deref(), Some("청년주거지원"));
        assert_eq!(project("시·도교육청 인건비 결산액").as_deref(), Some("시도교육청 인건비"));
        assert_eq!(project("정부안은 12억 원이다"), None);
    }

    #[test]
    fn a_second_amount_inherits_context_but_a_narrative_does_not() {
        let found =
            clauses("2023년 돌봄 사업의 확정 예산은 90억 원이고 2024년에는 110억 원이다. 물가가 올랐다.");
        let context: Vec<_> =
            found.iter().map(|c| (c.project.as_deref(), c.years.join(","), c.stage)).collect();
        assert_eq!(
            context,
            [
                (Some("돌봄"), "2023".to_owned(), Some(Stage::Approved)),
                (Some("돌봄"), "2024".to_owned(), Some(Stage::Approved)),
                (None, String::new(), None),
            ]
        );
    }

    #[test]
    fn a_word_that_only_looks_like_a_stage_a_year_or_a_particle() {
        // 정부 안전 is no 정부안.
        assert_eq!(stages("정부 안전 예산의 결산액은 3억 원이다."), [Stage::Spent]);
        assert_eq!(stages("정부 안보 예산의 결산액은 3억 원이다."), [Stage::Spent]);
        assert_eq!(stages("올해 예산은 정부안보다 3억 원 많다."), [Stage::Proposal]);
        // The window of 12 ends after 전 of 전국.
        assert_eq!(stages("예산 집행액 12345678 전국 합계"), [Stage::Spent]);
        assert_eq!(stages("예산 집행액 12345678 전에는"), []);
        // 시작년도 and 제작년도 are not 작년.
        assert_eq!(years("시작년도와 제작년도의 예산"), [""; 0]);
        assert_eq!(years("작년도 예산"), ["지난해"]);
        for (text, name) in [
            ("2025년 마을 도서관 사업의 예산", "마을도서관"),
            ("2025년 산촌마을 정비 사업의 예산", "산촌마을정비"),
            ("2025년 회의 지원 사업의 예산", "회의지원"),
            ("국회의 청년 지원 사업의 예산", "청년지원"),
            ("누리구는 도서관을 돌봄 사업의", "돌봄"),
        ] {
            assert_eq!(project(text).as_deref(), Some(name), "{text}");
        }
    }
}
