//! What a search answers.

use crate::columns::{HeadedCell, YearMatrix};
use crate::finder::Hit;
use crate::fiscal_table::{CellPosition, FiscalCell, ReserveRow, ReserveUse};
use crate::source::Row;
use crate::transcript::TranscriptPassage;
use crate::trend::{Reason, State, TrendRow};
use serde::{Deserialize, Serialize};

/// Serialized as `true`: the reader named by the field gave the answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "bool", from = "bool")]
pub struct Marked;

impl From<Marked> for bool {
    fn from(_: Marked) -> bool {
        true
    }
}
impl From<bool> for Marked {
    fn from(_: bool) -> Self {
        Self
    }
}

/// What the source lacks for the question.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Gap {
    Found(String),
    /// Checked, and nothing is missing. Serialized as null.
    None,
    /// The reader does not check. The field is absent.
    #[default]
    #[serde(skip)]
    Unchecked,
}

impl Gap {
    pub(super) fn is_unchecked(&self) -> bool {
        *self == Self::Unchecked
    }
    pub(super) fn message(&self) -> Option<&str> {
        if let Self::Found(message) = self { Some(message) } else { None }
    }
}

impl From<Option<String>> for Gap {
    fn from(message: Option<String>) -> Self {
        message.map_or(Self::None, Self::Found)
    }
}

/// The reader that limited what the passages are about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reader {
    Transcript(Marked),
    HouseholdScope(Marked),
    LabourScope(Marked),
    WageBasis(Marked),
    YearMatrix(YearMatrix),
    /// The clause of a longer sentence that the editor has to choose.
    ReserveUseChoice(String),
    #[serde(untagged, rename_all = "camelCase")]
    FiscalTable {
        fiscal_table: Marked,
        fiscal_navigation: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PhraseSearch {
    /// A reader fixed the scope of the answer, so the phrase was not searched.
    Structured,
    NoMatch,
    Matched,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PhraseLabel {
    PhraseLabelIncluded(Marked),
    PhraseLabelOmitted(Marked),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PhraseMatch {
    Both,
    Article,
    Phrase,
}

/// The answer of [`search`](super::search).
///
/// The texts are slices of the document. Read an answer back from a
/// `serde_json::Value`: a JSON string cannot lend a text with escapes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer<'t> {
    #[serde(borrow)]
    pub passages: Vec<Passage<'t>>,
    #[serde(default, skip_serializing_if = "Gap::is_unchecked")]
    pub gap: Gap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    pub used_article_context: bool,
    pub needs_publication_date: bool,
    #[serde(flatten)]
    pub reader: Option<Reader>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phrase_search: Option<PhraseSearch>,
    #[serde(flatten)]
    pub phrase_label: Option<PhraseLabel>,
}

impl<'t> Answer<'t> {
    pub(super) fn new(passages: Vec<Passage<'t>>) -> Self {
        Self {
            passages,
            gap: Gap::Unchecked,
            notice: None,
            state: State::Ordinary,
            reason: None,
            used_article_context: false,
            needs_publication_date: false,
            reader: None,
            phrase_search: None,
            phrase_label: None,
        }
    }
}

/// A source row offered to the editor, with what its reader found there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Passage<'t> {
    #[serde(borrow)]
    Speech(TranscriptPassage<'t>),
    Wage(WagePassage<'t>),
    Change(ChangePassage<'t>),
    Dated(DatedRow<'t>),
    LabourYears(LabourYearsPassage<'t>),
    Labour(LabourPassage<'t>),
    Reserve(ReservePassage<'t>),
    Cell(CellPassage<'t>),
    Fiscal(NavigationPassage<'t>),
    Trend(TrendPassage<'t>),
    Phrase(PhrasePassage<'t>),
    Hit(Hit<'t>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhrasePassage<'t> {
    #[serde(flatten, borrow)]
    pub hit: Hit<'t>,
    pub phrase_match: PhraseMatch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendPassage<'t> {
    #[serde(flatten, borrow)]
    pub row: TrendRow<'t>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annual_counts: Option<AnnualCounts<'t>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellPassage<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub context: Vec<Row<'t>>,
    pub fiscal_cell: FiscalCell,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReservePassage<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub context: Vec<Row<'t>>,
    pub reserve_use: ReserveUse,
}

/// A row of a fiscal table without a verified cell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavigationPassage<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub context: Vec<Row<'t>>,
    pub fiscal_navigation: FiscalNavigation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FiscalNavigation {
    Cell(CellPosition),
    Context(ContextNavigation),
    Printed(PrintedNavigation),
    Reserve(ReserveRow),
}

/// The article around the question may limit it to part of the row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextNavigation {
    pub row_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    pub reason: NavigationReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve_group: Option<Marked>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NavigationReason {
    Context,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintedNavigation {
    pub row_label: String,
    pub caption: String,
    pub heading_paragraph: usize,
}

/// A row of a dated register. `column` counts from 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatedRow<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub dated_cell: HeadedCell,
    pub dated_row_label: String,
    pub context: [Row<'t>; 1],
}

/// The change asked about and the one before it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeRows<'t> {
    #[serde(borrow)]
    pub previous: DatedRow<'t>,
    pub current: DatedRow<'t>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePassage<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub change_rows: ChangeRows<'t>,
    pub context: (Row<'t>, DatedRow<'t>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabourPassage<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub context: Vec<Row<'t>>,
    pub labour_scope: Marked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabourYears {
    pub previous: i32,
    pub current: i32,
    pub measure: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabourYearsPassage<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub context: Vec<Row<'t>>,
    pub labour_year_rows: LabourYears,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WageBasis<'t> {
    pub note: String,
    #[serde(borrow)]
    pub period_heading: Option<Row<'t>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WagePassage<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    pub context: Vec<Row<'t>>,
    pub wage_basis: WageBasis<'t>,
}

/// The counts behind two annual rates and the rows that print them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnualCounts<'t> {
    pub counts: Vec<YearCount>,
    #[serde(borrow)]
    pub rows: Vec<CountRow<'t>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CountRow<'t> {
    /// The row of the later year, with the two years it was found for.
    #[serde(borrow)]
    Later(LabourYearsPassage<'t>),
    Printed(Row<'t>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct YearCount {
    pub year: i32,
    pub employed: u64,
    pub population: u64,
}
