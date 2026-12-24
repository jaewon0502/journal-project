//! Words that show what kind of statement a passage makes.

use journal_source::js::{Re, trim};
use journal_source::re;
use std::sync::LazyLock;

/// Past-tense syllables (final ㅆ: 했 · 였 · 켰 · 렸 …).
pub(crate) static PAST: LazyLock<String> = LazyLock::new(|| ('가'..='힣').skip(20).step_by(28).collect());

/// Words that attribute a statement to a speaker or a document.
pub(crate) fn attributed() -> &'static Re {
    re!(
        r#"[“”"]|(?:라고|다고|다며|라며)\s*(?:말|전|주장|밝|비판|강조|지적|설명|반박|촉구|발표|덧붙|평가|해명)|(?:주장|해명|발언|반박|비판|강조|발표|지적|설명|촉구|비난|평가)(?:했|했다|한다|하며|했다는)|(?:말했다|말한다|밝혔다|전했다|에\s*(?:따르면|의하면)|에\s*따른\s*주장)"#
    )
}

pub(crate) fn allegation() -> &'static Re {
    re!(r"의혹|혐의|고발|의심|용의자|비리|횡령|뇌물")
}

fn assessment() -> &'static Re {
    re!(
        r"무책임|무능|참담|포퓰리즘|실정|졸속|폭거|망국|독선|탁월|치적|훌륭|위대|쾌거|현명|어리석|정쟁|기만|최악|최선|폭주|선동|굴욕|퍼주기|악법|잘못된|바람직|정당한|부당|해야\s*한다"
    )
}

/// Whether the text judges somebody or something.
pub(crate) fn has_assessment(text: &str) -> bool {
    // 정치+적, 상반기+만 and the legal term 부당이득금 each contain a different evaluative word.
    // Mask only that occurrence so a separate judgment in the same sentence still needs review.
    let other_words = re!(
        r"(?:정치|수치|가치|위치|자치|통치)적|(?:상반기|하반기|분기|학기|회기|임기|하기)만|부당이득|부당\s+이득(?:금|\s*반환)|시위대|실정법"
    );
    assessment().test(&other_words.replace_all(text, |_| " ".into()))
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
