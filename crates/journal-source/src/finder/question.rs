//! What a query asks for.

use super::amounts::{ProseAmount, prose_amounts};
use super::words::Term;
use crate::period::{Period, requested_period};
use crate::re;

pub(super) struct Question<'a> {
    pub(super) text: &'a str,
    pub(super) period: Option<Period>,
    /// The amount it states, if it states one.
    pub(super) amount: Option<ProseAmount>,
    pub(super) asks_units: bool,
    pub(super) asks_ratio: bool,
    /// The words that can name a measure.
    pub(super) measures: Vec<&'a str>,
}

impl<'a> Question<'a> {
    pub(super) fn new(text: &'a str, wanted: &'a [Term]) -> Self {
        let mut amounts = prose_amounts(text);
        let is_measure = |key: &&str| {
            re!(r"[\p{L}]{2}").test(key) && !re!(r"^(?:기준|단위|자료|연도|기간|항목|구분)$").test(key)
        };
        Self {
            text,
            period: requested_period(text),
            amount: if amounts.len() == 1 { amounts.pop() } else { None },
            asks_units: re!(r"(?:어떤|무슨|어느)\s*단위|단위(?:가|는|를)?\s*(?:각각\s*)?(?:무엇|뭐|알려)")
                .test(text),
            asks_ratio: re!(r"분모|분자|산식|계산식").test(text),
            measures: wanted.iter().map(|term| term.key.as_str()).filter(is_measure).collect(),
        }
    }

    /// Whether a word is only the year, month or day asked for.
    pub(super) fn is_date_part(&self, word: &str) -> bool {
        let Some(period) = &self.period else {
            return false;
        };
        let number = |digits: &str| digits.parse::<f64>().ok();
        let parts = [number(&period.year), period.month.map(f64::from), period.day.map(f64::from)];
        re!(r"^\d+$").test(word) && parts.iter().flatten().any(|part| number(word) == Some(*part))
    }
}
