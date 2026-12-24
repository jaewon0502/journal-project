//! Tells a statement of fact from words that ask, promise, guess or tell a feeling.
//!
//! 호소했다, 비판했다 and 적었다 report all of these. No record contradicts them, so the words must
//! show by themselves that they state something. What stays unsure is refused.

use crate::segments::subjects_of;
use crate::wording::{FUTURE, PAST, PRESENT, last_word};
use journal_source::js::Caps;
use journal_source::re;
use std::sync::LazyLock;

/// Syllables with a final ㅂ (맙 · 롭 · 합 …), which end 고맙다 and 합니다.
static B_FINAL: LazyLock<String> = LazyLock::new(|| ('가'..='힣').skip(17).step_by(28).collect());

/// Words by which the speaker plans, demands, doubts or guesses something: 늘릴 생각이다, 사라질지 모른다.
pub(super) fn meant(assertion: &str) -> Option<Caps<'_>> {
    let meant = re!(format!(
        r"[{F}]\s?(?:(?:생각|뜻|작정|의향|각오|필요|우려|길|뿐)|(?:때|차례|시간|시점|순간)(?:가\s(?:됐|왔)|이?다|입)|것(?:이?다|입니다|으로|\s같|$)|수(?:도|는|가|밖에)?\s?[있없]다)|[{F}](?:지\s?(?:도\s)?모|까(?:\s|$))|려고?\s?한다|고\s?싶|것\s?같|야\s\S+다$|(?:[는은던인]지|냐고|냐는)\s(?:\S+\s)?(?:묻|궁금|모르|모른|의문|답|밝|설명|알고)|(?:이대로|이러다)[가-힣]*\s|기를?\s(?:바라|바란|희망|기대|원)|[는은]\s(?:것|게|편)이?\s(?:맞|옳|낫|좋)|길밖에|(?<!\S)(?:꼭|반드시|끝까지|절대로?|기필코|기어이|다시는)\s.*[{P}]다$|(?<!\S)(?:답|정답|먼저|우선|최우선|순서|도리|순리|급선무|지옥|의문|걱정)(?:이|이었)?다$",
        F = *FUTURE,
        P = *PRESENT
    ));
    meant.exec(assertion)
}

/// Words that tell how the speaker feels.
pub(super) fn feels(assertion: &str) -> bool {
    let body = re!(
        r"(?<![가-힣])(?:(?:마음|가슴|기분|심정|억장|걱정|기대|감회|책임감|눈물|소름|분통|치)(?:이|가|은|는|도|을|를)?\s|화가\s[나난치]|속이\s[타탄터쓰상]|눈?앞이\s(?:캄|깜|막|안)|어깨가\s무|(?:잠|숨|목)[이을]\s|하늘이\s무너|말을\s잃|하루하루|(?:실망|아쉬움|안타까움|슬픔|고마움|두려움|절망)(?:감?이)?\s(?:크|컸|남|앞))"
    );
    let feeling = re!(format!(
        r"(?:(?![좁입습])[{B_FINAL}]|기쁘|슬프|아프|힘들|좋|싫|괜찮|(?:송구|미안|죄송|답답|억울|참담|속상|막막|캄캄|깜깜|창피|뿌듯|흐뭇|허탈|허망|씁쓸|착잡|비통|애통|감사|행복|불안|초조|섭섭|서운|대견|든든|황당|황망|절박|간절|비참|궁금|피곤|벅차|설레)(?:하|했)?|고마웠|그리웠|외로웠|무서웠|두려웠|부끄러웠|괴로웠|서러웠|안타까웠|아쉬웠|자랑스러웠|기뻤|슬펐|아팠|힘들었|좋았|싫었)다$",
        B_FINAL = *B_FINAL
    ));
    body.test(assertion) || feeling.test(last_word(assertion))
}

/// Whether a sentence says what a record can hold: a past event, a figure, what is there or not,
/// what something is, or what somebody else does. 깊이 반성한다 and 끝까지 싸운다 leave out the subject,
/// because the speaker talks of himself.
pub(super) fn states_something(assertion: &str) -> bool {
    let bare = assertion.trim_end_matches(|c: char| !c.is_alphanumeric());
    let last = last_word(bare);
    let own = re!(r"^(?:우리|저희|저|나|본인)[은는도]$|^(?:제|내|우리|저희)가$|^(?:것|적|수|점|때)[이가]$");
    let subject = subjects_of(bare).iter().any(|word| !own.test(word))
        || re!(r"[\dA-Za-z%％)](?:은|는|이|가)\s+\S").test(bare);
    let figure = re!(r"\d|(?<![가-힣])(?:한|두|세|네|몇|여러)\s(?:명|번|건|배|곳|차례)").test(bare);
    // 정부에 실망했다, 출마를 결심했다, 예산을 늘리기로 했다
    let of_himself = re!(
        r"(?:실망|절망|분노|감동|후회|반성|결심|다짐|각오|결정|감사|안도|통감|공감|동의|사랑|존경|응원|최선을\s다)하고\s있|(?:실망|절망|분노|감동|후회|반성|결심|다짐|각오|결정|감사|안도|통감|공감|동의|사랑|존경|응원|기로\s|다)했|놀랐|울었|느꼈|믿었"
    );
    let past = re!(format!(r"[{}](?:다|습니다|어요)$", *PAST)).test(last);
    let is_there = re!(r"[있없](?:다|습니다|어요)$").test(last);
    let present = re!(format!(r"[{}]다$|(?![입닙습])[{}]니다$", *PRESENT, *B_FINAL)).test(last);
    !feels(bare)
        && if past || is_there {
            subject || !of_himself.test(bare)
        } else if present {
            subject || figure && !re!(r"(?:까지|안에|이내에?)\s").test(bare)
        } else {
            subject
        }
}

/// Whether a quotation leaves out the copula after a figure, a rank or a count of votes: “우리 수출은
/// 세계 6위”라고. Other nouns can hold a demand or a judgment (사과할 일, 코미디), so they are left out.
pub(super) fn names_a_figure(assertion: &str, ending: &str) -> bool {
    let mut words = assertion.split_whitespace().rev();
    let (last, before) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let has_figure = |word: &str| word.contains(|c: char| c.is_ascii_digit());
    let figure = has_figure(last)
        || re!(r"^(?:이상|이하|미만|초과|안팎|가량|정도)$").test(last) && has_figure(before)
        || re!(r"^최(?:초|고|저|대|소|다)$").test(last)
            && re!(r"^(?:전국|세계|국내|아시아|역대|사상)$").test(before)
        || re!(r"^(?:적자|흑자)$").test(last);
    re!(r"^이?라(?:고|며|면서)").test(ending)
        && (figure && re!(r"(?<!목표|꿈)[은는이가]\s").test(assertion) || counts_votes(assertion))
}

/// 주민 90%가 찬성 is a count, and 우리는 반대 is a stance.
fn counts_votes(assertion: &str) -> bool {
    let counted = re!(
        r"(?:\d\S*|절반|과반|전원|다수|대부분|일부|모두)(?:\s\S+)?[은는이가]?\s(?:\S+\s)?(?:반대|찬성|지지|거부|몫)$"
    );
    re!(r"(?:반대|찬성|지지|거부|몫)$").test(last_word(assertion)) && counted.test(assertion)
}

/// Whether the last word asks or demands (늘리자, 어디 있었나), or is a noun for a stance, a plan or a
/// duty. Such a noun tells no fact.
pub(super) fn ends_in_no_fact(assertion: &str, ending: &str) -> bool {
    let last = last_word(assertion);
    // 이라고 follows a noun only.
    let asks = re!(format!(
        r"(?:[하나르치키히우추꾸되줄늘들막살찾뽑]|(?<!관|대|권|승|처|수|분|정)리|(?<=[가-힣])이|(?<!지)지|(?<![가-힣])[가보오주])자$|(?:[하해으마려져줘와워]|나서|물러나|떠나|달|(?<![가-힣])[가서])라$|(?:[{PAST}오되르있없않는]|(?<=[가-힣])하)나$|[{FUTURE}니]까$|(?<![수개가])요$|죠$|냐$|(?<!동)네$|(?:[{PAST}]|[하되이있없않])고$|며$|(?:에|면|해|라|아|어|여)서$|[은던인는]가$|[해돼]야$|(?<![피오방침재손이폐상공올난])해$|에게?$|으로$|를$",
        PAST = *PAST,
        FUTURE = *FUTURE
    ));
    let stance = re!(
        r"(?:반대|찬성|지지|거부|몫|유감|우려|기대|환영|약속|요구|촉구|각오|입장|생각|뜻|바람|희망|목표|계획|방침|예정|전망|예상|필요|당연|책임|의무|과제|차례|우선|먼저|순서|도리|대화|결단|듯)$"
    );
    !ending.starts_with("이라") && asks.test(last) || stance.test(last) && !counts_votes(assertion)
}
