//! Rows for two years of the overview of the labour force.

use super::{Subject, compact_labour, has_unknown_terms};
use crate::finder::{SourceRow, source_rows};
use crate::js::{nfkc, trim};
use crate::re;
use crate::search::answer::{Answer, Gap, LabourYears, LabourYearsPassage, Passage};
use crate::source::Row;

pub(in crate::search) fn annual_rows<'t>(
    text: &'t str,
    question: &str,
    separate: bool,
) -> Option<Answer<'t>> {
    let query = compact_labour(question);
    let baseline = re!(r"((?:19|20)\d{2})년(?:도)?(?:보다|대비|에비해)").exec(&query)?;
    if !query.contains("고용률") || !re!(r"전체\s*경제활동인구\s*총괄").test(text) {
        return None;
    }
    let period = re!(r"((?:19|20)\d{2})년(?:도)?(?:의)?(연간|한해(?:동안)?)").exec(&query);
    let year = |text: Option<&str>| text.and_then(|digits| digits.parse::<i32>().ok()).unwrap_or(0);
    let previous = year(baseline.get(1));
    let current = period.as_ref().map_or(0, |period| year(period.get(1)));
    let rest = period.map(|period| query.replacen(period.all(), "", 1).replacen(baseline.all(), "", 1));
    let subject = rest.as_ref().and_then(|rest| Subject::read(rest)).filter(|subject| {
        !separate
            && current == previous + 1
            && !subject.youth
            && subject.metric == "고용률"
            && !re!(r"전월|전년").test(subject.rest)
            && !has_unknown_terms(subject.rest)
    });
    let asked = Years { previous, current, age: subject.and_then(|subject| subject.age) };
    let mut answer = Answer::new(vec![]);
    if let Some(passage) = asked.find(text, false)? {
        answer.passages.push(Passage::LabourYears(passage));
        answer.gap = Gap::None;
        answer.notice = Some("두 해의 연간 행과 고용률 분모 각주를 찾았습니다. 고용률 열에서 두 표시값의 차이(%p)와 상대 변화율(%)을 구별하세요.".into());
    } else {
        answer.gap = Gap::Found("같은 대상의 연간 두 행과 고용률 분모 각주를 한 표에서 특정하지 못했습니다. 원표의 기간·대상·열을 확인하세요.".into());
    }
    Some(answer)
}

/// Two years of the employment rate of one population.
pub(super) struct Years<'q> {
    pub(super) previous: i32,
    pub(super) current: i32,
    /// `None` when the question does not name one population.
    pub(super) age: Option<&'q str>,
}

impl Years<'_> {
    /// The rows if the text has one overview and it covers both years. The
    /// outer `None` is for a text without an overview.
    pub(super) fn find<'t>(
        &self,
        text: &'t str,
        only_at_page_start: bool,
    ) -> Option<Option<LabourYearsPassage<'t>>> {
        let caption = re!(r"^(?:\d+[.)]|표\d+)?전체경제활동인구총괄$");
        let mut table: Option<Overview> = None;
        let mut captions = 0;
        let mut found = None;
        let mut last_page = None;
        for SourceRow { row, page, .. } in source_rows(text) {
            let starts_page = last_page.replace(page) != Some(page);
            if starts_page {
                table = None;
            }
            let line = compact_labour(row.text);
            if caption.test(&line) {
                captions += 1;
                table = (!only_at_page_start || starts_page).then(|| Overview::new(row));
                continue;
            }
            let (Some(age), Some(mut open)) = (self.age, table.take()) else {
                continue;
            };
            match open.add(row, &line, age) {
                Line::Part => table = Some(open),
                Line::Other => {}
                Line::Below => found = open.passage(self, age, row, &line).or(found),
            }
        }
        (captions > 0).then(|| found.filter(|_| captions == 1))
    }
}

/// The overview up to the last annual or monthly row read.
struct Overview<'t> {
    header: Vec<Row<'t>>,
    years: Vec<(i32, Row<'t>)>,
    /// The number of cells in each annual row, 0 before the first.
    width: usize,
    /// Whether quarters or months have followed the years.
    subannual: bool,
}

/// What a line is to an open overview.
enum Line {
    Part,
    /// Something that cannot follow.
    Other,
    /// The first line below its rows.
    Below,
}

impl<'t> Overview<'t> {
    fn new(caption: Row<'t>) -> Self {
        Self { header: vec![caption], years: vec![], width: 0, subannual: false }
    }

    /// `line` is the row without spaces.
    fn add(&mut self, row: Row<'t>, line: &str, age: &str) -> Line {
        let text = nfkc(row.text);
        let cells = re!(r"\s+").split(trim(&text));
        if re!(r"^(?:19|20)\d{2}년?$").test(cells[0]) {
            let year = cells[0].trim_end_matches('년').parse().unwrap_or(0);
            let number = re!(r"^(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?$");
            let fits = !self.subannual
                && self.years.iter().all(|(printed, _)| *printed != year)
                && cells.len() >= 4
                && (self.width == 0 || self.width == cells.len())
                && cells[1..].iter().all(|cell| number.test(cell));
            if !fits {
                return Line::Other;
            }
            self.width = cells.len();
            self.years.push((year, row));
            return Line::Part;
        }
        if self.width == 0 {
            // Only printed column headings and unit markers may precede the year
            // block. Other captions or a demographic restriction invalidate it.
            let heading = re!(
                r"경제활동|비경제|활동인구|인구|취업자|실업자|참가율|고용률|실업률|구분|연도|단위|천명|명|[%,:()\d]"
            );
            let is_heading = heading.remove_all(&line.replacen(&format!("{age}인구"), "", 1)).is_empty();
            if self.header.len() > 10 || !is_heading {
                return Line::Other;
            }
            self.header.push(row);
            return Line::Part;
        }
        // A quarterly/monthly row, including a continuation like “2/4” or
        // “12”, is never added to the year lookup.
        if re!(r"^(?:(?:19|20)\d{2}[.]\s*)?\d{1,2}(?:\/4)?\s+\d").test(trim(row.text)) {
            self.subannual = true;
            return Line::Part;
        }
        Line::Below
    }

    /// The rows of both years if the note below defines the rate asked for.
    fn passage(&self, asked: &Years, age: &str, note: Row<'t>, line: &str) -> Option<LabourYearsPassage<'t>> {
        let definition =
            re!(r"^(?:주(?:석)?[:：]?)?(\d+)[)]취업자(?:수)?\/([^/]+)인구[×x*]100[.]?$", "iu").exec(line)?;
        let header: String = self.header[1..].iter().map(|row| compact_labour(row.text)).collect();
        let is_defined = definition.get(2) == Some(age)
            && header.contains(&format!("{age}인구"))
            && header.contains(&format!("고용률{})", definition.get(1)?));
        // Check the number of numeric fields without assigning a value to a
        // position. The overview counts population and employment, optionally
        // the labour force, unemployed and inactive, followed by percentage columns.
        let percentages = re!(r"\(%\)").match_all(&header).len();
        let width = 3
            + percentages
            + usize::from(header.replacen("비경제활동인구", "", 1).contains("경제활동인구"))
            + usize::from(header.contains("비경제"))
            + usize::from(header.contains("실업자"));
        let row = |year| self.years.iter().find(|(printed, _)| *printed == year).map(|(_, row)| *row);
        let (earlier, later) = (row(asked.previous)?, row(asked.current)?);
        (is_defined
            && percentages > 0
            && header.contains("취업자")
            && self.width == width
            && later.paragraph.abs_diff(earlier.paragraph) == 1)
            .then(|| LabourYearsPassage {
                row: later,
                matched: vec![asked.current.to_string()],
                context: self.header.iter().copied().chain([earlier, note]).collect(),
                labour_year_rows: LabourYears {
                    previous: asked.previous,
                    current: asked.current,
                    measure: "고용률".into(),
                },
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OVERVIEW: &str = "1. 전체 경제활동인구 총괄\n(단위: 천명)\n15세이상인구 취업자 고용률1)\n(%)\n2023 45,407 28,416 62.6\n2024 45,573 28,576 62.7\n2024. 1/4 45,500 28,100 61.8\n주: 1) 취업자/15세이상인구×100";
    const QUESTION: &str = "2024년 연간 15세 이상 고용률은 2023년보다 올랐다";

    fn context(text: &str, question: &str) -> Option<Vec<usize>> {
        let answer = annual_rows(text, question, false)?;
        Some(match answer.passages.as_slice() {
            [Passage::LabourYears(rows)] => rows.context.iter().map(|row| row.paragraph).collect(),
            _ => vec![],
        })
    }

    #[test]
    fn two_adjacent_years_come_with_their_definition() {
        assert_eq!(context(OVERVIEW, QUESTION), Some(vec![1, 2, 3, 4, 5, 8]));
        assert_eq!(context(OVERVIEW, &QUESTION.replace("15세", "20세")), Some(vec![]));
        assert_eq!(context(OVERVIEW, &QUESTION.replace("2023", "2022")), Some(vec![]));
        assert_eq!(context(OVERVIEW, "2024년 연간 고용률은 얼마인가?"), None);
        assert_eq!(context("고용률", QUESTION), None);
    }

    #[test]
    fn an_overview_printed_twice_or_with_other_rows_is_not_read() {
        assert_eq!(context(&format!("{OVERVIEW}\n{OVERVIEW}"), QUESTION), Some(vec![]));
        let restricted = OVERVIEW.replace("(단위: 천명)", "여성 (단위: 천명)");
        assert_eq!(context(&restricted, QUESTION), Some(vec![]));
        let missing_column = OVERVIEW.replace("2024 45,573 28,576 62.7", "2024 45,573 62.7");
        assert_eq!(context(&missing_column, QUESTION), Some(vec![]));
    }
}
