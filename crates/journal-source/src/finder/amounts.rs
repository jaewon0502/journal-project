//! Amounts in prose, tied to their unit and subject.

use super::words::terms;
use crate::js::{is_space, length, nfkc};
use crate::re;

const DIGITS: &str = r"(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?";
const MAGNITUDE: &str = "(?:[십백천]?[만억조]|[십백천])";
const CURRENCIES: [&str; 4] = ["원", "달러", "유로", "엔"];

#[derive(Debug, PartialEq)]
pub(super) enum Scale {
    /// Several scales in one amount, so none to favor over another.
    Compound,
    Printed(Option<String>),
}

pub(super) struct ProseAmount {
    pub(super) subject: Vec<String>,
    pub(super) unit: String,
    pub(super) scale: Scale,
    pub(super) years: Vec<String>,
}

fn scale_rank(scale: &str) -> u32 {
    let rank = |c| match c {
        '십' => 1,
        '백' => 2,
        '천' => 3,
        '만' => 4,
        '억' => 8,
        _ => 12,
    };
    let chars: Vec<char> = scale.chars().collect();
    let last = chars.last().map_or(0, |c| rank(*c));
    if chars.len() == 2 { last + rank(chars[0]) } else { last }
}

// In prose, the same digits can count households, people or cases. Bind the
// printed unit to its amount and preceding subject within the same clause.
pub(super) fn prose_amounts(text: &str) -> Vec<ProseAmount> {
    let amount = re!(
        format!(
            r"(?<![\d.+−△▲▼-])(?<!\d,)([+−-]?{DIGITS}(?:[ \t]*{MAGNITUDE}[ \t]*{DIGITS}){{0,5}})[ \t]*(?:({MAGNITUDE})[ \t]*)?((?:%|퍼센트)[ \t]*(?:포인트|p)|퍼센트|%|가구|명|건|개|원|달러|유로|엔)"
        ),
        "giu"
    );
    let ending = re!(
        r"^(?:$|[^\p{L}\p{N}/]|으로|에서|까지|부터|였|입니다|입니까|이다|인가|이었|이고|이며|이라고|라는|[의은는을를이가로에와과도만다](?![\p{L}\p{N}]))"
    );
    let normalized = nfkc(text);
    let mut readings = vec![];
    let mut start = 0;
    for m in amount.match_all(&normalized) {
        let prefix = &normalized[start..m.start()];
        start = m.end();
        if !ending.test(m.rest()) || re!(r"\d\s*[십백천만억조]+\s*$").test(prefix) {
            continue;
        }
        let digits = m.get(1).unwrap_or_default();
        let unit = m.get(3).unwrap_or_default().to_lowercase().replace(is_space, "");
        let unit = unit.replacen("퍼센트", "%", 1).replacen("포인트", "p", 1);
        let is_currency = CURRENCIES.contains(&unit.as_str());
        let mut scale = Scale::Printed(m.get(2).map(str::to_owned));
        let scales = re!(r"[십백천만억조]+").match_all(digits);
        if !scales.is_empty() {
            // A compound expression carries one currency, across successively smaller
            // scales. A compound has no single printed scale to favor over another.
            if !is_currency || length(digits) > 128 {
                continue;
            }
            let mut ranks: Vec<u32> = scales.iter().map(|s| scale_rank(s.all())).collect();
            ranks.push(m.get(2).map_or(0, scale_rank));
            if ranks.windows(2).any(|pair| pair[1] >= pair[0]) {
                continue;
            }
            scale = Scale::Compound;
        }
        if is_currency
            && (re!(r"[~∼–—±/−+-]\s*$|[\d십백천만억조](?:부터|에서)\s*$").test(prefix)
                || (digits.starts_with(['+', '−', '-']) && re!(r"\d[ \t]*$").test(prefix))
                || re!(r"^\s*(?:[~∼–—±/-]|부터|에서)\s*[+\d−-]").test(m.rest()))
        {
            continue;
        }
        let clause = re!(r"[,;:。.!?\n\r|]").split(prefix).pop().unwrap_or_default();
        let mut subject: Vec<String> = terms(clause)
            .into_iter()
            .map(|term| term.key)
            .filter(|key| {
                re!(r"^\p{L}+$").test(key) && !re!(r"^(?:모두|각각|합계|대략|정확히|가량|약|총)$").test(key)
            })
            .collect();
        subject.drain(..subject.len().saturating_sub(3));
        let years = re!(r"(?<!\d)((?:19|20)\d{2})\s*년").match_all(clause);
        let years = years.iter().filter_map(|y| y.get(1)).map(str::to_owned).collect();
        readings.push(ProseAmount { subject, unit, scale, years });
    }
    readings
}

/// How an amount in a text matches the one asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum AmountMatch {
    Measure,
    MeasureAndScale,
}

/// The best match in a text for the measure and unit of an amount.
pub(super) fn prose_amount_match(text: &str, asked: &ProseAmount, year: Option<&str>) -> Option<AmountMatch> {
    let measure = asked.subject.last()?;
    let has_year = |found: &ProseAmount| {
        year.is_none_or(|year| found.years.is_empty() || found.years.iter().any(|printed| printed == year))
    };
    prose_amounts(text)
        .iter()
        .filter(|found| has_year(found) && found.unit == asked.unit && found.subject.last() == Some(measure))
        .filter(|found| asked.subject.iter().all(|word| found.subject.contains(word)))
        .map(|found| match &asked.scale {
            Scale::Printed(_) if found.scale == asked.scale => AmountMatch::MeasureAndScale,
            _ => AmountMatch::Measure,
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(text: &str) -> ProseAmount {
        prose_amounts(text).pop().unwrap()
    }

    #[test]
    fn an_amount_matches_the_same_subject_unit_and_year() {
        let asked = only("2023년 사망자는 12만 명");
        let matching = |text| prose_amount_match(text, &asked, Some("2023"));
        assert_eq!(matching("사망자 30만 명"), Some(AmountMatch::MeasureAndScale));
        assert_eq!(matching("2023년 사망자 30명"), Some(AmountMatch::Measure));
        assert_eq!(matching("2022년 사망자 30만 명"), None);
        assert_eq!(matching("부상자 12만 명"), None);
        assert_eq!(matching("사망자 12만 건"), None);
    }

    #[test]
    fn a_compound_amount_has_no_single_scale() {
        let asked = only("예산은 1억 2천만 원");
        assert_eq!(asked.scale, Scale::Compound);
        assert_eq!(prose_amount_match("예산 3억 원", &asked, None), Some(AmountMatch::Measure));
        assert!(prose_amounts("예산은 1만 2억 원").iter().all(|amount| amount.scale != Scale::Compound));
    }
}
