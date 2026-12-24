//! Locate raw values using explicit year and metric headings. Diagnostics never
//! register evidence or issue a verdict.
//!
//! A few patterns that only test for a match are shorter than the originals, which
//! take quadratic time on a long run of digits or spaces.

use crate::js::{Caps, Re, decimal_step, escape, is_space, length, nfkc, trim, unique};
use crate::period::{Passage, requested_period};
use crate::re;
use crate::source::lines;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashSet;

/// A value and the year printed over it. Columns count from 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct YearCell {
    pub year: String,
    pub column: usize,
    pub value: String,
}

/// The values of one row under the years a query names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YearRow {
    pub header_paragraph: usize,
    pub row_paragraph: usize,
    /// Columns count from the first value, not from the row label.
    pub cells: Vec<YearCell>,
    /// Years printed over more than one column.
    pub ambiguous_years: Vec<String>,
}

/// A value and the metric printed over it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadedCell {
    pub heading: String,
    pub column: usize,
    pub value: String,
}

/// The one cell of a yearly row that a query asks for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricCell {
    pub header_paragraph: usize,
    pub row_paragraph: usize,
    pub year: String,
    #[serde(flatten)]
    pub cell: HeadedCell,
}

/// Why the metric a query names cannot be reduced to its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ScopeIssue {
    Period,
    Unit,
    Population,
}

/// A row of a table with a year down the first column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnualRow {
    pub header_paragraph: usize,
    pub row_paragraph: usize,
    pub year: String,
    pub cells: Vec<HeadedCell>,
    pub metric: Option<MetricCell>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_issue: Option<ScopeIssue>,
}

/// A line above a matrix, as printed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub paragraph: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatrixRow {
    pub paragraph: usize,
    pub label: String,
    pub values: Vec<String>,
    pub text: String,
}

/// A complete table with a named stub and distinct years printed across it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearMatrix {
    pub header_paragraph: usize,
    /// The stub, then the years as printed.
    pub headers: Vec<String>,
    pub years: Vec<String>,
    pub rows: Vec<MatrixRow>,
    pub caption: Option<Line>,
    /// The line that prints the unit of the table.
    pub legend: Option<Line>,
}

/// The one cell of a year matrix that a query asks for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixCell {
    pub header_paragraph: usize,
    pub row_paragraph: usize,
    pub row_label: String,
    pub year: String,
    pub heading: String,
    pub column: usize,
    pub value: String,
}

/// The one row of a year matrix that a query names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixRowMatch {
    pub header_paragraph: usize,
    pub row_paragraph: usize,
    pub row_label: String,
    pub year: String,
}

/// Two equal levels next to a printed change that is not zero.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub prior: YearCell,
    pub current: YearCell,
    pub printed_change: String,
}

/// The printed changes of a row that conflict with its levels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeNote {
    pub row_paragraph: usize,
    pub header_paragraph: usize,
    pub legend_paragraph: usize,
    pub comparisons: Vec<Comparison>,
}

// ---------------------------------------------------------------------------
// Lines and cells

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Tab,
    Pipe,
    /// Columns set apart by two or more spaces.
    Layout,
}

struct Row<'t> {
    kind: Kind,
    cells: Vec<&'t str>,
}

/// The lines from the first to the last that is not blank.
fn block(text: &str) -> Vec<&str> {
    let lines = lines(text);
    let printed = |line: &&str| !trim(line).is_empty();
    let start = lines.iter().position(printed).unwrap_or(lines.len());
    let end = lines.iter().rposition(printed).map_or(start, |last| last + 1);
    lines[start..end].to_vec()
}

fn without_spaces(text: &str) -> String {
    text.chars().filter(|c| !is_space(*c)).collect()
}

fn has_letter(text: &str) -> bool {
    re!(r"\p{L}").test(text)
}

/// The text after a pattern that is anchored to the start.
fn strip<'t>(prefix: &Re, text: &'t str) -> &'t str {
    prefix.exec(text).map_or(text, |found| found.rest())
}

fn without_end_marks(text: &str) -> &str {
    trim(text.trim_end_matches(['?', '!', '.', '。']))
}

fn blank_out(pattern: &Re, text: &str) -> String {
    pattern.replace_all(text, |_| " ".into())
}

/// The year of a cell that holds nothing else.
fn printed_year(cell: &str) -> Option<&str> {
    re!(r"^((?:19|20)\d{2})(?:\s*년(?:도)?)?$").exec(cell)?.get(1)
}

/// A note, caption or unit line, which ends a table.
fn is_boundary(text: &str) -> bool {
    re!(r"^(?:[\[<〈【]\s*(?:표|그림|단위)|(?:표|그림)\s*\d|(?:주(?:석)?\s*\d*|자료|출처|단위)\s*[:：])")
        .test(text)
}

fn cells_of(line: &str) -> Option<Row<'_>> {
    let text = trim(line);
    if text.is_empty() || is_boundary(text) {
        return None;
    }
    let (kind, cells): (_, Vec<_>) = if line.contains('\t') {
        (Kind::Tab, line.split('\t').collect())
    } else if re!(r"^\s*\|.*\|\s*$").test(line) {
        (Kind::Pipe, text[1..text.len() - 1].split('|').collect())
    } else {
        (Kind::Layout, re!(r" {2,}").split(text))
    };
    // A header can start with empty label cells.
    let cells: Vec<_> = cells.into_iter().map(trim).skip_while(|cell| cell.is_empty()).collect();
    (cells.len() >= 2 && !is_boundary(cells[0])).then_some(Row { kind, cells })
}

impl<'t> Row<'t> {
    fn years(&self) -> Option<Vec<&'t str>> {
        self.cells.iter().map(|cell| printed_year(cell)).collect()
    }

    /// The cells after the row label, if all of them are values.
    fn values(&self, accepts: fn(&str) -> bool) -> Option<&[&'t str]> {
        // At least one non-numeric row label is required. Never silently shift a
        // missing internal cell, extra change column or numeric row label.
        let first = self.cells.iter().position(|cell| accepts(cell))?;
        let (labels, values) = self.cells.split_at(first);
        let has_labels = !labels.is_empty() && labels.iter().all(|cell| has_letter(cell));
        let has_values = values.len() >= 2 && values.iter().all(|cell| accepts(cell));
        let only_years = values.iter().all(|cell| printed_year(cell).is_some());
        (has_labels && has_values && !only_years).then_some(values)
    }
}

// ---------------------------------------------------------------------------
// Years printed above a selected row

struct Table<'t> {
    kind: Kind,
    lines: Vec<&'t str>,
    /// The line that holds the years.
    header_line: usize,
    header: Vec<&'t str>,
    values: Vec<&'t str>,
    wanted: Vec<String>,
    header_paragraph: usize,
    row_paragraph: usize,
}

/// The years a query names, unless it asks for part of a year or a range.
fn requested_years(query: &str) -> Vec<String> {
    let text = nfkc(query);
    if re!(r"\d{1,2}\s*월|[1-4]\s*분기|상반기|하반기").test(&text)
        || re!(r"(?:19|20)\d{2}\s*(?:년\s*)?(?:[~∼–—-]|부터|에서)\s*['’]?(?:\d{2}|\d{4})\s*년").test(&text)
    {
        return Vec::new();
    }
    let years = re!(r"(?<![\d,.])((?:19|20)\d{2})\s*년(?:도)?").match_all(&text);
    unique(years.iter().filter_map(|year| year.get(1)).map(str::to_owned))
}

fn locate_table<'t>(
    document: &'t str,
    query: &str,
    passage: Passage,
    accepts: fn(&str) -> bool,
) -> Option<Table<'t>> {
    let row_paragraph = passage.paragraph.filter(|paragraph| *paragraph >= 2)?;
    let wanted = requested_years(query);
    if wanted.is_empty() {
        return None;
    }
    let lines = lines(document);
    let mut printed = (0..lines.len()).filter(|i| !trim(lines[*i]).is_empty());
    let at = printed.nth(row_paragraph - 1)?;
    if lines[at] != passage.text || lines[at].contains('\u{c}') {
        return None;
    }
    let selected = cells_of(lines[at])?;
    let values = selected.values(accepts)?;

    // Work up from the selected row only. A break, note, caption, new column
    // shape or page boundary ends this table, even on the same printed page.
    for i in (0..at).rev() {
        let line = lines[i];
        let page_break = line.contains('\u{c}');
        if page_break && !re!(r"^\s*\f[^\f]*$").test(line) {
            return None;
        }
        let row = cells_of(line).filter(|row| row.kind == selected.kind)?;
        if let Some(header) = row.years() {
            let stacked =
                i > 0 && !page_break && cells_of(lines[i - 1]).is_some_and(|row| row.years().is_some());
            let covered = wanted.iter().all(|year| header.contains(&year.as_str()));
            if stacked || header.len() != values.len() || !covered {
                return None;
            }
            return Some(Table {
                kind: row.kind,
                header_line: i,
                header,
                values: values.to_vec(),
                wanted,
                // Every line in between is printed.
                header_paragraph: row_paragraph - (at - i),
                row_paragraph,
                lines,
            });
        }
        if page_break || row.values(accepts)?.len() != values.len() {
            return None;
        }
    }
    None
}

/// The values of a row under the years the query names.
pub fn for_row(document: &str, query: &str, passage: Passage) -> Option<YearRow> {
    let numeric = |cell: &str| {
        re!(
            r"^(?:[-—–…]|[+−△▲▼-]?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?(?:\s*(?:(?:%|퍼센트)\s*(?:포인트|p)?|원|명|건|개|톤))?)$",
            "iu"
        )
        .test(cell)
    };
    let Table { header, values, wanted, header_paragraph, row_paragraph, .. } =
        locate_table(document, query, passage, numeric)?;
    let wants = |year: &str| wanted.iter().any(|wanted| wanted == year);
    let cells = header.iter().zip(&values).enumerate().filter(|(_, (year, _))| wants(year));
    Some(YearRow {
        header_paragraph,
        row_paragraph,
        cells: cells.map(|(i, (year, value))| year_cell(year, i, value)).collect(),
        ambiguous_years: wanted
            .iter()
            .filter(|year| header.iter().filter(|printed| *printed == year).count() > 1)
            .cloned()
            .collect(),
    })
}

fn year_cell(year: &str, index: usize, value: &str) -> YearCell {
    YearCell { year: year.into(), column: index + 1, value: value.into() }
}

// ---------------------------------------------------------------------------
// Units

/// Keep a scale as part of its unit: the raw cell is never converted.
const UNIT: &str = r"(?:(?:%|퍼센트)\s*(?:포인트|p)?|(?:[십백천만억조]+\s*)?(?:가구|시간|개월|킬로그램|킬로미터|톤|kg|km|원|달러|유로|엔|건|명|개|회|대|종|곳|장|권|점|일|분))";
const NUMBER: &str = r"[+△▲▼−-]?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?";
const WORD_START: &str = r"(?<![\p{L}\p{N}])";
const WORD_END: &str = r"(?![\p{L}\p{N}])";

/// A printed value with its unit in group 1.
fn read_value(cell: &str) -> Option<Caps<'_>> {
    re!(format!(r"^{NUMBER}\s*({UNIT})?$"), "iu").exec(cell)
}

fn is_missing(cell: &str) -> bool {
    re!(r"^[-—–…]$").test(cell)
}

fn is_value(cell: &str) -> bool {
    read_value(&nfkc(cell)).is_some() || is_missing(cell)
}

fn unit_suffix(label: &str) -> Option<Caps<'_>> {
    re!(format!(r"\(\s*({UNIT})\s*\)$"), "iu").exec(label)
}

/// The unit in parentheses at the end of a label.
fn unit_of(label: &str) -> Option<&str> {
    unit_suffix(label)?.get(1)
}

fn without_unit(label: &str) -> &str {
    unit_suffix(label).map_or(label, |unit| &label[..unit.start()])
}

/// The amount or question word a question continues with, its unit in group 1.
fn read_amount(text: &str) -> Option<Caps<'_>> {
    re!(format!(r"^(?:몇|얼마(?:나)?|{NUMBER})\s*({UNIT})?"), "iu").exec(text)
}

fn normal_unit(unit: &str) -> String {
    without_spaces(&unit.to_lowercase())
        .replacen("퍼센트", "%", 1)
        .replacen("포인트", "p", 1)
        .replacen("킬로그램", "kg", 1)
        .replacen("킬로미터", "km", 1)
}

fn has_point_unit(text: &str) -> bool {
    re!(r"(?:%|퍼센트)\s*(?:포인트|p)", "iu").test(text)
}

fn has_percent(text: &str) -> bool {
    text.contains('%') || text.contains("퍼센트")
}

fn is_derived(text: &str) -> bool {
    re!(
        r"전년|대비|증감|증가|감소|격차|차이|변화|변동|상승|하락|오르|오른|올라|올랐|내렸|내려|내린|떨어[지졌진]|늘[었어난]|줄[었어인]|높아[지졌진]|낮아[지졌진]|얼마나\s*늘|보다(?:는|도|\s|$)|배수|평균|누계|누적|제외|빼고|분자|분모|비교|환산|합산|추정|나누"
    )
    .test(text)
}

fn is_ratio(text: &str) -> bool {
    re!(r"%|퍼센트|비중|구성비|[률율]").test(text)
}

fn is_per_unit(text: &str) -> bool {
    re!(r"(?:[명인건대구세원회]|\d[만천백]?)\s*(?:당|마다)").test(text)
}

/// A pattern for a name that is printed with or without spaces.
fn spaced(name: &str) -> String {
    let letters = name.chars().filter(|c| !is_space(*c));
    letters.map(|c| escape(c.encode_utf8(&mut [0; 4]))).collect::<Vec<_>>().join(r"\s*")
}

/// A whole word or phrase in any letter case.
///
/// These patterns are built for every heading. A case-insensitive `\p{L}` is slow
/// to build and only adds U+0345, which folds to a letter, so that is spelled out.
fn whole_name(pattern: &str) -> Re {
    let word = r"[\p{L}\p{N}\u0345]";
    Re::new(&format!("(?<!{word})(?i:{pattern})(?!{word})"), "u")
}

/// Remove phrases that only point to the table.
fn without_source(text: &str) -> String {
    let source = re!(format!(
        r"{WORD_START}(?:(?:이|위|아래)\s+)?(?:통계표|원표|표|원자료|자료)(?:에서(?:는)?|에\s*따르면|의|상(?:으로)?){WORD_END}"
    ));
    blank_out(source, text)
}

fn ends_question(text: &str) -> bool {
    re!(r"^(?:인가(?:요)?|입니까|입니다|이다|(?:이었|였)(?:나(?:요)?|는가|습니까|다|어)|이?야|인지|(?:로|으로)?\s*(?:집계|기록)(?:됐나|되었나)|(?:어떻게\s*)?(?:되나(?:요)?|됩니까)|알려\s*(?:줘|주세요))?$").test(text)
}

fn ends_claim(text: &str) -> bool {
    re!(r"^(?:이?라는|이?었다는|였다는)\s*(?:주장|내용|말)(?:이|은)?\s*(?:(?:원자료|통계|표)(?:와|과)\s*)?(?:맞(?:나(?:요)?|는가)|일치하(?:나(?:요)?|는가)|사실인가(?:요)?)$").test(text)
}

// ---------------------------------------------------------------------------
// A year down the first column and one explicitly named metric across the top

/// Read the row of the requested year and point to the metric the query names.
///
/// Only a complete, regular excerpt is read. A title, merged header or second
/// table may add a unit or population, so those excerpts are left for inspection.
pub fn inspect_annual_row(document: &str, query: &str, passage: Passage) -> Option<AnnualRow> {
    let row_paragraph = passage.paragraph.filter(|paragraph| *paragraph >= 2)?;
    if document.contains('\u{c}') {
        return None;
    }
    let query = nfkc(query);
    // A printed change column still belongs to a dated row. Keep relative
    // dates and ranges intact and check the original wording before cueing a cell.
    let dated = blank_out(re!(r"증가|감소|증감|상승|하락|늘었|줄었"), &query);
    let asked = requested_period(&dated)?;
    if asked.month.is_some() || asked.day.is_some() {
        return None;
    }
    let block = block(document);
    if *block.get(row_paragraph - 1)? != passage.text {
        return None;
    }
    let header = cells_of(block[0])?;
    let (stub, headings) = header.cells.split_first()?;
    if !re!(r"^(?:(?:발생|신고|등록|조사|관측|기준|회계)?\s*(?:연도|년도|년)|year)$", "iu").test(stub)
    {
        return None;
    }
    let labels: Vec<_> = headings.iter().map(|heading| without_spaces(&nfkc(heading))).collect();
    if labels.iter().any(|label| !has_letter(label) || printed_year(label).is_some())
        || unique(&labels).len() != labels.len()
    {
        return None;
    }
    let rows = annual_rows(&block, &header)?;
    let values = &rows.get(row_paragraph - 2).filter(|row| row.0 == asked.year)?.1;
    let cells: Vec<_> = headings
        .iter()
        .zip(values)
        .enumerate()
        .map(|(i, (heading, value))| HeadedCell {
            heading: (*heading).into(),
            column: i + 2,
            value: (*value).into(),
        })
        .collect();
    let (column, scope_issue) = match requested_column(&query, &labels, &cells) {
        Ok(column) => (column, None),
        Err(issue) => (None, Some(issue)),
    };
    let metric = column.map(|column| MetricCell {
        header_paragraph: 1,
        row_paragraph,
        year: asked.year.clone(),
        cell: cells[column].clone(),
    });
    Some(AnnualRow { header_paragraph: 1, row_paragraph, year: asked.year, cells, metric, scope_issue })
}

/// The one cell of a yearly row that the query asks for.
pub fn annual_metric_cell(document: &str, query: &str, passage: Passage) -> Option<MetricCell> {
    inspect_annual_row(document, query, passage)?.metric
}

/// The year and values of each row, if every row has the shape of the header
/// and a year of its own.
fn annual_rows<'t>(block: &[&'t str], header: &Row) -> Option<Vec<(&'t str, Vec<&'t str>)>> {
    // cells_of permits a blank stub in other layouts.
    if block.iter().any(|line| re!(r"^ *\t|^\s*\|\s*\|").test(line)) {
        return None;
    }
    let read = |line: &&'t str| {
        let row = cells_of(line)?;
        let (year, values) = row.cells.split_first()?;
        let regular = row.kind == header.kind && row.cells.len() == header.cells.len();
        let year = printed_year(year)?;
        (regular && values.iter().all(|cell| is_value(cell))).then(|| (year, values.to_vec()))
    };
    let rows: Vec<_> = block[1..].iter().map(read).collect::<Option<_>>()?;
    (unique(rows.iter().map(|row| row.0)).len() == rows.len()).then_some(rows)
}

/// A metric name found in the query, in byte offsets.
struct Mention {
    column: usize,
    start: usize,
    end: usize,
    /// The name is an action that modifies the counted object: 지정한, 취소된.
    action: bool,
}

impl Mention {
    fn is_inside(&self, other: &Mention) -> bool {
        other.start <= self.start && self.end <= other.end && other.end - other.start > self.end - self.start
    }
}

fn mentions(query: &str, label: &str, column: usize) -> Vec<Mention> {
    // Only remove a recognized printed unit or the final 수 in an agent noun
    // (사망자수 → 사망자). Keep qualifiers part of the printed metric.
    let base = without_unit(label);
    if !re!(r"^[가-힣A-Za-z0-9]{2,60}$").test(base) || (is_derived(base) && !has_point_unit(label)) {
        return Vec::new();
    }
    let agent = base.strip_suffix('수').filter(|agent| agent.ends_with(['자', '원']));
    let name = agent.map_or_else(|| spaced(base), |agent| spaced(agent) + r"(?:\s*수)?");
    // Only an administrative action that modifies the object being counted is
    // eligible. A report that someone "확인한 결과" does not ask for an 확인 count.
    let counted =
        re!(r"^(?:제정|개정|폐지|지정|승인|허가|취소|발급|등록|접수|채택|공포|시행|인증|설립|신설|폐쇄)$");
    let action = if counted.test(base) { "(한|된)|" } else { "" };
    let ending = format!("(?:{action}(?:은|는|이|가|을|를|와|과|의|도|만)?)");
    whole_name(&(name + &ending))
        .match_all(query)
        .iter()
        .map(|m| Mention { column, start: m.start(), end: m.end(), action: m.get(1).is_some() })
        .collect()
}

/// The unit of the amount immediately predicated of the named metric. Counts in a
/// date, sample description or another sentence do not specify its unit.
fn stated_unit(after: &str) -> Option<&str> {
    re!(
        format!(
            r"^\s*(?:(?:모두|총|약|정확히)\s*)?(?:몇|얼마(?:나)?|{NUMBER})\s*({UNIT})(?=$|[\s?!.。,:]|[은는이가을를](?=\s)|입니|이었|였|이[다며고라면]|인[가데지]|일까|으로|로)"
        ),
        "iu"
    )
    .exec(after)?
    .get(1)
}

/// Dates expressed as holidays or seasons may restrict an otherwise annual
/// question. Require a complete time expression, so 돌봄 and 연말정산 stay intact.
fn names_part_of_year(text: &str) -> bool {
    re!(
        r"(?<![\p{L}\p{N}])(?:설(?:날|\s*(?:연휴|명절|당일))|추석(?:\s*연휴)?|한가위|명절|연휴|공휴일|휴일|평일|주말|(?:봄|여름|가을|겨울)(?:철|휴가철)?|연초|연말|(?:19|20)\d{2}년(?:도)?\s*(?:초반|중반|후반|초|말))(?=(?:에는|에도|동안|기간|당일|에|의|은|는|을|를|만|간|께|쯤)?(?:$|[^\p{L}\p{N}]))"
    )
    .test(text)
}

/// The index of the one column the query asks for, or `None` if that is unclear.
fn requested_column(
    query: &str,
    labels: &[String],
    cells: &[HeadedCell],
) -> Result<Option<usize>, ScopeIssue> {
    let mentions: Vec<_> =
        labels.iter().enumerate().flat_map(|(i, label)| mentions(query, label, i)).collect();
    // A qualified heading may contain another column's entire name. Two
    // independently mentioned columns cannot be reduced to one requested cell.
    let outer = mentions.iter().filter(|m| !mentions.iter().any(|other| m.is_inside(other)));
    let [column] = unique(outer.map(|m| m.column))[..] else {
        return Ok(None);
    };
    let (label, value) = (labels[column].as_str(), cells[column].value.as_str());
    let chosen: Vec<_> = mentions.iter().filter(|m| m.column == column).collect();
    let mut remaining = query.to_owned();
    for mention in chosen.iter().rev() {
        remaining.replace_range(mention.start..mention.end, " ");
    }
    if names_part_of_year(&remaining) {
        return Err(ScopeIssue::Period);
    }
    let printed = nfkc(value);
    let printed = read_value(&printed);
    let units = [unit_of(label), printed.as_ref().and_then(|value| value.get(1))];
    let stated = chosen.iter().map(|m| stated_unit(&query[m.end..]));
    if unique(units.into_iter().chain(stated).flatten().map(normal_unit)).len() > 1 {
        return Err(ScopeIssue::Unit);
    }
    // A stage or a comparison must be part of the printed heading to license
    // that column. A final report may still contain several different counts.
    let stage =
        re!(r"최종|잠정|확정|예비(?!비)|중간|예상|전망|(?:\d|일|이|삼)차(?:\s|전형|집계|발표|시험|심사)");
    let count_asked = re!(r"(?:몇|\d[,.]*)\s*(?:명|건|개|회)(?!당|마다)");
    let differs = |property: fn(&str) -> bool| property(label) != property(query);
    let percent_mismatch =
        has_percent(value) && (!is_ratio(label) || has_point_unit(value) != has_point_unit(label));
    if stage.test(&remaining)
        || is_derived(&remaining)
        || differs(has_point_unit)
        || differs(is_per_unit)
        || differs(is_ratio)
        || (is_ratio(label) && count_asked.test(query))
        || percent_mismatch
    {
        return Ok(None);
    }
    if !chosen.iter().any(|mention| is_direct_lookup(query, mention, labels)) {
        return Err(ScopeIssue::Population);
    }
    Ok(printed.map(|_| column))
}

/// An unqualified death or injury count appears in fire and workplace reports too.
/// Carry the road-traffic topic only on a coherent table with a named event count
/// or the road authority's complete injury-severity schema.
fn is_road_accident_table(labels: &[String]) -> bool {
    const INJURIES: [&str; 4] = ["사망자수", "중상자수", "경상자수", "부상신고자수"];
    let event = re!(r"^(?:교통사고(?:발생)?건수|사고건수)$");
    let (events, others): (Vec<_>, Vec<_>) =
        labels.iter().map(|label| without_unit(label)).partition(|field| event.test(field));
    let [event] = events[..] else { return false };
    others.iter().all(|field| INJURIES.contains(field) || *field == "부상자수")
        && (event.starts_with("교통사고") || INJURIES.iter().all(|field| others.contains(field)))
}

/// Whether the text around a matched heading describes a lookup of that column.
/// Unknown nouns on either side may narrow the population or ask for a different entity.
fn is_direct_lookup(query: &str, mention: &Mention, labels: &[String]) -> bool {
    // The year may appear before or after the metric. Preserve every other qualifier.
    let year = re!(
        r"(?<![\p{L}\p{N}])(?:19|20)\d{2}년(?:도)?(?:에는|에도|의|에|은|는)?(?:\s+(?:기준(?:으로(?:는)?)?|한\s*해(?:\s*동안)?))?(?=$|[^\p{L}\p{N}])"
    );
    let before = without_source(&blank_out(year, &query[..mention.start]));
    let after = blank_out(year, &query[mention.end..]);
    is_plain_opening(trim(&before), mention.action, labels)
        && counted_object(trim(&after), mention.action, labels).is_some_and(is_plain_ending)
}

fn is_plain_opening(before: &str, action: bool, labels: &[String]) -> bool {
    let lookup = re!(
        r"^(?:(?:이|위|아래|공식)\s+)?(?:통계(?:표)?|원표|자료|기사|보고서)(?:에는|에서(?:는)?|에\s*따르면|에선)\s*"
    );
    let report =
        re!(r"^(?:앞서\s+)?(?:신고|접수|기록|보고)한\s+[\d,]+(?:건|명)을\s+(?:확인|검토|대조)한\s+결과\s*");
    let mut before = trim(strip(report, strip(lookup, before)));
    if before.starts_with("교통사고") && is_road_accident_table(labels) {
        let topic = re!(r"^교통사고(?:\s*통계(?:표)?에서(?:는)?|로(?:\s+인한)?|의)?(?=\s|$)");
        before = trim(strip(topic, before));
    }
    before.is_empty() || (action && ["새로", "다시", "직접"].contains(&before))
}

/// Skip the object of an action heading. `None` if no other column names it.
fn counted_object<'t>(after: &'t str, action: bool, labels: &[String]) -> Option<&'t str> {
    if !action {
        return Some(after);
    }
    // A bare action heading does not identify a different named object.
    // A stock column such as 보유시설수 supplies the object used in '지정한 시설'.
    let object = re!(r"^([\p{L}\p{N}]+(?:\([\p{L}\p{N}]+\))?)(?:\s*수)?(?:은|는|이|가)\s*").exec(after)?;
    let name = match object.get(1)? {
        "한국산업표준" | "한국산업표준(KS)" | "KS" => "표준",
        name => name,
    };
    let stock = |label: &String| {
        let label = strip(re!(r"^(?:보유|유효|전체|총)"), without_unit(label));
        label.strip_suffix('수').unwrap_or(label) == name
    };
    labels.iter().any(stock).then(|| object.rest())
}

fn is_plain_ending(after: &str) -> bool {
    let after = strip(re!(r"^(?:모두|총|약|정확히)\s*"), after);
    let after = without_end_marks(after);
    // A later, separately reported figure does not qualify this completed question.
    let aside = re!(r"\?\s*별도\s+자료(?:는|에는)\s+[\d,.]+(?:건|명|개)(?:이었다|였다|이다)$");
    let after = aside.exec(after).map_or(after, |found| &after[..found.start()]);
    let amount = read_amount(after);
    let ending = trim(amount.as_ref().map_or(after, |amount| amount.rest()));
    let request = re!(r"^(?:인지\s*)?(?:확인|조회)해\s*(?:줘|주세요|주십시오)$");
    let reported = re!(r"^(?:에\s*달했다|으?로\s*(?:나타났다|(?:집계|기록|확인)(?:됐|되었)(?:다|습니다)))$");
    let corrected = re!(
        r"^(?:이?라고|이?라)\s*(?:썼는데|했는데),?\s*실제로는\s*몇\s*(?:종|건|곳|개|명|회|장)(?:이었|였)나(?:요)?$"
    );
    ends_question(ending)
        || request.test(ending)
        || (amount.is_some() && (ends_claim(ending) || reported.test(ending) || corrected.test(ending)))
}

// ---------------------------------------------------------------------------
// A complete matrix with a named stub and distinct years printed across it

/// The unit of a line that prints nothing else.
fn legend_unit(line: &str) -> Option<String> {
    let text = nfkc(line);
    let text = trim(&text);
    let inner = re!(r"^\((.*)\)$").exec(text).and_then(|line| line.get(1)).map_or(text, trim);
    let unit = re!(format!(r"^단\s*위\s*:\s*({UNIT})$"), "iu").exec(inner)?;
    unit.get(1).map(str::to_owned)
}

fn is_caption(line: &str) -> bool {
    let text = nfkc(line);
    let text = trim(&text);
    let number = re!(
        r"^(?:표\s*\d+(?:[.-]\d+)*(?:\s*[.:]\s*|\s+)|\[\s*표\s*\d+(?:[.-]\d+)*\s*\]|<\s*표\s*\d+(?:[.-]\d+)*\s*>)"
    );
    let Some(number) = number.exec(text).filter(|_| !text.contains(['\t', '|'])) else {
        return false;
    };
    let title = trim(number.rest());
    let reference =
        re!(r"(?<![\p{L}\p{N}])표\s*\d|^[\]>]|^(?:을|를|은|는|에|에서|의|와|과)(?:\s|$)|^(?:참고|참조)$");
    let sentence = re!(r"(?:[.?!。]|한다|된다|있다|없다|습니다|입니다|하세요)$");
    re!(r"\p{L}").match_all(title).len() >= 2
        && !is_boundary(title)
        && legend_unit(title).is_none()
        && printed_year(title).is_none()
        && !reference.test(title)
        && !sentence.test(title)
}

/// The cells of a matrix line. Unlike in the grouped layout, column 1 must really
/// contain a label, even when a blank TSV cell contains Unicode whitespace.
fn matrix_cells(line: &str) -> Option<Row<'_>> {
    let blank_stub = line.split_once('\t').is_some_and(|(stub, _)| trim(stub).is_empty())
        || re!(r"^\s*\|\s*\|").test(line);
    if blank_stub { None } else { cells_of(line) }
}

/// Read a document that is one complete table with years across the top.
pub fn parse_year_matrix(document: &str) -> Option<YearMatrix> {
    if document.contains('\u{c}') {
        return None;
    }
    let block = block(document);
    let line = |i: usize| Line { paragraph: i + 1, text: block[i].into() };
    let caption = is_caption(block.first()?).then(|| line(0));
    let mut index = usize::from(caption.is_some());
    let legend = legend_unit(block.get(index)?).map(|_| line(index));
    index += usize::from(legend.is_some());

    let header = matrix_cells(block.get(index)?)?;
    let (stub, years) = header.cells.split_first()?;
    if years.len() < 2 || !re!(r"[가-힣]").test(stub) || printed_year(stub).is_some() {
        return None;
    }
    let years: Vec<_> = years.iter().map(|cell| printed_year(cell)).collect::<Option<_>>()?;
    if unique(&years).len() != years.len() {
        return None;
    }
    let (mut keys, mut rows) = (HashSet::new(), Vec::new());
    for (i, text) in block.iter().enumerate().skip(index + 1) {
        let row = matrix_cells(text)
            .filter(|row| row.kind == header.kind && row.cells.len() == header.cells.len())?;
        let is_rule = |cell: &&str| re!(r"^:?-{3,}:?$").test(cell);
        if i == index + 1 && row.kind == Kind::Pipe && row.cells.iter().all(is_rule) {
            continue;
        }
        let (label, values) = row.cells.split_first()?;
        if !keys.insert(row_key(label)?)
            || values.iter().all(|cell| printed_year(cell).is_some())
            || !values.iter().all(|cell| cell.is_empty() || is_value(cell))
        {
            return None;
        }
        rows.push(MatrixRow {
            paragraph: i + 1,
            label: (*label).into(),
            values: values.iter().copied().map(str::to_owned).collect(),
            text: (*text).into(),
        });
    }
    (!rows.is_empty()).then(|| YearMatrix {
        header_paragraph: index + 1,
        headers: header.cells.iter().copied().map(str::to_owned).collect(),
        years: years.into_iter().map(str::to_owned).collect(),
        rows,
        caption,
        legend,
    })
}

/// The name that must be unique among the rows of a matrix.
fn row_key(label: &str) -> Option<String> {
    let printed = nfkc(label);
    let name = trim(without_unit(&printed));
    let usable = has_letter(name) && printed_year(name).is_none();
    usable.then(|| without_spaces(name).to_lowercase())
}

/// The year a query asks about, if the matrix has a column for it.
fn matrix_year(matrix: &YearMatrix, query: &str) -> Option<String> {
    let asked = requested_period(query)?;
    let whole_year = asked.month.is_none() && asked.day.is_none();
    (whole_year && matrix.years.contains(&asked.year)).then_some(asked.year)
}

/// The one cell of a matrix that the query asks for.
pub fn find_year_matrix_cell(matrix: &YearMatrix, query: &str) -> Option<MatrixCell> {
    let year = matrix_year(matrix, query)?;
    // A table title can restrict all rows to a period, population or change.
    // Keep it alongside the manually browsable grid until its scope is known.
    if matrix.caption.is_some() {
        return None;
    }
    // A named stub can change the meaning of every level in the grid (e.g.
    // change since last year). Its digits are still available in the raw grid.
    let stub = nfkc(matrix.headers.first()?);
    if !["구분", "항목", "지표", "분류", "범주"].contains(&without_spaces(without_unit(&stub)).as_str())
    {
        return None;
    }
    let column = matrix.years.iter().position(|printed| *printed == year)?;
    let dated = re!(r"(?<!\d)(?:19|20)\d{2}년(?:도)?(?:에는|에도|의|에|은|는)?");
    let question = dated.replace_first(&nfkc(query), |_| " ".into());
    let legend = matrix.legend.as_ref().and_then(|line| legend_unit(&line.text));
    let units: Vec<_> = legend.as_deref().into_iter().chain(unit_of(&stub)).collect();
    let answers = |row: &&MatrixRow| {
        let value = row.values.get(column);
        value.is_some_and(|value| row_answers(&question, &row.label, value, &units))
    };
    let mut rows = matrix.rows.iter().filter(answers);
    let row = rows.next()?;
    if rows.next().is_some() {
        return None;
    }
    Some(MatrixCell {
        header_paragraph: matrix.header_paragraph,
        row_paragraph: row.paragraph,
        row_label: row.label.clone(),
        year,
        heading: matrix.headers.get(column + 1)?.clone(),
        column: column + 2,
        value: row.values.get(column)?.clone(),
    })
}

/// The unit a count is named after: 건수 counts 건.
fn count_unit(name: &str) -> Option<&'static str> {
    Some(match name {
        "건수" => "건",
        "인원" | "인원수" => "명",
        "가구수" => "가구",
        "횟수" => "회",
        _ => return None,
    })
}

/// Whether a question without its year asks for this value of the named row.
fn row_answers(question: &str, label: &str, value: &str, table_units: &[&str]) -> bool {
    let (printed, value) = (nfkc(label), nfkc(value));
    let label = trim(without_unit(&printed));
    let key = without_spaces(label);
    if !without_spaces(question).to_lowercase().contains(&key.to_lowercase()) {
        return false;
    }
    let Some(value) = read_value(&value) else {
        return false;
    };
    let row_units = [unit_of(&printed), value.get(1)].into_iter().flatten();
    let mut units = unique(table_units.iter().copied().chain(row_units).map(normal_unit));
    // 건수 and 횟수 name their counting unit. Other measures, particularly
    // rates and money amounts, need an explicit printed unit for a unit query.
    let count = re!(r"(?:건수|인원수?|가구수|횟수)$").exec(&key);
    if let Some(unit) = count.and_then(|count| count_unit(count.all())) {
        let scale = ['십', '백', '천', '만', '억', '조'];
        if units.iter().any(|printed| printed.trim_start_matches(scale) != unit) {
            return false;
        }
        if units.is_empty() {
            units.push(unit.into());
        }
    }
    units.len() <= 1 && is_matrix_question(question, label, units.first().map(String::as_str))
}

/// Require all qualifications to be accounted for by the dated row itself.
/// An unprinted district, program, comparison or denominator can be any noun.
fn is_matrix_question(question: &str, label: &str, unit: Option<&str>) -> bool {
    let agrees = |stated: Option<&str>| stated.is_none_or(|u| Some(normal_unit(u).as_str()) == unit);
    let mention = whole_name(&format!(
        r"{}(?:\s*\(\s*({UNIT})\s*\))?(?:에서는|에서|에는|의|은|는|이|가|을|를)?",
        spaced(label)
    ));
    let Some(named) = mention.exec(question).filter(|named| agrees(named.get(1))) else {
        return false;
    };
    let rest = without_source(&format!("{} {}", &question[..named.start()], named.rest()));
    let subject = re!(r"^(?:(?:행|항목)(?:에서|의|은|는)?\s*)?(?:(?:수치|값)(?:은|는|이|가|을|를)?\s*)?");
    let mut rest = without_end_marks(strip(subject, trim(&rest)));
    let count = re!(r"^(건\s*수|인원(?:\s*수)?|가구\s*수|횟수)(?:는|은|이|가|을|를)?(?=\s|[?!.。]|$)");
    if let Some(count) = count.exec(rest) {
        if count.get(1).and_then(|name| count_unit(&without_spaces(name))) != unit {
            return false;
        }
        rest = trim(count.rest());
    }
    let amount = read_amount(rest);
    if let Some(amount) = &amount {
        if !agrees(amount.get(1)) {
            return false;
        }
        rest = trim(amount.rest());
    }
    ends_question(rest) || (amount.is_some() && ends_claim(rest))
}

/// The one row of a matrix that the query names, whatever it asks about the row.
pub fn find_year_matrix_row(matrix: &YearMatrix, query: &str) -> Option<MatrixRowMatch> {
    let year = matrix_year(matrix, query)?;
    let text = nfkc(query).to_lowercase();
    let compared = re!(
        r"\d\s*(?:월|일)|지난주|이듬해|보다(?:는|도|\s|$)|늘[었어난]|줄[었어인]|높아[지졌진]|낮아[지졌진]|올랐|내렸"
    );
    if compared.test(&text) {
        return None;
    }
    let compact = without_spaces(&text);
    let mut mentions = Vec::new();
    for (i, row) in matrix.rows.iter().enumerate() {
        let name = without_spaces(without_unit(&nfkc(&row.label))).to_lowercase();
        if !compact.contains(&name) || re!(r"[\p{L}\p{N}]").match_all(&name).len() < 2 {
            continue;
        }
        let term = Re::new(
            &format!(
                "{WORD_START}{}(?=(?:에서는|에서|으로는|으로|로|에는|에도|에|의|은|는|이|가|을|를|와|과|도|만)?{WORD_END})",
                spaced(&name)
            ),
            "u",
        );
        mentions.extend(term.match_all(&text).iter().map(|m| (m.start(), Reverse(m.end()), i)));
    }
    // A shorter name inside a longer printed name is not a second request.
    // A separately mentioned shorter name or a partial overlap is ambiguous.
    mentions.sort();
    let mut end = 0;
    mentions.retain(|(_, Reverse(mention_end), _)| {
        let outside = *mention_end > end;
        end = end.max(*mention_end);
        outside
    });
    let [row] = unique(mentions.into_iter().map(|(.., row)| row))[..] else {
        return None;
    };
    let row = &matrix.rows[row];
    Some(MatrixRowMatch {
        header_paragraph: matrix.header_paragraph,
        row_paragraph: row.paragraph,
        row_label: row.label.clone(),
        year,
    })
}

// ---------------------------------------------------------------------------
// Printed changes next to levels: 47.5(-4.5)

/// A level with the printed change in group 2.
fn read_level(cell: &str) -> Option<Caps<'_>> {
    re!(r"^(\d+(?:\.\d+)?)(?:\(\s*([+−-]?\d+(?:\.\d+)?)\s*\))?$").exec(cell)
}

/// The group each block of `width` year columns belongs to.
fn group_labels<'t>(table: &Table<'t>, line: &'t str, width: usize) -> Option<Vec<&'t str>> {
    let pieces: Vec<_> = match table.kind {
        Kind::Layout => return layout_group_labels(table, line, width),
        Kind::Tab => line.split('\t').collect(),
        Kind::Pipe => {
            let line = trim(line);
            let line = line.strip_prefix('|').unwrap_or(line);
            line.strip_suffix('|').unwrap_or(line).split('|').collect()
        }
    };
    let mut columns: Vec<_> = pieces.into_iter().map(trim).collect();
    if columns.len() == table.header.len() + 1 && ["", "구분", "항목"].contains(&columns[0]) {
        columns.remove(0);
    }
    if columns.len() != table.header.len() {
        return None;
    }
    let only_name = |group: &[&'t str]| {
        let names = unique(group.iter().copied().filter(|name| !name.is_empty()));
        if let [name] = names[..] { Some(name) } else { None }
    };
    columns.chunks(width).map(only_name).collect()
}

/// Printed group labels must sit over their own span of year columns.
/// A collapsed list of names alone cannot supply the missing colspans.
fn layout_group_labels<'t>(table: &Table<'t>, line: &'t str, width: usize) -> Option<Vec<&'t str>> {
    let groups = cells_of(line).filter(|row| row.kind == Kind::Layout)?;
    if groups.cells.len() * width != table.header.len() {
        return None;
    }
    // Positions count UTF-16 units and are doubled to keep the centre whole.
    let header = table.lines[table.header_line];
    let years: Vec<_> = re!(r"(?:19|20)\d{2}")
        .match_all(header)
        .iter()
        .map(|year| 2 * length(&header[..year.start()]))
        .collect();
    let mut offset = 0;
    for (name, span) in groups.cells.iter().zip(years.chunks(width)) {
        let start = offset + line[offset..].find(name)?;
        offset = start + name.len();
        let centre = 2 * length(&line[..start]) + length(name);
        if centre < *span.first()? || centre > span.last()? + 2 * 4 {
            return None;
        }
    }
    Some(groups.cells)
}

/// A printed decimal and the largest error of its rounding.
struct Decimal {
    value: f64,
    error: f64,
}

fn decimal(text: &str) -> Option<Decimal> {
    let places = text.split_once('.').map_or(0, |(_, fraction)| fraction.len());
    Some(Decimal { value: text.replace('−', "-").parse().ok()?, error: 0.5 * decimal_step(places) })
}

/// How two levels and the change printed next to the later one relate.
#[derive(PartialEq, Eq)]
enum Change {
    /// The levels differ by the printed change.
    Confirmed,
    /// The levels are equal and the printed change cannot come from rounding.
    Conflict,
    Unclear,
}

fn compare(prior: &Decimal, current: &Decimal, printed: &Decimal, in_points: bool) -> Change {
    let change = printed.value.abs();
    let tolerance = prior.error + current.error + printed.error + 1e-9;
    if change <= tolerance {
        return Change::Unclear;
    }
    if prior.value != current.value {
        let gap = (current.value - prior.value - printed.value).abs();
        return if gap <= tolerance { Change::Confirmed } else { Change::Unclear };
    }
    // Without a percentage-point label, also allow for a relative change
    // between underlying rounded rates; near zero it can be arbitrarily large.
    let rounded = 100.0 * (prior.error + current.error) / (prior.value - prior.error);
    let relative = prior.value <= prior.error || change <= rounded + printed.error + 1e-9;
    if !in_points && relative { Change::Unclear } else { Change::Conflict }
}

/// Changes printed in parentheses that conflict with the levels they follow.
pub fn change_note(document: &str, query: &str, passage: Passage) -> Option<ChangeNote> {
    let table = locate_table(document, query, passage, |cell| read_level(cell).is_some())?;
    let Table { header, values, lines, .. } = &table;
    // The same ascending years must repeat under every group.
    let width = 1 + header.iter().skip(1).position(|year| *year == header[0])?;
    let (first, groups) = (&header[..width], header.chunks(width));
    if width < 2 || !first.is_sorted_by(|a, b| a < b) || !groups.into_iter().all(|g| g == first) {
        return None;
    }

    let mut label_line = table.header_line.checked_sub(1)?;
    let has_stub = re!(r"^(?:구\s*분|항\s*목)$").test(trim(lines[label_line]));
    label_line = label_line.checked_sub(usize::from(has_stub))?;
    let labels = group_labels(&table, lines[label_line], width)?;
    let mut unit_line = label_line.checked_sub(1)?;
    if trim(lines[unit_line]).is_empty() {
        unit_line = unit_line.checked_sub(1)?;
    }
    if lines[unit_line..=table.header_line].iter().any(|line| line.contains('\u{c}')) {
        return None;
    }
    let unit = nfkc(lines[unit_line]);
    let legend = re!(
        r"^\(?\s*단위\s*:\s*%\s*[/,]\s*(?:\(\s*\)|괄호(?:\s*안)?(?:은|는)?)\s*(?:직전\s*조사\s*대비\s*)?증감(?:폭)?(?:\s*\(\s*%p\s*\))?\s*\)?$",
        "iu"
    );
    let names: Vec<_> = labels.iter().map(|label| without_spaces(&nfkc(label)).to_lowercase()).collect();
    if !legend.test(trim(&unit))
        || !labels.iter().all(|label| has_letter(label))
        || unique(&names).len() != names.len()
        || re!(r"제외|빼고").test(query)
    {
        return None;
    }
    let in_points = re!(r"%p", "iu").test(&unit);
    let mentioned = mentioned_groups(query, &names);

    let mut comparisons = Vec::new();
    let wanted = |within: &usize| table.wanted.iter().any(|year| year == header[*within]);
    for within in (1..width).filter(wanted) {
        let (mut questionable, mut confirmed) = (Vec::new(), false);
        for column in (within..values.len()).step_by(width) {
            let (before, after) = (read_level(values[column - 1])?, read_level(values[column])?);
            let Some(printed) = after.get(2) else {
                continue;
            };
            let (prior, current) = (decimal(before.get(1)?)?, decimal(after.get(1)?)?);
            if prior.value > 100.0 || current.value > 100.0 {
                return None;
            }
            match compare(&prior, &current, &decimal(printed)?, in_points) {
                Change::Confirmed => confirmed = true,
                Change::Conflict if mentioned.contains(&names[column / width]) => {
                    questionable.push(Comparison {
                        prior: year_cell(header[column - 1], column - 1, values[column - 1]),
                        current: year_cell(header[column], column, values[column]),
                        printed_change: printed.into(),
                    });
                }
                Change::Conflict | Change::Unclear => {}
            }
        }
        // Another group must show that the parentheses hold the change since that year.
        if confirmed {
            comparisons.append(&mut questionable);
        }
    }
    (!comparisons.is_empty()).then(|| ChangeNote {
        row_paragraph: table.row_paragraph,
        header_paragraph: table.header_paragraph,
        legend_paragraph: table.header_paragraph - if has_stub { 3 } else { 2 },
        comparisons,
    })
}

/// The group names a query mentions. Match the longest printed heading at a word
/// start. "비수도권" must not select "수도권", even if only the shorter heading
/// exists in the table.
fn mentioned_groups(query: &str, names: &[String]) -> Vec<String> {
    let mut longest_first: Vec<_> = names.iter().collect();
    longest_first.sort_by_key(|name| Reverse(length(name)));
    let names: Vec<_> = longest_first.into_iter().map(|name| spaced(name)).collect();
    let headings = Re::new(&format!("{WORD_START}(?:{})", names.join("|")), "u");
    let query = nfkc(query).to_lowercase();
    headings.match_all(&query).iter().map(|found| without_spaces(&nfkc(found.all()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Call a row reader with the line that has this paragraph number.
    fn at<T>(
        read: fn(&str, &str, Passage) -> Option<T>,
        document: &str,
        paragraph: usize,
        query: &str,
    ) -> Option<T> {
        let printed: Vec<_> = lines(document).into_iter().filter(|l| !trim(l).is_empty()).collect();
        let passage = Passage { paragraph: Some(paragraph), text: printed[paragraph - 1] };
        read(document, query, passage)
    }

    fn metric(document: &str, paragraph: usize, query: &str) -> Option<String> {
        Some(at(annual_metric_cell, document, paragraph, query)?.cell.value)
    }

    fn issue(document: &str, paragraph: usize, query: &str) -> Option<ScopeIssue> {
        let row = at(inspect_annual_row, document, paragraph, query).expect("a yearly row");
        assert_eq!(row.metric, None, "{query}");
        row.scope_issue
    }

    fn matrix_value(document: &str, query: &str) -> Option<String> {
        Some(find_year_matrix_cell(&parse_year_matrix(document)?, query)?.value)
    }

    fn years_and_columns(row: &YearRow) -> Vec<(&str, usize, &str)> {
        row.cells.iter().map(|c| (c.year.as_str(), c.column, c.value.as_str())).collect()
    }

    #[test]
    fn a_row_keeps_every_column_of_a_repeated_year() {
        let table = "일반 점검\t정밀 점검\n2019\t2022\t2024\t2022\n시설\t중형\t63.2\t61.0\t66.4\t51.5\n대형\t60.3\t55.2\t68.2\t53.1";
        let row = at(for_row, table, 4, "2022년 대형 점검률은?").unwrap();
        assert_eq!((row.header_paragraph, row.row_paragraph), (2, 4));
        assert_eq!(years_and_columns(&row), [("2022", 2, "55.2"), ("2022", 4, "53.1")]);
        assert_eq!(row.ambiguous_years, ["2022"]);
        for query in ["2020~2022년 현황", "올해 점검률", "2022년 8월 점검률", "2022년과 2021년 점검률"]
        {
            assert_eq!(at(for_row, table, 4, query), None, "{query}");
        }
    }

    #[test]
    fn a_row_does_not_reach_past_the_end_of_its_table() {
        for cut in ["", "주: 비교 연도 변경", "[표 2] 다른 지표", "지역\t2021\t2022", "\u{c}"] {
            let table = format!("2021\t2022\n서울\t20\t30\n{cut}\n대전\t60\t50");
            let last = lines(&table).iter().filter(|line| !trim(line).is_empty()).count();
            assert_eq!(at(for_row, &table, last, "2022년 대전"), None, "{cut:?}");
        }
    }

    #[test]
    fn a_yearly_row_answers_with_the_named_metric_in_every_layout() {
        let rows = [["발생년", "신고건수", "사망자수"], ["2023", "90", "1,402"], ["2024", "91", "1,263"]];
        let query = "2024년 사망자는 1,402명이었다는 주장이 통계와 일치하나?";
        let formats: [fn(&[&str]) -> String; 3] =
            [|c| c.join("\t"), |c| format!("| {} |", c.join(" | ")), |c| c.join("   ")];
        for format in formats {
            let table = rows.map(|cells| format(&cells)).join("\n");
            assert_eq!(metric(&table, 3, query).as_deref(), Some("1,263"));
            assert_eq!(metric(&table, 2, query), None);
        }
    }

    #[test]
    fn a_yearly_row_must_be_part_of_a_complete_table() {
        let query = "2024년 사망자 수는?";
        let table = "연도\t사망자수\t부상자수\n2023\t63\t90\n2024\t68\t95";
        assert_eq!(metric(table, 3, query).as_deref(), Some("68"));
        for tail in ["2024\t72\t98", "2025\t\t120", "2025\t90", "2025\t70\t90\t100"] {
            assert_eq!(metric(&format!("{table}\n{tail}"), 3, query), None, "{tail}");
        }
        assert_eq!(metric(&table.replace("연도", "순번"), 3, query), None);
        assert_eq!(metric(&table.replace("부상자수", "사망자 수"), 3, query), None);
    }

    #[test]
    fn a_narrower_question_is_not_answered_with_the_total() {
        let table = "연도\t사망자수\t어린이 사망자수\n2024\t350\t20";
        for query in ["2024년 여성 사망자 수는?", "2024년 사망자 중 65세 이상은 몇 명인가?"]
        {
            assert_eq!(issue(table, 2, query), Some(ScopeIssue::Population), "{query}");
        }
        for query in ["2024년 설 연휴 사망자는 몇 명이었나?", "2024년 말 사망자는?"] {
            assert_eq!(issue(table, 2, query), Some(ScopeIssue::Period), "{query}");
        }
        assert_eq!(metric(table, 2, "2024년 어린이 사망자는?").as_deref(), Some("20"));
        assert_eq!(metric(table, 2, "공식 통계에서 2024년 사망자는 몇 명인가?").as_deref(), Some("350"));
    }

    #[test]
    fn the_units_of_heading_value_and_question_must_agree() {
        for (heading, value, question) in [
            ("지원자수(명)", "300", "지원자수는 300건이었나?"),
            ("지원자수(명)", "300건", "지원자 수는 얼마인가?"),
            ("지원자수(천명)", "300", "지원자 수는 300명이었나?"),
            ("매출(억 달러)", "27억 유로", "매출은 27억 달러인가?"),
        ] {
            let table = format!("연도\t{heading}\n2025\t{value}");
            assert_eq!(issue(&table, 2, &format!("2025년 {question}")), Some(ScopeIssue::Unit));
        }
        let table = "연도\t수입중량(kg)\n2025\t3kg";
        assert_eq!(metric(table, 2, "2025년 수입중량은 3킬로그램인가?").as_deref(), Some("3kg"));
    }

    #[test]
    fn rates_and_point_changes_are_different_columns() {
        let table = "연도\t영업이익률(%)\t영업이익률 증감폭(%p)\n2024\t17.1%\t+3.6%p";
        let ask = |question: &str| metric(table, 2, &format!("2024년 영업이익률{question}"));
        assert_eq!(ask("은 몇 퍼센트였나?").as_deref(), Some("17.1%"));
        assert_eq!(ask(" 증감폭은 몇 퍼센트포인트인가?").as_deref(), Some("+3.6%p"));
        assert_eq!(ask("은 몇 %p 올랐나?"), None);
        assert_eq!(ask(" 증감폭은 몇 퍼센트인가?"), None);
    }

    #[test]
    fn traffic_deaths_need_a_table_about_traffic() {
        let query = "2024년 교통사고 사망자 수는 몇 명인가?";
        for event in ["화재건수", "산업재해건수", "사고건수"] {
            let table = format!("연도\t{event}\t사망자수\n2024\t100\t7");
            assert_eq!(issue(&table, 2, query), Some(ScopeIssue::Population), "{event}");
        }
        for events in ["교통사고건수", "사고건수\t중상자수\t경상자수\t부상신고자수"] {
            let values = "\t1".repeat(events.split('\t').count());
            let table = format!("연도\t사망자수\t{events}\n2024\t7{values}");
            assert_eq!(metric(&table, 2, query).as_deref(), Some("7"), "{events}");
        }
    }

    #[test]
    fn an_action_heading_counts_only_the_object_the_table_names() {
        let table = "연도\t지정\t취소\t확인\t보유시설수\n2020\t9\t3\t49\t108";
        let ask = |query| metric(table, 2, query);
        assert_eq!(ask("2020년에 새로 지정한 시설은 몇 곳이었나?").as_deref(), Some("9"));
        assert_eq!(ask("2020년에 취소된 시설이 2건이라는 주장은 맞나?").as_deref(), Some("3"));
        assert_eq!(ask("2020년에 취소된 인증이 2건이라는 주장은 맞나?"), None);
        assert_eq!(ask("2020년에 확인한 결과 인증서는 몇 장이었나?"), None);
    }

    #[test]
    fn a_matrix_keeps_its_lines_and_paragraph_numbers() {
        let raw = "  | 정기 작업(건) | 1,005 |   |  ";
        let source = format!(
            "\r\n  (단위: 건) \r\n| 구분 | 2022년 | 2023년도 |\r\n|:---|---:|---:|\r\n{raw}\r\n| 야간 정비 | — | +8 |\r\n"
        );
        let matrix = parse_year_matrix(&source).unwrap();
        assert_eq!(matrix.header_paragraph, 2);
        assert_eq!(matrix.years, ["2022", "2023"]);
        assert_eq!(matrix.legend, Some(Line { paragraph: 1, text: "  (단위: 건) ".into() }));
        assert_eq!((matrix.rows[0].paragraph, matrix.rows[0].text.as_str()), (4, raw));
        assert_eq!(matrix.rows[0].values, ["1,005", ""]);
        for extra in ["\n다른 설명", "\n\n구분\t2022\t2023\n다른 행\t1\t2", "\u{c}"] {
            assert_eq!(parse_year_matrix(&(source.clone() + extra)), None);
        }
    }

    #[test]
    fn a_matrix_cell_is_found_by_name_year_and_unit() {
        let table = "구분\t2021년\t2023년도\t2022\n공구 반납(건)\t31\t92\t17\n공구 대여(건)\t81\t1,270\t92";
        let query = "원표에서 2023년의 공구대여는 92건이라는 주장이 맞나?";
        let cell = find_year_matrix_cell(&parse_year_matrix(table).unwrap(), query).unwrap();
        assert_eq!((cell.row_paragraph, cell.column, cell.value.as_str()), (3, 3, "1,270"));
        assert_eq!(matrix_value(table, "2023년 공구 대여 건수는 몇 건인가요?").as_deref(), Some("1,270"));
        assert_eq!(matrix_value(table, "2023년 공구 대여(명)은 얼마였나?"), None);
        assert_eq!(matrix_value(table, "2023년 동부 공구 대여는 몇 건인가?"), None);
        let counts = "구분\t2022\t2023\n회수 건수\t20\t13";
        assert_eq!(matrix_value(counts, "2023년 회수 건수는 몇 건인가?").as_deref(), Some("13"));
        assert_eq!(matrix_value(&format!("단위: 명\n{counts}"), "2023년 회수 건수는 몇 명인가?"), None);
    }

    #[test]
    fn a_broken_matrix_is_not_read() {
        let (header, row) = ("구분\t2022\t2023", "점검(건)\t10\t21");
        assert!(parse_year_matrix(&format!("{header}\n{row}")).is_some());
        for rows in [
            format!("{header}\n{row}\n점 검(명)\t5\t9"),
            format!("구분\t2023\t2023\n{row}"),
            format!("{header}\n{row}\n유지\t10"),
            format!("{header}\n\t{row}"),
            format!("{header}\n\u{3000}\t{row}"),
            format!("{header}\n{row}\n{header}\n정비\t10\t3"),
        ] {
            assert_eq!(parse_year_matrix(&rows), None, "{rows:?}");
        }
    }

    #[test]
    fn a_caption_is_kept_and_blocks_a_direct_answer() {
        let grid = "항목\t2021\t2022\n보수(건)\t8\t9";
        let matrix = parse_year_matrix(&format!("[표 7-1] 야간 보수 합계\n{grid}")).unwrap();
        let query = "2022년 보수는 몇 건인가?";
        assert_eq!(matrix_value(grid, query).as_deref(), Some("9"));
        assert_eq!(find_year_matrix_cell(&matrix, query), None);
        assert_eq!(find_year_matrix_row(&matrix, query).unwrap().row_paragraph, 3);
        for line in ["표 4", "표 4를 참고하면", "표 4 보수 내역을 설명한다.", "표 7 단위: 건", "보수 내역"]
        {
            assert_eq!(parse_year_matrix(&format!("{line}\n{grid}")), None, "{line}");
        }
    }

    #[test]
    fn a_long_question_leads_to_the_one_row_it_names() {
        let table = "구분\t2022\t2023\n정기 정비\t7\t9\n정비\t6\t8\n반납\t11\t12\n갑\t3\t4";
        let matrix = parse_year_matrix(table).unwrap();
        let row = |query| Some(find_year_matrix_row(&matrix, query)?.row_label);
        assert_eq!(row("2023년 정기 정비 중 특수 차량에 쓰인 금액은?").as_deref(), Some("정기 정비"));
        for query in [
            "2023년 정기 정비와 정비 기록은?",
            "2023년 정비소에서 작업했나?",
            "2023년 갑은 왜 많은가?",
            "2023년 정기 정비가 전년보다 얼마나 늘었나?",
        ] {
            assert_eq!(row(query), None, "{query}");
        }
    }

    fn note(lines: &[&str], query: &str) -> Option<ChangeNote> {
        let printed = lines.iter().filter(|line| !trim(line).is_empty()).count();
        at(change_note, &lines.join("\n"), printed, query)
    }

    #[test]
    fn equal_levels_with_a_printed_change_are_noted() {
        let grid = [
            "단위: % / () 증감",
            "일반\t\t정밀\t",
            "구 분",
            "2022\t2024\t2022\t2024",
            "전체\t30.0\t35.0(+5.0)\t62.1\t62.1(−4.5)",
        ];
        let found = note(&grid, "2024년 정밀 점검률").unwrap();
        assert_eq!((found.legend_paragraph, found.header_paragraph, found.row_paragraph), (1, 4, 5));
        let [comparison] = &found.comparisons[..] else { panic!("{found:?}") };
        assert_eq!((comparison.prior.column, comparison.prior.value.as_str()), (3, "62.1"));
        assert_eq!((comparison.current.column, comparison.printed_change.as_str()), (4, "−4.5"));
        assert_eq!(note(&grid, "2024년 일반 점검률"), None);
        assert_eq!(note(&grid, "2024년 비정밀 점검률"), None);
    }

    #[test]
    fn group_labels_must_stand_over_their_columns() {
        let row = "전체   52.1   40.7   32.3(-8.4)   16.5   19.0   19.4(0.4)   55.7   47.5   47.5(-4.5)";
        let years = "      2019   2021   2023      2019   2021   2023      2019   2021   2023";
        let unit = "                           (단위: %/ (）증감)";
        let query = "2023년 성인 종합독서율은 얼마인가?";
        let labels = "             종이책                   전자책                   종합";
        let found = note(&[unit, "", labels, "구    분", years, row], query).unwrap();
        assert_eq!((found.legend_paragraph, found.comparisons[0].current.column), (1, 9));
        assert_eq!(note(&[unit, "", "종이책   전자책   종합", "구    분", years, row], query), None);
    }

    #[test]
    fn a_change_that_rounding_can_explain_is_not_noted() {
        for (prior, later) in [("45.2", "45.2(+0.1)"), ("0.1", "0.1(4.0)"), ("45.2", "43.2(+2.0)")] {
            let row = format!("계\t60.0\t59.0(-1.0)\t{prior}\t{later}");
            let grid = ["단위: % / () 증감", "일반\t\t정밀\t", "2023\t2024\t2023\t2024", &row];
            assert_eq!(note(&grid, "2024년 정밀 점검률"), None, "{later}");
        }
    }

    #[test]
    fn a_row_name_is_found_in_any_letter_case() {
        let table = "구분\t2024\t2025\npv 설비\t120\t150\nESS 설비\t30\t45";
        assert_eq!(matrix_value(table, "2025년 PV 설비는 얼마인가?").as_deref(), Some("150"));
        assert_eq!(matrix_value(table, "2025년 ess 설비는 얼마인가?").as_deref(), Some("45"));
        let matrix = parse_year_matrix(table).unwrap();
        assert_eq!(find_year_matrix_row(&matrix, "2025년 PV 설비 현황").unwrap().row_paragraph, 2);
        assert_eq!(mentioned_groups("PV 설비 비율", &["pv설비".to_owned()]), ["pv설비"]);
    }
}
