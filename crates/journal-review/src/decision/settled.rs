//! Tells whether reported words state something that a record can settle.
//!
//! These rules only guard a fact on a passage that reports speech. The checks for an attribution
//! stay as they were, because old receipts rest on them.

use super::RefusalKind::WordRule;
use super::{EXPECTATION, Refusal, refuse_denial, refuse_estimate};
use crate::wording::{PAST, has_assessment};
use journal_source::re;
use std::sync::LazyLock;

/// Syllables with a final ㄹ: 할, 될, 이를.
static FINAL_L: LazyLock<String> = LazyLock::new(|| ('가'..='힣').skip(8).step_by(28).collect());

/// Those that can end a verb before 것 or 예정 (줄어들 것, 지을 예정). Left out are those that mostly
/// end a noun (3월 계획, 개발 계획) and 일, which needs a look at the syllable before it (줄일 계획,
/// 내일 계획).
static FUTURE: LazyLock<String> =
    LazyLock::new(|| FINAL_L.chars().filter(|c| !"를월일발말달물술별율률".contains(*c)).collect());

/// Refuse a denial, a question, an estimate, a condition, a duty, a wish or a plan.
pub(super) fn require_settled(words: &str) -> Result<(), Refusal> {
    if denies(words) || asks(words) {
        return refuse_denial();
    }
    if estimates(words) {
        return refuse_estimate();
    }
    if sets_a_condition(words) {
        return WordRule.refuse(
            "조건을 붙인 말은 확인된 사실로 기록할 수 없습니다. 발언 확인에서 내용 미확인으로 남겨 주세요.",
        );
    }
    if wants(words) {
        return WordRule.refuse(
            "해야 한다거나 바란다는 말은 확인된 사실로 기록할 수 없습니다. 발언 확인에서 의견이나 내용 미확인으로 남겨 주세요.",
        );
    }
    if expects(words) { WordRule.refuse(EXPECTATION) } else { Ok(()) }
}

/// 420명이라고 말한 바 없다, 420명이라는 보도는 사실이 아니다. A plain negative statement (전용은
/// 없었다) is no denial of words.
fn denies(words: &str) -> bool {
    re!(
        r"사실이\s*아[니닌]|사실과\s*(?:다[르른]|달[라랐])|사실무근|[다라]고\s+\S*(?:말|주장|발표|발언|언급|설명|밝|한)\S*\s*(?:적|바|사실|일)(?:이|은|도|조차)?\s*없|[다라]고\s+(?:말|주장|발표|발언|언급|설명)?(?:하|히)지\s*않|밝히지\s*않|[다라]는\s+\S+\s+(?:동의|인정|수긍|공감|납득|확인)하(?:지|기)\s*(?:않|못|어렵|힘들)|(?:볼|말할|알|답할|단정할|장담할|확인할|확신할)\s*수(?:는|가|도)?\s*없"
    )
    .test(words)
}

/// 420명이냐, 420명인지 모른다, 420명이라니. 단지 and 원산지 are nouns.
fn asks(words: &str) -> bool {
    re!(
        r"[?？]|(?<=[가-힣])냐(?=$|[\s.,”]|[고며는]\s)|(?<=[가-힣])(?:는|던|인)가(?=$|[\s.,”]*(?:$|라[고며]))|까(?=$|[.”]|라[고며]|\s*(?:한|하|싶|봐))|가\s*싶|[다라]니(?=$|[\s.,!…”])|는지|(?<=[가-힣])[던은인한된될할일을]지(?:를|는|도|조차)?\s*(?:모[르른를릅]|몰[라랐]|알[지려 ]|확인|여부|의문|미지수|불분명|따져|살펴|검토|점검|파악)"
    )
    .test(words)
}

/// 420명으로 보인다, 420명쯤 될 것 같다, 420명에 이를 수 있다.
fn estimates(words: &str) -> bool {
    let guess = re!(
        r"추정|추산|추측|짐작|어림|(?:예상|예측|예견|관측)(?:된|돼|되[며고]|한다|하[며고]|이?[다라]|치)|으?로\s*(?:보[인이여였임]|여겨|생각|알고|안다|기억)|아마|어쩌면|혹시|[다라]고\s*(?:믿|생각|확신|본다|보고|봤|여[기긴겼]|느[끼낀꼈]|들[었은]|전해\s?들|알고\s*있)|것\s*같|(?:쯤|정도)\s*(?:인|일|는|될|된)?\s*(?:것\s*)?같|듯(?=$|[\s하싶한합])"
    );
    let possible = re!(format!(r"[{}]\s*(?:수(?:도|는|가|밖에)?\s*있|지도?\s*모[르른를릅])", *FINAL_L));
    guess.test(words) || possible.test(words)
}

/// 420명이면, 넘었다면, 420명일 경우. A comparison (지난해와 비교하면) and a noun (측면) set none.
fn sets_a_condition(words: &str) -> bool {
    let no_condition = re!(
        r"(?:^|[·\s])(?:측|반|장|화|전|지|표|방|수|서|정|당|대|냉|도|국|단|벽|노|사|파|외|직|체|바닥|경사|보|치|빼|읍)?면$|[^가-힣]면$|(?:따르|의하|비교하|견주|합하|합치|더하|제외하|포함하|환산하|계산하|따지|말하자|살펴보|알아보|따져보)면$"
    );
    let ends = re!(r"([^\s,]*면)(?:은|야)?(?=[\s,])").match_all(words);
    // A verb ends in a vowel or ㄹ before 면. 가온면 is a place.
    let after_a_verb = |word: &str| {
        let last = word.chars().rev().nth(1).filter(|c| ('가'..='힣').contains(c));
        last.is_some_and(|c| matches!((c as u32 - '가' as u32) % 28, 0 | 8))
    };
    ends.iter().filter_map(|end| end.get(1)).any(|word| after_a_verb(word) && !no_condition.test(word))
        || re!(r"경우(?:에|에는|엔|에만|에도)?(?=$|[\s,])|때(?:에)?만\s|조건으로|전제로|가정(?:하|해|한)")
            .test(words)
}

/// 늘려야 한다, 바란다, 요구한다. 여야 합의 is no duty.
fn wants(words: &str) -> bool {
    re!(
        r"(?<!(?<![가-힣])여)(?<!분)야(?:만)?\s*(?:한다|합니다|하[며고는]|할(?!인)|했다|된다|됩니다|되[며고는])|필요가\s*있|바란다|바랍니다|바라[며고]|바람이다|(?:기[를을]?|길)\s*(?:바[라랐]|희망|기대|원[하했])|(?:기대|희망|촉구|요구|요청|당부|제안|건의)(?:한다|합니다|하[며고]\s|된다)"
    )
    .test(words)
}

/// 늘어날 것, 지을 계획, 5월 개관 예정이다.
fn expects(words: &str) -> bool {
    let coming = re!(format!(
        r"(?:[{}](?<!서울|겨울|마을|가을|오늘|[건시증신개]설|[수지대매배제]출)|(?<![\d내매휴평생기당익요])일)\s*(?:것|거[라다예야]|전망(?!대)|예정(?!된|대로)|가능성|생각|작정|(?:계획|방침)(?!\s*(?:했|한|하|중)))",
        *FUTURE
    ));
    let planned = re!(
        r"(?:예정|계획|방침|전망|목표)(?:이?다|이?라|이[고며지나]|이었|입니다|인데|임)?(?=$|[.”])|(?:예정|계획|방침|전망|목표)(?:이[고며지]|인데)\s|목표로\s*(?:한다|하[며고]|삼|잡)"
    );
    coming.test(words) || planned.test(words)
}

/// Whether a judgment also tells an act, which a record can confirm: 직원을 내쫓은 무책임한 조직,
/// 무책임하게 예산을 깎았다. 무책임한 조직이었다 tells none.
pub(super) fn tells_an_act(judgment: &str) -> bool {
    let words: Vec<_> = judgment.split_whitespace().filter(|word| !has_assessment(word)).collect();
    let words = words.join(" ");
    let past = re!(format!(r"(?!(?:[있겠였]|(?<=이)었))[{}]|[줄높보움직붙들속모죽쌓덧]였", *PAST));
    let on_an_object = re!(
        r"[을를]\s+(?:\S+\s+)?[가-힣]*(?<!위|대|향|통|관|비롯|포함|제외)[은한된린른진난킨친긴준간산낸탄둔](?=\s|$)"
    );
    let undergone = re!(
        r"(?:해임|파면|사임|사퇴|퇴임|체포|구속|기소|사망|파손|붕괴|폐쇄|중단|취소|삭제|은폐|조작|유출|매각|철거|해산|탈퇴|퇴출|해고|징계)(?:한|된|시킨)(?=\s|$)"
    );
    past.test(&words) || on_an_object.test(&words) || undergone.test(&words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_no_record_can_settle_are_refused() {
        for words in [
            "신청자가 420명이라고 말한 바 없다",
            "신청자가 420명이라는 보도는 사실이 아니",
            "신청자가 420명이라고 볼 수 없다",
            "신청자가 420명이냐고 따지며 자료를 요구했다",
            "신청자가 420명이냐고 질의했다",
            "신청자가 420명이라니",
            "신청자가 420명인지 모른다",
            "신청자가 420명이 아닐까 한다",
            "신청자가 420명으로 보인다",
            "신청자는 420명으로 보이고",
            "신청자가 420명 정도로 짐작된다",
            "신청자가 420명쯤 될 것 같다",
            "신청자가 420명에 이를 수 있다",
            "신청자가 420명일 수도 있다",
            "신청자는 추정치로 420명이다",
            "신청자가 420명이라고 들었다",
            "신청자가 420명이었다고 믿는다",
            "신청자가 아마 420명이었다",
            "신청자가 420명은 넘었을 거라",
            "신청자가 420명이었다는 데 동의하지 않는다",
            "신청자가 420명이면 증원한다",
            "신청자가 420명을 넘으면 증원했다",
            "신청자가 420명일 경우 증원했다",
            "신청자를 420명으로 늘려야 한다",
            "신청자가 420명이기를 바란다",
            "신청자가 420명이길 기대한다",
            "센터가 5월 개관 예정이라",
            "신청자 420명이 목표이다",
        ] {
            assert!(require_settled(words).is_err_and(|refusal| refusal.kind == WordRule), "{words}");
        }
    }

    #[test]
    fn a_plain_statement_stays_open_to_a_fact() {
        for words in [
            "신청자가 지난달 420명이었다",
            "예산 전용은 없었다",
            "신청자가 420명이 아니다",
            "예산 3억 원을 집행하지 않았다",
            "의회 의원 30명이 예산안에 동의하지 않았다",
            "여야 합의로 예산 3억 원이 늘었다",
            "산업단지 입주 기업 30곳이 문을 닫았다",
            "복지 분야 하루 이용자가 300명이었다",
            "해솔군 가온면 주민 300명이 서명했다",
            "지난해와 비교하면 이용자가 20% 늘었다",
            "한편 측면 도로 3곳이 막혔다",
            "이용자가 예상보다 300명 많았다",
            "3월 계획보다 이용자가 300명 늘었다",
            "개관 예정일을 5월 3일로 정했다",
            "직원 30명이 학교에 다니는 이용자를 도왔다",
        ] {
            assert_eq!(require_settled(words), Ok(()), "{words}");
        }
    }

    #[test]
    fn a_judgment_without_an_act_is_only_a_judgment() {
        for words in
            ["의회는 무책임하다", "앞으로도 늘어날 것", "무책임한 조직이었다", "모두를 위한 현명한 결정"]
        {
            assert!(!tells_an_act(words), "{words}");
        }
        for words in [
            "의회는 직원을 내쫓은 무책임한 조직",
            "의회는 무책임하게 예산을 깎았다",
            "국장은 사임했다",
            "창고는 불에 타 없어졌다",
            "해임된 국장은 무능하다",
        ] {
            assert!(tells_an_act(words), "{words}");
        }
    }
}
