//! Reads dates and compares them part by part.

use super::parse::{Amount, Bound, Figure, Reading, Sign};
use super::units::Unit;
use journal_source::js::{Caps, Re, after, before};
use journal_source::re;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Year,
    Quarter,
    Month,
    Day,
}

use Part::*;

impl Part {
    /// Whether a date can have this number: no month 25.
    pub fn is_possible(self, number: u32) -> bool {
        match self {
            Year => (1900..=2100).contains(&number),
            Quarter => (1..=4).contains(&number),
            Month => (1..=12).contains(&number),
            Day => (1..=31).contains(&number),
        }
    }
}

/// The parts that a text prints. A missing part is no contradiction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Date {
    parts: [Option<u32>; 4],
}

impl Date {
    pub fn year(year: u32) -> Self {
        Self::default().with(Year, year)
    }
    pub fn with(mut self, part: Part, number: u32) -> Self {
        self.parts[part as usize] = Some(number);
        self
    }
    pub fn get(&self, part: Part) -> Option<u32> {
        self.parts[part as usize]
    }
    pub fn key(&self) -> [Option<u32>; 4] {
        self.parts
    }
    /// The first `to` of two dates in one year or two, in days.
    fn days(&self, other: &Self) -> Option<i64> {
        let number = |date: &Self, year: u32| {
            // Days since 1 March of year 0, so that a leap day is the last day of its year.
            let (month, day) = (i64::from(date.get(Month)?), i64::from(date.get(Day)?));
            let year = i64::from(year) - i64::from(month < 3);
            Some(year * 365 + year / 4 - year / 100 + year / 400 + (153 * ((month + 9) % 12) + 2) / 5 + day)
        };
        let year = self.get(Year).or(other.get(Year)).unwrap_or(2001);
        Some(number(other, other.get(Year).unwrap_or(year))? - number(self, year)?)
    }
    /// The months or the minutes from this date to a later one.
    pub fn until(&self, later: &Self, unit: Unit) -> Option<f64> {
        let months = |date: &Self| Some(f64::from(date.get(Year)? * 12 + date.get(Month)?));
        let span = match (unit, months(self), months(later)) {
            (Unit::Minutes, ..) => self.days(later)? as f64 * 1440.0,
            (Unit::Months, Some(from), Some(to)) => to - from,
            (Unit::Months, ..) => 12.0 * (f64::from(later.get(Year)?) - f64::from(self.get(Year)?)),
            _ => return None,
        };
        (span > 0.0).then_some(span)
    }
    /// The same with the last day, month or year in it: whichever is the smallest printed part.
    pub fn with_last(&self, last: &Self, unit: Unit) -> Option<f64> {
        let span = self.until(last, unit).unwrap_or(0.0);
        let day = self.get(Day).zip(last.get(Day));
        let months = self.get(Month).is_some() && last.get(Month).is_some();
        match unit {
            Unit::Minutes => day.map(|_| span + 1440.0),
            // From 1 January to 31 December are 12 months.
            Unit::Months if months => Some(day.map_or(span + 1.0, |(from, to)| {
                let rest = (f64::from(to) + 1.0 - f64::from(from)) / 30.4;
                if (rest.round() - rest).abs() < 0.1 { span + rest.round() } else { span + rest }
            })),
            Unit::Months => Some(span + 12.0),
            _ => None,
        }
    }
    pub fn show(&self) -> String {
        let names = [(Year, "년"), (Quarter, "분기"), (Month, "월"), (Day, "일")];
        let parts = names.iter().filter_map(|(part, name)| Some(format!("{}{name}", self.get(*part)?)));
        parts.collect::<Vec<_>>().join(" ")
    }
}

/// Read a date at `at` and return its end. Each part becomes a figure of its own.
pub(super) fn read(text: &str, at: usize, figures: &mut Vec<Figure>) -> Option<usize> {
    let rest = after(text, at, 40);
    let written = re!(
        r"^(\d{4})\s?(?:학년도|회계연도|년도|년)(?:\s{0,2}(\d{1,2})\s?월(?!급)(?:\s{0,2}(\d{1,2})\s?일(?!간|\s동안))?|\s{0,2}([1-4])(?:/4)?\s?분기)?"
    );
    let printed = re!(
        r"^(\d{4})\s?([.\-/])\s?(\d{1,2})(?:\s?(?:\2|월)\s?(\d{1,2})(?![\d,%]|\s?[명건원개조억만천])일?|월|(?![\d,]|\s?[가-힣%]))"
    );
    let short = re!(r"^'?(\d{2})\.\s?(\d{1,2})\.\s?(\d{1,2})(?!\d)");
    let two_digits = re!(r"^(\d{2})년\s?(\d{1,2})월(?:\s?(\d{1,2})일)?");
    let apostrophe = re!(r"^'(\d{2})(?!\d)(?:년|\.\s?([1-4])Q|\.\s?(\d{1,2})(?!\d))?");
    let month = re!(r"^(\d{1,2})\s?월(?!급)(?:\s{0,2}(\d{1,2})\s?일(?!간|\s동안))?");
    // Tables of statistics write 2/4분기.
    let quarter = re!(r"^([1-4])(?:/4)?\s?(?:분기|Q(?![A-Za-z]))");
    // A day alone can be a number of days.
    let day =
        re!(r"^(\d{1,2})\s?일(?!간|째|차|\s?(?:동안|만에|만의|(?:전|뒤|후)(?![가-힣]))|자리|반|부(?!터))");
    let numeric = re!(
        r"^(\d{1,2})\.\s(\d{1,2})\.(?!\d)|^(\d{1,2})\.\s?(\d{1,2})\.?\s?(?=\([월화수목금토일]\))|^(\d{1,2})\.(\d{1,2})\.\s?(?=~)|^(\d{1,2})/(\d{1,2})(?=\s?\([월화수목금토일]\)|\s\d{1,2}:\d\d)"
    );
    // 3. 5.(목) ~ 7.(토) ends on a day of the same month.
    let last_day = re!(r"^(\d{1,2})(?:\.(?!\s?\d)|(?=\s?\([월화수목금토일]\)))");
    let to = re!(r"^\.?\s?(?:\([월화수목금토일]\)\s?)?~\s?$");
    if figures.last().is_some_and(|last| {
        last.date().is_some_and(|(_, part)| part == Day) && to.test(&text[last.range.end..at])
    }) && let Some(day) = last_day.exec(rest)
        && let Some(number) = day.get(1)?.parse().ok().filter(|day| Day.is_possible(*day))
    {
        let end = at + day.get(1)?.len();
        let readings = vec![Reading::Date(Date::default().with(Day, number), Day)];
        figures.push(Figure { range: at..end, readings });
        return Some(end);
    }
    let forms: [(&Re, &[(Part, usize)]); 9] = [
        (written, &[(Year, 1), (Month, 2), (Day, 3), (Quarter, 4)]),
        (printed, &[(Year, 1), (Month, 3), (Day, 4)]),
        (short, &[(Year, 1), (Month, 2), (Day, 3)]),
        (two_digits, &[(Year, 1), (Month, 2), (Day, 3)]),
        (apostrophe, &[(Year, 1), (Quarter, 2), (Month, 3)]),
        (month, &[(Month, 1), (Day, 2)]),
        (quarter, &[(Quarter, 1)]),
        (day, &[(Day, 1)]),
        (numeric, &[(Month, 1), (Day, 2), (Month, 3), (Day, 4), (Month, 5), (Day, 6), (Month, 7), (Day, 8)]),
    ];
    let (found, parts) = forms.into_iter().find_map(|(form, groups)| {
        form.exec(rest).and_then(|found| Some((parts(&found, groups)?, found.end()))).map(|(p, end)| (end, p))
    })?;
    let date = parts.iter().fold(Date::default(), |date, (part, number, _)| date.with(*part, *number));
    for (i, (part, number, start)) in parts.iter().enumerate() {
        let end = parts.get(i + 1).map_or(found, |next| next.2);
        let words = rest[*start..end].trim_end_matches([' ', '\'']);
        let mut readings = vec![Reading::Date(date, *part)];
        if parts.len() == 1 && *part == Day {
            let value = f64::from(*number) * 1440.0;
            let amount = Amount {
                value,
                unit: Unit::Minutes,
                size: 1440.0,
                step: 1440.0,
                rounded: false,
                bound: Bound::Exact,
                sign: Sign::None,
                text: words.to_owned(),
            };
            readings.push(Reading::Amount(amount));
        }
        figures.push(Figure { range: at + start..at + start + words.len(), readings });
    }
    Some(at + found)
}

/// The parts of a match with their offsets. `None` when one is impossible, such as month 25.
fn parts(found: &Caps, groups: &[(Part, usize)]) -> Option<Vec<(Part, u32, usize)>> {
    let printed =
        groups.iter().filter_map(|(part, group)| Some((*part, found.range(*group)?, found.get(*group)?)));
    let mut read = vec![];
    for (part, range, digits) in printed {
        let number: u32 = digits.parse().ok()?;
        let number = if part == Year && digits.len() == 2 { 2000 + number } else { number };
        if !part.is_possible(number) {
            return None;
        }
        read.push((part, number, range.start));
    }
    Some(read)
}

/// A date takes the year and the month that the dates before it in the line print.
pub(super) fn inherit(text: &str, figures: &mut [Figure]) {
    let mut last: Option<(Date, usize)> = None;
    for figure in figures {
        let start = figure.range.start;
        let own = figure.readings.iter_mut().find_map(|reading| match reading {
            Reading::Date(date, _) => Some(date),
            _ => None,
        });
        let Some(date) = own else { continue };
        if let Some((earlier, end)) = last.filter(|(_, end)| !text[*end..start].contains('\n')) {
            let first = date.parts.iter().position(Option::is_some).unwrap_or(0);
            for part in 0..first {
                // Quarter and month stand side by side.
                if !(part == Quarter as usize && first > part) {
                    date.parts[part] = earlier.parts[part];
                }
            }
            debug_assert!(end <= start);
        }
        last = Some((*date, figure.range.end));
    }
}

/// The dates of a source, with those inside its ranges: 2023~2025년, 1~3월, 1분기, 상반기.
pub(super) fn all(text: &str, figures: &[Figure]) -> Vec<Date> {
    let found: Vec<(Date, Part, &Figure)> =
        figures.iter().filter_map(|figure| figure.date().map(|(date, part)| (*date, part, figure))).collect();
    let mut dates: Vec<Date> = found.iter().map(|(date, ..)| *date).collect();
    for pair in found.windows(2) {
        let [(from, part, left), (to, last, right)] = pair else { continue };
        let range = re!(r"^[\s월]*(?:[~\-]|부터|에서)\s?$").test(&text[left.range.end..right.range.start]);
        if let (true, true, Some(a), Some(b)) =
            (range, part == last && *part != Day, from.get(*part), to.get(*part))
        {
            dates.extend((a..b.min(a + 100)).map(|n| from.with(*part, n)));
            if *part == Month && b % 3 == 0 && b == a + 2 {
                dates.push(Date { parts: [to.get(Year), Some(b / 3), None, None] });
            }
        }
    }
    let of_quarters: Vec<Date> = dates
        .iter()
        .filter_map(|date| Some((date, date.get(Quarter)?)))
        .flat_map(|(date, quarter)| {
            [2, 0].map(|back| Date { parts: [date.get(Year), None, Some(quarter * 3 - back), None] })
        })
        .collect();
    dates.extend(of_quarters);
    for (half, months) in [("상반기", [1, 6]), ("하반기", [7, 12])] {
        if text.contains(half) {
            dates.extend(months.map(|month| Date::default().with(Month, month)));
        }
    }
    dates
}

/// Two dates that follow each other in a source.
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub from: Date,
    pub to: Date,
    /// 3. 5. ~ 3. 14. and 3월부터 5월까지 name both ends.
    pub range: bool,
}

/// The pairs of dates that follow each other.
pub(super) fn spans(text: &str, figures: &[Figure]) -> Vec<Span> {
    let mut whole: Vec<(Date, usize, usize)> = vec![];
    for figure in figures {
        let Some((date, _)) = figure.date() else { continue };
        match whole.last_mut() {
            Some((last, _, end)) if last == date && text[*end..figure.range.start].trim().is_empty() => {
                *end = figure.range.end;
            }
            _ => whole.push((*date, figure.range.start, figure.range.end)),
        }
    }
    let spans = whole.windows(2).map(|pair| {
        let [(from, _, end), (to, start, _)] = pair else { unreachable!("windows of two") };
        let gap = before(&text[*end..*start], start - end, 20);
        let range = gap.len() == start - end && re!(r"^[^\n]*(?:[~\-→]|부터|에서)\s?$").test(gap);
        Span { from: *from, to: *to, range }
    });
    spans.collect()
}

/// Whether the sources hold a part of a date. The source date with the most equal parts decides.
pub(super) fn holds(date: &Date, part: Part, sources: &[Date]) -> bool {
    let same = |source: &Date, part| date.get(part).is_some() && date.get(part) == source.get(part);
    let score = |source: &Date| {
        let equal = [Year, Quarter, Month, Day].iter().filter(|part| same(source, **part)).count();
        (equal, same(source, Month), same(source, Year))
    };
    let best = sources.iter().max_by(|a, b| match score(a).cmp(&score(b)) {
        // Of two equal dates the one without a contradiction decides.
        Ordering::Equal => conflicts(date, b).cmp(&conflicts(date, a)),
        order => order,
    });
    best.is_some_and(|best| match best.get(part) {
        Some(_) => same(best, part),
        None => sources.iter().any(|source| same(source, part)),
    })
}

fn conflicts(a: &Date, b: &Date) -> usize {
    a.parts.iter().zip(b.parts).filter(|(a, b)| a.is_some() && b.is_some() && *a != b).count()
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use super::*;

    fn dates(text: &str) -> Vec<String> {
        let mut figures = vec![];
        let text = parse::fold(text);
        for (at, _) in text.char_indices().filter(|(_, c)| c.is_ascii_digit() || *c == '\'') {
            let inside = text[..at].ends_with(|c: char| c.is_ascii_digit());
            if !inside && figures.last().is_none_or(|last: &Figure| last.range.end <= at) {
                read(&text, at, &mut figures);
            }
        }
        inherit(&text, &mut figures);
        figures.iter().filter_map(|figure| Some(figure.date()?.0.show())).collect()
    }

    #[test]
    fn every_way_to_write_a_date() {
        for text in ["2026년 3월 5일", "2026. 3. 5.", "2026.03.05", "2026-3-5", "’26. 3. 5.", "2026.3월 5일"]
        {
            assert_eq!(dates(text), ["2026년 3월 5일"; 3], "{text}");
        }
        assert_eq!(dates("2026. 3. 5.(목) ~ 4. 2.")[3..], ["2026년 4월 2일"; 2]);
        assert_eq!(dates("3. 5.(목)"), ["3월 5일"; 2]);
        assert_eq!(dates("2026년 1분기"), ["2026년 1분기"; 2]);
        assert_eq!(dates("’24년"), ["2024년"]);
        for text in ["5일간", "2026명", "13월", "3.5.", "2026. 3개", "3월급"] {
            assert_eq!(dates(text), [""; 0], "{text}");
        }
    }

    #[test]
    fn time_between_two_dates() {
        let date = |year, month, day| Date { parts: [Some(year), None, month, day] };
        let days = |a: Date, b| a.until(&b, Unit::Minutes).map(|n| n / 1440.0);
        assert_eq!(days(date(2024, Some(2), Some(28)), date(2024, Some(3), Some(1))), Some(2.0));
        assert_eq!(date(2024, Some(10), None).until(&date(2026, Some(3), None), Unit::Months), Some(17.0));
        assert_eq!(date(2019, None, None).until(&date(2026, None, None), Unit::Months), Some(84.0));
        assert_eq!(date(2026, None, None).until(&date(2019, None, None), Unit::Months), None);
    }

    #[test]
    fn a_missing_part_is_no_contradiction() {
        let date = Date::year(2026).with(Month, 3).with(Day, 5);
        let without_year = Date::default().with(Month, 3).with(Day, 5);
        assert!(holds(&without_year, Day, &[date]));
        assert!(!holds(&date, Year, &[without_year]));
        assert!(holds(&date, Year, &[without_year, Date::year(2026)]));
        // The day of one date and the month of another are no date.
        let others =
            [Date::default().with(Month, 3).with(Day, 1), Date::default().with(Month, 4).with(Day, 5)];
        assert!(holds(&date, Month, &others) && !holds(&date, Day, &others));
    }
}
