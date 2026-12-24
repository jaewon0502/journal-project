//! Port of `tools/rust_parity/reference/evidence-trend.js`: locate comparable
//! annual changes in layout-preserving text. A hit is a source row with labelled
//! years, never a verdict about the article or its publication date.

use crate::js::{self, Caps, Re};
use crate::re;
use crate::source::{Row, lines};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

/// What the search found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Candidates,
    /// The rows start after the first year of the claimed record.
    PartialSeries,
    NeedsContext,
    /// Not an annual change question: use the ordinary finder.
    Ordinary,
}

/// Why the search needs more context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    ComparisonUnit,
    MissingSubject,
    NoSeries,
    RecordPeriod,
}

/// Percent or percentage points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RateUnit {
    #[serde(rename = "%")]
    Percent,
    #[serde(rename = "%p")]
    Point,
}

/// A printed number under a year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YearValue {
    pub year: i32,
    pub value: String,
}

/// A printed difference from the year before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    #[serde(flatten)]
    pub at: YearValue,
    pub unit: RateUnit,
}

/// Two adjacent annual rates of one population.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnualRate {
    pub population: String,
    pub measure: String,
    pub requested_unit: RateUnit,
    pub header_paragraph: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change_paragraph: Option<usize>,
    pub previous: YearValue,
    pub current: YearValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
}

/// Years the claim mentions and the row does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearCoverage {
    pub missing_years: Vec<i32>,
}

/// A source row with the years of its columns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendRow<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub context: Vec<Row<'t>>,
    pub years: Vec<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year_coverage: Option<YearCoverage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annual_rate: Option<AnnualRate>,
}

/// The answer of [`find`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendSearch<'t> {
    pub hits: Vec<TrendRow<'t>>,
    pub used_article_context: bool,
    pub needs_publication_date: bool,
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
}

fn group<'t>(found: &Caps<'t>, i: usize) -> &'t str {
    found.get(i).unwrap_or_default()
}

/// A run of digits as a number. The result saturates: longer runs equal no year
/// and fit no table.
fn integer(digits: &str) -> i32 {
    digits.parse().unwrap_or(i32::MAX)
}

/// The year in group 1 of every match.
fn years_in(pattern: &Re, text: &str) -> Vec<i32> {
    pattern.match_all(text).iter().map(|found| integer(group(found, 1))).collect()
}

fn includes_all(years: &[i32], wanted: &[i32]) -> bool {
    wanted.iter().all(|year| years.contains(year))
}

fn change_label() -> &'static Re {
    re!(r"(?:전년\s*대비\s*)?(?:증감(?:액|분)?|증가분|감소분|순증(?:가)?)")
}

fn count_unit() -> &'static Re {
    re!(r"(천만|백만|조|억|만|천|백)?\s*(명|가구|건|원|톤|대)(?=[\s),/·:：]|$)")
}

fn subannual() -> &'static Re {
    re!(r"분기|반기|누계|월별|월간|\d+\s*월")
}

/// `<year>년 이후 <n>년 만의 최대`: group 1 is the year, group 2 the span.
fn historical_start() -> &'static Re {
    re!(
        r"((?:19|20)\d{2})\s*년\s*(?:\([\d.,\s천백만억조명건원가구톤대]+\)\s*)?(?:이후|이래)\s*(?:(\d+)\s*년\s*만(?:의|에)\s*)?(?:최대|최소|최고|최저)"
    )
}

fn scale(name: Option<&str>) -> f64 {
    match name {
        Some("백") => 1e2,
        Some("천") => 1e3,
        Some("만") => 1e4,
        Some("백만") => 1e6,
        Some("천만") => 1e7,
        Some("억") => 1e8,
        Some("조") => 1e12,
        _ => 1.0,
    }
}

/// The name of the count series: the content words of the question without
/// years, amounts and words about change.
fn subject(text: &str) -> String {
    let neutral = re!(
        "^(?:올해|금년|작년|지난해|내년|해당|전년도?|연간|연도|대비|비교|증감|증가|감소|상승|하락|반토막|절반|연속|수준|규모|가량|최대|최소|전체|총계|합계|폭|폭이|수|분|년|명|명대|천|만|백만|천만|억|조|원|건|가구|톤|대|등)$"
    );
    let predicate = re!(
        "^(?:그쳤|그친|났다|났습|됐다|됐습|떨어|줄었|줄어|줄던|늘었|늘어|낮아|둔화|가속|커졌|높아|기록했|나타났|부지|감소했|증가했|감소하|증가하)"
    );
    let particle = re!("(?:으로는|으로|에서|보다|은|는|을|를|이|가|에|로)$");
    // Nouns whose last letter looks like a particle.
    let noun = re!(
        "^(?:도로|고속도로|철로|경로|진로|주가|유가|여가)$|(?:어린이|놀이|평가|물가|국가|농가|작가|단가|휴가|허가|증가|추가|참가)$"
    );
    let space = |_: &Caps| " ".to_owned();
    let first = |found: &Caps| group(found, 1).to_owned();

    // The start of a record stays available for coverage checks, separate from the name.
    let text = historical_start().replace_all(&js::nfkc(text), space);
    let text = re!(r"(?<![가-힣A-Za-z])이후(?=\s+(?:19|20)\d{2}\s*년)").replace_all(&text, space);
    let text = re!(r"((?:19|20)\d{2})년(?:에는|에도|에|은|는)")
        .replace_all(&text, |found| format!("{}년 ", group(found, 1)));
    let text =
        re!(r"(\d\s*(?:천만|백만|천|백|만|억|조)?\s*(?:명|건|원|가구|톤|대))(?:가량|\s+넘게)(?=[\s,.!?]|$)")
            .replace_all(&text, first);
    let text = re!(r"전년도?(?:와|과)\s*(?:비교하면|비교해|견주면)(?=[\s,.!?]|$)").replace_all(&text, space);
    let text = re!(r"(?:축소|확대)(?:한|된)\s*데\s*이어(?=[\s,.!?]|$)").replace_all(&text, space);
    let text = re!(r"(증가|감소|상승|하락)\s*(폭|분)")
        .replace_all(&text, |found| format!(" {} {} ", group(found, 1), group(found, 2)));

    let words = re!("[가-힣A-Za-z]+").match_all(&text);
    let names = words
        .iter()
        .map(|word| match word.all() {
            whole if noun.test(whole) => whole.to_owned(),
            word => particle.replace_first(word, |_| String::new()),
        })
        .filter(|word| js::length(word) > 1 && !neutral.test(word) && !predicate.test(word));
    js::unique(names).concat()
}

/// A count in the text. `low..high` is a range for a form such as `2만 명대`.
struct Amount<'t> {
    unit: &'t str,
    year: Option<i32>,
    low: f64,
    high: f64,
}

impl Amount<'_> {
    fn covers(&self, value: f64) -> bool {
        if self.low == self.high { value == self.low } else { value >= self.low && value < self.high }
    }
}

fn count_amounts(text: &str) -> Vec<Amount<'_>> {
    // Read number-scale components once, including mixed forms such as 3만 5천 명.
    let component = re!(r"(\d[\d,]*(?:\.\d+)?)\s*(천만|백만|조|억|만|천|백)?\s*(명|가구|건|원|톤|대)?(대)?");
    let year_before = re!(r"((?:19|20)\d{2})년(?:에는|에|은|는)?\s*$");
    let mut amounts = Vec::new();
    let (mut sum, mut year) = (0.0, None);
    // Where the next component of the same amount must start.
    let mut until = None;
    for found in component.match_all(text) {
        if until != Some(found.start()) {
            sum = 0.0;
            year = year_before
                .exec(js::before(text, found.start(), 16))
                .map(|preceding| integer(group(&preceding, 1)));
        }
        let number = group(&found, 1).replace(',', "");
        let factor = scale(found.get(2));
        sum += number.parse::<f64>().unwrap_or(f64::NAN) * factor;
        until = (found.get(2).is_some() && found.get(3).is_none()).then_some(found.end());
        if let Some(unit) = found.get(3) {
            let decimals = number.split_once('.').map_or(0, |(_, fraction)| fraction.len());
            let high = if found.get(4).is_some() { sum + factor * js::decimal_step(decimals) } else { sum };
            amounts.push(Amount { unit, year, low: sum, high });
        }
    }
    amounts
}

/// Read a header of ascending years. A two-digit year needs the year of the page.
fn year_header(text: &str, page_year: Option<i32>) -> Option<Vec<i32>> {
    let text = re!(r"^\s*(?:구분|연도|항목)\s*").replace_first(&js::nfkc(text), |_| String::new());
    let fields: Vec<&str> =
        re!(r"[\s|]+").split(&text).into_iter().filter(|field| !field.is_empty()).collect();
    if fields.len() < 2 {
        return None;
    }
    let mut years: Vec<i32> = Vec::new();
    for field in fields {
        let found = re!(r"^(?:((?:19|20)\d{2})|['‘’](\d{2}))년?$").exec(field)?;
        let year = match found.get(2) {
            Some(short) => full_year(integer(short), page_year?),
            None => integer(group(&found, 1)),
        };
        if years.last().is_some_and(|last| *last >= year) {
            return None;
        }
        years.push(year);
    }
    Some(years)
}

/// The year ending in two digits that lies within 50 years of the page.
fn full_year(short: i32, page_year: i32) -> i32 {
    let year = page_year / 100 * 100 + short;
    if year > page_year + 50 {
        year - 100
    } else if year < page_year - 50 {
        year + 100
    } else {
        year
    }
}

/// A table row: a label and one number for each year.
struct DataRow {
    label: String,
    values: Vec<f64>,
}

fn data_row(text: &str, count: usize) -> Option<DataRow> {
    let fields = re!(r"\s+").split(js::trim(text));
    let split = fields.len().checked_sub(count).filter(|at| *at > 0)?;
    let (label, cells) = fields.split_at(split);
    let values = cells.iter().map(|cell| cell_value(cell)).collect::<Option<_>>()?;
    let label = label.join(" ");
    let unclear = re!(r"\d\s*$").test(&label) || re!("[。!?]").test(&label);
    (!unclear).then_some(DataRow { label, values })
}

fn cell_value(cell: &str) -> Option<f64> {
    // Some annual reports print all differences in parentheses; a literal minus sign still matters.
    let found = re!(r"^\(?([+△−-]?\d[\d,]*(?:\.\d+)?)\)?$").exec(cell)?;
    group(&found, 1).replace(',', "").replace(['△', '−'], "-").parse().ok()
}

/// The series name in a row label. Qualifiers such as 방문객(외국인) stay. Only
/// measurement labels and change notation may be removed from parentheses.
fn label_name(label: &str) -> String {
    let remove = |_: &Caps| String::new();
    let unit = re!(r"^(?:천만|백만|조|억|만|천|백)?\s*(?:명|가구|건|원|톤|대)$");
    let label = re!(r"\(([^)]*)\)").replace_all(label, |found| {
        re!("[,·/]")
            .split(group(found, 1))
            .into_iter()
            .map(|part| js::trim(&change_label().replace_first(part, remove)).to_owned())
            .filter(|part| !unit.test(part))
            .collect()
    });
    let label = change_label().replace_first(&label, remove);
    let label = re!(r"(?:전년\s*대비|[^가-힣A-Za-z0-9])").replace_all(&label, remove);
    re!("^(?:전체|합계|총계)").replace_first(&label, remove)
}

/// A unit and its scale, such as 만 and 명.
struct Unit {
    name: String,
    scale: f64,
}

fn unit_in(text: &str) -> Option<Unit> {
    count_unit()
        .exec(text)
        .map(|found| Unit { name: group(&found, 2).to_owned(), scale: scale(found.get(1)) })
}

/// The unit of a whole table, when its unit line names only one.
fn table_unit(unit_line: Option<Row>) -> Option<Unit> {
    let text = unit_line?.text;
    re!(r"^[（(]?단\s*위\s*[:：]\s*(?:천만|백만|조|억|만|천|백)?\s*(?:명|가구|건|원|톤|대)\s*[)）]?$")
        .test(js::trim(text))
        .then(|| unit_in(text))?
}

/// A row of years and the lines above it that qualify the table.
#[derive(Clone)]
struct YearHeader<'t> {
    row: Row<'t>,
    years: Vec<i32>,
    period: String,
    unit_line: Option<Row<'t>>,
    caption: Option<Row<'t>>,
}

/// A row of annual changes in a count.
struct Series<'t> {
    row: Row<'t>,
    header: YearHeader<'t>,
    identity: String,
    values: Vec<f64>,
    unit: Unit,
    context: Vec<Row<'t>>,
}

impl Series<'_> {
    /// How many amounts of the article the row shows.
    fn overlap(&self, amounts: &[Amount]) -> usize {
        let shows = |amount: &Amount| {
            self.values.iter().zip(&self.header.years).any(|(value, year)| {
                amount.year.is_none_or(|wanted| wanted == *year)
                    && amount.covers(value.abs() * self.unit.scale)
            })
        };
        amounts.iter().filter(|amount| shows(amount)).count()
    }
}

/// Read a row of changes. A row such as `(전년대비 증감, 천명)` takes its name and
/// unit from the row above.
fn change_series<'t>(
    row: Row<'t>,
    data: &DataRow,
    header: &YearHeader<'t>,
    previous: Option<&(DataRow, Row<'t>)>,
) -> Option<Series<'t>> {
    if !change_label().test(&data.label)
        || re!("(?:율|률|%|퍼센트)").test(&data.label)
        || subannual().test(&header.period)
    {
        return None;
    }
    let name = label_name(&data.label);
    let inherited = previous.filter(|_| name.is_empty());
    let unit = unit_in(&data.label)
        .or_else(|| unit_in(&inherited?.0.label))
        .or_else(|| table_unit(header.unit_line))?;
    let identity = inherited.map_or(name, |(above, _)| label_name(&above.label));
    let context = [header.caption, header.unit_line, Some(header.row), inherited.map(|(_, row)| *row)];
    (!identity.is_empty()).then(|| Series {
        row,
        header: header.clone(),
        identity,
        values: data.values.clone(),
        unit,
        context: context.into_iter().flatten().collect(),
    })
}

fn annual_rows(text: &str) -> Vec<Series<'_>> {
    let mut series = Vec::new();
    let mut paragraph = 0;
    let (mut page_year, mut period) = (None, String::new());
    let (mut unit_line, mut caption) = (None, None);
    let mut header: Option<YearHeader> = None;
    let mut previous: Option<(DataRow, Row)> = None;
    for raw in lines(text) {
        if raw.contains('\u{c}') {
            (page_year, unit_line, caption, header, previous) = (None, None, None, None, None);
            period.clear();
        }
        if js::trim(raw).is_empty() {
            continue;
        }
        paragraph += 1;
        let row = Row { paragraph, text: raw };
        let line = js::nfkc(js::trim(raw));
        if let Some(years) = year_header(&line, page_year) {
            header = Some(YearHeader { row, years, period: period.clone(), unit_line, caption });
            previous = None;
            continue;
        }
        if let Some(header) = &header
            && let Some(data) = data_row(&line, header.years.len())
        {
            series.extend(change_series(row, &data, header, previous.as_ref()));
            previous = Some((data, row));
            continue;
        }
        (header, previous) = (None, None);
        if re!(r"^[（(]?단\s*위\s*[:：]").test(&line) {
            unit_line = Some(row);
            continue;
        }
        unit_line = None;
        caption = re!(r"^[<〈【[]").test(&line).then_some(row);
        if !re!("^[□○●-]").test(&line) && !re!("[.!?。]$").test(&line) && js::length(&line) < 100 {
            if let Some(year) = re!(r"((?:19|20)\d{2})년").exec(&line) {
                page_year = Some(integer(group(&year, 1)));
            }
            if subannual().test(&line) || re!(r"연간|연도별|연도\s?추이").test(&line) {
                period = line;
            }
        }
    }
    series
}

fn normalize_rate(text: &str) -> String {
    js::nfkc(text).replace(['∼', '–'], "~")
}

fn compact(text: &str) -> String {
    let text = text.replace(js::is_space, "");
    re!(r"(?<=\d)-(?=\d)").replace_all(&text, |_| "~".to_owned())
}

/// A question about the change of one rate between two adjacent years.
struct RateQuestion {
    current: i32,
    previous: i32,
    population: String,
    measure: String,
    requested_unit: RateUnit,
}

fn rate_question(question: &str, article_context: &str) -> Option<RateQuestion> {
    let query = normalize_rate(question);
    let relative = re!(r"상대\s*(?:변화율|증가율|감소율)|상대(?:적으로)?\s*(?=\d+(?:\.\d+)?\s*(?:%|퍼센트))");
    let points = re!(r"(?:%|퍼센트)\s*(?:포인트|p)", "iu").test(&query);
    let requested_unit = match (relative.test(&query), points) {
        (true, false) => RateUnit::Percent,
        (false, true) => RateUnit::Point,
        _ => return None,
    };
    let age =
        re!(r"(\d{1,3}\s*(?:세\s*(?:이상|이하)|[~∼–-]\s*\d{1,3}\s*세))\s*(고용률|실업률|경제활동참가율)")
            .exec(&query)?;
    if re!(r"[가-힣\d]$").test(&query[..age.start()]) {
        return None;
    }
    if requested_unit == RateUnit::Point && states_plain_percent(&query) {
        return None;
    }
    // Only a year in the surrounding article can supply a missing time anchor.
    // An added location, denominator or subgroup calls for manual matching.
    let context = normalize_rate(article_context);
    let context = Some(js::trim(&context)).filter(|text| !text.is_empty() && *text != js::trim(&query));
    let anchor = match context {
        Some(text) => Some(integer(group(&re!(r"^((?:19|20)\d{2})년(?:\s*연간)?$").exec(text)?, 1))),
        None => None,
    };
    if has_other_terms(&query, age.all(), relative) {
        return None;
    }

    let mut years = js::unique(years_in(re!(r"((?:19|20)\d{2})\s*년"), &query));
    if let Some(anchor) = anchor.filter(|year| !years.contains(year)) {
        if !years.is_empty() {
            return None;
        }
        years.push(anchor);
    }
    let rate = |previous| RateQuestion {
        current: previous + 1,
        previous,
        population: compact(group(&age, 1)),
        measure: group(&age, 2).to_owned(),
        requested_unit,
    };
    if let [year] = years[..] {
        return re!(r"전년(?:도)?\s*(?:보다|대비|에\s*비해)").test(&query).then(|| rate(year - 1));
    }
    match years_in(re!(r"((?:19|20)\d{2})\s*년\s*(?:보다|대비|에\s*비해)"), &query)[..] {
        [baseline] if years.len() == 2 && years.contains(&(baseline + 1)) => Some(rate(baseline)),
        _ => None,
    }
}

/// Whether a percentage other than a level (`99.9%로`) stands beside the points.
fn states_plain_percent(query: &str) -> bool {
    re!(r"(?:%|퍼센트)(?:\s*(포인트|p))?", "iu")
        .match_all(query)
        .iter()
        .any(|unit| unit.get(1).is_none() && !re!(r"^\s*(?:로|였)").test(unit.rest()))
}

/// Whether the question holds words beyond the rate, its years and the change.
fn has_other_terms(query: &str, age: &str, relative: &Re) -> bool {
    let remove = |_: &Caps| String::new();
    let text = relative.replace_first(&query.replacen(age, "", 1), remove);
    let text = re!(r"(?:19|20)\d{2}\s*년").replace_all(&text, remove);
    let text = re!(r"(?:\d+(?:\.\d+)?\s*)?(?:%|퍼센트)\s*(?:포인트|p)?", "iu").replace_all(&text, remove);
    let text = re!(
        "(?:증가|상승|감소|하락)(?:했(?:습니다|습니까|나요|는지|다는|다|나)|한)?|(?:올랐|내렸)(?:습니다|습니까|나요|는지|다|나)|떨어졌(?:습니다|다|나)|바뀌었(?:습니다|다|나)|전년(?:도)?|연간|대비|보다|비해|얼마나|얼마|였나요|였나|차이는|몇|은|는|이|가|로|에|와|과|의|인가요|인가"
    )
    .replace_all(&text, remove);
    !re!(r"^[\s.,?!·]*$").test(&text)
}

/// The years of a rate table and the columns of the two years in question.
struct RateHeader<'t> {
    row: Row<'t>,
    years: Vec<i32>,
    previous: usize,
    current: usize,
}

/// Progress through a document while looking for one rate.
struct RateScan<'t, 'q> {
    ask: &'q RateQuestion,
    new_page: bool,
    /// Year of the last annual title. It carries over to a continuation page.
    section_year: Option<i32>,
    /// Year of the section being read, or `None` outside a recognised one.
    annual_year: Option<i32>,
    header: Option<RateHeader<'t>>,
    page_title: Option<Row<'t>>,
    /// The page title above the last matching rate row.
    level_title: Option<Row<'t>>,
    /// A rate row whose change row should come next.
    waiting: Option<TrendRow<'t>>,
    /// A rate row that ended without a printed change.
    level_only: Option<TrendRow<'t>>,
    matching_rows: usize,
    hits: Vec<TrendRow<'t>>,
}

fn is_section_heading(line: &str) -> bool {
    re!(r"^(?:[가-하]|\d+)\.\s*(?:취업자\s*(?:동향|및\s*고용률)|실업자\s*(?:동향|및\s*실업률)|경제활동참가율)$")
        .test(line)
}

fn is_rate_caption(line: &str) -> bool {
    re!(r"^(?:[<〈]\s*(?:고용률|실업률|경제활동참가율)(?:\s*추이)?\s*[>〉]|[（(]?단\s*위\s*[:：]\s*[%pP,\s]+[)）]?)$")
        .test(line)
}

/// The employment table also prints a count series before its rate series.
fn is_count_row(line: &str) -> bool {
    re!(r"^(?:취\s*업\s*자|실\s*업\s*자|경제활동인구)\s*\(\s*천명\s*\)\s+[+−△\d,.-][\s+−△\d,.-]*$").test(line)
        || re!(r"^\(전년\s*대비\s*증감,\s*(?:천|만)?명\)\s+[\s\d,().+−△-]+$").test(line)
}

impl<'t, 'q> RateScan<'t, 'q> {
    fn new(ask: &'q RateQuestion) -> Self {
        Self {
            ask,
            new_page: true,
            section_year: None,
            annual_year: None,
            header: None,
            page_title: None,
            level_title: None,
            waiting: None,
            level_only: None,
            matching_rows: 0,
            hits: vec![],
        }
    }

    fn turn_page(&mut self) {
        self.level_only = self.waiting.take().or(self.level_only.take());
        self.header = None;
        self.page_title = None;
        self.new_page = true;
    }

    /// `line` is the normalized text of `row`.
    fn read(&mut self, row: Row<'t>, line: &str) {
        let title = re!(
            r"^(?:[<〈]\s*)?((?:19|20)\d{2})\s*년\s*연간\s*(?:고용동향|고용통계|고용률|실업률|경제활동참가율|통계)(?:\s*\(요약\))?\s*[>〉]?$"
        )
        .exec(line);
        if self.new_page {
            if title.is_none() && !is_section_heading(line) {
                self.section_year = None;
            }
            self.annual_year = self.section_year;
        }
        self.new_page = false;
        if let Some(title) = title {
            self.section_year = Some(integer(group(&title, 1)));
            self.annual_year = self.section_year;
            self.page_title = Some(row);
            self.header = None;
            self.waiting = None;
            return;
        }
        let Some(annual_year) = self.annual_year else {
            return;
        };
        if let Some(years) = year_header(line, Some(annual_year)) {
            self.header = self.rate_header(row, years, annual_year);
            self.waiting = None;
        } else if let Some(header) = self.header.take() {
            if self.read_table_row(row, line, &header) {
                self.header = Some(header);
            } else if !is_rate_caption(line) && !is_section_heading(line) {
                self.annual_year = None;
            }
        } else if !is_section_heading(line)
            && !is_rate_caption(line)
            && !re!("^[□○●※-]").test(line)
            && !re!("(?:하였음|했음|되었음|됨|였음|[.!?。])$").test(line)
        {
            // A different, unrecognised section or table must establish its own scope.
            self.annual_year = None;
        }
    }

    fn rate_header(&self, row: Row<'t>, years: Vec<i32>, annual_year: i32) -> Option<RateHeader<'t>> {
        let column = |wanted| years.iter().position(|year| *year == wanted);
        let (previous, current) = (column(self.ask.previous)?, column(self.ask.current)?);
        let fits = current == previous + 1 && years.last().is_some_and(|last| *last <= annual_year);
        fits.then_some(RateHeader { row, years, previous, current })
    }

    /// Read a row below a year header. Returns whether the header still applies:
    /// unrelated rows and new captions cannot carry it forward.
    fn read_table_row(&mut self, row: Row<'t>, line: &str, header: &RateHeader<'t>) -> bool {
        let change = re!(r"^\(\s*전년\s*대비\s*증감\s*,\s*%\s*p\s*\)\s+(.+)$", "iu").exec(line);
        let level = re!(
            r"^(\d{1,3}\s*(?:세\s*(?:이상|이하)|[~∼–-]\s*\d{1,3}\s*세))\s*(고용률|실업률|경제활동참가율)\s*\(\s*%\s*\)\s+(.+)$"
        )
        .exec(line);
        let waiting = self.waiting.take();
        if let (Some(change), Some(rate)) = (&change, &waiting) {
            self.hits.extend(with_change(rate, row, group(change, 1), header));
        }
        // The previous population's row ended without a printed change. A new
        // named rate row or end of input is different from an unreadable change row.
        if level.is_some() && waiting.is_some() {
            self.level_only = waiting;
        }
        if let Some(level) = &level {
            self.read_level(row, level, header);
        }
        level.is_some() || change.is_some() || is_count_row(line)
    }

    /// Keep a rate row when it is about the population and measure in question.
    fn read_level(&mut self, row: Row<'t>, level: &Caps, header: &RateHeader<'t>) {
        let ask = self.ask;
        if compact(group(level, 1)) != ask.population || group(level, 2) != ask.measure {
            return;
        }
        self.matching_rows += 1;
        let values = re!(r"\s+").split(group(level, 3));
        let is_rate = |value: &&str| {
            re!(r"^\d+(?:\.\d+)?$").test(value) && value.parse::<f64>().is_ok_and(|rate| rate <= 100.0)
        };
        if values.len() != header.years.len() || !values.iter().all(is_rate) {
            return;
        }
        self.level_title = self.page_title;
        self.waiting = Some(TrendRow {
            row,
            matched: vec![ask.population.clone(), ask.measure.clone()],
            context: vec![header.row],
            years: header.years.clone(),
            year_coverage: None,
            annual_rate: Some(AnnualRate {
                population: ask.population.clone(),
                measure: ask.measure.clone(),
                requested_unit: ask.requested_unit,
                header_paragraph: header.row.paragraph,
                change_paragraph: None,
                previous: YearValue { year: ask.previous, value: values[header.previous].to_owned() },
                current: YearValue { year: ask.current, value: values[header.current].to_owned() },
                change: None,
            }),
        });
    }

    fn finish(self) -> Vec<TrendRow<'t>> {
        // The same scope may occur in multiple sections. Do not choose between differing series.
        if self.matching_rows != 1 {
            return vec![];
        }
        if !self.hits.is_empty() {
            return self.hits;
        }
        let level = self.waiting.or(self.level_only).filter(|_| self.ask.requested_unit == RateUnit::Percent);
        level
            .into_iter()
            .map(|mut level| {
                level.context.splice(0..0, self.level_title);
                level
            })
            .collect()
    }
}

/// The rate row together with the change printed below it.
fn with_change<'t>(
    rate: &TrendRow<'t>,
    row: Row<'t>,
    cells: &str,
    header: &RateHeader<'t>,
) -> Option<TrendRow<'t>> {
    let cells =
        re!(r"\(\s*([+−△-]?\d+(?:\.\d+)?)\s*\)").replace_all(cells, |found| group(found, 1).to_owned());
    let numbers = re!(r"\s+").split(&cells);
    let readable = numbers.len() == header.years.len()
        && numbers.iter().all(|number| re!(r"^[+−△-]?\d+(?:\.\d+)?$").test(number));
    let annual_rate = rate.annual_rate.clone().filter(|_| readable)?;
    let at = YearValue { year: annual_rate.current.year, value: numbers[header.current].to_owned() };
    Some(TrendRow {
        context: vec![header.row, row],
        annual_rate: Some(AnnualRate {
            change_paragraph: Some(row.paragraph),
            change: Some(Change { at, unit: RateUnit::Point }),
            ..annual_rate
        }),
        ..rate.clone()
    })
}

fn comparable_rates<'t>(text: &'t str, ask: &RateQuestion) -> Vec<TrendRow<'t>> {
    let mut scan = RateScan::new(ask);
    let mut paragraph = 0;
    for raw in lines(text) {
        if raw.contains('\u{c}') {
            scan.turn_page();
        }
        if js::trim(raw).is_empty() {
            continue;
        }
        paragraph += 1;
        scan.read(Row { paragraph, text: raw }, &normalize_rate(js::trim(raw)));
    }
    scan.finish()
}

fn stated_years(text: &str) -> Vec<i32> {
    // Korean ranges often print 년 only after the second endpoint.
    years_in(re!(r"((?:19|20)\d{2})(?=\s*년|\s*(?:[~～∼–—-]|부터|에서)\s*(?:19|20)\d{2}\s*년)"), text)
}

fn title_fits_metric(title: &str, metric: &str) -> bool {
    // A row labelled simply '이용자' can sit in a table whose caption supplies
    // a city or a population. Keep unknown title words for ordinary source review.
    let general = re!(
        "^(?:연간|연도별|연도|서비스|이용|요약|지표|자료|통계|추이|현황|동향|고용동향|고용률|실업률|경제활동참가율|구분|표|전체|총계|합계)$"
    );
    let title = re!(r"(?:19|20)\d{2}\s*년").replace_all(title, |_| String::new());
    re!("[가-힣A-Za-z0-9]+")
        .match_all(&title)
        .iter()
        .all(|word| general.test(word.all()) || metric.contains(word.all()))
}

/// The claimed record: `2001년 이후 20년 만의 최대`.
struct History {
    start_years: Vec<i32>,
    /// Years of the records whose span is given.
    record_years: Vec<i32>,
}

/// `None` when the clause gives the record a year that contradicts its span.
fn read_history(query: &str) -> Option<History> {
    let mut history = History { start_years: vec![], record_years: vec![] };
    for record in historical_start().match_all(query) {
        let start = integer(group(&record, 1));
        history.start_years.push(start);
        let Some(span) = record.get(2) else { continue };
        let year = start.saturating_add(integer(span));
        let clause = re!(r"((?:19|20)\d{2})\s*년(?:에는|에도|에|은|는)\s*[^년.!?;\n]*$")
            .exec(&query[..record.start()]);
        if clause.is_some_and(|clause| integer(group(&clause, 1)) != year) {
            return None;
        }
        history.record_years.push(year);
    }
    Some(history)
}

/// How many years of data a claim about consecutive changes needs.
fn years_needed(text: &str) -> usize {
    match re!(r"(\d+)\s*년\s*연속").exec(text) {
        Some(found) => group(&found, 1).parse().unwrap_or(usize::MAX).saturating_add(1),
        None if re!(r"두\s*해\s*연속").test(text) => 3,
        None => 2,
    }
}

/// The outcome of a search before the common fields are added.
enum Outcome<'t> {
    Found(State, Vec<TrendRow<'t>>),
    NeedsContext(Reason),
    Ordinary,
}

fn find_counts<'t>(document: &'t str, query: &str, article_context: &str, combined: &str) -> Outcome<'t> {
    let trend_words = re!(r"(?:증가|감소|상승|하락)\s*(?:폭|분)|증감|반토막|절반|연속.{0,16}(?:둔화|가속)");
    let ratio = re!("%|퍼센트|증가율|감소율");
    if !trend_words.test(query) || subannual().test(combined) || ratio.test(query) {
        return Outcome::Ordinary;
    }
    if ratio.test(article_context) {
        return if count_amounts(query).is_empty() {
            Outcome::Ordinary
        } else {
            Outcome::NeedsContext(Reason::ComparisonUnit)
        };
    }
    // A numeric age restriction cannot be discarded by the Korean word tokenizer.
    // Leave scoped subgroup searches to the ordinary finder until parsed exactly.
    // 215대 counts vehicles, and 20대 may be an age group.
    if re!(r"(?:\d\s*세|(?<![\d,.])[1-9]0\s*대)(?=\s|[가-힣]|$)").test(combined) {
        return Outcome::Ordinary;
    }
    let metric = subject(combined);
    if metric.is_empty() {
        return Outcome::NeedsContext(Reason::MissingSubject);
    }
    let Some(history) = read_history(query) else {
        return Outcome::NeedsContext(Reason::RecordPeriod);
    };

    let amounts = count_amounts(combined);
    let years = stated_years(combined);
    let spans = years_in(re!(r"(\d+)\s*년\s*만(?:의|에)\s*(?:최대|최소|최고|최저)"), combined);
    let min_years = years_needed(combined);
    let fits = |item: &Series| {
        let header = &item.header;
        item.identity == metric
            && title_fits_metric(&header.period, &metric)
            && title_fits_metric(header.caption.map_or("", |caption| caption.text), &metric)
            && header.years.len() >= min_years
            && header.years.windows(2).all(|pair| pair[1] - pair[0] == 1)
            && amounts.iter().all(|amount| amount.unit == item.unit.name)
    };
    let compatible: Vec<Series> = annual_rows(document).into_iter().filter(fits).collect();

    let covers = |item: &Series| {
        let columns = &item.header.years;
        let length = columns.last().zip(columns.first()).map_or(0, |(last, first)| last - first);
        includes_all(columns, &years)
            && includes_all(columns, &history.record_years)
            && spans.iter().all(|span| length >= *span)
    };
    let covers_comparison = |item: &Series, comparison: &[i32]| {
        let columns = &item.header.years;
        includes_all(columns, comparison)
            && includes_all(columns, &history.record_years)
            && history.start_years.iter().all(|start| columns.first().is_some_and(|first| start < first))
    };
    let mut state = State::Candidates;
    let mut candidates: Vec<&Series> = compatible.iter().filter(|item| covers(item)).collect();
    if candidates.is_empty() {
        let recent = historical_start().replace_all(query, |_| " ".to_owned());
        let comparison = js::unique(stated_years(&format!("{recent} {article_context}")));
        if !history.start_years.is_empty() && comparison.len() >= 2 {
            state = State::PartialSeries;
            candidates = compatible.iter().filter(|item| covers_comparison(item, &comparison)).collect();
        }
    }
    if candidates.is_empty() {
        return Outcome::NeedsContext(Reason::NoSeries);
    }

    // Do not suppress an otherwise exact subject-year row for disagreeing with
    // the article's figures. Numeric overlap only orders eligible source rows.
    candidates.sort_by_cached_key(|item| (Reverse(item.overlap(&amounts)), item.row.paragraph));
    let missing = |item: &Series| {
        let columns = &item.header.years;
        js::unique(years.iter().copied().filter(|year| !columns.contains(year)))
    };
    let rows = candidates.into_iter().take(3).map(|item| TrendRow {
        row: item.row,
        matched: vec![item.identity.clone()],
        context: item.context.clone(),
        years: item.header.years.clone(),
        year_coverage: (state == State::PartialSeries).then(|| YearCoverage { missing_years: missing(item) }),
        annual_rate: None,
    });
    Outcome::Found(state, rows.collect())
}

/// Find annual rows that a claim about a change can be compared with.
/// `article_context` is the text around the claim, or empty.
pub fn find<'t>(document: &'t str, query: &str, article_context: &str) -> TrendSearch<'t> {
    let combined = match (query, article_context) {
        ("", text) | (text, "") => text.to_owned(),
        _ => format!("{query} {article_context}"),
    };
    let rates = rate_question(query, article_context).map(|ask| comparable_rates(document, &ask));
    let outcome = match rates {
        Some(rates) if !rates.is_empty() => Outcome::Found(State::Candidates, rates),
        _ => find_counts(document, query, article_context, &combined),
    };
    let (state, reason, hits) = match outcome {
        Outcome::Found(state, hits) => (state, None, hits),
        Outcome::NeedsContext(reason) => (State::NeedsContext, Some(reason), vec![]),
        Outcome::Ordinary => (State::Ordinary, None, vec![]),
    };
    TrendSearch {
        hits,
        used_article_context: !js::trim(article_context).is_empty(),
        needs_publication_date: re!("올해|금년|작년|지난해|내년|지난달|이달").test(&combined),
        state,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "2023년 연간 통계
< 서비스 이용 추이 >
        ’21년   ’22년   ’23년
독서실 이용자(만명, 전년대비증감)    8.4     3.8     2.1
온라인 가입자(만명, 전년대비증감)    8.4     3.8     2.1
독서실 이용자(외국인, 만명, 전년대비증감)    8.4     3.8     2.1";
    const HALVED: &str = "증가 폭이 절반 수준으로 줄었습니다.";
    const ARTICLE: &str = "2023년 독서실 이용자 증가 2만 1천 명";

    fn paragraphs(search: &TrendSearch) -> Vec<usize> {
        search.hits.iter().map(|hit| hit.row.paragraph).collect()
    }

    #[test]
    fn finds_the_row_with_the_same_subject_years_and_unit() {
        let search = find(REPORT, HALVED, ARTICLE);
        assert_eq!((search.state, search.used_article_context), (State::Candidates, true));
        assert_eq!(paragraphs(&search), [4]);
        assert_eq!(search.hits[0].years, [2021, 2022, 2023]);
        assert_eq!(search.hits[0].context.iter().map(|row| row.paragraph).collect::<Vec<_>>(), [2, 3]);
    }

    #[test]
    fn a_claim_without_a_subject_needs_context() {
        let search = find(REPORT, "올해 2만 명대로 떨어지는 등 2년 연속 증가 폭이 둔화했습니다.", "");
        assert_eq!((search.state, search.reason), (State::NeedsContext, Some(Reason::MissingSubject)));
        assert!(search.needs_publication_date);
    }

    #[test]
    fn another_period_unit_or_subgroup_is_not_comparable() {
        for altered in [
            REPORT.replace("2023년 연간 통계", "2023년 11월 통계"),
            REPORT.replace("만명,", "만건,"),
            REPORT.replace("’23년", "’25년"),
            REPORT.replace("8.4     3.8", "8.4     0.3     3.8"),
            REPORT.replace("전년대비증감", "전년대비증감률"),
            REPORT.replace("2023년 연간 통계", "1923년 연간 통계"),
            REPORT.replace("서비스", "수도권 서비스"),
        ] {
            assert_eq!(find(&altered, HALVED, ARTICLE).reason, Some(Reason::NoSeries), "{altered}");
        }
    }

    #[test]
    fn a_change_row_inherits_its_name_and_unit_only_from_the_row_above() {
        let article = "2019년 가입자 증가 1만 5천 명";
        let table = "2019년 연간 자료\n구분 2017년 2018년 2019년\n가입자(천명)   200   230   245\n";
        let change = "(전년대비 증감, 천명)     71    30    15";
        let inherited = format!("{table}{change}");
        let search = find(&inherited, HALVED, article);
        assert_eq!(paragraphs(&search), [4]);
        assert_eq!(search.hits[0].context.iter().map(|row| row.paragraph).collect::<Vec<_>>(), [2, 3]);
        for between in ["\u{c}", "다른 지표\n"] {
            assert!(find(&format!("{table}{between}{change}"), HALVED, article).hits.is_empty());
        }
    }

    #[test]
    fn numbers_of_the_article_only_order_the_rows() {
        let table = |values| format!("2021년 2022년 2023년\n수입(억원, 전년대비 증감)  {values}\n");
        let document = format!("{}\u{c}{}", table("3  5  8"), table("8  5  3"));
        let query = "수입 증가폭이 절반으로 줄었다.";
        assert_eq!(paragraphs(&find(&document, query, "2021년 8억 원 2023년 3억 원")), [4, 2]);
        assert_eq!(paragraphs(&find(&document, query, "2021년 99억 원")), [2, 4]);
    }

    #[test]
    fn reads_mixed_scales_and_open_ranges() {
        let amounts = count_amounts("2022년에는 3만 5천 명, 1.5만 명대");
        assert_eq!((amounts[0].unit, amounts[0].year, amounts[0].low), ("명", Some(2022), 35_000.0));
        assert!(amounts[0].covers(35_000.0) && !amounts[0].covers(35_001.0));
        assert_eq!(amounts[1].year, None);
        assert!(amounts[1].covers(15_999.0) && !amounts[1].covers(16_000.0));
    }

    #[test]
    fn a_long_record_reports_the_years_the_table_lacks() {
        let query = "2021년에는 8만 명가량 늘어나며 2001년(9만 명) 이후 20년 만의 최대 폭을 기록했지만, 이후 2022년 4만 명으로 축소한 데 이어 올해 2만 명대로 떨어지는 등 2년 연속 증가 폭이 둔화했다.";
        let search = find(REPORT, query, "독서실 이용자");
        assert_eq!((search.state, paragraphs(&search)), (State::PartialSeries, vec![4]));
        assert_eq!(search.hits[0].year_coverage, Some(YearCoverage { missing_years: vec![2001] }));
        let contradictory = query.replace("2001년(", "2002년(");
        assert_eq!(find(REPORT, &contradictory, "독서실 이용자").reason, Some(Reason::RecordPeriod));
        let percent = find(REPORT, query, "독서실 이용자 증가 폭 99%");
        assert_eq!(percent.reason, Some(Reason::ComparisonUnit));
    }

    const LABOUR: &str = "2024년 연간 고용동향
2. 취업자 동향
가. 취업자 및 고용률
          ’20년    ’21년    ’22년    ’23년    ’24년
취 업 자(천명)  26,904  27,273  28,089  28,416  28,576
(전년대비 증감, 천명)  (-218)  (369)  (816)  (327)  (159)
 15～64세  고용률(%)     65.9    66.5    68.5    69.2    69.5
 (전년대비 증감, %p)    (-0.9) ( 0.6) ( 2.0) ( 0.7) ( 0.3)
 15세이상  고용률(%)    60.1    60.5    62.1    62.6    62.7
 (전년대비 증감, %p)    (-0.8) ( 0.4) ( 1.6) ( 0.5) ( 0.1)";
    const POINTS: &str = "2024년 연간 15세 이상 고용률은 2023년보다 몇 퍼센트포인트 올랐나?";

    fn annual_rate(document: &str, query: &str) -> Option<AnnualRate> {
        find(document, query, "").hits.into_iter().next()?.annual_rate
    }

    #[test]
    fn links_two_adjacent_rates_to_the_printed_change_below() {
        let at = |year, value: &str| YearValue { year, value: value.to_owned() };
        let expected = AnnualRate {
            population: "15세이상".to_owned(),
            measure: "고용률".to_owned(),
            requested_unit: RateUnit::Point,
            header_paragraph: 4,
            change_paragraph: Some(10),
            previous: at(2023, "62.6"),
            current: at(2024, "62.7"),
            change: Some(Change { at: at(2024, "0.1"), unit: RateUnit::Point }),
        };
        assert_eq!(annual_rate(LABOUR, POINTS), Some(expected));
    }

    #[test]
    fn a_rate_question_about_another_scope_selects_no_cells() {
        for (from, to) in [
            ("2023년", "2022년"),
            ("연간", "12월"),
            ("연간", "여성"),
            ("15세 이상", "15세 이하"),
            ("고용률", "실업률"),
            ("퍼센트포인트", "퍼센트"),
        ] {
            assert_eq!(annual_rate(LABOUR, &POINTS.replace(from, to)), None, "{to}");
        }
        let repeated = format!("{LABOUR}\n{LABOUR}");
        assert_eq!(annual_rate(&repeated, POINTS), None);
    }

    #[test]
    fn a_relative_change_needs_only_the_two_levels() {
        let levels: Vec<&str> = LABOUR.lines().filter(|line| !line.contains("증감, %p")).collect();
        let levels = levels.join("\n");
        let relative = "2024년 연간 15세 이상 고용률은 2023년보다 상대 0.1% 증가했다.";
        let search = find(&levels, relative, "");
        let rate = search.hits[0].annual_rate.as_ref().unwrap();
        assert_eq!((rate.previous.value.as_str(), rate.current.value.as_str()), ("62.6", "62.7"));
        assert_eq!((rate.requested_unit, &rate.change), (RateUnit::Percent, &None));
        assert_eq!(search.hits[0].context.iter().map(|row| row.paragraph).collect::<Vec<_>>(), [1, 4]);
        assert_eq!(annual_rate(&levels, POINTS), None);
    }

    #[test]
    fn a_subject_keeps_nouns_that_end_like_a_particle() {
        for (text, name) in [
            ("어린이 급식 인원은 3백만 명", "어린이급식인원"),
            ("도로 사고가 2천만 건", "도로사고"),
            ("생활물가 평가가", "생활물가평가"),
            ("이용자가 정도로 늘었다", "이용자정도"),
        ] {
            assert_eq!(subject(text), name, "{text}");
        }
    }

    #[test]
    fn a_count_of_vehicles_is_no_age_group() {
        let table = "2023년 연간 통계\n        ’21년   ’22년   ’23년\n시내버스(대, 전년대비증감)    840     380     215";
        let article = |count| format!("2023년 시내버스 증가 {count}대");
        assert_eq!(paragraphs(&find(table, HALVED, &article("215"))), [3]);
        assert_eq!(find(table, HALVED, "2023년 20대 시내버스 증가").state, State::Ordinary);
    }
}
