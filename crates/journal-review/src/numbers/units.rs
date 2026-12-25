//! The words and signs after a number that say what it counts.

use journal_source::js::after;
use journal_source::re;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unit {
    /// Nothing is printed, so any unit may be meant.
    Bare,
    Percent,
    Point,
    Times,
    Won,
    Dollar,
    Euro,
    Yen,
    Yuan,
    Person,
    Household,
    /// Events: cases, times, rounds.
    Case,
    /// Things and places.
    Thing,
    Age,
    Degree,
    /// Years and months, counted in months.
    Months,
    /// Weeks to seconds, counted in minutes.
    Minutes,
    /// Grams, metres, square metres, litres, kilowatt hours and kilowatts.
    Mass,
    Length,
    Area,
    Volume,
    Energy,
    Power,
}

use Unit::*;

/// The unit, its size and its names. The first name that fits wins. A `Bare` name only
/// begins like a unit: 대표 is no 대.
const UNITS: &[(Unit, f64, &str)] = &[
    (
        Bare,
        0.0,
        "개발|건물|건설|건강|년생|년차|대구|대기|대륙|대비|대상|대선|대전|대책|대통령|대표|대학|대한|대형|대회|\
         대째|도내|도민|도서|도시|명령|명목|배당|배럴|배송|배우|배출|배치|번째|번지|분기|분야|분위|불가|불교|불능|불량|불만|불법|불편|불황|석유|세계|세금|세트|\
         세기|시즌|원내|원장|원칙|위안부|인당|인분|인승|인실|인용|인조|인치|일자리|일차|장관|장소|장애|\
         점검|점유|조각|종합|주년|주요|주차|주택|초과|초등|초반|톤당|팀장|편성|평가|평균|평년|평일|표본|프로그램|프로야구|\
         프로젝트|회계|회사|회원|회장|회차",
    ),
    (Point, 1.0, "%포인트|% 포인트|%p|% p|%P|퍼센트포인트|퍼센트 포인트|포인트"),
    (Point, 0.01, "bp|베이시스포인트"),
    (Percent, 1.0, "%|퍼센트|프로"),
    (Won, 1.0, "원"),
    (Dollar, 1.0, "달러|불"),
    (Euro, 1.0, "유로"),
    (Yen, 1.0, "엔"),
    (Yuan, 1.0, "위안"),
    (Times, 1.0, "배"),
    (Household, 1.0, "가구|세대|농가"),
    (Months, 12.0, "개년|년|해"),
    (Months, 1.0, "개월|달"),
    (Minutes, 10080.0, "주일|주간|주"),
    (Minutes, 1440.0, "일"),
    (Minutes, 60.0, "시간"),
    (Minutes, 1.0, "분"),
    (Minutes, 1.0 / 60.0, "초"),
    (Age, 1.0, "세|살"),
    (Degree, 1.0, "도|℃|°C|°"),
    (Area, 1e6, "㎢|km²|km2|제곱킬로미터"),
    (Area, 1e4, "㏊|ha|헥타르"),
    (Area, 1.0, "㎡|m²|m2|제곱미터"),
    (Area, 3.3058, "평"),
    (Volume, 1000.0, "㎥|m³|m3|세제곱미터"),
    (Volume, 1.0, "ℓ|L|리터"),
    (Volume, 0.001, "㎖|ml|mL|밀리리터"),
    (Energy, 1e6, "GWh|기가와트시"),
    (Energy, 1e3, "MWh|메가와트시"),
    (Energy, 1.0, "kWh|㎾h|킬로와트시"),
    (Power, 1e6, "GW|기가와트"),
    (Power, 1e3, "MW|㎿|메가와트"),
    (Power, 1.0, "kW|㎾|킬로와트"),
    (Mass, 1e6, "톤CO2eq|톤CO2-eq|톤CO2|tCO2eq|tCO2-eq|tCO2|톤|t"),
    (Mass, 1e3, "㎏|kg|킬로그램"),
    (Mass, 1.0, "g|그램"),
    (Mass, 0.001, "㎎|mg|밀리그램"),
    (Length, 1e3, "㎞|km|킬로미터"),
    (Length, 0.01, "㎝|cm|센티미터|센티"),
    (Length, 0.001, "㎜|mm|밀리미터"),
    (Length, 1.0, "m|미터"),
    // One vote is one voter: minutes print 찬성 23인, and an article 찬성 23표.
    (Person, 1.0, "명|사람|인|표"),
    (Case, 1.0, "건|회|차례|번"),
    (
        Thing,
        1.0,
        "개|곳|군데|가지|대|권|편|종|마리|채|척|그루|벌|쌍|팀|석|장|점|동|필지|량|병|상자|자리|통|단지",
    ),
];

impl Unit {
    /// Whether two figures may count the same. Counters of things and events are used loosely.
    pub fn fits(self, other: Self) -> bool {
        const LOOSE: [Unit; 3] = [Household, Case, Thing];
        self == other || [self, other].contains(&Bare) || LOOSE.contains(&self) && LOOSE.contains(&other)
    }
    /// Whether a writer can take one unit for the other: % for %p, 명 for 가구, 원 for 달러.
    pub fn is_mistaken_for(self, other: Self) -> bool {
        const MONEY: [Unit; 5] = [Won, Dollar, Euro, Yen, Yuan];
        let both = |units: &[Unit]| units.contains(&self) && units.contains(&other);
        self != other && (both(&[Percent, Point]) || both(&MONEY) || self.counts() && other.counts())
    }
    /// The unit of a table column that only a word names: 인원 912.
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "인원" | "인원수" | "명수" => Some(Person),
            "가구" | "가구수" | "세대" | "세대수" => Some(Household),
            "건수" => Some(Case),
            _ => None,
        }
    }
    /// Units that count one by one, so that a part of them is a whole number.
    pub fn counts(self) -> bool {
        matches!(self, Person | Household | Case | Thing)
    }
}

/// The unit at the start of `text[at..]`, its size and its end.
pub(super) fn unit_at(text: &str, at: usize) -> Option<(Unit, f64, usize)> {
    let rest = after(text, at, 24);
    let word = rest.strip_prefix(' ').unwrap_or(rest);
    let spaced = word.len() < rest.len();
    for (unit, size, names) in UNITS {
        for name in names.split('|') {
            let Some(tail) = word.strip_prefix(name) else { continue };
            let letters = |c: char| c.is_ascii_alphanumeric();
            if name.ends_with(letters) && tail.starts_with(letters) || spaced && !ends_word(tail) {
                continue;
            }
            return (*unit != Bare).then_some((*unit, *size, at + rest.len() - tail.len()));
        }
    }
    None
}

/// Whether a word can end here: no letter follows, or a particle does.
pub(super) fn ends_word(tail: &str) -> bool {
    re!(
        r"^(?:$|[^가-힣A-Za-z]|(?:[은는이가을를의에로와과도만씩당대여간째꼴중전후뒤새내선다였]|까지|부터|보다|으로|짜리|가량|정도|쯤|안팎|남짓|미만|초과|규모|수준|어치|동안|[인임](?![가-힣])))"
    )
    .test(tail)
}

/// Whether only a particle or an ending of 이다 is glued to a number.
pub(super) fn ends_number(tail: &str) -> bool {
    re!(
        r"^(?:$|[^가-힣]|(?:[은는이가을를의에로와과도만씩여대인다]|까지|부터|보다|으로|에서|에는|이나|이고|이며|이던|이란|정도|가량)(?![가-힣])|이었|였|이라|입니|에서|까지|부터|으로)"
    )
    .test(tail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(text: &str) -> Option<(Unit, f64)> {
        unit_at(text, 0).map(|(unit, size, _)| (unit, size))
    }

    #[test]
    fn the_longest_name_wins() {
        assert_eq!(unit("%p 올랐다"), Some((Point, 1.0)));
        assert_eq!(unit("%로"), Some((Percent, 1.0)));
        assert_eq!(unit("km²"), Some((Area, 1e6)));
        assert_eq!(unit("m의"), Some((Length, 1.0)));
        assert_eq!(unit("mm"), Some((Length, 0.001)));
        assert_eq!(unit("시간"), Some((Minutes, 60.0)));
    }

    #[test]
    fn a_word_that_begins_like_a_unit_is_none() {
        for text in ["대표팀", "인당", "세기", "분기", " 대통령", " 명단", "GB", " 개정안", "주년"]
        {
            assert_eq!(unit(text), None, "{text}");
        }
        for text in ["대로", "도로", "회의", "분의", "세부터", "일부터", " 명이"] {
            assert!(unit(text).is_some(), "{text}");
        }
        assert_eq!(unit("명이용"), Some((Person, 1.0)));
    }

    #[test]
    fn people_are_not_cases() {
        assert!(Thing.fits(Case) && Bare.fits(Won) && !Person.fits(Case) && !Percent.fits(Point));
    }
}
