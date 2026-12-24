//! Tables with one row for each population interval.

use super::super::question::Question;
use super::super::table::{Line, split_columns, table_caption, unit_heading};
use super::{Target, TargetRow, column_years, grid_cells, is_grid_number, only};
use crate::js::{self, is_space, nfkc, trim};
use crate::re;

const INTERVAL_UNIT: &str = "(개월|시간|만원|억원|살|세|년|명|건|점|회|분|원|톤|kg|km|%)";
// The lookbehind changes no match: it only avoids trying every digit of a long number.
const INTERVAL_NUMBER: &str = r"((?:[+−-]|(?<!\d))\d+(?:\.\d+)?)";

/// A population interval in a label or a query.
#[derive(Clone, Debug, PartialEq)]
enum Interval {
    Range { unit: String, from: f64, to: f64 },
    Limit { unit: String, bound: String, at: f64 },
}

fn intervals(text: &str) -> Vec<Interval> {
    let range = re!(
        format!(
            r"{INTERVAL_NUMBER}(?:\s*{INTERVAL_UNIT})?\s*(?:[~∼〜–—-]|부터)\s*{INTERVAL_NUMBER}\s*{INTERVAL_UNIT}"
        ),
        "giu"
    );
    let limit = re!(format!(r"{INTERVAL_NUMBER}\s*{INTERVAL_UNIT}\s*(이상|이하|초과|미만)"), "giu");
    let text = nfkc(text).to_lowercase().replace('살', "세").replace('−', "-");
    let number = |digits: Option<&str>| digits.and_then(|digits| digits.parse::<f64>().ok());
    let ranges = range.match_all(&text).into_iter().filter_map(|m| {
        let (from, to, unit) = (number(m.get(1))?, number(m.get(3))?, m.get(4)?.to_owned());
        let one_unit = m.get(2).is_none_or(|left| left == unit);
        (one_unit && from <= to).then_some(Interval::Range { unit, from, to })
    });
    let limits = limit.match_all(&text).into_iter().filter_map(|m| {
        Some(Interval::Limit {
            unit: m.get(2)?.to_owned(),
            bound: m.get(3)?.to_owned(),
            at: number(m.get(1))?,
        })
    });
    ranges.chain(limits).collect()
}

/// What a query asks of a table of intervals.
struct Asked<'q> {
    interval: Option<Interval>,
    total: bool,
    /// The meaning of the numbers in parentheses.
    legend: bool,
    /// An amount or a duration, not a rate.
    amount: bool,
    years: Vec<&'q str>,
    topics: Vec<&'q str>,
}

impl<'q> Asked<'q> {
    fn read(question: &Question<'q>) -> Option<Self> {
        let query = question.text;
        let mut intervals = intervals(query);
        let amount = re!(
            r"(?:몇|얼마의?)\s*(?:분|시간|일|원|달러)|(?:금액|가격|소요\s*시간).{0,8}얼마|\d[,.]*\s*(?:[천만백억조]*원|달러|분|시간)(?:이었|였|인가|이라|이\s*맞)"
        );
        let is_topic = |key: &&&str| {
            !key.ends_with('별')
                && !re!(r"^(?:전체|총계|합계|이상|이하|초과|미만|괄호|무엇|숫자|의미)$").test(key)
        };
        // A single lookup row cannot settle a comparison between two groups.
        if intervals.len() > 1 || re!(r"제외|빼고").test(query) {
            return None;
        }
        let asked = Self {
            interval: intervals.pop(),
            total: re!(r"(?:^|[\s|])(?:전체|총계|합계)(?:로|의|가|는|를|$|[\s|])").test(query),
            legend: re!(r"괄호.{0,30}(?:뜻|의미|무엇|가리키|나타내)").test(query),
            amount: amount.test(query) && !re!(r"%|퍼센트|[율률]|비중|계산|환산").test(query),
            years: re!(r"((?:19|20)\d{2})년").match_all(query).iter().filter_map(|m| m.get(1)).collect(),
            topics: question.measures.iter().filter(is_topic).copied().collect(),
        };
        (asked.interval.is_some() || asked.total || asked.legend || asked.amount).then_some(asked)
    }
}

// Repeated year headings describe groups of columns. Only a row label,
// never one of its numeric cells, may identify a population interval.
pub(super) fn target(rows: &[Line], question: &Question) -> Target {
    let Some(asked) = Asked::read(question) else {
        return Target::Open;
    };
    let mut matches = vec![];
    for i in 0..rows.len() {
        let Some(years) = column_years(&grid_cells(rows[i].row.text)).filter(|years| years.len() >= 2) else {
            continue;
        };
        if !asked.years.iter().all(|year| years.contains(year)) {
            continue;
        }
        let headings = headings_above(rows, i);
        if !names_topic(rows, &headings, &asked.topics) {
            continue;
        }
        let block = Block::read(rows, i, years.len());
        if block.rows.len() < 2 || block.rows.iter().all(|row| row.interval.is_none()) {
            continue;
        }
        // A stand-alone rate table cannot directly provide an amount or duration.
        // In a longer document unrelated prose and other tables remain searchable.
        if asked.amount && headings.iter().any(|heading| declares_percent(rows[*heading].row.text)) {
            if headings[0] == 0 && block.end == rows.len() - 1 {
                return Target::Unavailable;
            }
            continue;
        }
        let explained = headings.iter().filter(|heading| explains_parentheses(rows[**heading].row.text));
        let row = if asked.legend {
            js::only(explained.chain(&block.notes).copied())
        } else {
            js::only(block.rows.iter().filter(|row| row.answers(&asked))).map(|row| row.row)
        };
        matches.extend(row.map(|row| TargetRow { row, headings: Some(headings) }));
    }
    only(matches)
}

/// The rows from the title of a table to its row of years.
fn headings_above(rows: &[Line], years: usize) -> Vec<usize> {
    let mut first = years;
    for i in (0..years).rev().take_while(|i| rows[*i].page == rows[years].page) {
        let line = trim(rows[i].row.text);
        let is_unit = unit_heading().test(line);
        let is_title =
            !is_unit && (re!(r"^(?:【.+】|\[.+\]|<.+>|〈.+〉)$").test(line) || table_caption().test(line));
        let is_columns = || split_columns(line).len() >= 2 && !re!(r"\d|[.!?。]$").test(line);
        if !is_title && !is_unit && line.replace(is_space, "") != "구분" && !is_columns() {
            break;
        }
        first = i;
        if is_title {
            break;
        }
    }
    (first..=years).collect()
}

fn names_topic(rows: &[Line], headings: &[usize], topics: &[&str]) -> bool {
    headings[..headings.len() - 1]
        .iter()
        .map(|heading| rows[*heading].row.text)
        .filter(|text| !unit_heading().test(trim(text)))
        .map(|text| re!(r"\([^()]*\)").remove_all(text).replace(is_space, ""))
        .any(|label| topics.iter().any(|topic| label.contains(topic)))
}

/// The numeric rows below a row of years.
struct Block {
    rows: Vec<BlockRow>,
    /// Rows that explain the numbers in parentheses.
    notes: Vec<usize>,
    end: usize,
}

struct BlockRow {
    row: usize,
    interval: Option<Interval>,
    total: bool,
}

impl BlockRow {
    fn answers(&self, asked: &Asked) -> bool {
        if asked.interval.is_some() { self.interval == asked.interval } else { asked.total && self.total }
    }
}

impl Block {
    fn read(rows: &[Line], years: usize, width: usize) -> Self {
        let mut block = Self { rows: vec![], notes: vec![], end: years };
        for (i, row) in rows.iter().enumerate().skip(years + 1) {
            let line = trim(row.row.text);
            if row.page != rows[years].page {
                break;
            }
            // One glyph of a vertically printed side heading can occupy a separate line.
            if re!(r"^[가-힣]$").test(line) {
                continue;
            }
            if re!(r"^(?:주\s*[):：]|※|단\s*위\s*[:：])").test(line) && explains_parentheses(line) {
                block.notes.push(i);
            } else {
                let cells = grid_cells(line);
                let labels = cells.len().checked_sub(width).filter(|labels| *labels >= 1);
                let Some((label, values)) = labels.map(|labels| cells.split_at(labels)) else {
                    break;
                };
                if !values.iter().all(|cell| is_grid_number(cell)) {
                    break;
                }
                let label = label.join(" ");
                let total = re!(r"^(?:전체|합계|총계|계)$").test(&label);
                block.rows.push(BlockRow { row: i, interval: js::only(intervals(&label)), total });
            }
            block.end = i;
        }
        block
    }
}

fn explains_parentheses(text: &str) -> bool {
    re!(r"\(\s*\)\s*[:=]?\s*[가-힣A-Za-z]|괄호\s*(?:안|속|내).+[가-힣]").test(&nfkc(text))
}

fn declares_percent(text: &str) -> bool {
    re!(r"^[(\[]?단\s*위\s*[:：]\s*%p?\s*(?:[)\]]?\s*$|[/,]\s*\(\s*\))", "iu").test(&nfkc(trim(text)))
}
