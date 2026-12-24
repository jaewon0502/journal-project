//! Words that say how a figure came about: 늘었다, 감소율, 보다 많다.

use super::parse::Sign;
use journal_source::js::before;
use journal_source::re;

/// What the words beside a figure say about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cue {
    /// 늘었다 is a rise, 감소율 a fall, and 변동 폭 either.
    Change(Option<bool>),
    /// 많다, 적다, 격차.
    Compare(Option<bool>),
    None,
}

const WORDS: &str = "(?:\
    ((?<![가-힣])늘(?=[어었려렸린릴리고며지])|증가|상승|급증|급등|(?<![가-힣])오[른르]|(?<![가-힣])올[랐라려린]|뛰|뛴|치솟|인상|증액|증원|불어|확대|추가|신장)|\
    ((?<![가-힣])줄(?=[어었여였이인일고며지])|감소|하락|급감|급락|(?<![가-힣])내[렸린려릴리]|떨어|인하|감액|감원|감축|깎|삭감|축소|사라[졌진지]|없어[졌진]|(?<![가-힣])빠[졌진])|\
    (높|많|(?<![가-힣])길[다고었]|(?<![가-힣])긴\\s|(?<![가-힣])크[다고]|컸|(?<![가-힣])큰\\s|비[싸쌌싼]|웃돌|앞[서섰선]|(?<![가-힣])더\\s)|\
    (낮|(?<![가-힣])적[은었다고]|짧|(?<![가-힣])작[다고았은]|밑돌|뒤[지진졌처]|(?<![가-힣])덜\\s)|\
    (격차|차이|차액|일교차|탈락|불합격|결원|모자|부족|차로\\s?(?:이|앞|승|꺾|눌)|뺀|(?<![가-힣])빼|제외|나머지|(?<![가-힣])남[은았]|벌어|좁|빠르|빨[랐라]|늦|(?<![가-힣비])싸[다고]|적자|흑자|순이익|순손실))";

/// The cue at the words directly after a figure: 20% 이상 늘었다, 20%의 증가.
pub(super) fn cue_after(tail: &str) -> Cue {
    let near = re!(format!(
        "^(?:(?:[이가은는을를나의]|까지|씩|이나|이상|가량|정도|쯤|남짓|안팎|넘게|가까이|내외|수준|더|약|크게|대폭|소폭|급격히|훨씬)?\\s?){{0,4}}{WORDS}"
    ));
    let tail =
        &tail[..tail.find(|c: char| c.is_ascii_digit() || ",.!?;\n".contains(c)).unwrap_or(tail.len())];
    let Some(found) = near.exec(tail) else { return Cue::None };
    match (1..=5).find(|group| found.get(*group).is_some()) {
        Some(1) => Cue::Change(Some(true)),
        Some(2) => Cue::Change(Some(false)),
        Some(3) => Cue::Compare(Some(true)),
        Some(4) => Cue::Compare(Some(false)),
        _ => Cue::Compare(None),
    }
}

/// The cue in a noun directly before a figure: 증가율은 20%, 감소 폭은 20명. `minus` is the
/// printed sign.
pub(super) fn cue_before(gap: &str, sign: Sign) -> Cue {
    let noun = re!(
        r"(?:(증가|상승|성장|인상|확대|신장|증액|추가|늘어난|늘린|오른|올린)|(감소|하락|인하|감액|삭감|축소|감축|줄어든|줄인|내린|떨어진|깎인)|(증감|변화|변동|등락))\s?(율|률|폭|분|액|세|치|규모|금액|인원|비율|수|건수)?\s?(?:은|는|이|가|도|을|를)?\s?:?\s?(?:약|최대|모두|총|무려|연|평균)?\s?[(]?(?:마이너스\s?|플러스\s?|[\-△▽▼▲+])?$"
    );
    let gap = before(gap, gap.len(), 40);
    let Some(found) = noun.exec(gap) else {
        let apart = re!(
            r"(?:격차|차이|차액|일교차|탈락|불합격|결원|나머지|적자|흑자|순이익|순손실)[가-힣]*\s?(?:약\s?)?$"
        )
        .test(gap);
        return if apart { Cue::Compare(None) } else { Cue::None };
    };
    let minus = matches!(sign, Sign::Minus | Sign::Triangle);
    if found.get(3).is_some() {
        // 변화율 has a sign, and 변동 폭 has none.
        let rate = matches!(found.get(4), Some("율" | "률"));
        return Cue::Change(if minus { Some(false) } else { rate.then_some(true) });
    }
    Cue::Change(Some(found.get(1).is_some() && !minus))
}

/// A cue somewhere in the sentence. It can belong to another figure, so its direction is left out.
pub(super) fn cue_anywhere(sentence: &str) -> Cue {
    re!(WORDS).exec(sentence).map_or(Cue::None, |found| {
        if found.get(1).or(found.get(2)).is_some() { Cue::Change(None) } else { Cue::Compare(None) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_after_a_figure() {
        for (tail, cue) in [
            (" 늘었다.", Cue::Change(Some(true))),
            ("의 증가를 보였다.", Cue::Change(Some(true))),
            (" 이상 크게 줄었다.", Cue::Change(Some(false))),
            (" 많다.", Cue::Compare(Some(true))),
            (" 적은 63명이다.", Cue::Compare(Some(false))),
            (" 차이가 났다.", Cue::Compare(None)),
            ("다. 신청은 늘었다.", Cue::None),
            ("이며 40명이 늘었다.", Cue::None),
            (" 오늘 하늘", Cue::None),
        ] {
            assert_eq!(cue_after(tail), cue, "{tail}");
        }
    }

    #[test]
    fn the_noun_before_a_figure() {
        for (gap, sign, cue) in [
            ("신청 증가율은 ", Sign::None, Cue::Change(Some(true))),
            ("신청 감소 폭은 ", Sign::None, Cue::Change(Some(false))),
            ("변화율은 -", Sign::Minus, Cue::Change(Some(false))),
            ("변동 폭은 ", Sign::None, Cue::Change(None)),
            ("두 동의 격차는 ", Sign::None, Cue::Compare(None)),
            ("신청자는 ", Sign::None, Cue::None),
        ] {
            assert_eq!(cue_before(gap, sign), cue, "{gap}");
        }
    }
}
