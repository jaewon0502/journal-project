//! Port of `tools/rust_parity/reference/evidence-search.js`: route table searches
//! and flag count questions when the pasted table has no visible unit.

use crate::columns;
use crate::finder::{Hit, Options, find, passage_query};
use crate::js::{nfkc, trim};
use crate::transcript;
use crate::trend::{self, State, TrendSearch};

mod answer;
mod budget;
mod coverage;
mod household;
mod labour;
mod phrase;
mod register;
mod wages;

pub use answer::*;
pub use coverage::coverage_notice;
pub use phrase::with_source_phrase;

use budget::{fiscal_prose, fiscal_table_answer};
use household::household_scope_rows;
use labour::{annual_counts, annual_rows, is_from_accepted_pdf, labour_summary};
use register::dated_rows;
use wages::wage_basis_rows;

const WITH_CONTEXT: Options = Options {
    include_context: true,
    matrix_cell: None,
    matrix_navigation: None,
    fiscal_targets: None,
    industry_context: "",
    passage_filter: None,
    require_any_term: None,
    names_in: &[],
};

/// Find passages of a document to compare with a sentence of an article.
/// `article_context` is the text around the sentence, or empty.
pub fn search<'t>(
    document: &'t str,
    raw_query: &str,
    article_context: &str,
    pdf_sha256: Option<&str>,
) -> Answer<'t> {
    answer(document, raw_query, article_context, pdf_sha256, true)
}

/// The same for a page of a study. Those editors were measured with a search that left a sentence with
/// two quotations to the ordinary words.
pub fn search_as_measured<'t>(
    document: &'t str,
    raw_query: &str,
    article_context: &str,
    pdf_sha256: Option<&str>,
) -> Answer<'t> {
    let speech = !transcript::joins_quotations(passage_query(raw_query));
    answer(document, raw_query, article_context, pdf_sha256, speech)
}

fn answer<'t>(
    document: &'t str,
    raw_query: &str,
    article_context: &str,
    pdf_sha256: Option<&str>,
    reads_speech: bool,
) -> Answer<'t> {
    let query = passage_query(raw_query);
    let context = trim(article_context);
    let context = if context == trim(raw_query) { trim(query) } else { context };
    let separate = !context.is_empty() && context != trim(query);
    let speech = if reads_speech { speech(document, query, separate) } else { None };
    speech
        .or_else(|| household_scope_rows(document, query, context))
        .or_else(|| wage_basis_rows(document, query, context))
        .unwrap_or_else(|| {
            let table = trend::find(document, query, context);
            if table.state != State::Ordinary {
                return trend_answer(document, query, context, pdf_sha256, table);
            }
            labour_answer(document, query, separate)
                .or_else(|| fiscal_table_answer(document, query, context, separate))
                .unwrap_or_else(|| ordinary(document, query, context, separate, &table))
        })
}

/// Speech that the query attributes to a speaker.
fn speech<'t>(document: &'t str, query: &str, separate: bool) -> Option<Answer<'t>> {
    let found = transcript::lookup(document, query)?;
    let context = if separate {
        " 추가한 기사 문맥의 시점과 조건도 원문에서 대조하세요."
    } else {
        ""
    };
    let mut answer = Answer::new(found.passages.into_iter().map(Passage::Speech).collect());
    answer.notice = Some(found.notice + context);
    answer.reader = Some(Reader::Transcript(Marked));
    Some(answer)
}

fn labour_answer<'t>(document: &'t str, query: &str, separate: bool) -> Option<Answer<'t>> {
    let summary = labour_summary(document, query, separate);
    if summary.as_ref().is_some_and(|summary| !summary.passages.is_empty()) {
        return summary;
    }
    annual_rows(document, query, separate).or(summary)
}

/// An answer in the state of the trend reader, with no passages yet.
fn in_state<'t>(table: &TrendSearch) -> Answer<'t> {
    Answer {
        state: table.state,
        reason: table.reason,
        used_article_context: table.used_article_context,
        needs_publication_date: table.needs_publication_date,
        ..Answer::new(vec![])
    }
}

fn trend_answer<'t>(
    document: &'t str,
    query: &str,
    context: &str,
    pdf_sha256: Option<&str>,
    table: TrendSearch<'t>,
) -> Answer<'t> {
    let mut answer = in_state(&table);
    if table.state == State::PartialSeries {
        answer.notice = Some("최근 증감 행은 찾았습니다. 장기간의 최고·최저 기록을 확인하려면 표에 없는 연도의 자료도 대조하세요.".into());
    } else {
        answer.gap = coverage_notice(document, query).into();
    }
    if table.state == State::NeedsContext {
        let options = Options { industry_context: context, names_in: &[query, context], ..WITH_CONTEXT };
        answer.passages = find(document, query, options).into_iter().map(Passage::Hit).collect();
        return answer;
    }
    let row = match table.hits.as_slice() {
        [row] if table.state == State::Candidates => Some(row),
        _ => None,
    };
    let counts = row.and_then(|row| annual_counts(document, row, pdf_sha256));
    // The accepted text is one reader's. Other readers space the same page differently.
    if counts.is_none() && row.is_some_and(|row| is_from_accepted_pdf(row, pdf_sha256)) {
        answer.notice = Some("이 PDF의 취업자 수와 인구는 Poppler로 만든 검색 파일에서만 함께 보여 줍니다. 원표에서 두 해의 인원을 확인하세요.".into());
    }
    let rows = table.hits.into_iter().map(|row| TrendPassage { row, annual_counts: None });
    answer.passages = rows.map(Passage::Trend).collect();
    if let Some(Passage::Trend(row)) = answer.passages.first_mut() {
        row.annual_counts = counts;
    }
    answer
}

/// The answer when no reader of one kind of source applies.
fn ordinary<'t>(
    document: &'t str,
    query: &str,
    context: &str,
    separate: bool,
    table: &TrendSearch,
) -> Answer<'t> {
    let mut answer = in_state(table);
    let year_matrix = columns::parse_year_matrix(document);
    if let Some(dated) = (!separate).then(|| dated_rows(document, query)).flatten() {
        answer.passages = dated.passages;
        answer.gap = dated.gap.into();
        answer.notice = dated.notice;
        answer.reader = year_matrix.map(Reader::YearMatrix);
        return answer;
    }
    let gap = coverage_notice(document, query);
    // The cell resolver checks only the query. Additional article context
    // may restrict the population or period beyond what this row describes.
    let matrix = year_matrix.as_ref();
    let matrix_cell =
        matrix.filter(|_| !separate).and_then(|matrix| columns::find_year_matrix_cell(matrix, query));
    let matrix_navigation = matrix
        .filter(|_| matrix_cell.is_none())
        .and_then(|matrix| columns::find_year_matrix_row(matrix, query));
    let budget = if gap.is_none() && matrix.is_none() && !separate {
        fiscal_prose(document, &nfkc(query))
    } else {
        None
    };
    let options = Options {
        matrix_cell: matrix_cell.as_ref(),
        matrix_navigation: matrix_navigation.as_ref(),
        fiscal_targets: budget.as_ref().map(|budget| &budget.targets),
        industry_context: context,
        names_in: &[query, context],
        ..WITH_CONTEXT
    };
    answer.passages = find(document, query, options).into_iter().map(Passage::Hit).collect();
    answer.gap = budget.and_then(|budget| budget.gap).or(gap).into();
    answer.reader = year_matrix.map(Reader::YearMatrix);
    answer
}

/// The hits with nothing but their words.
fn plain(hits: Vec<Hit>) -> Vec<Passage> {
    let plain = |hit| Hit {
        fiscal_stage: None,
        matrix_cell: None,
        matrix_navigation: None,
        wrapped_opening: None,
        ..hit
    };
    hits.into_iter().map(plain).map(Passage::Hit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    const MATRIX: &str = "구분\t2022\t2023\n정기 정비\t7\t9\n도서 반납\t11\t12\n장비 교체\t3\t4";

    #[test]
    fn plain_words_leave_the_answer_to_the_finder() {
        let answer = search("도서관 이용자는 27만 명이다.\n박물관", "도서관 이용자", "", None);
        assert_eq!((answer.state, &answer.gap, answer.reader), (State::Ordinary, &Gap::None, None));
        assert!(matches!(answer.passages.as_slice(), [Passage::Hit(hit)] if hit.row.paragraph == 1));
    }

    #[test]
    fn a_cell_needs_a_question_without_other_context() {
        let cell = |context| match search(MATRIX, "2023년 정기 정비는?", context, None).passages.remove(0)
        {
            Passage::Hit(hit) => (hit.matrix_cell.map(|cell| cell.value), hit.matrix_navigation.is_some()),
            other => panic!("{other:?}"),
        };
        assert_eq!(cell(""), (Some("9".into()), false));
        assert_eq!(cell("2023년 정기 정비는?"), (Some("9".into()), false));
        assert_eq!(cell("서울만 조사한 수치다"), (None, true));
    }

    #[test]
    fn a_partial_series_is_not_a_record() {
        let table = "2023년 연간 통계\n< 서비스 이용 추이 >\n        ’21년   ’22년   ’23년\n독서실 이용자(만명, 전년대비증감)    8.4     3.8     2.1";
        let claim = "2021년에는 8만 명가량 늘어나며 2001년(9만 명) 이후 20년 만의 최대 폭을 기록했지만, 이후 2022년 4만 명으로 축소한 데 이어 올해 2만 명대로 떨어지는 등 2년 연속 증가 폭이 둔화했다.";
        let answer = search(table, claim, "독서실 이용자", None);
        assert_eq!((answer.state, &answer.gap), (State::PartialSeries, &Gap::Unchecked));
        assert!(answer.notice.is_some() && matches!(answer.passages[0], Passage::Trend(_)));
    }

    /// Quadratic patterns need minutes for these.
    #[test]
    fn a_long_run_of_one_character_is_read_in_linear_time() {
        const SIZE: usize = 50_000;
        let started = std::time::Instant::now();
        let query = "2024년 도서관 이용자는 몇 명인가?";
        for run in [" ", "\t", "1", "1,", "·"] {
            let run = run.repeat(SIZE);
            search(&format!("도서관{run}가"), query, "", None);
            search("도서관 이용자  5", &format!("이용자 {run}가"), "", None);
        }
        let gap = " ".repeat(SIZE);
        search(
            &format!("변경일 | 요{gap}금\n2022.7.1 | 1\n2022.7.2 | 2"),
            "2022년 7월 1일 요금은?",
            "",
            None,
        );
        search(&format!("1{gap}인 가"), "1인 가구 쌀 소비량은 몇 kg인가?", "", None);
        assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
    }

    #[test]
    fn an_answer_survives_json() {
        for (document, query) in [
            (MATRIX, "2023년 정기 정비는?"),
            ("변경일 | 요금\n2021.3.2 | 1\n2022.7.1 | 2", "2022년 7월 1일 요금은?"),
        ] {
            let answer = search(document, query, "", None);
            let json = serde_json::to_value(&answer).unwrap();
            assert_eq!(Answer::deserialize(&json).unwrap(), answer);
        }
    }
}
