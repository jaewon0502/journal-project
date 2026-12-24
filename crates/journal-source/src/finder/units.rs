//! Units of measurement in headings and questions.

use crate::js::{Re, compact};
use crate::re;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unit {
    Area,
    Length,
    Mass,
    People,
    Count,
    Money,
    Ratio,
    /// One unit for each of another, such as 원/명.
    Quotient,
}

const AREA: &str = "(?:헥타르|제곱(?:킬로|센티)?미터|평방(?:킬로)?미터|ha|(?:km|cm|m)[²2])";
const LENGTH: &str = "(?:킬로미터|센티미터|밀리미터|미터|km|mm|cm|m)";
const MASS: &str = "(?:킬로그램|그램|톤|kg|mg|g)";
const PATTERNS: [(Unit, &str, &str); 7] = [
    (Unit::Area, AREA, "iu"),
    (Unit::Length, LENGTH, "iu"),
    (Unit::Mass, MASS, "iu"),
    (Unit::People, "(?:[천만백]?명|인원)", "u"),
    (Unit::Count, "(?:[천만백]?건|[천만백]?개)", "u"),
    (Unit::Money, "[백천만억조]*(?:원|달러|유로|엔)", "u"),
    (Unit::Ratio, "(?:%p?|퍼센트(?:포인트)?)", "iu"),
];

/// The lengths, weights and areas that a query names.
pub(super) fn physical_units(query: &str) -> Vec<Option<Unit>> {
    let named = re!(
        format!("(?<![가-힣A-Za-z])(?:{AREA}|{LENGTH}|{MASS})(?=$|[\\s?.,]|[인였었로을를이가는은])"),
        "giu"
    );
    named.match_all(query).iter().map(|unit| measure_unit(unit.all())).collect()
}

pub(super) fn unit_in_header() -> &'static Re {
    re!(r"[（(]([^()（）]{1,16})[)）]")
}

pub(super) fn measure_unit(unit: &str) -> Option<Unit> {
    static ALIASES: LazyLock<Vec<(Unit, Re)>> = LazyLock::new(|| {
        PATTERNS
            .iter()
            .map(|(unit, source, flags)| (*unit, Re::new(&format!("^(?:{source})$"), flags)))
            .collect()
    });
    let text = compact(unit);
    ALIASES.iter().find(|(_, re)| re.test(&text)).map(|(unit, _)| *unit)
}

/// Whether a note mentions one of the units.
pub(super) fn mentions_unit(line: &str, units: &[Option<Unit>]) -> bool {
    static MENTIONS: LazyLock<Vec<(Unit, Re)>> = LazyLock::new(|| {
        PATTERNS.iter().map(|(unit, source, flags)| (*unit, Re::new(source, flags))).collect()
    });
    MENTIONS.iter().any(|(unit, re)| units.contains(&Some(*unit)) && re.test(line))
}

pub(super) fn aggregate_name() -> &'static Re {
    re!("(?:평균|중앙값|중앙치|합계|총계|누계|소계)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_of_one_unit_are_equal() {
        for (text, unit) in [
            ("㎢", Unit::Area),
            ("km", Unit::Length),
            ("톤", Unit::Mass),
            ("천 명", Unit::People),
            ("만 건", Unit::Count),
            ("백만 원", Unit::Money),
            ("퍼센트포인트", Unit::Ratio),
        ] {
            assert_eq!(measure_unit(text), Some(unit), "{text}");
        }
        assert_eq!(measure_unit("시간"), None);
        assert_eq!(
            physical_units("몇 미터인가, 몇 ha인가, 몇 명인가"),
            [Some(Unit::Length), Some(Unit::Area)]
        );
    }
}
