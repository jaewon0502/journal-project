//! Nominal and real wages in one paragraph.

use super::WITH_CONTEXT;
use super::answer::{Answer, Gap, Marked, Passage, Reader, WageBasis, WagePassage};
use super::register::decimal;
use crate::finder::{SourceRow, find, source_rows};
use crate::js::{self, Re, nfkc, trim};
use crate::re;
use std::fmt;

const MEASURE: &str = r"(명목|실질)\s*임금(?:은|이)?\s*";
const RATE: &str = r"(?:전년\s*(?:보다|대비|에\s*비해)\s*)?(\d+(?:\.\d+)?)\s*%\s*(증가|감소)";
const AMOUNT: &str = r"(?:\d[\d,]*(?:만(?:\s*\d[\d,]*)?)?\s*원(?:으로|로)\s*)?";

/// The rate of change of nominal or real wages.
struct WageChange {
    basis: String,
    rate: String,
    direction: String,
}

impl WageChange {
    /// Read the first three groups after `skip` others.
    fn read(pattern: &Re, text: &str, skip: usize) -> Option<Self> {
        let found = pattern.exec(text)?;
        let group = |i| found.get(skip + i).map(str::to_owned);
        Some(Self { basis: group(1)?, rate: group(2)?, direction: group(3)? })
    }

    fn agrees(&self, other: &Self) -> bool {
        decimal(&self.rate) == decimal(&other.rate) && self.direction == other.direction
    }
}

impl fmt::Display for WageChange {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}임금 {}% {}", self.basis, self.rate, self.direction)
    }
}

// Annual wage briefings can give both price bases in one paragraph. Keep
// the paragraph verbatim, but bind each rate to its own subject.
pub(super) fn wage_basis_rows<'t>(text: &'t str, query: &str, context: &str) -> Option<Answer<'t>> {
    let claim = re!(format!(
        r"^((?:19|20)\d{{2}})\s*년\s*(?:연간\s*)?월\s*평균\s*{MEASURE}{RATE}(?:했다|하였다|했습니다|하였습니다)\.?$"
    ));
    let claim_text = nfkc(query);
    let claim_text = trim(&claim_text);
    let year = claim.exec(claim_text)?;
    let (year, claim) = (year.get(1)?, WageChange::read(claim, claim_text, 1)?);
    if !context.is_empty() && context != trim(query) {
        return None;
    }
    let rows = source_rows(text);
    let pairs: Vec<_> = (0..rows.len()).filter_map(|i| Some((i, WagePair::read(&rows, i)?))).collect();
    if pairs.is_empty() {
        return None;
    }
    let of_year = pairs.into_iter().filter(|(_, pair)| pair.is_about(year)).take(3);
    let passages: Vec<_> =
        of_year.map(|(i, pair)| Passage::Wage(pair.passage(&rows, i, year, &claim))).collect();
    let mut answer;
    if passages.is_empty() {
        answer = Answer::new(find(text, query, WITH_CONTEXT).into_iter().map(Passage::Hit).collect());
        answer.gap = Gap::Found("명목·실질임금의 증감률을 함께 적은 구절이 있지만, 기사 연도의 연간 수치인지 확인할 수 없습니다. 발표일과 조사 기간을 구분해 원표의 기간을 확인하세요.".into());
    } else {
        answer = Answer::new(passages);
        answer.notice = Some("원문에 함께 적힌 명목·실질임금의 증감률입니다. 조사 대상과 전년 대비 기준을 원표에서 대조하세요.".into());
    }
    answer.reader = Some(Reader::WageBasis(Marked));
    Some(answer)
}

/// A paragraph that states the changes of nominal and of real wages.
struct WagePair {
    /// The year that the paragraph names.
    year: Option<String>,
    /// The year of the annual heading directly above it.
    heading_year: Option<String>,
    first: WageChange,
    second: WageChange,
}

impl WagePair {
    fn read(rows: &[SourceRow], i: usize) -> Option<Self> {
        let linked = re!(format!("^{MEASURE}{AMOUNT}{RATE}(?:했|하였)(?:고|으며)$"));
        let statement = re!(format!(
            r"^{MEASURE}{AMOUNT}{RATE}(?:(?:했|하였)(?:다|습니다)|한\s*것으로\s*나타났(?:다|습니다))\.?$"
        ));
        let repeated_subject = re!(
            r"^실질\s*임금은\s*,?\s*물가\s*수준을\s*반영(?:해(?:서)?|하여)\s*실질\s*임금(?:은|을)\s*계산(?:해\s*본|한)\s*결과\s*"
        );
        let annual_heading = re!(r"^((?:19|20)\d{2})\s*년\s*연간(?:\s*임금(?:\s*[·ㆍ]\s*근로시간)?)?$");
        let line = nfkc(rows[i].row.text);
        let opening = re!(r"^(?:((?:19|20)\d{2})\s*년\s*)?(연간\s*)?월\s*평균\s*").exec(trim(&line))?;
        let rest = opening.rest();
        let separators = re!(r"([,.])\s*(?=(?:월\s*평균\s*)?(?:명목|실질)\s*임금)").match_all(rest);
        let separator = js::only(&separators)?;
        let two_sentences = separator.get(1) == Some(".");
        if two_sentences && opening.get(2).is_none() {
            return None;
        }
        let second = re!(r"^월\s*평균\s*").remove_first(separator.rest());
        let second = repeated_subject.replace_first(&second, |_| "실질임금은 ".into());
        let first =
            WageChange::read(if two_sentences { statement } else { linked }, &rest[..separator.start()], 0)?;
        let second = WageChange::read(statement, &second, 0)?;
        let above = i.checked_sub(1).map(|above| &rows[above]);
        let above = above
            .filter(|above| above.page == rows[i].page && above.line_index + 1 == rows[i].line_index)
            .map(|above| nfkc(above.row.text));
        let heading = above.as_ref().and_then(|above| annual_heading.exec(trim(above)));
        (first.basis != second.basis).then(|| Self {
            year: opening.get(1).map(str::to_owned),
            heading_year: heading.and_then(|heading| heading.get(1).map(str::to_owned)),
            first,
            second,
        })
    }

    fn is_about(&self, year: &str) -> bool {
        let years = [&self.year, &self.heading_year];
        years.iter().any(|printed| printed.is_some())
            && years.into_iter().flatten().all(|printed| printed == year)
    }

    fn passage<'t>(
        self,
        rows: &[SourceRow<'t>],
        i: usize,
        year: &str,
        claim: &WageChange,
    ) -> WagePassage<'t> {
        let Self { first, second, .. } = self;
        let (asked, other) = if first.basis == claim.basis { (first, second) } else { (second, first) };
        let mut note = format!("{year}년 월평균 임금 증감률 · {asked} / {other}");
        if !asked.agrees(claim) && other.agrees(claim) {
            note += &format!(
                ". 기사의 {}% {}는 원문에서 {}임금에 붙은 수치입니다.",
                claim.rate, claim.direction, other.basis
            );
        }
        let nearby = i.saturating_sub(2)..(i + 3).min(rows.len());
        let context = nearby.filter(|near| *near != i && rows[*near].page == rows[i].page);
        let heading = i.checked_sub(1).filter(|_| self.year.is_none());
        WagePassage {
            row: rows[i].row,
            matched: vec![],
            context: context.map(|near| rows[near].row).collect(),
            wage_basis: WageBasis { note, period_heading: heading.map(|above| rows[above].row) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = "2023년 연간 임금\n월평균 명목임금은 396만 6,000원으로 전년보다 2.5% 증가하였고, 실질임금은 355만 4,000원으로 1.1% 감소하였다.";

    fn note(document: &str, query: &str) -> Option<Result<String, String>> {
        let answer = wage_basis_rows(document, query, "")?;
        Some(match answer.passages.first() {
            Some(Passage::Wage(wage)) => Ok(wage.wage_basis.note.clone()),
            _ => Err(answer.gap.message()?.to_owned()),
        })
    }

    #[test]
    fn each_rate_stays_with_its_price_basis() {
        assert_eq!(
            note(RELEASE, "2023년 월평균 실질임금은 1.1% 감소했다."),
            Some(Ok("2023년 월평균 임금 증감률 · 실질임금 1.1% 감소 / 명목임금 2.5% 증가".into()))
        );
        let swapped = note(RELEASE, "2023년 월평균 실질임금은 2.5% 증가했다.").unwrap().unwrap();
        assert!(swapped.ends_with("기사의 2.5% 증가는 원문에서 명목임금에 붙은 수치입니다."));
    }

    #[test]
    fn another_year_is_a_gap() {
        assert!(note(RELEASE, "2022년 월평균 실질임금은 1.1% 감소했다.").unwrap().is_err());
        assert_eq!(note("임금 통계", "2023년 월평균 실질임금은 1.1% 감소했다."), None);
        assert_eq!(note(RELEASE, "2023년 실질임금은 1.1% 감소했다."), None);
    }
}
