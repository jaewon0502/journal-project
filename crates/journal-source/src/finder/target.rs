//! The row that a table identifies as the one a query asks for.

use super::Options;
use super::question::Question;
use super::table::Line;
use crate::js::{self, trim};
use crate::re;

mod annual;
mod groups;
mod industry;
mod measures;

pub(super) enum Target {
    Open,
    /// The table cannot hold the requested measure.
    Unavailable,
    Row(TargetRow),
}

/// Indices of a row and, when its reader knows them, of its headings.
pub(super) struct TargetRow {
    pub(super) row: usize,
    pub(super) headings: Option<Vec<usize>>,
}

impl From<Option<TargetRow>> for Target {
    fn from(row: Option<TargetRow>) -> Self {
        row.map_or(Self::Open, Self::Row)
    }
}

pub(super) fn locate(rows: &[Line], question: &Question, options: &Options) -> Target {
    let mut target = Target::Open;
    if options.matrix_cell.is_none() {
        let readers: [fn(&[Line], &Question) -> Target; 4] =
            [annual::target, groups::target, measures::target, industry::target];
        // The article around a question can limit it to part of an industry.
        let context = options.industry_context;
        let whole_question = context.is_empty() || trim(context) == trim(question.text);
        let readers = &readers[..if whole_question { 4 } else { 3 }];
        let mut found = readers.iter().map(|read| read(rows, question));
        target = found.find(|target| !matches!(target, Target::Open)).unwrap_or(Target::Open);
    }
    // A printed row and header can guide inspection even when the query adds
    // a condition the table does not resolve. Only matrix_cell supplies a value.
    let matrix_row = options
        .matrix_cell
        .map(|cell| (cell.row_paragraph, cell.header_paragraph))
        .or(options.matrix_navigation.map(|row| (row.row_paragraph, row.header_paragraph)));
    match matrix_row {
        Some((row, header)) if !matches!(target, Target::Unavailable) => {
            let headings = Some((0..header.min(rows.len())).collect());
            let row = row.checked_sub(1).filter(|row| *row < rows.len());
            row.map(|row| TargetRow { row, headings }).into()
        }
        _ => target,
    }
}

/// The row if exactly one table has it.
fn only(matches: Vec<TargetRow>) -> Target {
    js::only(matches).into()
}

fn grid_cells(text: &str) -> Vec<&str> {
    re!(r"[\s|]+").split(trim(text))
}

fn is_grid_number(cell: &str) -> bool {
    re!(r"^(?:[+△−-]?\d[\d,.]*%?(?:\(\s*[+△−-]?\d[\d,.]*%?\))?|[-–—…])$").test(cell)
}

/// The years that head the columns, if every cell is one.
fn column_years<'t>(cells: &[&'t str]) -> Option<Vec<&'t str>> {
    let year = |cell: &&'t str| {
        re!(r"^(?:19|20)\d{2}년?$").test(cell).then(|| cell.strip_suffix('년').unwrap_or(cell))
    };
    cells.iter().map(year).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finder::{Hit, find};

    const PLAIN: Options = Options {
        include_context: true,
        matrix_cell: None,
        matrix_navigation: None,
        fiscal_targets: None,
        industry_context: "",
        passage_filter: None,
        require_any_term: None,
        names_in: &[],
    };

    /// The first hit and its context, by paragraph.
    fn first(document: &str, query: &str) -> Option<(usize, Vec<usize>)> {
        let Hit { row, context, .. } = find(document, query, PLAIN).into_iter().next()?;
        Some((row.paragraph, context.unwrap_or_default().iter().map(|row| row.paragraph).collect()))
    }

    const ANNUAL: &str =
        "연도 | 생산량 | 재배면적\n단위 | 톤 | ha\n2022년 | 120 | 30\n2023년 | 140 | 35\n평균 | 130 | 32";

    #[test]
    fn an_annual_table_gives_its_unit_year_and_average_row() {
        assert_eq!(first(ANNUAL, "생산량의 단위는 무엇인가?").unwrap().0, 2);
        assert_eq!(first(ANNUAL, "2022년 생산량은 140톤이다").unwrap().0, 3);
        assert_eq!(first(ANNUAL, "생산량 평균은 얼마인가?").unwrap().0, 5);
    }

    #[test]
    fn a_table_without_the_unit_asked_for_answers_nothing() {
        assert_eq!(first(ANNUAL, "2023년 생산량은 몇 미터인가?"), None);
        assert!(first(ANNUAL, "2023년 생산량은 몇 톤인가?").is_some());
        assert!(first(ANNUAL, "2023년 생산량을 미터로 환산하면 몇 미터인가?").is_some());
    }

    const MEASURES: &str = "(단위: 억원, %)\n구분 2022년 2023년\n수출액 120 140\n전년대비 5.0% 3.1%\n수입액 110 100\n전년대비 (2.0) (-9.1)";

    #[test]
    fn a_change_row_belongs_to_the_measure_above_it() {
        assert_eq!(first(MEASURES, "2023년 수입액은 얼마인가?").unwrap().0, 5);
        let change = first(MEASURES, "2023년 수입액의 전년대비 증감률은 몇 %인가?");
        assert_eq!(change, Some((6, vec![1, 2, 4, 5])));
        assert_eq!(first(MEASURES, "2023년 수입액은 몇 톤인가?"), None);
    }

    #[test]
    fn a_doubled_year_suffix_still_makes_a_column() {
        let doubled = MEASURES.replace("2022년", "2022년년");
        let change = first(&doubled, "2023년 수입액의 전년대비 증감률은 몇 %인가?");
        assert_eq!(change, Some((6, vec![1, 2, 4, 5])));
    }

    const GROUPS: &str = "[표 1] 연령별 이용률\n(단위: %)\n구분\n2022년 2023년\n전체 40.0 42.0\n10~19세 50.0 52.0\n20~29세 45.0 47.0\n70세 이상 20.0 21.0";

    #[test]
    fn an_interval_in_a_label_identifies_the_row() {
        assert_eq!(first(GROUPS, "2023년 20~29세 이용률은 52.0%다"), Some((7, vec![1, 2, 3, 4, 5, 6, 8])));
        assert_eq!(first(GROUPS, "2023년 70살 이상 이용률").unwrap().0, 8);
        assert_eq!(first(GROUPS, "2023년 전체 이용률은 몇 %인가?").unwrap().0, 5);
        let reading = GROUPS.replace("이용률", "독서");
        assert_eq!(first(&reading, "2023년 독서는 몇 시간인가?"), None);
    }

    const INDUSTRIES: &str = "[표 2] 산업별 취업자\n(단위: 천명, %)\n2022년 2023년\n산업 취업자 증감률\n제조업 4,500 1.2\n식료품제조업 350 -2.1\n건설업 2,100 0.3";

    #[test]
    fn an_industry_is_not_its_parent() {
        assert_eq!(
            first(INDUSTRIES, "2023년 식료품 제조업 취업자는 전년보다 1.2% 증가했다"),
            Some((6, vec![1, 2, 3, 4, 5, 7]))
        );
        // A condition from the article leaves the word search.
        let limited = Options { industry_context: "서울의 고용", ..PLAIN };
        let query = "2023년 건설업 취업자는 전년보다 0.3% 증가했다";
        let question_only = find(INDUSTRIES, query, PLAIN);
        assert_eq!(question_only[0].row.paragraph, 7);
        assert_eq!(question_only[0].context.as_ref().unwrap().len(), 6);
        assert_eq!(find(INDUSTRIES, query, limited)[0].context.as_ref().unwrap().len(), 6);
    }
}
