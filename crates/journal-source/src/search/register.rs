//! Registers with one dated row for each event.

use super::answer::{ChangePassage, ChangeRows, DatedRow, Passage};
use crate::columns::HeadedCell;
use crate::js::{self, Re, is_space, length, nfkc, trim};
use crate::period::{Period, date_cell, requested_period};
use crate::re;
use crate::source::{Row, lines};
use std::cmp::Ordering;

const NUMBER: &str = r"[+−-]?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?";
const UNIT: &str = r"(?:(?:%|퍼센트)\s*(?:포인트|p)?|(?:[백천만억조]+\s*)?(?:가구|달러|유로|엔|원|명|건|개|대|회|톤|kg|km|mm|점|도))";

/// What a register says about a question.
pub(super) struct Dated<'t> {
    pub(super) passages: Vec<Passage<'t>>,
    pub(super) gap: Option<String>,
    pub(super) notice: Option<String>,
}

impl Dated<'_> {
    fn gap(message: impl Into<String>) -> Self {
        Self { passages: vec![], gap: Some(message.into()), notice: None }
    }
}

pub(super) fn dated_rows<'t>(text: &'t str, question: &str) -> Option<Dated<'t>> {
    let asked = Asked::read(question)?;
    let register = Register::read(text)?;
    if register.lines.len() < (if asked.before_change { 2 } else { 3 }) {
        return None;
    }
    let column = register.column(&asked)?;
    let measure = &register.measures[column];
    let figure = asked.figure(measure.unit.as_deref())?;
    if asked.before_change
        && (asked.day().is_none()
            || figure.value.is_some()
            || register.measures.len() != 1
            || !re!(r"^변경일(?:자)?$").test(&register.key()))
    {
        return Some(Dated::gap(
            "변경 전 수치를 확인하려면 해당 날짜와 앞선 변경을 기록한 같은 지표의 변경 이력이 필요합니다.",
        ));
    }
    let events = register.events()?;
    let is_asked = |event: &Event| {
        asked.covers(&event.date) && figure.value.as_ref().is_none_or(|value| *value == event.values[column])
    };
    if asked.before_change {
        let changes: Vec<usize> = (0..events.len()).filter(|i| is_asked(&events[*i])).collect();
        return Some(prior_change(&register, &events, js::only(changes)));
    }
    let found: Vec<&Event> = events.iter().filter(|event| is_asked(event)).collect();
    if found.is_empty() {
        return register.absent(&asked, &figure);
    }
    let mut notices = vec![];
    if measure.unit.is_none() && (figure.is_stated || !asked.asks_date) {
        notices.push(format!("‘{}’ 열에 단위가 없습니다. 원표에서 수치의 단위를 확인하세요.", measure.name));
    }
    if found.len() > 3 {
        notices.push(format!("조건이 맞는 날짜 행 {}개 중 처음 3개를 표시합니다.", found.len()));
    }
    let row = |event: &&Event<'t>| {
        let row = register.row(event, column);
        // A question about a value is answered by the date, and the reverse.
        let matched = figure.value.as_ref().map_or(row.matched, |_| vec![row.dated_cell.value.clone()]);
        Passage::Dated(DatedRow { matched, ..row })
    };
    Some(Dated {
        passages: found.iter().take(3).map(row).collect(),
        gap: None,
        notice: (!notices.is_empty()).then(|| notices.join(" ")),
    })
}

/// A question about the value on a date or the date of a value.
struct Asked {
    query: String,
    /// The query without the words for "before the change".
    lookup: String,
    before_change: bool,
    period: Option<Period>,
    asks_date: bool,
}

/// The figure that a question states.
struct Figure {
    /// The value whose date is asked for.
    value: Option<String>,
    is_stated: bool,
}

impl Asked {
    fn read(question: &str) -> Option<Self> {
        let before_change = re!(
            r"(?:(?:변경|인상|인하|조정|개정|시행|상승|하락|결정|발표)(?:되기|하기|[이가]\s*(?:있기|이뤄지기|이루어지기))?|(?:올리|내리|바꾸|바뀌|오르|내려가)기)\s*(?:바로\s*)?(?:직전|이전|전)(?:에는|의|에|은|과|후)?(?!\p{L})"
        );
        let earlier_time = re!(r"(?<!\p{L})(?:전날|전일|직전|전)(?:에는|의|에|은|과|후)?(?!\p{L})");
        let comparison = re!(
            r"대비|이상|이하|초과|미만|이전|이후|부터|까지|무렵|평균|최[고저]|보다|증감|등락|상승|하락|인상폭|인하폭"
        );
        let query = nfkc(question);
        let change = before_change.exec(&query);
        let lookup = match &change {
            Some(change) => trim(&query.replacen(change.all(), " ", 1)).to_owned(),
            None => query.clone(),
        };
        let asked = Self {
            before_change: change.is_some(),
            period: requested_period(&lookup),
            asks_date: re!(r"날짜|언제|며칠|몇\s*월|몇\s*일|어느\s*날").test(&query),
            lookup,
            query,
        };
        let is_dated = asked.month().is_some() || asked.asks_date;
        (is_dated && !earlier_time.test(&asked.lookup) && !comparison.test(&asked.lookup)).then_some(asked)
    }

    fn month(&self) -> Option<u32> {
        self.period.as_ref()?.month
    }

    fn day(&self) -> Option<u32> {
        self.period.as_ref()?.day
    }

    fn covers(&self, date: &Period) -> bool {
        self.period.as_ref().is_none_or(|asked| {
            date.year == asked.year
                && (asked.month.is_none() || date.month == asked.month)
                && (asked.day.is_none() || date.day == asked.day)
        })
    }

    /// `None` when the question asks for more than one value or date.
    fn figure(&self, unit: Option<&str>) -> Option<Figure> {
        let quantity = re!(
            format!(r"(?<![\d.,])({NUMBER})\s*({UNIT})(?=$|[\s.,?!]|으로|로|인|이|였|은|는|을|를|에|가)"),
            "giu"
        );
        let number = re!(format!(r"(?<![\d.,])({NUMBER})(?![\d.,])"), "gu");
        let then_date = re!(
            r"^\s*(?:(?:으로|로)\s*(?:바뀐|변경된|정한|결정된|관측된|측정된|발표된)|(?:이었|였)던|인|(?:이|가)\s*된|(?:을|를)\s*기록한|에\s*해당하는)?\s*(?:날짜|날(?:[은이가을에?]|\s|$)|일자|시점|때|며칠|언제)"
        );
        let mut stated = quantity.match_all(&self.query);
        let has_quantity = !stated.is_empty();
        if unit.is_some() && stated.iter().any(|found| found.get(2).map(clean_unit).as_deref() != unit) {
            return None;
        }
        // With no declared unit, a question can explicitly ask for the raw figure
        // as printed. Only the number immediately tied to the requested date counts.
        if unit.is_none() && !has_quantity {
            stated = number.match_all(&self.query);
            stated.retain(|found| then_date.test(found.rest()));
        }
        let is_stated = !stated.is_empty();
        let only = js::only(&stated).filter(|found| then_date.test(found.rest()));
        let value = only.and_then(|found| found.get(1)).map(decimal);
        let is_clear = match value {
            Some(_) => !self.limits_period(),
            None => self.month().is_some() && !(self.asks_date && has_quantity),
        };
        is_clear.then_some(Figure { value, is_stated })
    }

    /// Whether words other than a complete date limit the time asked about.
    fn limits_period(&self) -> bool {
        (self.period.is_none() && re!(r"(?:19|20)\d{2}|\d+\s*(?:년|월|일)").test(&self.query))
            || re!(r"전년|지난|올해|작년|내년|최근|직전|이듬해|다음|최초|처음|마지막|가장|기간|동안|아니|아닌|아닐|않|제외|주말|평일|분기|반기|연휴|봄철|여름|가을|겨울")
                .test(&self.query)
    }
}

/// A pasted table whose first column is a date.
struct Register<'t> {
    lines: Vec<&'t str>,
    delimiter: &'static Re,
    date_heading: &'t str,
    measures: Vec<Measure<'t>>,
}

struct Measure<'t> {
    heading: &'t str,
    name: String,
    unit: Option<String>,
}

struct Event<'t> {
    /// Its line, counted from the header.
    line: usize,
    date: Period,
    cells: Vec<&'t str>,
    /// How many cells print the date.
    date_cells: usize,
    /// By measure.
    values: Vec<String>,
}

impl<'t> Register<'t> {
    fn read(text: &'t str) -> Option<Self> {
        if text.contains('\u{c}') {
            return None;
        }
        let mut lines = lines(text);
        let is_printed = |line: &&str| !trim(line).is_empty();
        lines.truncate(lines.iter().rposition(is_printed)? + 1);
        lines.drain(..lines.iter().position(is_printed)?);
        let delimiter = if lines[0].contains(['|', '｜']) {
            re!(r"[|｜]")
        } else if lines[0].contains('\t') {
            re!(r"\t")
        } else {
            re!(r"[ \u3000]{2,}")
        };
        let mut register = Self { delimiter, date_heading: "", measures: vec![], lines };
        let header = register.cells(register.lines[0]);
        let (date, headings) = header.split_first()?;
        register.date_heading = date;
        register.measures = headings.iter().map(|heading| Measure::read(heading)).collect::<Option<_>>()?;
        let date_key = re!(
            r"^(?:날짜|일자|date|(?:변경|발표|관측|측정|조사|기준|고시|공시|거래|결정|시행)일(?:자)?)$",
            "iu"
        );
        (!headings.is_empty() && date_key.test(&register.key())).then_some(register)
    }

    fn cells(&self, line: &'t str) -> Vec<&'t str> {
        let line = trim(line);
        let line = line.strip_prefix(['|', '｜']).unwrap_or(line);
        let line = line.strip_suffix(['|', '｜']).unwrap_or(line);
        self.delimiter.split(line).into_iter().map(trim).collect()
    }

    /// The heading of the dates without spaces.
    fn key(&self) -> String {
        self.date_heading.replace(is_space, "")
    }

    /// The one measure that the question names.
    fn column(&self, asked: &Asked) -> Option<usize> {
        // For a question asking which day an event occurred in a given month,
        // a short name can locate the date in a single-series register. A
        // shortened name never establishes an absent row or a value lookup.
        let allows_short_name = self.measures.len() == 1
            && asked.month().is_some()
            && asked.day().is_none()
            && re!(r"(?:바꾼|변경한|발표한|관측한|측정한)\s*날").test(&asked.query)
            && !re!(r"지역|수도권|한정|가운데|에서").test(&asked.query);
        let particle = re!(r"(?:인가|으로|에서|[이가은는을를에의])$");
        let words = re!(r"[가-힣A-Za-z]+").match_all(&asked.query);
        let words: Vec<String> = words
            .iter()
            .flat_map(|word| [word.all().to_owned(), particle.remove_first(word.all())])
            .collect();
        let has_short_name = |name: &str| {
            !name.contains(' ') && words.iter().any(|word| length(word) >= 2 && name.ends_with(word.as_str()))
        };
        let is_named = |measure: &Measure| {
            names_measure(&asked.lookup, &measure.name)
                || (allows_short_name && has_short_name(&measure.name))
        };
        js::only((0..self.measures.len()).filter(|column| is_named(&self.measures[*column])))
    }

    /// `None` when a row does not fit the header.
    fn events(&self) -> Option<Vec<Event<'t>>> {
        let events: Vec<_> = (1..self.lines.len()).map(|line| self.event(line)).collect::<Option<_>>()?;
        let same_layout = events.windows(2).all(|pair| pair[0].date_cells == pair[1].date_cells);
        same_layout.then_some(events)
    }

    fn event(&self, line: usize) -> Option<Event<'t>> {
        let number_cell = re!(format!(r"^({NUMBER})\s*({UNIT})?$"), "iu");
        let cells = self.cells(self.lines[line]);
        let row: Vec<String> = cells.iter().map(|cell| nfkc(cell)).collect();
        // Some HTML tables span a date heading across two cells. Only join an
        // explicit year and month-day pair consistently printed on every row.
        let is_split = row.len() == self.measures.len() + 2
            && re!(r"^(?:19|20)\d{2}$").test(&row[0])
            && re!(r"^\d{1,2}월\s*\d{1,2}일$").test(&row[1]);
        let date_cells = if is_split { 2 } else { 1 };
        let date =
            if is_split { date_cell(&format!("{}년 {}", row[0], row[1])) } else { date_cell(&row[0]) };
        if row.len() != date_cells + self.measures.len() {
            return None;
        }
        let value = |(cell, measure): (&String, &Measure)| {
            let cell = number_cell.exec(cell)?;
            let unit = cell.get(2).map(clean_unit);
            if unit.is_some() && unit != measure.unit { None } else { cell.get(1).map(decimal) }
        };
        let values = row[date_cells..].iter().zip(&self.measures).map(value).collect::<Option<_>>()?;
        Some(Event { line, date: date?, cells, date_cells, values })
    }

    /// The row that prints the value of an event.
    fn row(&self, event: &Event<'t>, column: usize) -> DatedRow<'t> {
        let dates = &event.cells[..event.date_cells];
        let cell = event.date_cells + column;
        DatedRow {
            row: Row { paragraph: event.line + 1, text: self.lines[event.line] },
            matched: dates.iter().map(|date| (*date).to_owned()).collect(),
            dated_cell: HeadedCell {
                heading: self.measures[column].heading.to_owned(),
                column: cell + 1,
                value: event.cells[cell].to_owned(),
            },
            dated_row_label: dates.join(" "),
            context: [Row { paragraph: 1, text: self.lines[0] }],
        }
    }

    /// The answer to a question that no row fits.
    fn absent(&self, asked: &Asked, figure: &Figure) -> Option<Dated<'t>> {
        if figure.value.is_some() {
            return Some(Dated::gap(
                "붙여 넣은 표에서 질문의 기간과 수치가 함께 맞는 날짜 행을 찾지 못했습니다. 원표의 단위와 전체 기간을 확인하세요.",
            ));
        }
        // A change-date register cannot tell us the effective value on every
        // intervening day. Only signal an absent row when the event itself was asked.
        let key = self.key();
        let event = re!(r"^(변경|발표|관측|측정|조사|고시|공시|거래|결정)일").exec(&key)?;
        (asked.day().is_some()
            && asked.query.contains(event.get(1)?)
            && !re!(r"당시|유효|적용|효력|이래|유지|전후|현재|당일까지").test(&asked.query))
        .then(|| {
            Dated::gap(format!(
                "붙여 넣은 표의 ‘{}’ 열에 질문의 날짜가 없습니다. 원표에서 그 날짜의 행을 확인하세요.",
                self.date_heading
            ))
        })
    }
}

impl<'t> Measure<'t> {
    fn read(heading: &'t str) -> Option<Self> {
        let measure =
            re!(format!(r"^([가-힣A-Za-z][가-힣A-Za-z0-9 ]*?)(?:(?<!\s)\s*\(\s*({UNIT})\s*\))?$"), "iu");
        let text = nfkc(heading);
        let found = measure.exec(&text)?;
        Some(Self { heading, name: trim(found.get(1)?).to_owned(), unit: found.get(2).map(clean_unit) })
    }
}

/// The change before the one asked about.
fn prior_change<'t>(register: &Register<'t>, events: &[Event<'t>], asked: Option<usize>) -> Dated<'t> {
    const CHECK: &str = "질문에 적힌 변경일과 그보다 앞선 변경일을 원표에서 함께 확인하세요.";
    let Some(asked) = asked else {
        return Dated::gap(CHECK);
    };
    let order = |pair: &[Event]| compare_dates(&pair[0].date, &pair[1].date);
    let mut orders = events.windows(2).map(order);
    let direction = orders.next();
    if direction == Some(Ordering::Equal) || orders.any(|other| Some(other) != direction) {
        return Dated::gap(format!("날짜가 중복되거나 행 순서가 일정하지 않습니다. {CHECK}"));
    }
    let before = if direction == Some(Ordering::Less) { asked.checked_sub(1) } else { asked.checked_add(1) };
    let Some(before) = before.and_then(|before| events.get(before)) else {
        return Dated::gap(format!("발췌한 표에 이 변경일보다 앞선 행이 없습니다. {CHECK}"));
    };
    let (previous, current) = (register.row(before, 0), register.row(&events[asked], 0));
    let measure = &register.measures[0];
    let unit = if measure.unit.is_some() {
        String::new()
    } else {
        format!(" ‘{}’ 열에 단위가 없습니다. 원표에서 단위를 확인하세요.", measure.name)
    };
    let notice = format!(
        "붙여 넣은 변경 이력에서 두 날짜를 찾았습니다. 사이에 생략된 변경이 있는지 원표에서 확인하세요.{unit}"
    );
    let passage = ChangePassage {
        row: previous.row,
        matched: previous.matched.clone(),
        context: (previous.context[0], current.clone()),
        change_rows: ChangeRows { previous, current },
    };
    Dated { passages: vec![Passage::Change(passage)], gap: None, notice: Some(notice) }
}

fn compare_dates(a: &Period, b: &Period) -> Ordering {
    a.year.cmp(&b.year).then(a.month.cmp(&b.month)).then(a.day.cmp(&b.day))
}

fn clean_unit(unit: &str) -> String {
    unit.replace(is_space, "").to_lowercase().replacen("퍼센트", "%", 1).replacen("포인트", "p", 1)
}

/// The number without its optional sign, separators and zeros.
pub(super) fn decimal(number: &str) -> String {
    let text = number.replace(',', "").replacen('−', "-", 1);
    let text = text.strip_prefix('+').unwrap_or(&text);
    let text = re!(r"^(-?)0+(?=\d)").replace_first(text, |m| m.get(1).unwrap_or_default().into());
    let text = re!(r"(\.\d*?)0+$").replace_first(&text, |m| m.get(1).unwrap_or_default().into());
    let text = text.strip_suffix('.').unwrap_or(&text);
    if text == "-0" { "0".into() } else { text.into() }
}

/// Whether the query asks about the measure without limiting it to a group.
fn names_measure(query: &str, name: &str) -> bool {
    // The heading grammar permits only letters, digits and spaces.
    let name = re!(r"\s+").split(name).join(r"\s*");
    let particle = "(?:에서는|에서|으로|[이가은는을를에의])?";
    let mention = Re::new(&format!(r"(?<![\p{{L}}\d]){name}{particle}(?![\p{{L}}\d])"), "iu");
    let Some(mention) = mention.exec(query) else {
        return false;
    };
    let before = query[..mention.start()].trim_end_matches(is_space);
    let is_neutral = re!(
        r"^(?:원표에서|표에서|자료에서|원고에|통계에서|표의|원표의|이|해당|정한|변경된|기록한|관측한|공시된|발표된|측정한|그날)$"
    );
    if let Some(modifier) = re!(r"[가-힣A-Za-z]+$").exec(before)
        && !re!(r"\d+\s*(?:년|월|일)(?:의|에|에는)?$").test(before)
        && !is_neutral.test(modifier.all())
    {
        return false;
    }
    let rest = format!("{} {}", &query[..mention.start()], mention.rest());
    !re!(r"수도권|지역별|성별|연령별|도시별|가운데|한정|대상자|중에서").test(&rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRICES: &str = "변경일 | 요금(원)\n2021.3.2 | 1,200\n2022.7.1 | 1,300\n2024.2.5 | 1,500";

    /// The paragraphs found, or the gap.
    fn answer(document: &str, question: &str) -> Option<Result<Vec<usize>, String>> {
        let dated = dated_rows(document, question)?;
        let paragraph = |passage: &Passage| match passage {
            Passage::Dated(row) => row.row.paragraph,
            Passage::Change(change) => change.row.paragraph,
            other => panic!("{other:?}"),
        };
        Some(dated.gap.map_or_else(|| Ok(dated.passages.iter().map(paragraph).collect()), Err))
    }

    #[test]
    fn a_date_selects_its_value_and_a_value_its_date() {
        assert_eq!(answer(PRICES, "2022년 7월 1일 요금은 얼마인가?"), Some(Ok(vec![3])));
        let dated = dated_rows(PRICES, "요금이 1300원으로 바뀐 날짜는?").unwrap();
        let [Passage::Dated(row)] = dated.passages.as_slice() else { panic!("{dated:?}", dated = dated.gap) };
        assert_eq!(
            (row.matched.as_slice(), row.dated_row_label.as_str()),
            (&["1,300".to_owned()][..], "2022.7.1")
        );
        assert_eq!((row.dated_cell.heading.as_str(), row.dated_cell.column), ("요금(원)", 2));
    }

    #[test]
    fn another_measure_unit_or_comparison_is_left_to_the_finder() {
        for question in [
            "2022년 7월 1일 이용자는 몇 명인가?",
            "요금이 1300명으로 바뀐 날짜는?",
            "2022년 7월 이후 요금은 얼마인가?",
            "2022년 7월 1일 서울 요금은 얼마인가?",
            "요금은 얼마인가?",
        ] {
            assert_eq!(answer(PRICES, question), None, "{question}");
        }
    }

    #[test]
    fn a_missing_date_is_a_gap_only_for_the_event() {
        assert!(matches!(answer(PRICES, "2023년 1월 1일 변경된 요금은 얼마인가?"), Some(Err(_))));
        assert_eq!(answer(PRICES, "2023년 1월 1일 요금은 얼마인가?"), None);
        assert!(matches!(answer(PRICES, "요금이 1,400원인 날짜는?"), Some(Err(_))));
    }

    #[test]
    fn the_value_before_a_change_comes_from_the_earlier_row() {
        let question = "2022년 7월 1일 변경 전 요금은 얼마인가?";
        assert_eq!(answer(PRICES, question), Some(Ok(vec![2])));
        let reversed = "변경일 | 요금(원)\n2024.2.5 | 1,500\n2022.7.1 | 1,300\n2021.3.2 | 1,200";
        assert_eq!(answer(reversed, question), Some(Ok(vec![4])));
        assert!(matches!(answer(PRICES, "2021년 3월 2일 변경 전 요금은 얼마인가?"), Some(Err(_))));
        let shuffled = "변경일 | 요금(원)\n2021.3.2 | 1,200\n2024.2.5 | 1,500\n2022.7.1 | 1,300";
        assert!(matches!(answer(shuffled, question), Some(Err(_))));
    }

    #[test]
    fn a_table_with_an_odd_row_is_not_a_register() {
        let question = "2022년 7월 1일 요금은 얼마인가?";
        for odd in ["합계 | 1,400", "2023.1.1 | 1,400 | 2", "2023.1.1 | 1,400명", "2023.1.1 | 미정"] {
            assert_eq!(answer(&format!("{PRICES}\n{odd}"), question), None, "{odd}");
        }
    }

    #[test]
    fn a_date_may_span_two_cells() {
        let split = "일자 | 기온\n2024 | 1월 2일 | 3.10\n2024 | 1월 3일 | −4.0\n2024 | 1월 4일 | 0";
        let dated = dated_rows(split, "2024년 1월 3일 기온은 얼마인가?").unwrap();
        let [Passage::Dated(row)] = dated.passages.as_slice() else { panic!() };
        assert_eq!((row.dated_row_label.as_str(), row.dated_cell.column), ("2024 1월 3일", 3));
        assert!(dated.notice.unwrap().contains("단위가 없습니다"));
    }

    #[test]
    fn equal_numbers_share_one_decimal() {
        for (number, expected) in [
            ("1,200", "1200"),
            ("+3.10", "3.1"),
            ("−04.00", "-4"),
            ("-0", "0"),
            ("100", "100"),
            ("0.50", "0.5"),
        ] {
            assert_eq!(decimal(number), expected);
        }
    }
}
