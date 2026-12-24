//! The calendar periods that a text names.

use journal_source::js::{Re, unique};
use journal_source::{fiscal, re};

/// The years, quarters and months that a text names, as written without leading zeros.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Period {
    pub years: Vec<String>,
    pub quarters: Vec<String>,
    pub months: Vec<String>,
}

impl Period {
    /// `None` when the text names an interval, which can leave out a month, quarter or year inside it.
    pub fn read(text: &str) -> Option<Self> {
        if re!(r"\d\s*(?:년|월|분기)?\s*(?:[~∼〜–—-]\s*\d|부터|까지)").test(text) {
            return None;
        }
        let named = |re: &Re| {
            let found = re.match_all(text);
            unique(found.iter().map(|m| m.get(1).unwrap_or_default().trim_start_matches('0').to_owned()))
        };
        Some(Self {
            years: named(re!(r"(?<!\d)((?:19|20)\d{2})\s*년")),
            quarters: named(re!(r"(?<!\d)([1-4])\s*분기")),
            months: named(re!(r"(?<!\d)(1[0-2]|0?[1-9])\s*월")),
        })
    }
    /// The same with the fiscal years that a text about public money names.
    pub fn fiscal(text: &str) -> Self {
        Self { years: fiscal::years(text), ..Self::read(text).unwrap_or_default() }
    }
    pub fn parts(&self) -> [&[String]; 3] {
        [&self.years, &self.quarters, &self.months]
    }
    /// Whether both texts name exactly one year, quarter or month, and not the same one.
    pub fn conflicts(&self, other: &Self) -> bool {
        self.parts()
            .iter()
            .zip(other.parts())
            .any(|(own, other)| own.len() == 1 && other.len() == 1 && *own != other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_named_periods() {
        let period = Period::read("2024년 1분기와 03월, 2024년 3월").unwrap_or_default();
        assert_eq!(
            (period.years, period.quarters, period.months),
            (vec!["2024".into()], vec!["1".into()], vec!["3".into()])
        );
        assert_eq!(Period::read("2022년~2024년"), None);
    }

    #[test]
    fn two_single_years_conflict() {
        let period = |text| Period::read(text).unwrap_or_default();
        assert!(period("2023년").conflicts(&period("2024년")));
        assert!(
            !period("2023년, 2024년").conflicts(&period("2024년"))
                && !period("3월").conflicts(&period("2024년"))
        );
    }
}
