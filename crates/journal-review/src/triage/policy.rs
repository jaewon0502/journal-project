//! Finds the few plain opinions that hold a figure or a word such as 인상.
//!
//! Such a sentence mostly tells a fact, and an accusation can end in a judgment too (신고 3건을 무시한
//! 구청은 무능하다). No list of accusing words is complete. So this is a positive match of a whole
//! sentence: every word must be known, and one unknown word leaves the older offers as they are.

use crate::wording::is_office;
use journal_source::re;

/// Whether the sentence only judges a policy, an amount or a decision, or demands another policy: 요금
/// 인상은 너무 성급했다, 300억 원은 지나치다, 정부는 요금 인상을 철회해야 한다.
pub(super) fn is_weighed(sentence: &str) -> bool {
    let plain = re!(format!("^(?:{}|{})[.!。]?$", judgment(), demand())).exec(sentence.trim());
    plain.is_some_and(|plain| (1..=3).filter_map(|group| plain.get(group)).all(is_office))
}

/// The one whose policy it is. The caller asks whether the noun names an office.
const OFFICE: &str = "([가-힣]{1,8})";
const AMOUNT: &str = r"\d[\d,.]*\s?(?:[%％]|퍼센트|[천백십]?[만억조]?\s?[원명]|배)";

/// A policy, or what is paid or fixed by one, with the words before it. A verb there can tell only that
/// an amount changed.
fn matter(or_amount: &str) -> String {
    const PLAN: &str =
        r"(?:인상|인하|삭감|증액|감액|증원|감축|증세|감세|폐지|도입|동결)(?:안|액|률|율|\s?폭)?";
    const PRICE: &str = r"(?:(?:버스|지하철|택시|전기|가스|수도|대중교통|최저|기준|국민|건강|고용|기초|교육|복지|국방|의대)\s?)?(?:요금|예산안?|세금|세율|관세|정원|금리|임금|연금|보험료|수수료|통행료|등록금|지원금|보조금|수당)";
    const BEFORE: &str = "(?:이|이번|올해|내년|지난해|현행|새|오른|내린|늘어난|줄어든|인상된|인하된|삭감된)";
    const STEP: &str = "(?:결정|방침|계획|시기|속도)";
    format!(
        r"(?:{OFFICE}의\s)?(?:(?:{BEFORE}|{PRICE}|{PLAN}|{AMOUNT})\s)*(?:{PLAN}(?:\s{STEP})?|{PRICE}{or_amount})"
    )
}

fn judgment() -> String {
    const PLAIN: &str = "(?:성급|부당|과도|가혹|무리|부적절|적절|타당|정당|합당|당연|미흡|안일|불합리)";
    const SIZE: &str = "(?:크|많|적|작|높|낮|비싸|늦|이르|빠르|느리)";
    let verdicts = [
        format!("{PLAIN}[하했]다"),
        r"(?:부당|적절|타당|정당|합당|바람직)하지\s않(?:았)?다".into(),
        "지나(?:치|쳤)다|섣(?:부르|불렀)다|어리석(?:었)?다|아(?:쉽|쉬웠|깝|까웠)다|반(?:갑|가웠)다".into(),
        r"실망스(?:럽|러웠)다|(?:무리|시기상조|졸속이|잘못이)다|(?:납득|이해|동의)하기\s어렵다".into(),
        format!(
            r"(?:{PLAIN}한|지나친|섣부른|어리석은|잘못된)\s(?:결정|선택|조치|정책|처사|발상|일)(?:이|이었|였)?다"
        ),
    ];
    let verdicts = verdicts.join("|");
    // Without 너무 a size is measured: 인상 폭은 크다. 사망자 3명은 is about people, and so is 3명은.
    format!(
        r"{}[은는이가]\s(?:(?:서민|시민|국민|주민|청년|노인|소비자)에게\s)?(?:(?:(?:너무|매우|몹시|정말|참|여전히)\s)?(?:{verdicts})|(?:너무|턱없이|터무니없이)\s(?:{SIZE}|부족하)다)",
        matter(&format!("|{AMOUNT}(?<!명)"))
    )
}

/// An amount as the object can be the threshold of a rule: 3억 원을 줄여야 한다.
fn demand() -> String {
    const CHANGE: &str = "(?:(?:철회|재고|재검토|중단|보류|유예|연기|취소|백지화|폐지|도입|확대|축소|동결|인상|인하|삭감|증액|감액)해|늘려|줄여|낮춰|높여|올려|내려|멈춰|거둬|미뤄|되돌려|없애)";
    format!(
        r"(?:{OFFICE}[은는이가도]\s)?{}[을를]\s(?:(?:당장|즉각|이제|다시|전면)\s)?{CHANGE}야\s(?:한다|합니다)",
        matter("")
    )
}
