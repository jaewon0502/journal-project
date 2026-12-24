//! Describe explicit dates in a query and the first cell of a candidate row.
//! Periods are navigation cues. All dates refer to the printed local calendar.

use crate::js::{Caps, nfkc, trim};
use crate::re;
use serde::Serialize;

/// A printed year, with the month and day that follow it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Period {
    pub year: String,
    pub month: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<u32>,
    /// False for a bare number, which can also be an amount or a count.
    pub explicit: bool,
    /// The text after the date.
    pub tail: String,
}

impl Period {
    fn month_label(&self) -> String {
        let month = self.month.map_or(String::new(), |month| format!(" {month}월"));
        format!("{}년{month}", self.year)
    }

    fn day_label(&self) -> String {
        let day = self.day.map_or(String::new(), |day| format!(" {day}일"));
        self.month_label() + &day
    }

    fn same_month(&self, other: &Period) -> bool {
        self.year == other.year && self.month == other.month
    }
}

/// The date a query asks for and the different date its candidate row prints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Mismatch {
    pub requested: String,
    pub source: String,
}

/// A line of a source. Paragraph numbers count the lines that are not blank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passage<'a> {
    pub paragraph: Option<usize>,
    pub text: &'a str,
}

fn years(text: &str) -> Vec<Caps<'_>> {
    re!(r"(?<!\d)(?:19|20)\d{2}(?!\d)").match_all(text)
}

/// Written months. One digit is enough to find each of them, and `\d+` would
/// take quadratic time on a long run of digits.
fn months(text: &str) -> Vec<Caps<'_>> {
    re!(r"\d\s*월").match_all(text)
}

fn compares(text: &str) -> bool {
    re!(
        r"대비|비교|전년|전월(?!세)|전분기|지난해|지난달|전년도|직전|(?<![시제])작년|올해|내년|증가|감소|증감|상승|하락|늘었|줄었|부터|까지|사이(?!버|트)|분기|반기|[~∼～–—]|(?<!\d)\d{1,2}\s*-\s*\d{1,2}\s*월|\d\s*-\s*(?:'|’)?\d{2,4}년"
    )
    .test(text)
}

fn has_range_mark(text: &str) -> bool {
    re!(r"[~∼～–—]|\s-\s").test(text)
}

/// A day on one continuous count. As in `Date.UTC`, a month or day outside its
/// range carries over, and the years 0 to 99 mean 1900 to 1999.
fn day_number(year: i64, month: i64, day: i64) -> i64 {
    let year = if (0..100).contains(&year) { year + 1900 } else { year };
    // Years that start in March put the leap day last.
    let months = year * 12 + month - 3;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12));
    let leap_days = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leap_days + (month * 153 + 2) / 5 + day
}

fn is_date(year: i64, month: u32, day: u32) -> bool {
    let (month, day) = (i64::from(month), i64::from(day));
    let length = day_number(year, month + 1, 1) - day_number(year, month, 1);
    (1..=12).contains(&month) && (1..=length).contains(&day)
}

/// Skip a printed time of day. `None` if it starts like a time but is not one.
fn skip_clock(rest: &str) -> Option<&str> {
    if !re!(r"^(?:[Tt]|[ \t]+[+−-]?\d+:)").test(rest) {
        return Some(rest);
    }
    let clock = re!(
        r"^(?:[Tt]|[ \t]+)(\d{1,2}):(\d{2})(?::(\d{2})(?:\.\d{1,9})?)?(?:Z|[+-](\d{2}):?(\d{2}))?(?![\d:.+Z-])",
        "iu"
    )
    .exec(rest)?;
    let part = |i| clock.get(i).and_then(|digits| digits.parse().ok()).unwrap_or(0);
    let time = part(1) <= 23 && part(2) <= 59 && part(3) <= 59;
    // UTC offsets end at 14:00.
    let offset = part(5) <= 59 && part(4) * 60 + part(5) <= 14 * 60;
    (time && offset).then(|| clock.rest())
}

/// Read the calendar date as printed. Converting a timestamp to local time can
/// move a month-end or year-end observation into the next reporting period.
fn calendar_period(year: &str, month: &str, day: &str, rest: &str) -> Option<Period> {
    if month.len() > 2 || day.len() > 2 {
        return None;
    }
    let (month, day) = (month.parse().ok()?, day.parse().ok()?);
    if !is_date(year.parse().ok()?, month, day) {
        return None;
    }
    let tail = skip_clock(rest)?;
    if re!(r"^(?:[TtZz:/+−-]|\.\d|[A-Za-z0-9])").test(tail) {
        return None;
    }
    Some(Period { year: year.into(), month: Some(month), day: Some(day), explicit: true, tail: tail.into() })
}

fn period_at_year(text: &str, allow_bare: bool) -> Option<Period> {
    let found = re!(r"^(?:19|20)\d{2}(?!\d)").exec(text)?;
    let (year, tail) = (found.all(), found.rest());
    if let Some(date) = re!(r"^년\s*(\d+)\s*월\s*(\d+)\s*일").exec(tail) {
        return calendar_period(year, date.get(1)?, date.get(2)?, date.rest());
    }
    // One optional space accepts Korean dotted dates. Two spaces or a tab after
    // a trailing dot can mark the next numeric table cell in a year-month row.
    if re!(r"^[./-] ?\d+[./-] ?\d").test(tail) {
        let date = re!(r"^([./-]) ?(\d+)\1 ?(\d+)").exec(tail)?;
        return calendar_period(year, date.get(2)?, date.get(3)?, date.rest());
    }
    let month = re!(r"^년\s*(0?[1-9]|1[0-2])\s*월")
        .exec(tail)
        .or_else(|| re!(r"^[./-]\s*(0?[1-9]|1[0-2])(?![\d,.]\d)(?!\d)").exec(tail));
    if month.is_none() && re!(r"^년\s*\d+\s*월").test(tail) {
        return None;
    }
    let suffix = month.clone().or_else(|| re!(r"^(?:년(?:도)?|회계연도)").exec(tail));
    if suffix.is_none() && !allow_bare {
        return None;
    }
    Some(Period {
        year: year.into(),
        month: month.and_then(|m| m.get(1)?.parse().ok()),
        day: None,
        explicit: suffix.is_some(),
        tail: suffix.map_or(tail, |s| s.rest()).into(),
    })
}

/// The one year, month or day a query asks about.
pub fn requested_period(query: &str) -> Option<Period> {
    let text = nfkc(query);
    let years = years(&text);
    let [year] = years.as_slice() else {
        return None;
    };
    if compares(&text) || months(&text).len() > 1 {
        return None;
    }
    let period = period_at_year(&text[year.start()..], false)?;
    // One written month can govern multiple observation days (e.g. "6일과 9일").
    let days = re!(r"\d\s*일");
    let one_day = !days.test(&period.tail) && days.match_all(&text).len() <= 1;
    one_day.then_some(period)
}

/// One end of a printed range. Some Korean tables mark both years with
/// apostrophes, so the year can have two digits.
struct RangeDate<'t> {
    label: &'t str,
    year: &'t str,
    month: u32,
    day: u32,
}

impl RangeDate<'_> {
    fn abbreviated(&self) -> bool {
        self.year.len() == 2
    }

    /// The years the label can mean, given the century of the other dates.
    fn years(&self, century: i64) -> Vec<i64> {
        let year = self.year.parse().unwrap_or(0);
        if !self.abbreviated() {
            return vec![year];
        }
        [century - 100, century, century + 100].map(|base| base + year).into()
    }
}

fn range_date(text: &str) -> Option<RangeDate<'_>> {
    let korean = re!(r"^((?:19|20)\d{2}|['’‘]\d{2})년\s*(\d{1,2})월\s*(\d{1,2})일");
    let numeric = re!(r"^((?:19|20)\d{2}|['’‘]\d{2})([-./]) ?(\d{1,2})\2 ?(\d{1,2})\.?(?![\d.])");
    let (date, month, day) = match korean.exec(text) {
        Some(date) => (date, 2, 3),
        None => (numeric.exec(text)?, 3, 4),
    };
    Some(RangeDate {
        label: date.all(),
        year: date.get(1)?.trim_start_matches(['\'', '’', '‘']),
        month: date.get(month)?.parse().ok()?,
        day: date.get(day)?.parse().ok()?,
    })
}

enum RangeRelation {
    /// The row does not start with a range.
    Absent,
    /// It does, but its dates cannot be read with certainty.
    Unclear,
    Overlaps,
    Apart(Mismatch),
}

/// A year from the caller, which need not be a printed one. As in `Number(text)`,
/// blank text is zero. The limit is about that of a JavaScript date.
fn supplied_year(text: &str) -> Option<i64> {
    let text = trim(text);
    let year = if text.is_empty() { 0.0 } else { text.parse::<f64>().ok()? };
    (year.abs() < 270_000.0).then_some(year as i64)
}

/// Whether the requested period and the printed range share a day. All
/// plausible centuries count before a gap is reported. `None` if uncertain.
fn overlaps(asked: &Period, start: &RangeDate, end: &RangeDate) -> Option<bool> {
    let asked_year = supplied_year(&asked.year)?;
    let anchor = [start, end].into_iter().find(|date| !date.abbreviated());
    let anchor = anchor.map_or(Some(asked_year), |date| date.year.parse().ok())?;
    let century = anchor.div_euclid(100) * 100;

    let (month, day) = (asked.month.map(i64::from), asked.day.map(i64::from));
    let requested_start = day_number(asked_year, month.unwrap_or(1), day.unwrap_or(1));
    let requested_end = match day {
        Some(_) => requested_start,
        None => day_number(asked_year, month.unwrap_or(12) + 1, 0),
    };
    let abbreviated = start.abbreviated() || end.abbreviated();
    let mut valid = false;
    for start_year in start.years(century) {
        for end_year in end.years(century) {
            if end_year < start_year || (abbreviated && end_year > start_year + 1) {
                continue;
            }
            // If even leap-day validity depends on the unknown century, abstain.
            if !is_date(start_year, start.month, start.day) || !is_date(end_year, end.month, end.day) {
                return None;
            }
            let first = day_number(start_year, start.month.into(), start.day.into());
            let last = day_number(end_year, end.month.into(), end.day.into());
            if last < first {
                continue;
            }
            valid = true;
            if first <= requested_end && requested_start <= last {
                return Some(true);
            }
        }
    }
    valid.then_some(false)
}

/// The normalized line from its first cell on.
fn row_text(line: &str) -> String {
    let text = nfkc(line);
    let text = trim(&text);
    re!(r"^\|\s*").exec(text).map_or(text, |edge| edge.rest()).into()
}

fn range_relation(asked: &Period, line: &str) -> RangeRelation {
    let text = row_text(line);
    let Some(start) = range_date(&text) else {
        return RangeRelation::Absent;
    };
    let separator = re!(r"^(?:\s*[~∼–—]\s*|\s+-\s+)").exec(&text[start.label.len()..]);
    let Some(separator) = separator else {
        return RangeRelation::Absent;
    };
    let rest = separator.rest();
    let Some(end) = range_date(rest) else {
        return RangeRelation::Unclear;
    };
    let cells = &rest[end.label.len()..];
    if !re!(r"^[\s|,]+[+△−-]?\d[\d,.]*(?:%|원|명|건)?(?=$|[\s|,])").test(cells)
        || re!(r"[~∼–—]|[.!?。]$").test(trim(cells))
    {
        return RangeRelation::Unclear;
    }
    match overlaps(asked, &start, &end) {
        None => RangeRelation::Unclear,
        Some(true) => RangeRelation::Overlaps,
        // Keep the printed dates in the notice.
        Some(false) => RangeRelation::Apart(Mismatch {
            requested: asked.day_label(),
            source: format!("{} ~ {}", start.label, end.label),
        }),
    }
}

/// The date in the first cell of a data row.
fn first_period(line: &str) -> Option<Period> {
    let text = re!(r"^((?:19|20)\d{2})[ \t]+(?=\d{1,2}월(?:\s|\d{1,2}일|$))")
        .replace_first(&row_text(line), |year| format!("{}년 ", year.get(1).unwrap_or_default()));
    let period = period_at_year(&text, true)?;
    let gap = re!(r"^\.?[\s|,]+").exec(&period.tail)?;
    if !period.explicit && period.tail.starts_with(',') {
        return None;
    }
    // A year at the start of ordinary prose or a range does not identify a data row.
    let cells = trim(gap.rest());
    let prose = re!(r"[.!?。]$").test(cells) || compares(cells) || !months(cells).is_empty();
    let data = re!(r"(?:^|[\s|])[+△−-]?\d[\d,.]*%?(?:$|[\s|])").test(cells);
    (!prose && data && years(cells).is_empty()).then_some(period)
}

/// How the period of a search hit differs from the period the query asks for.
pub fn different(query: &str, hit: Passage, context: &[Passage]) -> Option<Mismatch> {
    let asked = requested_period(query)?;
    // If years are column labels, their relationship to the leading cell is unresolved.
    let year_columns = re!(r"(?:19|20)\d{2}년?(?:\s*\|\s*|\s+)(?:19|20)\d{2}(?:년|\s|\||$)");
    if context.iter().any(|row| year_columns.test(trim(&nfkc(row.text)))) {
        return None;
    }
    if has_range_mark(hit.text) {
        match range_relation(&asked, hit.text) {
            RangeRelation::Absent => {}
            RangeRelation::Apart(mismatch) => return Some(mismatch),
            // The first date alone cannot establish a mismatch.
            RangeRelation::Unclear | RangeRelation::Overlaps => return None,
        }
    }
    let source = first_period(hit.text)?;
    if asked.same_month(&source) && asked.day.zip(source.day).is_some_and(|(a, b)| a != b) {
        return Some(Mismatch { requested: asked.day_label(), source: source.day_label() });
    }
    let same_month = asked.month.zip(source.month).is_none_or(|(a, b)| a == b);
    if asked.year == source.year && same_month {
        return None;
    }
    if !source.explicit && !is_bare_year(&source, hit, context) {
        return None;
    }
    Some(Mismatch { requested: asked.month_label(), source: source.month_label() })
}

/// A bare 4-digit cell can also be an amount or a count. Require a year header
/// or a neighbouring data row with another plausible adjacent year.
fn is_bare_year(source: &Period, hit: Passage, context: &[Passage]) -> bool {
    let amount = re!(r"^\s*\|?\s*(?:금액|가격|수량|인구|인원|번호|코드|단가|소득|거리)(?:\s|\(|\||$)");
    let year = re!(r"^\s*\|?\s*(?:연도|연월|년도|기준연도|기준년월)(?:\s|\||$)");
    let number = |period: &Period| period.year.parse::<i32>().ok();
    let adjacent = |row: &Passage| {
        let near = row.paragraph.zip(hit.paragraph).is_some_and(|(a, b)| a.abs_diff(b) <= 2);
        let years = || first_period(row.text).and_then(|other| number(&other)).zip(number(source));
        near && years().is_some_and(|(a, b)| a.abs_diff(b) == 1)
    };
    !context.iter().any(|row| amount.test(row.text))
        && context.iter().any(|row| year.test(row.text) || adjacent(row))
}

/// Whether a table row records the requested period. The caller has established
/// that the leading table column is a date or application period. Other dates in
/// the same row never identify this record.
pub fn matches_table_period(asked: &Period, text: &str) -> bool {
    if has_range_mark(text) {
        match range_relation(asked, text) {
            RangeRelation::Absent => {}
            RangeRelation::Overlaps => return true,
            RangeRelation::Unclear | RangeRelation::Apart(_) => return false,
        }
    }
    first_period(text).is_some_and(|cell| {
        asked.year == cell.year
            && (asked.month.is_none() || asked.month == cell.month)
            && (asked.day.is_none() || asked.day == cell.day)
    })
}

/// The date of a cell that holds one full date and nothing else.
pub fn date_cell(text: &str) -> Option<Period> {
    let period = period_at_year(trim(&nfkc(text)), false)?;
    (period.day.is_some() && matches!(period.tail.as_str(), "" | ".")).then_some(period)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(text: &str) -> Passage<'_> {
        Passage { paragraph: Some(1), text }
    }

    /// The mismatch for a data row that starts with `date`.
    fn check(query: &str, date: &str) -> Option<(String, String)> {
        let text = format!("{date}   45.2    197");
        different(query, row(&text), &[]).map(|found| (found.requested, found.source))
    }

    fn pair(requested: &str, source: &str) -> Option<(String, String)> {
        Some((requested.into(), source.into()))
    }

    #[test]
    fn reads_a_timestamp_in_the_printed_calendar() {
        for stamp in [
            "2024-01-31 00:00:00",
            "2024-01-31T23:59:59.999999-09:00",
            "2024-01-31T12:15:30+0900",
            "2024/1/31 9:05",
            "2024. 1. 31.",
            "2024년 1월 31일",
        ] {
            assert_eq!(check("2024년 2월 지수", stamp), pair("2024년 2월", "2024년 1월"), "{stamp}");
        }
        assert_eq!(check("2024년 2월 지수", "2024-02-29 23:59:59-14:00"), None);
    }

    #[test]
    fn ignores_invalid_dates_and_identifiers() {
        for bad in [
            "2023-02-29",
            "2024-04-31",
            "2024-13-01",
            "2024-01/12",
            "2023년 2월 29일",
            "2024-02-01 25:00:00",
            "2024-02-01T12:15:30+14:10",
            "2024-02-01.123",
            "시리얼 2024-02-01T12:15:30",
        ] {
            assert_eq!(check("2022년 1월 지수", bad), None, "{bad}");
        }
        for query in ["2023-02-29 지수", "2024년 13월 지수", "2024-03-01 전월 대비 지수"] {
            assert_eq!(requested_period(query), None, "{query}");
        }
    }

    #[test]
    fn reports_a_range_only_when_it_misses_the_requested_period() {
        let range = "’23.10.01 ~'24.01.31";
        for asked in ["2025년", "2024년 2월", "2023년 9월 30일"] {
            let query = format!("{asked} 요금");
            assert_eq!(check(&query, range), pair(asked, "’23.10.01 ~ '24.01.31"));
        }
        for query in ["2023년 요금", "2024년 1월 31일 요금", "1923년 12월 요금", "2123년 12월 요금"]
        {
            assert_eq!(check(query, range), None, "{query}");
        }
    }

    #[test]
    fn abstains_when_the_century_or_the_order_of_a_range_is_unclear() {
        assert_eq!(check("2000년 1월 요금", "'99.12.15 ~ '00.01.15"), None);
        assert!(check("2001년 2월 요금", "'99.12.15 ~ '00.01.15").is_some());
        for range in [
            "'00.02.29~'00.04.30",
            "'23.01.32 ~ '23.12.31",
            "'23.06.01 ~ '23.05.31",
            "'21.12.31 ~ '24.01.01",
            "'23.01.01 ~ 12.31",
            "'23.01.01 ~ '23.12.31 ~ '24.03.31",
        ] {
            assert_eq!(check("2026년 10월 요금", range), None, "{range}");
        }
    }

    #[test]
    fn tells_days_apart_but_not_when_a_query_names_several() {
        let query = "2025년 8월 6일 저수율은 78.5%였나?";
        assert_eq!(check(query, "2025\t8월 9일"), pair("2025년 8월 6일", "2025년 8월 9일"));
        assert_eq!(check(query, "2025년 8월"), None);
        assert_eq!(requested_period("2025년 8월 6일과 9일의 저수율"), None);
        assert_eq!(requested_period("2025년 8월 6·9일 저수율"), None);
    }

    #[test]
    fn a_bare_year_needs_a_year_header_or_an_adjacent_year() {
        let hit = Passage { paragraph: Some(3), text: "2023   312" };
        let with = |text| different("2024년 지수", hit, &[Passage { paragraph: Some(2), text }]);
        assert!(with("연도   지수").is_some());
        assert!(with("2022   143").is_some());
        assert_eq!(with("2019   143"), None);
        assert_eq!(with("금액   건수"), None);
        assert_eq!(different("2024년 지수", hit, &[]), None);
    }

    #[test]
    fn a_table_row_matches_by_date_or_by_overlapping_range() {
        let asked = requested_period("2024년 1월 요금").unwrap();
        assert!(matches_table_period(&asked, "2024년 1월   45.2"));
        assert!(matches_table_period(&asked, "2023.12.15 ~ 2024.01.15   8,235원"));
        assert!(!matches_table_period(&asked, "2023.12.15 ~ 2023.12.31   8,235원"));
        assert!(!matches_table_period(&asked, "2024년 2월   45.2"));
        // Unlike after a range, a unit other than % hides the only value of a row.
        assert!(!matches_table_period(&asked, "2024년 1월   8,235원"));
    }

    #[test]
    fn reads_a_long_run_of_digits_in_linear_time() {
        let digits = "1".repeat(100_000);
        let asked = requested_period(&format!("2024년 지수 {digits}")).unwrap();
        assert!(matches_table_period(&asked, &format!("2024 {digits}")));
    }

    #[test]
    fn a_date_cell_holds_one_full_date() {
        let date = date_cell(" 2024. 1. 31. ").unwrap();
        assert_eq!((date.month, date.day), (Some(1), Some(31)));
        assert_eq!(date_cell("2024년 1월"), None);
        assert_eq!(date_cell("2024-01-31 접수"), None);
    }

    #[test]
    fn day_numbers_follow_date_utc() {
        assert_eq!(day_number(2024, 3, 1) - day_number(2024, 2, 1), 29);
        assert_eq!(day_number(2100, 3, 1) - day_number(2100, 2, 1), 28);
        assert_eq!(day_number(2024, 13, 0), day_number(2024, 12, 31));
        assert_eq!(day_number(24, 1, 1), day_number(1924, 1, 1));
    }

    #[test]
    fn a_name_can_hold_a_word_of_comparison() {
        for name in ["사이버 안전 예산", "전월세 지원", "사이트 방문", "제작년도 확인", "시작년도 확인"]
        {
            let period = requested_period(&format!("2025년 {name}"));
            assert_eq!(period.map(|period| period.year).as_deref(), Some("2025"), "{name}");
        }
        for query in ["2025년 전월보다", "2025년과 그 사이의 지수", "2025년 지수는 작년보다"]
        {
            assert_eq!(requested_period(query), None, "{query}");
        }
    }
}
