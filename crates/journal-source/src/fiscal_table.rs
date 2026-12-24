//! Port of `tools/rust_parity/reference/evidence-fiscal-table.js`.
//!
//! Locates a printed fiscal table cell using the named row, year, measure and
//! original unit.

use crate::fiscal::{self, GOVERNMENT_BILL, Stage};
use crate::js::{Caps, Re, compact, escape, is_space, length, nfkc, trim};
use crate::re;
use crate::source::{Row, lines};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::ops::Range;

mod reserve;
pub use reserve::*;

const NUMBER: &str = r"(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?";
const SCALE: &str = "(?:(?:십|백|천)?[만억조]|[십백천])";
const RATE_BASIS: &str = "본예산|당초예산|예산현액|예산액|최종예산|추경예산";

// ---- Results ----

/// A source row to show, with the rows that give it meaning.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Passage<'t> {
    #[serde(flatten)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub context: Vec<Row<'t>>,
    #[serde(flatten)]
    pub finding: Finding,
}

/// What was read from the row.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Finding {
    /// A cell whose unit is printed.
    FiscalCell(FiscalCell),
    /// A cell whose unit could not be established.
    FiscalNavigation(CellPosition),
    /// A row of a reserve fund execution table.
    #[serde(rename = "fiscalNavigation")]
    ReserveRow(ReserveRow),
    ReserveUse(ReserveUse),
}

/// Where a cell is printed and what its headings say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellPosition {
    pub heading: String,
    pub value: String,
    /// Counted from 1, including the label columns.
    pub column: usize,
    pub row_label: String,
    pub header_paragraph: usize,
    pub year: String,
    pub stage: Stage,
    /// The printed denominator of an execution rate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub basis: Option<String>,
}

/// A cell with its printed unit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FiscalCell {
    #[serde(flatten)]
    pub position: CellPosition,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount_comparison: Option<AmountComparison>,
}

/// The claimed and printed amounts in whole won, as decimal digits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmountComparison {
    pub claim_text: String,
    pub claim_won: String,
    pub cell_won: String,
    pub same: bool,
}

/// The answer of [`lookup`]. `gap` says what to check by hand and is null for a verified cell.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lookup<'t> {
    pub gap: Option<&'static str>,
    pub passages: Vec<Passage<'t>>,
}

/// Why a cell could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gap {
    Layout,
    Scope,
    Notes,
    QueryYear,
    QueryStage,
    StageContext,
    QueryMeasure,
    Year,
    Stage,
    DuplicateColumn,
    DuplicateRow,
    Blank,
    RateColumn,
    RateMeasure,
    RateUnits,
    AmountUnits,
    NonCurrency,
}

impl Gap {
    fn message(self) -> &'static str {
        match self {
            Self::Layout => {
                "표의 행과 열을 맞출 수 없습니다. 표 하나의 연도·단계 머리글과 금액 행을 함께 확인하세요."
            }
            Self::Scope => {
                "질문의 항목과 범위가 일치하는 행을 찾지 못했습니다. 사업명·회계 구분과 추가 조건을 원표에서 확인하세요."
            }
            Self::Notes => {
                "표 제목이나 주석이 금액의 범위 또는 단위를 제한할 수 있습니다. 원표에서 해당 행에 적용되는 설명을 확인하세요."
            }
            Self::QueryYear => "조회할 회계연도 하나를 특정할 수 없습니다. 기준 연도를 확인하세요.",
            Self::QueryStage => {
                "어떤 예산 단계의 금액을 묻는지 특정할 수 없습니다. 요구액·정부안·확정 예산·결산액 등 필요한 단계를 확인하세요."
            }
            Self::StageContext => {
                "질문에서 언급한 자료의 단계와 확인할 금액의 단계가 다릅니다. 확인할 금액의 단계와 연도를 함께 지정하세요."
            }
            Self::QueryMeasure => {
                "질문의 비율이나 복수 금액을 단일 금액 셀로 확인할 수 없습니다. 원표의 지표와 단위를 확인하세요."
            }
            Self::Year => {
                "붙여 넣은 표에서 질문의 회계연도를 찾지 못했습니다. 해당 연도가 표시된 행 또는 열을 확인하세요."
            }
            Self::Stage => {
                "질문의 회계연도에 해당 예산 단계의 열을 찾지 못했습니다. 그 단계의 금액이 표시된 원표를 확인하세요."
            }
            Self::DuplicateColumn => {
                "같은 연도와 단계로 읽힐 수 있는 열이 여러 개입니다. 각 열의 상위 제목을 확인하세요."
            }
            Self::DuplicateRow => {
                "같은 연도와 항목 이름을 가진 행이 여러 개입니다. 사업 코드나 회계 구분을 확인하세요."
            }
            Self::Blank => {
                "해당 행과 열에 수치가 인쇄되지 않았습니다. 원표에서 빈칸이나 기호의 뜻을 확인하세요."
            }
            Self::RateColumn => {
                "요청한 연도와 기준의 집행률 열을 특정할 수 없습니다. 원표에 인쇄된 분모와 집행률 머리글을 확인하세요."
            }
            Self::RateMeasure => {
                "집행률 한 개를 확인하려면 연도, 항목과 기준을 지정하세요. 집행률 변화나 퍼센트포인트 차이는 비교할 두 값을 확인하세요."
            }
            Self::RateUnits => {
                "집행률 행과 열을 찾았지만 퍼센트 단위를 확인할 수 없습니다. 원표의 단위와 주석을 확인하세요."
            }
            Self::AmountUnits => {
                "해당 행과 열은 찾았지만 금액 단위를 특정할 수 없습니다. 원표의 단위와 주석을 확인하세요."
            }
            Self::NonCurrency => {
                "해당 셀에는 금액 이외의 단위가 붙어 있습니다. 원표에서 금액 열을 확인하세요."
            }
        }
    }
}

impl From<Gap> for Lookup<'_> {
    fn from(gap: Gap) -> Self {
        Self { gap: Some(gap.message()), passages: vec![] }
    }
}

// ---- Shared vocabulary ----

fn is_currency(compacted: &str) -> bool {
    re!(format!("^{SCALE}?원$")).test(compacted)
}

fn is_percent(compacted: &str) -> bool {
    matches!(compacted, "%" | "퍼센트")
}

fn is_stub(compacted: &str) -> bool {
    matches!(compacted, "구분" | "항목" | "사업" | "사업명" | "세목" | "회계구분")
}

fn is_project_heading(compacted: &str) -> bool {
    matches!(compacted, "사업" | "사업명")
}

/// Wording of a ratio or a change, which is not an amount.
fn non_amount() -> &'static Re {
    re!(r"(?:집행률|집행율|비중|비율|증감률|증감율|구성비|%|퍼센트)")
}

fn rate_terms() -> &'static Re {
    re!(format!("(?:({RATE_BASIS})(?:대비|기준|(?:을|를)?기준으로(?:한)?))?(?:예산)?집행[률율]"))
}

/// The year at the start of a compacted heading, and the text after it.
fn split_year(text: &str) -> (Option<&str>, &str) {
    match re!(r"^((?:19|20)\d{2})(?:회계연도|년도|년)?").exec(text) {
        Some(found) => (found.get(1), found.rest()),
        None => (None, text),
    }
}

/// The year of a compacted cell that holds nothing else.
fn year_only(text: &str) -> Option<&str> {
    match split_year(text) {
        (year, "") => year,
        _ => None,
    }
}

/// The stage that a compacted heading names in full.
fn heading_stage(text: &str) -> Option<Stage> {
    let headings = [
        (Stage::Request, re!(r"^(?:부처|기관)?(?:요구|요청)(?:액|안)$")),
        (Stage::Proposal, re!(r"^(?:정부안|정부(?:제출|편성)안|국회제출안|(?:정부)?예산안)$")),
        (
            Stage::Approved,
            re!(
                r"^(?:(?:국회|의회|본회의)(?:본회의)?)?(?:최종)?(?:확정(?:액|예산)|(?:의결|승인)(?:액|예산)|본예산)$"
            ),
        ),
        (Stage::Spent, re!(r"^(?:결산(?:액)?|(?:실제)?(?:집행|지출)(?:액|실적)|실제집행|실제지출)$")),
        (Stage::Budget, re!(r"^(?:예산|예산액)$")),
        (Stage::Difference, re!(r"^예산대비(?:증감액?|차액)?$")),
    ];
    headings.into_iter().find(|(_, heading)| heading.test(text)).map(|(stage, _)| stage)
}

/// How a question words a stage.
///
/// Match the whole question after removing the printed subject and fiscal wording.
/// Leftover names, dates and qualifiers can limit a total to a different population.
fn stage_wording(stage: Stage) -> &'static Re {
    match stage {
        Stage::Request => re!(r"(?:부처|기관)?(?:가|에서)?(?:요구|요청)(?:한|했던|액|안)"),
        Stage::Proposal => re!(format!(
            r"(?:정부가국회에(?:제출한|낸)|정부가제출한|정부(?:제출|편성)안|{GOVERNMENT_BILL}|국회제출안|(?:정부)?예산안)"
        )),
        Stage::Approved => re!(
            r"(?:(?:국회|의회)(?:본회의)?|본회의)?(?:에서|가|는)?(?:최종)?(?:확정(?:예산|액|된|한)|의결(?:예산|액|한|된)|통과(?:한|된)|승인(?:한|된|액)|본예산)"
        ),
        Stage::Spent => re!(
            r"(?:결산(?:기준|에서|액)?|실제로?(?:집행|지출|지급)(?:액|한)?|실제(?:집행|지출|지급)(?:액|한)?|(?:집행|지출)(?:실적|액|한))"
        ),
        Stage::Budget => re!(r"예산(?:액)?"),
        Stage::Difference => re!(r"예산대비(?:증감액?|차액)"),
        Stage::ExecutionRate => rate_terms(),
    }
}

// ---- Column headings ----

/// What a column heading says. `stage` is `None` for a separate measure, such
/// as a pending settlement, a percentage or a change since last year.
#[derive(Default)]
struct Heading {
    year: Option<String>,
    stage: Option<Stage>,
    unit: Option<String>,
    basis: Option<String>,
    unclear_rate: bool,
}

fn rate_heading(raw: &str, group_year: Option<&str>) -> Option<Heading> {
    let text = compact(raw);
    let (own_year, text) = split_year(&text);
    if group_year.is_some() && own_year.is_some() && own_year != group_year {
        return None;
    }
    let year = own_year.or(group_year).map(str::to_owned);
    if re!(r"증감|변화|차이|%p|퍼센트포인트", "iu").test(text) {
        return Some(Heading { year, ..Heading::default() });
    }
    let unit = re!(r"\((%|퍼센트)\)$").exec(text);
    let text = unit.as_ref().map_or(text, |found| &text[..found.start()]);
    // Publish only a printed rate. A formula or unknown qualifier could name another denominator.
    let suffix = re!(format!(r"^(?:예산)?집행[률율]\(({RATE_BASIS})(?:대비|기준)\)$")).exec(text);
    let terms = rate_terms().exec(text);
    let basis = [&suffix, &terms].into_iter().flatten().find_map(|found| found.get(1));
    Some(Heading {
        year,
        stage: Some(Stage::ExecutionRate),
        unit: unit.and_then(|found| found.get(1)).map(str::to_owned),
        basis: basis.map(str::to_owned),
        unclear_rate: suffix.is_none() && terms.is_none_or(|found| found.all() != text),
    })
}

/// Read a column heading, or `None` when its meaning is unknown.
///
/// Only formatting parentheses and the usual A/B/C column references are transparent.
fn heading(raw: &str, group_year: Option<&str>) -> Option<Heading> {
    if re!(r"집행[률율]").test(&compact(raw)) {
        return rate_heading(raw, group_year);
    }
    let text = nfkc(raw);
    let text = trim(&text);
    let (mut unit, mut formula) = (None, false);
    for note in re!(r"\(([^()]*)\)").match_all(text) {
        let inner = note.get(1).unwrap_or_default();
        let value = compact(inner);
        if is_currency(&value) && unit.is_none() {
            unit = Some(trim(inner).to_owned());
        } else if re!(r"^[A-Z][-−][A-Z]$").test(&value) {
            formula = true;
        } else if !re!(r"^[A-Z]$").test(&value) {
            return non_amount().test(text).then(Heading::default);
        }
    }
    let text = compact(&re!(r"\([^()]*\)").replace_all(text, |_| String::new()));
    let (own_year, text) = split_year(&text);
    if group_year.is_some() && own_year.is_some() && own_year != group_year {
        return None;
    }
    if re!(r"^(?:예산현액|당초예산|최종예산|추경예산|이월액|불용액)$").test(text)
        || non_amount().test(text)
        || re!(r"^(?:증감)?(?:전년(?:도)?대비|국회증감)(?:증감액?|차액|액)?$").test(text)
    {
        return Some(Heading::default());
    }
    let stage = heading_stage(text).filter(|stage| !formula || *stage == Stage::Difference)?;
    let year = own_year.or(group_year).map(str::to_owned);
    Some(Heading { year, stage: Some(stage), unit, ..Heading::default() })
}

// ---- Questions ----

/// Whether the text is made only of question wording.
fn only_filler(text: &str) -> bool {
    // Consume complete tokens once so a long failed match cannot backtrack across particles.
    consists_of(
        text,
        re!(
            r"^(?:예산서에서|결산서에서|원표에서|자료에서|기사에서|표에서|원표의|기사의|표의|얼마|였다는|이었다는|이었나|이었다|였다|인가요|인가|인지|이었|이에요|입니다|입니까|이라고|라고|이라는|라는|보도한|제시한|기재한|기록한|적은|쓴|였나|였던|맞는가|맞나요|맞습니까|맞나|(?:수치|금액|규모|주장|보도)(?:으로|[은는이가의를를에로])?|해당|이다|[?!.])"
        ),
    )
}

/// Whether the text splits into tokens. The token pattern starts with `^` and is never empty.
fn consists_of(text: &str, token: &Re) -> bool {
    let mut rest = text;
    while !rest.is_empty() {
        match token.exec(rest) {
            Some(found) => rest = found.rest(),
            None => return false,
        }
    }
    true
}

fn question_year() -> &'static Re {
    re!(r"(?<!\d)((?:19|20)\d{2})\s*(?:회계\s*연도|년도|년)")
}

fn claimed_amount() -> &'static Re {
    re!(format!(
        r"(?<![\d.,+−△▲▼-])[+−-]?(?:{NUMBER}[ \t]*{SCALE}[ \t]*){{0,15}}{NUMBER}(?:[ \t]*{SCALE})?[ \t]*원"
    ))
}

fn claimed_rate() -> &'static Re {
    re!(format!(r"[+−-]?{NUMBER}\s*(?:%|퍼센트)"))
}

/// A single amount quoted in a question.
struct MoneyClaim {
    /// The original spelling.
    text: String,
    won: Won,
    /// Position in the normalized question.
    at: Range<usize>,
}

struct Question {
    /// The normalized question.
    text: String,
    /// The same without white space.
    terms: String,
    stage: Option<Stage>,
    stage_conflict: bool,
    money_claim: Option<MoneyClaim>,
    basis: Option<String>,
    year: Option<String>,
    supported: bool,
    /// Something remains besides the year, the stage, amounts and question wording.
    names_item: bool,
}

fn question(original: &str) -> Option<Question> {
    let text = nfkc(original);
    if text.contains('\0')
        || !re!(format!(
            "예산|결산|총지출|총수입|일반회계|특별회계|기금|금액|사업비|재정수지|{GOVERNMENT_BILL}|요구액|확정액|집행|지출액"
        ))
        .test(&text)
        // 의원급 and 한의원 are clinics, and 이유식 is food.
        || re!(
            r"(?<![병한과])의원(?!급)|표결|몇\s*(?:명|표|건|일)|누가|누구|언제|날짜|이유(?!식)|왜|이메일|연락처|명단"
        )
        .test(&text)
    {
        return None;
    }
    let terms = compact(&text);
    let rate = rate_terms().exec(&terms);
    let stage = if rate.is_some() { Some(Stage::ExecutionRate) } else { asked_stage(&text, &terms) };
    let years = question_year().match_all(&text);
    let amounts = claimed_amount().match_all(&text);

    let (mut money_claim, mut invalid_compound) = (None, false);
    if let [amount] = amounts.as_slice() {
        match claimed_won(amount.all()) {
            Some(won) => {
                money_claim = printed_spelling(original, &text, amount).map(|spelling| MoneyClaim {
                    text: spelling,
                    won,
                    at: amount.start()..amount.end(),
                });
            }
            None => invalid_compound = re!(r"[십백천만억조][ \t]*\d").test(amount.all()),
        }
    }
    let supported = if rate.is_some() {
        amounts.is_empty()
            && claimed_rate().match_all(&text).len() <= 1
            && !re!(r"%\s*p|퍼센트\s*포인트|%\s*포인트|증감|증가|감소|상승|하락|차이|변화", "iu").test(&text)
    } else {
        amounts.len() <= 1 && !invalid_compound && !non_amount().test(&text)
    };
    let year = match years.as_slice() {
        [year] => year.get(1).map(str::to_owned),
        _ => None,
    };
    let stage_conflict = has_stage_conflict(&terms);
    let basis = rate.and_then(|found| found.get(1)).map(str::to_owned);
    let names_item = !only_filler(&remainder(&text, stage, stage_conflict));
    Some(Question { stage, stage_conflict, money_claim, basis, year, supported, names_item, terms, text })
}

/// The stage of the amount in a question that does not ask for a rate.
fn asked_stage(text: &str, terms: &str) -> Option<Stage> {
    if stage_wording(Stage::Difference).test(terms) {
        return Some(Stage::Difference);
    }
    let text = format!("{text} 예산");
    fiscal::request(&text).or_else(|| {
        let plain_budget =
            fiscal::stages(&text).is_empty() && re!(r"예산(?:액)?(?:[은는이가의을?]|$)").test(terms);
        plain_budget.then_some(Stage::Budget)
    })
}

/// Whether the question cites a document of one stage and asks for another.
///
/// A review of an earlier stage can quote later (or prior) amounts. A stage
/// identifying the source must not override a different named amount.
fn has_stage_conflict(terms: &str) -> bool {
    let source = re!(r"(결산|정부안|예산안|본예산|확정예산|요구안)(?:보고서|자료|표|서)?(?:에서|에따르면)");
    let target = source.replace_all(terms, |_| String::new());
    let explicit_budget =
        re!(r"(?<!확정|의결|본)예산액|(?<!확정|의결|본)예산(?=[은는이가을?]|$)").test(&target);
    source.match_all(terms).iter().any(|mention| {
        let cited = heading_stage(mention.get(1).unwrap_or_default());
        let others = [
            Stage::Request,
            Stage::Proposal,
            Stage::Approved,
            Stage::Spent,
            Stage::Difference,
            Stage::ExecutionRate,
        ];
        (explicit_budget && cited != Some(Stage::Budget))
            || others.into_iter().any(|stage| Some(stage) != cited && stage_wording(stage).test(&target))
    })
}

/// The compacted question without its year, amounts and stage wording.
fn remainder(text: &str, stage: Option<Stage>, stage_conflict: bool) -> String {
    let mark = |_: &Caps| "\0".to_owned();
    let how_much = |_: &Caps| "얼마".to_owned();
    let rest = question_year().replace_all(text, mark);
    let rest = claimed_amount().replace_all(&rest, mark);
    let rest = re!(r"몇\s*(?:(?:십|백|천)?(?:만|억|조)|십|백|천)?\s*원").replace_all(&rest, how_much);
    let mut rest = compact(&rest);
    if stage == Some(Stage::ExecutionRate) {
        rest = claimed_rate().replace_all(&rest, mark);
        rest = re!(r"몇(?:%|퍼센트)").replace_all(&rest, how_much);
    }
    if let Some(stage) = stage {
        rest = stage_wording(stage).replace_all(&rest, mark);
    }
    // An approval may name the object explicitly ('국회가 의결한 … 예산').
    if stage == Some(Stage::Approved) && !stage_conflict {
        rest = stage_wording(Stage::Budget).replace_all(&rest, mark);
    }
    // A particle can follow a printed row, monetary claim, year or stage once.
    // Free-standing words made of the same syllables can be place names.
    re!(r"\u0000(?:(?:에서는|에서도|에는|에도|에서|으로|[은는가의를를에로]|이(?!었|라|다|에)))?")
        .replace_all(&rest, |_| String::new())
}

/// A question about one year, one stage and a named item.
pub struct RowQuestion {
    question: Question,
    year: String,
    stage: Stage,
}

/// Read a question that identifies a monetary row, for text without a verified cell.
pub fn row_question(query: &str) -> Option<RowQuestion> {
    if length(query) > 1000 {
        return None;
    }
    question(query)?.scoped().filter(|ask| ask.stage != Stage::ExecutionRate)
}

impl Question {
    fn scoped(self) -> Option<RowQuestion> {
        if self.stage_conflict || !self.supported || !self.names_item {
            return None;
        }
        Some(RowQuestion { stage: self.stage?, year: self.year.clone()?, question: self })
    }
}

impl RowQuestion {
    /// The fiscal year asked about, as four digits.
    pub fn year(&self) -> &str {
        &self.year
    }

    /// The stage asked about.
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// The normalized question.
    pub fn text(&self) -> &str {
        &self.question.text
    }

    /// Whether the printed row label is the whole subject of the question.
    pub fn matches(&self, label: &str, project_column: bool) -> bool {
        self.matching_label(label, project_column).is_some()
    }

    /// Where the normalized question names the row.
    pub fn matching_label(&self, label: &str, project_column: bool) -> Option<Range<usize>> {
        if !re!(r"\p{L}").test(label) {
            return None;
        }
        let label = nfkc(label);
        let words = re!(r"\s+").split(trim(&label));
        if !self.question.terms.contains(&words.concat()) {
            return None;
        }
        let name = words.into_iter().map(escape).collect::<Vec<_>>().join(r"\s*");
        let suffix = if project_column { r"(?:\s*사업)?" } else { "" };
        // Detect the printed name in the original words, before removing stage vocabulary.
        // In 연구원 the last syllable is part of the name. In 예산군립도서관 the
        // opening syllables are a place name. Neither side is a disposable keyword.
        let pattern = Re::new(
            &format!(
                r"(?<![\p{{L}}\p{{N}}]){name}{suffix}(?:에서는|에는|에도|에서|으로|[은는이가의를를에로])?(?![\p{{L}}\p{{N}}])"
            ),
            "u",
        );
        let text = &self.question.text;
        pattern.match_all(text).into_iter().map(|found| found.start()..found.end()).find(|at| {
            let outside = format!("{}\0{}", &text[..at.start], &text[at.end..]);
            stage_wording(self.stage).test(&compact(&outside))
                && only_filler(&remainder(&outside, Some(self.stage), false))
        })
    }
}

// ---- Amounts in won ----

/// A whole amount in won. The digits stay decimal because a printed number may
/// have 64 characters, more than `i128` can hold.
#[derive(PartialEq, Eq)]
struct Won {
    negative: bool,
    digits: String,
}

impl Won {
    fn new(negative: bool, digits: String) -> Self {
        Self { negative: negative && digits != "0", digits }
    }
}

impl fmt::Display for Won {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}{}", if self.negative { "-" } else { "" }, self.digits)
    }
}

fn is_negative(amount: &str) -> bool {
    amount.starts_with(['−', '-'])
}

fn without_sign(amount: &str) -> &str {
    amount.strip_prefix(['+', '−', '-']).unwrap_or(amount)
}

/// The power of ten of a scale such as '천억'.
fn exponent(scale: &str) -> usize {
    let power = |c| match c {
        '십' => 1,
        '백' => 2,
        '천' => 3,
        '만' => 4,
        '억' => 8,
        '조' => 12,
        _ => 0,
    };
    scale.chars().map(power).sum()
}

/// The digits of `number` times ten to the `power`, unless that leaves a fraction.
fn whole_won(number: &str, power: usize) -> Option<String> {
    if number.len() > 64 {
        return None;
    }
    let number = number.replace(',', "");
    let (whole, decimal) = number.split_once('.').unwrap_or((&number, ""));
    let fraction = decimal.trim_end_matches('0');
    let zeros = "0".repeat(power.checked_sub(fraction.len())?);
    let digits = format!("{whole}{fraction}{zeros}");
    let digits = digits.trim_start_matches('0');
    Some(if digits.is_empty() { "0" } else { digits }.to_owned())
}

/// The value of a Korean amount such as '1조 2,300억 원'.
fn claimed_won(amount: &str) -> Option<Won> {
    let body = without_sign(amount);
    let mut rest = body.strip_suffix('원').unwrap_or(body).trim_end_matches(is_space);
    let (mut total, mut last_power) = ("0".to_owned(), None);
    while !rest.is_empty() {
        let component = re!(format!(r"^({NUMBER})(?:[ \t]*({SCALE}))?[ \t]*")).exec(rest)?;
        let number = component.get(1)?;
        let power = exponent(component.get(2).unwrap_or_default());
        let value = whole_won(number, power)?;
        rest = component.rest();
        // Each successive amount must fit strictly below the preceding scale.
        // A decimal is unambiguous only on the final component.
        if last_power.is_some_and(|last| power >= last || value.len() > last)
            || (!rest.is_empty() && number.contains('.'))
        {
            return None;
        }
        total = match last_power {
            Some(last) if total != "0" => {
                // The total so far ends in `last` zeros, which the value replaces.
                format!("{}{value:0>last$}", &total[..total.len().saturating_sub(last)])
            }
            _ => value,
        };
        last_power = Some(power);
    }
    Some(Won::new(is_negative(amount), total))
}

/// Read fullwidth ASCII as ASCII and keep the number of characters. Other
/// compatibility glyphs such as superscripts or circled digits have no monetary
/// meaning here.
fn money_glyphs(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '！'..='～' => char::from_u32(u32::from(c) - 0xfee0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        })
        .collect()
}

/// The original spelling of an amount found in the normalized question.
///
/// The project name may be compatibility-normalized to match a row. Never turn
/// e.g. 10² into 102.
fn printed_spelling(original: &str, normalized: &str, amount: &Caps) -> Option<String> {
    if original == normalized {
        return Some(amount.all().to_owned());
    }
    let glyphs = money_glyphs(original);
    let expected = length(&normalized[..amount.start()]);
    claimed_amount().match_all(&glyphs).iter().filter(|raw| raw.all() == amount.all()).find_map(|raw| {
        let start = glyphs[..raw.start()].chars().count();
        let preceding: String = original.chars().take(start).collect();
        let spelling = original.chars().skip(start).take(raw.all().chars().count());
        (length(&nfkc(&preceding)) == expected).then(|| spelling.collect())
    })
}

/// Compare the claim with the printed number, unless the amount is part of the row name.
fn compare_amount(
    claim: &MoneyClaim,
    numeric: &str,
    unit: &str,
    row: &Range<usize>,
) -> Option<AmountComparison> {
    if numeric.starts_with(['△', '▲', '▼']) || (claim.at.start < row.end && claim.at.end > row.start) {
        return None;
    }
    let unit = compact(unit);
    let printed = whole_won(without_sign(numeric), exponent(unit.strip_suffix('원').unwrap_or(&unit)))?;
    let cell = Won::new(is_negative(numeric), printed);
    Some(AmountComparison {
        claim_text: claim.text.clone(),
        claim_won: claim.won.to_string(),
        cell_won: cell.to_string(),
        same: claim.won == cell,
    })
}

// ---- Table text ----

struct PhysicalRows<'t> {
    rows: Vec<Row<'t>>,
    /// Paragraphs that start after a form feed.
    page_starts: HashSet<usize>,
}

fn physical_rows(text: &str) -> PhysicalRows<'_> {
    let (mut rows, mut page_starts) = (vec![], HashSet::new());
    for line in lines(text) {
        let paragraph = rows.len() + 1;
        if line.contains('\u{c}') {
            page_starts.insert(paragraph);
        }
        if !trim(line).is_empty() {
            rows.push(Row { text: line, paragraph });
        }
    }
    PhysicalRows { rows, page_starts }
}

impl<'t> PhysicalRows<'t> {
    /// The row after this one, when it is on the same page.
    fn below(&self, row: Row) -> Option<Row<'t>> {
        self.rows.get(row.paragraph).copied().filter(|next| !self.starts_page(next))
    }
    fn starts_page(&self, row: &Row) -> bool {
        self.page_starts.contains(&row.paragraph)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Delimiter {
    Tab,
    Pipe,
}

struct Cells<'t> {
    delimiter: Delimiter,
    cells: Vec<&'t str>,
}

/// Split a table row at its tabs or enclosing pipes. There is always one cell.
fn split_cells(line: &str) -> Option<Cells<'_>> {
    let (delimiter, cells) = if line.contains('\t') {
        (Delimiter::Tab, line.split('\t'))
    } else {
        let inner = trim(line).strip_prefix('|')?.strip_suffix('|')?;
        (Delimiter::Pipe, inner.split('|'))
    };
    Some(Cells { delimiter, cells: cells.map(trim).collect() })
}

/// A printed unit legend such as '(단위: 백만원)'.
enum Legend {
    Unit(String),
    /// Compacted units. A mixed legend alone does not assign its money unit to
    /// any one column. Empty when a unit is unknown.
    Options(Vec<String>),
}

impl Legend {
    fn into_unit(self) -> Option<String> {
        match self {
            Self::Unit(unit) => Some(unit),
            Self::Options(_) => None,
        }
    }
}

fn legend(line: &str) -> Option<Legend> {
    let line = nfkc(line);
    let inside = |found: &Caps| found.get(1).unwrap_or_default().to_owned();
    let text = re!(r"^\((.*)\)$").replace_first(trim(&line), inside);
    let text = re!(r"^\[(.*)\]$").replace_first(&text, inside);
    let value = trim(re!(r"^단\s*위\s*:\s*(.+)$").exec(&text)?.get(1)?);
    if value.is_empty() {
        return None;
    }
    let whole = compact(value);
    if is_currency(&whole) || is_percent(&whole) {
        return Some(Legend::Unit(value.to_owned()));
    }
    let units: Vec<_> = value.split([',', '·', '/']).map(compact).collect();
    let known = |unit: &String| is_currency(unit) || re!(r"^(?:%p?|퍼센트(?:포인트)?)$", "iu").test(unit);
    Some(Legend::Options(if units.iter().all(known) { units } else { vec![] }))
}

/// The currency unit printed in a legend row.
fn currency_legend(line: &str) -> Option<String> {
    legend(line)?.into_unit().filter(|unit| is_currency(&compact(unit)))
}

/// Whether the line is a plain fiscal table title.
///
/// Captions can qualify every amount in a table. Accept plain fiscal descriptions
/// only. Never borrow the caption's year, reporting stage or unit for a cell.
fn is_caption(line: &str) -> bool {
    let line = nfkc(line);
    let line = trim(&line);
    let marked =
        re!(r"^(?:\[표\s*\d+(?:[-.]\d+)*\]|〈표\s*\d+(?:[-.]\d+)*〉|<표\s*\d+(?:[-.]\d+)*>)\s*(.*)$")
            .exec(line);
    let enclosed = || re!(r"^\[([^\[\]]+)\]$|^〈([^〈〉]+)〉$|^<([^<>]+)>$").exec(line);
    let title = match marked {
        Some(found) => found.get(1),
        None => enclosed().and_then(|found| (1..=3).find_map(|i| found.get(i))),
    };
    let Some(title) = title else { return false };
    let title = re!(r"^표\d+(?:[-.]\d+)*").replace_first(&compact(title), |_| String::new());
    consists_of(
        &title,
        re!(
            r"^(?:(?:19|20)\d{2}(?:회계연도|년도|년)|총지출|총수입|재정총량|재정수지|회계연도|본예산|예산안|예산|결산|집행액|집행[률율]|집행|의결|확정|국회|정부안|부처|요구액|단계별|연도별|회계별|사업별|항목별|사업|회계|금액|심의|결과|편성|현황|내역|총괄|규모|비교|및|의|[·ㆍ,])"
        ),
    )
}

/// Whether the line only names the publisher or address of the table.
fn is_attribution(line: &str) -> bool {
    let line = nfkc(line);
    let found = re!(r"^(?:자료|출처)\s*:\s*(.+)$").exec(trim(&line));
    let Some(value) = found.and_then(|found| found.get(1)) else {
        return false;
    };
    !re!(r"단위|잠정|미확정|제외|포함|조정|수정|정정|환산|누락|오류|주석|기준|별도").test(value)
        && (re!(
            r"^[가-힣A-Za-z· ]{1,60}(?:부|처|청|회|단|원|센터|은행|공사|연구소|시청|도청|예산서|결산서|원표)$"
        )
        .test(value)
            || re!(r"^https?:\/\/[^\s]+$").test(value))
}

enum CellValue {
    Missing,
    Printed {
        /// Empty when the cell holds only a number.
        unit: String,
        /// `None` when normalization changed more than fullwidth characters.
        numeric: Option<String>,
    },
}

/// Read a cell, or `None` when it is neither blank nor a number.
fn cell_value(raw: &str) -> Option<CellValue> {
    if matches!(raw, "" | "-" | "—" | "–" | "…") {
        return Some(CellValue::Missing);
    }
    let normalized = nfkc(raw);
    let normalized = trim(&normalized);
    let parts = re!(format!("^([+−△▲▼-]?{NUMBER})(.*)$")).exec(normalized)?;
    let unit = trim(parts.get(2)?);
    if !unit.is_empty() && !is_currency(&compact(unit)) && !re!(r"^(?:%|%p|퍼센트)$", "iu").test(unit) {
        return None;
    }
    let same_glyphs = trim(&money_glyphs(raw)) == normalized;
    let numeric = parts.get(1).filter(|_| same_glyphs).map(str::to_owned);
    Some(CellValue::Printed { unit: unit.to_owned(), numeric })
}

struct Column {
    heading: Heading,
    raw: String,
    index: usize,
}

struct Header {
    delimiter: Delimiter,
    width: usize,
    /// The first column holds the year of each row.
    vertical: bool,
    /// The number of label columns.
    offset: usize,
    columns: Vec<Column>,
    /// The labels are project names.
    project_column: bool,
    /// Index of the last header row.
    last: usize,
}

fn header_rows(rows: &[Row], start: usize) -> Option<Header> {
    let top = split_cells(rows.get(start)?.text)?;
    let labels: Vec<_> = top.cells.iter().map(|cell| compact(cell)).collect();
    let (first, others) = labels.split_first()?;
    let second = others.first().map_or("", String::as_str);
    let vertical =
        re!(r"^(?:회계)?(?:연도|년도)$").test(first) && re!(r"^(?:사업명?|항목|구분)$").test(second);
    let grouped = !vertical
        && year_only(second).is_some()
        && others.iter().all(|label| label.is_empty() || year_only(label).is_some());
    if !vertical && !is_stub(first) && !(grouped && matches!(first.as_str(), "" | "회계연도")) {
        return None;
    }
    let last = start + usize::from(grouped);
    let leaf = if grouped {
        let leaf = split_cells(rows.get(last)?.text)?;
        let stub = leaf.cells.first()?;
        if leaf.delimiter != top.delimiter
            || leaf.cells.len() != labels.len()
            || (!stub.is_empty() && !is_stub(&compact(stub)))
        {
            return None;
        }
        leaf
    } else {
        top
    };
    let offset = if vertical { 2 } else { 1 };
    let mut group_year = None;
    let mut columns = vec![];
    for (index, raw) in leaf.cells.iter().enumerate().skip(offset) {
        if grouped {
            // A year heading applies until the next one.
            group_year = year_only(&labels[index]).or(group_year);
        }
        let heading = heading(raw, group_year).filter(|heading| !(vertical && heading.year.is_some()))?;
        columns.push(Column { heading, raw: (*raw).to_owned(), index });
    }
    (!columns.is_empty()).then(|| Header {
        delimiter: leaf.delimiter,
        width: labels.len(),
        vertical,
        offset,
        columns,
        project_column: is_project_heading(&labels[offset - 1]),
        last,
    })
}

// ---- Cell lookup ----

/// Find the cell that answers the question in a pasted table.
///
/// `None` means that the text is no fiscal table or the query no fiscal
/// question, so the ordinary search applies.
pub fn lookup<'t>(text: &'t str, query: &str) -> Option<Lookup<'t>> {
    match locate_cell(text, query) {
        Ok(passage) => passage.map(|passage| Lookup {
            gap: match &passage.finding {
                Finding::FiscalNavigation(at) if at.stage == Stage::ExecutionRate => {
                    Some(Gap::RateUnits.message())
                }
                Finding::FiscalNavigation(_) => Some(Gap::AmountUnits.message()),
                _ => None,
            },
            passages: vec![passage],
        }),
        Err(gap) => Some(gap.into()),
    }
}

fn locate_cell<'t>(text: &'t str, query: &str) -> Result<Option<Passage<'t>>, Gap> {
    if length(query) > 1000 || !text.contains(['\t', '|']) {
        return Ok(None);
    }
    let Some(ask) = question(query) else {
        return Ok(None);
    };
    // No item was named. Leave ordinary heading navigation available.
    if ask.stage.is_some() && !ask.names_item {
        return Ok(None);
    }
    let rows = physical_rows(text).rows;
    if !has_fiscal_headings(&rows) {
        return Ok(None);
    }
    if text.contains('\u{c}') {
        return Err(Gap::Layout);
    }
    if ask.stage_conflict {
        return Err(Gap::StageContext);
    }
    let stage = ask.stage.ok_or(Gap::QueryStage)?;
    if ask.year.is_none() {
        return Err(Gap::QueryYear);
    }
    if !ask.supported {
        return Err(if stage == Stage::ExecutionRate { Gap::RateMeasure } else { Gap::QueryMeasure });
    }
    let target = ask.scoped().ok_or(Gap::Scope)?;

    let mut start = usize::from(rows.first().is_some_and(|row| is_caption(row.text)));
    let unit_line = rows.get(start).and_then(|row| legend(row.text));
    start += usize::from(unit_line.is_some());
    if rows.get(start).is_some_and(|row| split_cells(row.text).is_none()) {
        return Err(Gap::Notes);
    }
    let header = header_rows(&rows, start).ok_or(Gap::Layout)?;
    let (above, mut body) = rows.split_at(header.last + 1);
    let footer = body.last().ok_or(Gap::Layout)?;
    if is_attribution(footer.text) {
        body = &body[..body.len() - 1];
    }
    let column = choose_column(&header, &target)?;
    select_cell(above, body, &header, column, unit_line.as_ref(), &target).map(Some)
}

/// Whether the first two table rows look like fiscal headings. Other tables can
/// use the same year and subject.
fn has_fiscal_headings(rows: &[Row]) -> bool {
    let mut hints = rows.iter().filter(|row| row.text.contains(['\t', '|']));
    let mut next = || hints.next().and_then(|row| split_cells(row.text)).map(|row| row.cells);
    let Some(top) = next() else { return false };
    if !re!(r"^(?:구분|항목|사업명?|세목|회계구분|(?:회계)?(?:연도|년도)|)$").test(&compact(top[0]))
    {
        return false;
    }
    let lower = next().filter(|cells| cells[0].is_empty() || is_stub(&compact(cells[0])));
    let fiscal = re!(format!("예산|결산|{GOVERNMENT_BILL}|확정액|요구액|집행액|집행[률율]|지출액"));
    top.iter().skip(1).chain(lower.iter().flatten().skip(1)).any(|cell| fiscal.test(cell))
}

fn choose_column<'h>(header: &'h Header, target: &RowQuestion) -> Result<&'h Column, Gap> {
    let is_rate = target.stage == Stage::ExecutionRate;
    let asked_year = |column: &Column| column.heading.year.as_deref() == Some(target.year());
    if !header.vertical && !header.columns.iter().any(asked_year) {
        return Err(Gap::Year);
    }
    let mut candidates: Vec<_> = header
        .columns
        .iter()
        .filter(|column| column.heading.stage == Some(target.stage))
        .filter(|column| header.vertical || column.heading.year.is_none() || asked_year(column))
        .collect();
    if is_rate && candidates.iter().any(|column| column.heading.unclear_rate) {
        return Err(Gap::RateColumn);
    }
    if let Some(basis) = &target.question.basis {
        candidates.retain(|column| column.heading.basis.as_ref() == Some(basis));
    }
    match candidates.as_slice() {
        [column] if header.vertical || asked_year(column) => Ok(column),
        [_, _, ..] if !is_rate => Err(Gap::DuplicateColumn),
        _ if is_rate => Err(Gap::RateColumn),
        _ => Err(Gap::Stage),
    }
}

fn select_cell<'t>(
    above: &[Row<'t>],
    body: &[Row<'t>],
    header: &Header,
    column: &Column,
    unit_line: Option<&Legend>,
    target: &RowQuestion,
) -> Result<Passage<'t>, Gap> {
    let is_rate = target.stage == Stage::ExecutionRate;
    let (mut selected, mut year_present) = (None, !header.vertical);
    // Read every row: an unreadable or repeated row makes the whole table uncertain.
    for row in body {
        let data = split_cells(row.text).ok_or(Gap::Notes)?;
        if data.delimiter != header.delimiter || data.cells.len() != header.width {
            return Err(Gap::Layout);
        }
        let label = data.cells[header.offset - 1];
        let values: Option<Vec<_>> =
            data.cells[header.offset..].iter().map(|cell| cell_value(cell)).collect();
        let values = values.ok_or(Gap::Layout)?;
        if !re!(r"\p{L}").test(label)
            || re!(r"[()\[\]*※]").test(label)
            || values.iter().all(|value| matches!(value, CellValue::Missing))
        {
            return Err(Gap::Layout);
        }
        if header.vertical {
            let first = compact(data.cells[0]);
            if year_only(&first).ok_or(Gap::Layout)? != target.year() {
                continue;
            }
        }
        year_present = true;
        let Some(named_at) = target.matching_label(label, header.project_column) else {
            continue;
        };
        if selected.is_some() {
            return Err(Gap::DuplicateRow);
        }
        let CellValue::Printed { unit, numeric } = &values[column.index - header.offset] else {
            return Err(Gap::Blank);
        };
        let position = CellPosition {
            heading: column.raw.clone(),
            value: data.cells[column.index].to_owned(),
            column: column.index + 1,
            row_label: label.to_owned(),
            header_paragraph: header.last + 1,
            year: target.year.clone(),
            stage: target.stage,
            basis: column.heading.basis.clone(),
        };
        let finding = match printed_unit(unit_line, column.heading.unit.as_deref(), unit, is_rate)? {
            Some(unit) => {
                let claim = target.question.money_claim.as_ref().filter(|_| !is_rate);
                let amount_comparison = claim
                    .zip(numeric.as_deref())
                    .and_then(|(claim, numeric)| compare_amount(claim, numeric, &unit, &named_at));
                Finding::FiscalCell(FiscalCell { position, unit, amount_comparison })
            }
            None => Finding::FiscalNavigation(position),
        };
        selected = Some(Passage { row: *row, matched: vec![], context: above.to_vec(), finding });
    }
    selected.ok_or(if year_present { Gap::Scope } else { Gap::Year })
}

/// The unit that the legend, the heading and the cell agree on, or `None` when
/// it cannot be established.
fn printed_unit(
    unit_line: Option<&Legend>,
    heading: Option<&str>,
    cell: &str,
    is_rate: bool,
) -> Result<Option<String>, Gap> {
    let fits = |unit: &str| {
        if is_rate { is_percent(unit) } else { is_currency(unit) }
    };
    if !cell.is_empty() && !fits(&compact(cell)) {
        return Err(if is_rate { Gap::RateUnits } else { Gap::NonCurrency });
    }
    let line = match unit_line {
        Some(Legend::Unit(unit)) => Some(unit.as_str()),
        _ => None,
    };
    let units: Vec<_> =
        [line, heading, Some(cell)].into_iter().flatten().filter(|unit| !unit.is_empty()).collect();
    let Some(first) = units.first() else {
        return Ok(None);
    };
    // '%' and '퍼센트' are the same unit of a rate.
    let key = |unit: &str| match compact(unit) {
        unit if is_rate && is_percent(&unit) => "%".to_owned(),
        unit => unit,
    };
    let agreed = units.iter().all(|unit| fits(&compact(unit)) && key(unit) == key(first))
        && match unit_line {
            Some(Legend::Options(options)) => options.iter().any(|unit| key(unit) == key(first)),
            _ => true,
        };
    Ok(agreed.then(|| (*first).to_owned()))
}

// ---- Registered cells ----

/// The fields of a registered source that bind it to a cell. An absent field is empty.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub locator: &'a str,
    pub excerpt: &'a str,
}

/// An execution rate read again from a registered source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RateCell {
    pub row_label: String,
    pub heading: String,
    pub column: usize,
    pub year: String,
    pub value: String,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub basis: Option<String>,
}

/// Whether a registered cell answers a question about an amount.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum AmountMatch {
    Incompatible,
    Compatible { cell: Box<FiscalCell> },
}

/// Whether a registered cell answers a question about an execution rate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum RateMatch {
    Unknown,
    Incompatible,
    Compatible {
        value: String,
        unit: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        basis: Option<String>,
    },
}

/// The editor stores the raw headers and row separately from this specific, editable locator.
fn cell_locator() -> &'static Re {
    re!(
        r"^(?:PDF [1-9]\d*쪽 · )?(?:((?:19|20)\d{2})년 · )?‘([^‘’\r\n]+)’ 행 · ‘([^‘’\r\n]+)’ 열 \(왼쪽에서 ([1-9]\d*)번째 열\) · 단위 ([^\r\n]+)$"
    )
}

/// The cell that a question finds in a stored excerpt.
fn archived_cell(excerpt: &str, query: &str) -> Option<FiscalCell> {
    let mut rows = lines(excerpt);
    // citationRows marks the gap between the complete headers and the selected row.
    if let Some(at) = rows.len().checked_sub(2).filter(|at| rows[*at] == "[…]") {
        rows.remove(at);
    }
    match locate_cell(&rows.join("\n"), query).ok()??.finding {
        Finding::FiscalCell(cell) => Some(cell),
        _ => None,
    }
}

/// Read the cell that a registered source cites.
///
/// Re-read the cited column before using it. Titles and arbitrary page references
/// do not bind a number.
pub fn registered_cell(source: Source) -> Option<FiscalCell> {
    let cited = cell_locator().exec(source.locator)?;
    let (row_label, printed, unit) = (cited.get(2)?, cited.get(3)?, cited.get(5)?);
    let parsed = heading(printed, cited.get(1))?;
    if parsed.unclear_rate {
        return None;
    }
    let is_rate = parsed.stage == Some(Stage::ExecutionRate) && is_percent(&compact(unit));
    if !is_rate && !is_currency(&compact(unit)) {
        return None;
    }
    let measure = match parsed.stage? {
        Stage::Request => "부처 요구액",
        Stage::Proposal => "정부안",
        Stage::Approved => "국회 확정액",
        Stage::Spent => "결산액",
        Stage::Budget => "예산액",
        Stage::Difference => "예산 대비 증감액",
        Stage::ExecutionRate if is_rate => "집행률",
        Stage::ExecutionRate => return None,
    };
    let basis = parsed.basis.map(|basis| format!("{basis} 대비 ")).unwrap_or_default();
    let query = format!("{}년 {row_label}의 {basis}{measure}은 얼마인가?", parsed.year?);
    archived_cell(source.excerpt, &query).filter(|cell| {
        cell.position.row_label == row_label
            && cell.position.heading == printed
            && Some(cell.position.column) == cited.get(4).and_then(|column| column.parse().ok())
            && cell.unit == unit
    })
}

/// Read the execution rate that a registered source cites.
pub fn registered_rate_cell(source: Source) -> Option<RateCell> {
    let FiscalCell { position, unit, .. } = registered_cell(source)?;
    (position.stage == Stage::ExecutionRate).then_some(RateCell {
        row_label: position.row_label,
        heading: position.heading,
        column: position.column,
        year: position.year,
        value: position.value,
        unit,
        basis: position.basis,
    })
}

/// A question about an amount, to compare with registered sources.
pub struct AmountQuestion {
    query: String,
    ask: RowQuestion,
}

/// Prepare a question about one amount for comparison with registered sources.
pub fn registered_amount_question(query: &str) -> Option<AmountQuestion> {
    Some(AmountQuestion { query: query.to_owned(), ask: row_question(query)? })
}

impl AmountQuestion {
    /// Compare the question with the cell that the source cites.
    pub fn compare(&self, source: Source) -> Option<AmountMatch> {
        // Older single-row excerpts and free-form sources still use the ordinary search.
        if !cell_locator().test(source.locator)
            || !source.excerpt.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
        {
            return None;
        }
        let compatible = || {
            let cell = registered_cell(source)?;
            if self.ask.year != cell.position.year || self.ask.stage != cell.position.stage {
                return None;
            }
            let requested = archived_cell(source.excerpt, &self.query)?.position;
            (requested.column == cell.position.column && requested.row_label == cell.position.row_label)
                .then_some(AmountMatch::Compatible { cell: Box::new(cell) })
        };
        Some(compatible().unwrap_or(AmountMatch::Incompatible))
    }
}

/// A question about an execution rate, to compare with registered sources.
pub struct RateQuestion {
    query: String,
    /// `None` when the question does not identify one rate.
    ask: Option<RowQuestion>,
}

/// Prepare a question that mentions an execution rate for comparison with registered sources.
pub fn registered_rate_question(query: &str) -> Option<RateQuestion> {
    if !re!(r"집행\s*[률율]").test(query) {
        return None;
    }
    let ask = if length(query) <= 1000 { question(query).and_then(Question::scoped) } else { None };
    let ask = ask.filter(|ask| ask.stage == Stage::ExecutionRate);
    Some(RateQuestion { query: query.to_owned(), ask })
}

impl RateQuestion {
    /// Compare the question with the rate that the source cites.
    pub fn compare(&self, source: Source) -> RateMatch {
        let Some((ask, cell)) = self.ask.as_ref().zip(registered_rate_cell(source)) else {
            return RateMatch::Unknown;
        };
        let other_basis =
            ask.question.basis.is_some() && cell.basis.is_some() && ask.question.basis != cell.basis;
        if cell.year != ask.year || other_basis {
            return RateMatch::Incompatible;
        }
        // Reuse the full query so qualifiers or multiple eligible denominators stay unresolved.
        let Some(requested) = archived_cell(source.excerpt, &self.query) else {
            return RateMatch::Unknown;
        };
        if cell.row_label != requested.position.row_label || cell.column != requested.position.column {
            return RateMatch::Incompatible;
        }
        RateMatch::Compatible { value: cell.value, unit: cell.unit, basis: cell.basis }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOTALS: &str = "단위: 조 원\r\n구분\t2023년 결산(A)\t2024년 예산(B)\t2024년 결산(C)\t2024년 예산 대비(C-B)\t전년 대비(C-A)\r\n총지출\t610.7\t656.6\t638.0\t-18.6\t27.3\r\n특별회계\t51\t55\t53\t-2\t2";
    const PROJECTS: &str = "회계연도\t사업명\t부처 요구액(억 원)\t정부안(억 원)\t국회 확정액(억 원)\t실제 집행액(억 원)\n2024\t별빛 주거 지원\t15\t14\t14\t13\n2025\t달빛 주거 지원\t19\t18\t17\t16\n2025\t별빛 주거 지원\t15\t13\t12\t11";
    const QUERY: &str = "2024년 총지출 결산액은 656.6조 원인가?";

    /// The verified cell, or the notice when there is none.
    fn read(text: &str, query: &str) -> Result<FiscalCell, &'static str> {
        let found = lookup(text, query).ok_or("not a fiscal table question")?;
        match found.passages.into_iter().next().map(|passage| passage.finding) {
            Some(Finding::FiscalCell(cell)) => Ok(cell),
            _ => Err(found.gap.unwrap_or("no gap")),
        }
    }

    fn value(text: &str, query: &str) -> Result<String, &'static str> {
        read(text, query).map(|cell| cell.position.value)
    }

    fn gap(gap: Gap) -> Result<String, &'static str> {
        Err(gap.message())
    }

    /// The claimed and printed won for a one-row table, with the claim's spelling.
    fn compared(unit: &str, printed: &str, claim: &str) -> Option<(String, String, String)> {
        let table = format!("단위: {unit}\n항목\t2024년 결산\n시설 지원\t{printed}");
        let comparison =
            read(&table, &format!("2024년 시설 지원 결산액은 {claim}인가?")).ok()?.amount_comparison?;
        assert_eq!(comparison.same, comparison.claim_won == comparison.cell_won);
        Some((comparison.claim_text, comparison.claim_won, comparison.cell_won))
    }

    #[test]
    fn the_printed_value_wins_over_a_neighboring_number_in_the_question() {
        let found = lookup(TOTALS, QUERY).unwrap();
        assert_eq!(found.gap, None);
        let passage = &found.passages[0];
        assert_eq!(passage.row.paragraph, 3);
        assert_eq!(passage.context.iter().map(|row| row.paragraph).collect::<Vec<_>>(), [1, 2]);
        let cell = read(TOTALS, QUERY).unwrap();
        assert_eq!(
            (cell.position.value.as_str(), cell.position.column, cell.unit.as_str()),
            ("638.0", 4, "조 원")
        );
        let comparison = cell.amount_comparison.unwrap();
        assert_eq!(comparison.claim_won, "656600000000000");
        assert_eq!(comparison.cell_won, "638000000000000");
        assert!(!comparison.same);
    }

    #[test]
    fn another_project_or_year_does_not_answer_the_question() {
        assert_eq!(
            value(PROJECTS, "2025회계연도 별빛 주거 지원 사업의 정부안은 17억 원인가?").unwrap(),
            "13"
        );
        for scope in ["2023년 별빛 주거 지원", "2025년 주거 지원", "2025년 서울 별빛 주거 지원"]
        {
            assert!(value(PROJECTS, &format!("{scope} 사업의 정부안은 얼마인가?")).is_err(), "{scope}");
        }
    }

    #[test]
    fn year_groups_apply_to_the_second_header_row() {
        let table =
            "단위: 억 원\n구분\t2023년\t\t2024년\t\n\t예산\t결산(A)\t예산\t결산(B)\n총지출\t14\t13\t18\t16";
        let cell = read(table, QUERY).unwrap().position;
        assert_eq!((cell.heading.as_str(), cell.value.as_str()), ("결산(B)", "16"));
        assert_eq!((cell.column, cell.header_paragraph), (5, 3));
    }

    #[test]
    fn each_missing_or_ambiguous_key_has_its_own_notice() {
        for (query, expected) in [
            ("2021년 총지출 결산액은 얼마인가?", Gap::Year),
            ("2024년 총지출의 정부안은 얼마인가?", Gap::Stage),
            ("2024년 총지출은 얼마인가?", Gap::QueryStage),
            ("총지출의 결산액은 얼마인가?", Gap::QueryYear),
            ("2024년 다른회계의 결산액은 얼마인가?", Gap::Scope),
            ("2024년 결산에서 총지출 예산액은 얼마인가?", Gap::StageContext),
            ("2024년 총지출 결산액은 몇 퍼센트인가?", Gap::QueryMeasure),
        ] {
            assert_eq!(value(TOTALS, query), gap(expected), "{query}");
        }
        let changed = |from, to| value(&TOTALS.replace(from, to), QUERY);
        assert_eq!(changed("2024년 예산(B)", "2024년 결산(D)"), gap(Gap::DuplicateColumn));
        assert_eq!(changed("638.0", "—"), gap(Gap::Blank));
        assert_eq!(changed("638.0", "97.2%"), gap(Gap::NonCurrency));
        assert_eq!(changed("특별회계", "총지출"), gap(Gap::DuplicateRow));
        assert_eq!(changed("2\t2", "2\t2\r\n주: 일부 제외"), gap(Gap::Notes));
    }

    #[test]
    fn other_tables_and_questions_are_left_to_the_ordinary_search() {
        assert_eq!(lookup(TOTALS, "국회가 의결한 날짜는 언제인가?"), None);
        assert_eq!(lookup(TOTALS, "2024년도 본예산은 얼마인가?"), None);
        assert_eq!(lookup("2024년 총지출 결산은 638조 원이다.", QUERY), None);
        assert_eq!(lookup("연도\t법안 제목\n2024\t예산안 심의", QUERY), None);
    }

    #[test]
    fn an_unknown_unit_gives_only_the_position() {
        let mixed = TOTALS.replace("단위: 조 원", "단위: 조원, %, %p");
        let found = lookup(&mixed, QUERY).unwrap();
        assert_eq!(found.gap, Some(Gap::AmountUnits.message()));
        assert!(matches!(&found.passages[0].finding, Finding::FiscalNavigation(at) if at.value == "638.0"));
        let labeled = mixed.replace("결산(C)", "결산(C)(조 원)");
        assert_eq!(read(&labeled, QUERY).unwrap().unit, "조 원");
    }

    #[test]
    fn row_names_keep_their_boundaries() {
        let table = "단위: 억원\n항목\t2024년 예산\t2024년 결산\n연구\t12\t11\n군립도서관\t20\t19";
        for subject in ["연구원", "예산군립도서관"] {
            assert_eq!(value(table, &format!("2024년 {subject} 결산액은 얼마인가?")), gap(Gap::Scope));
        }
        let ask = row_question("국회가 의결한 2025년 서울시 총지출은 391억 원인가?").unwrap();
        assert_eq!((ask.year(), ask.stage()), ("2025", Stage::Approved));
        assert!(ask.matches("서울시 총지출", false));
        assert!(!ask.matches("총지출", false));
    }

    #[test]
    fn a_rate_needs_its_printed_denominator_and_unit() {
        let table = "회계연도\t사업명\t집행액(억원)\t본예산 대비 집행률(%)\t집행률(예산현액 기준)(%)\n2024\t별빛 돌봄\t90\t90.0\t75.0";
        let cell = read(table, "2024년 별빛 돌봄 사업의 예산현액을 기준으로 한 집행률은 90%인가?").unwrap();
        assert_eq!(
            (cell.position.value.as_str(), cell.position.basis.as_deref()),
            ("75.0", Some("예산현액"))
        );
        let ask = "2024년 별빛 돌봄 사업의 집행률은 얼마인가?";
        assert_eq!(value(table, ask), gap(Gap::RateColumn));
        let plain = "사업명\t2024년 집행률\n별빛 돌봄\t91.5";
        assert_eq!(value(plain, ask), gap(Gap::RateUnits));
        assert_eq!(value(&format!("단위: %\n{plain}"), ask).unwrap(), "91.5");
    }

    #[test]
    fn amounts_are_compared_in_whole_won() {
        let same = |unit, printed, claim: &str, won: &str| {
            let expected = Some((claim.to_owned(), won.to_owned(), won.to_owned()));
            assert_eq!(compared(unit, printed, claim), expected, "{claim}");
        };
        same("백만 원", "120", "1억2천만원", "120000000");
        same("백만 원", "120", "１억　２천만 원", "120000000");
        same("조 원", "0.1200", "1,200억원", "120000000000");
        same("백만 원", "−120.0", "-1억 2천만 원", "-120000000");
        same("원", "123456789120000301", "123,456조 7,891억 2천만 301원", "123456789120000301");
        same("천 원", "0", "-0원", "0");
        let long = "9".repeat(64);
        same("조 원", &long, &format!("{long}조 원"), &format!("{long}000000000000"));
        let (_, claim, cell) = compared("백만 원", "120", "1억 2천만 1원").unwrap();
        assert_eq!((claim.as_str(), cell.as_str()), ("120000001", "120000000"));
    }

    #[test]
    fn ambiguous_amounts_are_not_compared() {
        for claim in [
            "1억 2억 원",
            "2천만 1억 원",
            "1.5억 2천만 원",
            "△120백만 원",
            "10²백만 원",
            "1.25원",
            "약 120백만 원",
        ] {
            assert_eq!(compared("백만 원", "120", claim), None, "{claim}");
        }
        for printed in ["△120", "12⁰", &"1".repeat(65)] {
            assert_eq!(compared("원", printed, "120원"), None, "{printed}");
        }
        let named = "단위: 백만 원\n항목\t2024년 결산\n1억 원 지원\t120";
        assert_eq!(read(named, "2024년 1억 원 지원의 결산액은 얼마인가?").unwrap().amount_comparison, None);
    }

    #[test]
    fn a_registered_cell_must_still_match_its_locator() {
        let excerpt =
            "구분\t2024년 본예산 대비 집행률(%)\t2024년 예산현액 대비 집행률(%)\n[…]\n별빛돌봄\t90.0\t75.0";
        let locator = "‘별빛돌봄’ 행 · ‘2024년 예산현액 대비 집행률(%)’ 열 (왼쪽에서 3번째 열) · 단위 %";
        let source = Source { locator, excerpt };
        assert_eq!(registered_rate_cell(source).unwrap().value, "75.0");
        for changed in
            [locator.replace("3번째", "2번째"), locator.replace("별빛돌봄", "별빛교육"), "32쪽".to_owned()]
        {
            assert_eq!(registered_cell(Source { locator: &changed, excerpt }), None, "{changed}");
        }
        let compare = |query| registered_rate_question(query).unwrap().compare(source);
        let compatible =
            RateMatch::Compatible {
                value: "75.0".into(), unit: "%".into(), basis: Some("예산현액".into())
            };
        assert_eq!(compare("2024년 별빛돌봄의 예산현액 대비 집행률은 75%인가?"), compatible);
        assert_eq!(compare("2024년 별빛돌봄의 본예산 대비 집행률은 75%인가?"), RateMatch::Incompatible);
        assert_eq!(compare("2024년 별빛돌봄의 집행률은 75%인가?"), RateMatch::Unknown);
    }

    #[test]
    fn an_amount_question_accepts_only_the_cited_row() {
        let source = Source {
            locator: "2025년 · ‘별빛 주거 지원’ 행 · ‘정부안(억 원)’ 열 (왼쪽에서 4번째 열) · 단위 억 원",
            excerpt: PROJECTS,
        };
        let compare = |query, source| registered_amount_question(query).unwrap().compare(source);
        let asked = "2025년 별빛 주거 지원 사업의 정부안은 13억 원인가?";
        assert!(
            matches!(compare(asked, source), Some(AmountMatch::Compatible { cell }) if cell.position.value == "13")
        );
        let other = "2025년 달빛 주거 지원 사업의 정부안은 13억 원인가?";
        assert_eq!(compare(other, source), Some(AmountMatch::Incompatible));
        assert_eq!(compare(asked, Source { excerpt: "한 줄", ..source }), None);
    }

    #[test]
    fn item_names_can_hold_words_of_other_questions() {
        let table = "회계연도\t사업명\t정부안(억 원)\t실제 집행액(억 원)\n\
                     2025\t의원급 의료 지원\t15\t13\n\
                     2025\t이유식 지원\t9\t8\n\
                     2025\t정부 안전 점검\t7\t6\n\
                     2025\t사이버 안전\t5\t4\n\
                     2025\t마을 도서관\t3\t2";
        for (name, printed) in [
            ("의원급 의료 지원", "13"),
            ("이유식 지원", "8"),
            ("정부 안전 점검", "6"),
            ("사이버 안전", "4"),
            ("마을 도서관", "2"),
        ] {
            let query = format!("2025년 {name} 사업의 집행액은 얼마인가?");
            assert_eq!(value(table, &query).as_deref(), Ok(printed), "{name}");
        }
        for query in
            ["2025년 사이버 안전 예산에 의원 몇 명이 찬성했나?", "2025년 마을 도서관 집행액이 준 이유는?"]
        {
            assert_eq!(lookup(table, query), None, "{query}");
        }
    }
}
