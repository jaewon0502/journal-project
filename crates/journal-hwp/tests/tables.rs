//! Tables as the page searches them. tools/test_hwp_tables.cjs asks questions about the
//! same two files, so a change here must keep those answers right.

mod build;

use build::*;
use journal_hwp::read_text;

fn check(content: &[Para], golden: &str) {
    for data in [hwp::file(content), hwpx::file(content)] {
        assert_eq!(read_text(&data).unwrap().text, golden.trim_end_matches('\n'));
    }
}

#[test]
fn a_document_that_is_one_table_of_years() {
    let table = plain_table(&[
        &["구분", "2022년", "2023년", "2024년"],
        &["장비 반납(건)", "48", "87", "65"],
        &["장비 대여(건)", "29", "31", "1,204"],
        &["부품 점검(건)", "36", "92", "31"],
    ]);
    check(&[Para(0, vec![table])], include_str!("golden/matrix.txt"));
}

#[test]
fn a_press_release_with_merged_cells() {
    let cell = |row, column, row_span, column_span, content: &str| {
        (row, column, row_span, column_span, CLEAR, vec![line(content)])
    };
    // The heading above the years and the city names cover several rows or columns.
    let mut cells = vec![
        cell(0, 0, 2, 2, "구분"),
        cell(0, 2, 1, 3, "도서관 이용자(명)"),
        cell(1, 2, 1, 1, "2022년"),
        cell(1, 3, 1, 1, "2023년"),
        cell(1, 4, 1, 1, "2024년"),
        cell(2, 0, 2, 1, "한빛시"),
        cell(4, 0, 2, 1, "새솔시"),
    ];
    let rows = [
        ["어린이", "1,310", "1,425", "1,507"],
        ["어른", "5,120", "5,007", "4,981"],
        ["어린이", "2,214", "2,198", "2,341"],
        ["어른", "7,730", "7,812", "7,905"],
    ];
    for (row, values) in rows.iter().enumerate() {
        for (column, value) in values.iter().enumerate() {
            cells.push(cell(row as u16 + 2, column as u16 + 1, 1, 1, value));
        }
    }
    let content = [
        line("도서관 이용 현황"),
        line("두 도시의 도서관 이용자를 나이에 따라 조사했다."),
        Para(0, vec![Part::Table(6, 5, cells)]),
        line("이용자는 한 해에 한 번만 셌다."),
    ];
    check(&content, include_str!("golden/release.txt"));
}
