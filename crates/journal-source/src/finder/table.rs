//! The printed lines of a document and the tables they belong to.

use super::Word;
use super::words::terms;
use crate::js::{Re, is_space, length, trim};
use crate::re;
use crate::source::{Row, lines};
use serde::Serialize;

/// A printed line with its page and its place among all lines, both from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRow<'t> {
    #[serde(flatten)]
    pub row: Row<'t>,
    pub page: usize,
    pub line_index: usize,
}

pub fn source_rows(text: &str) -> Vec<SourceRow<'_>> {
    let mut rows = vec![];
    let mut page = 0;
    for (line_index, line) in lines(text).into_iter().enumerate() {
        if line.contains('\u{c}') {
            page += 1;
        }
        if !trim(line).is_empty() {
            rows.push(SourceRow { row: Row { paragraph: rows.len() + 1, text: line }, page, line_index });
        }
    }
    rows
}

pub(super) fn unit_heading() -> &'static Re {
    re!(r"^[([（［]?\s*단\s*위\s*[:：]")
}

pub(super) fn table_caption() -> &'static Re {
    re!(r"^(?:\[(?:표\s*\d+\]|[^\]]+\]$)|[〈<]표\s*\d+|\d+\.\s+.+\d{4})")
}

/// The page leader of a line in a list of contents.
pub(super) fn contents_entry() -> &'static Re {
    re!(r"[·.…]{2}\s*\d*$")
}

/// A line with what its table and a query say about it.
pub(super) struct Line<'t> {
    pub(super) row: Row<'t>,
    pub(super) page: usize,
    pub(super) line_index: usize,
    pub(super) table: Option<usize>,
    pub(super) column_names: Option<Vec<String>>,
    /// The wanted words that it contains.
    pub(super) words: Vec<Word>,
}

pub(super) fn read_lines(document: &str) -> Vec<Line<'_>> {
    let line = |SourceRow { row, page, line_index }| Line {
        row,
        page,
        line_index,
        table: None,
        column_names: None,
        words: vec![],
    };
    source_rows(document).into_iter().map(line).collect()
}

#[derive(Default)]
pub(super) struct Table {
    pub(super) headings: Vec<usize>,
    /// Whether a row of values has followed the headings.
    started: bool,
    /// 천, 만, 억 or 조 when one monetary unit covers every cell.
    pub(super) money_scale: Option<String>,
    /// The forms of the words that name its columns.
    pub(super) metric_terms: Option<Vec<String>>,
}

/// What a line is to the table above it.
enum Place {
    Heading,
    Row,
    Outside,
}

impl Table {
    fn place(&mut self, text: &str) -> Place {
        let takes_headings = !self.started && self.headings.len() < 8;
        let years = re!(r"(?:19|20)\d{2}년?(?:\s+(?:19|20)\d{2}년?)+");
        if takes_headings && years.test(text) && !re!(r"\d[.,]\d").test(text) {
            Place::Heading
        } else if self.is_values(text) {
            self.started = true;
            Place::Row
        } else if takes_headings && length(text) < 110 && !re!(r"[다요]\.$").test(text) {
            Place::Heading
        } else if self.started && re!(r"^[(]?\s*[△−+-]?[\d,.]+\s*[)]?$").test(text) {
            Place::Row // A wrapped cell, common with merged year labels.
        } else {
            Place::Outside
        }
    }

    fn is_values(&self, text: &str) -> bool {
        (self.metric_terms.is_some()
            && re!(r"^(?:\|\s*)?(?:(?:19|20)\d{2}|['’‘]\d{2})").test(text)
            && re!(r"(?:\t|\|| {2,})\s*[+△−-]?\d").test(text))
            || re!(r"(?:^|\s)\(?[△−+-]?\d[\d,.]*%?\)?\s+\(?[△−+-]?\d[\d,.]*%?\)?(?=\s|$)").test(text)
            || ends_in_value(text)
    }
}

/// `/\p{L}.*?(?:\t| {2,})[△−+-]?\d[\d,.]*%?$/u`, in linear time.
fn ends_in_value(text: &str) -> bool {
    let value = re!(r"(?:\t| {2})[△−+-]?\d[\d,.]*%?$").exec(text);
    // `.` does not cross these line breaks.
    let label =
        value.and_then(|value| text[..value.start()].rsplit(['\n', '\r', '\u{2028}', '\u{2029}']).next());
    label.is_some_and(|label| re!(r"\p{L}").test(label))
}

pub(super) fn split_columns(text: &str) -> Vec<String> {
    let text = trim(text);
    let text = text.strip_prefix('|').map_or(text, |rest| rest.trim_start_matches(is_space));
    let text = text.strip_suffix('|').map_or(text, |rest| rest.trim_end_matches(is_space));
    re!(r"\s*\|\s*|\t+| {2,}").split(text).into_iter().map(|cell| trim(cell).to_owned()).collect()
}

/// The columns of a line that names them below a date heading.
fn dated_columns(text: &str) -> Option<Vec<String>> {
    let date_header = re!(
        r"^(?:[가-힣 ]{0,12}(?:연도|년도|연월|년월|기간|일자|일시|기준일|날짜)|(?:발생|신고|등록|조사|관측)\s*년|시점|date|period)$",
        "iu"
    );
    let columns = split_columns(text);
    let (date, names) = columns.split_first()?;
    (date_header.test(date) && names.iter().any(|name| re!(r"\p{L}").test(name))).then_some(columns)
}

// A table unit line is an explicit boundary in layout-preserving PDF text.
// Keep its source rows so column names can be inspected even far down a table.
pub(super) fn mark_tables(rows: &mut [Line]) -> Vec<Table> {
    let mut tables: Vec<Table> = vec![];
    let mut open = false;
    for i in 0..rows.len() {
        let text = trim(rows[i].row.text);
        let same_page = i > 0 && rows[i - 1].page == rows[i].page;
        if !same_page || re!(r"^(?:주\s*\d*|자료|출처)\s*[:：]").test(text) {
            open = false;
        }
        if unit_heading().test(text) {
            let captioned = same_page && table_caption().test(trim(rows[i - 1].row.text));
            // Mixed-unit tables require a human to associate numbers with columns.
            let unit = re!(r"^[([（［]?\s*단\s*위\s*[:：]\s*([천만억조])\s*원\s*[)\]）］]?$").exec(text);
            tables.push(Table {
                headings: if captioned { vec![i - 1, i] } else { vec![i] },
                money_scale: unit.and_then(|unit| unit.get(1)).map(str::to_owned),
                ..Table::default()
            });
            open = true;
        } else if table_caption().test(text) && !contents_entry().test(text) {
            tables.push(Table { headings: vec![i], ..Table::default() });
            open = true;
        } else if let Some(columns) = dated_columns(text) {
            // HTML tables copied as text often have named columns but no caption or
            // unit line. The first column determines which date selects a record.
            if !open || tables.last().is_none_or(|table| table.started) {
                tables.push(Table::default());
                open = true;
            }
            if let Some(table) = tables.last_mut() {
                table.headings.push(i);
                let names = terms(&columns[1..].join(" "));
                table.metric_terms = Some(names.into_iter().flat_map(|term| term.forms).collect());
            }
            rows[i].column_names = Some(columns);
        } else if let Some((id, table)) = tables.iter_mut().enumerate().next_back().filter(|_| open) {
            match table.place(text) {
                Place::Heading => table.headings.push(i),
                Place::Row => rows[i].table = Some(id),
                Place::Outside => open = false,
            }
        }
    }
    tables
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_keep_their_page_and_line() {
        let rows = source_rows("가\n\n나\n\u{c}다\n\u{c}\n라");
        let places: Vec<_> = rows.iter().map(|row| (row.row.paragraph, row.page, row.line_index)).collect();
        assert_eq!(places, [(1, 0, 0), (2, 0, 2), (3, 1, 3), (4, 2, 5)]);
    }

    #[test]
    fn a_unit_line_opens_a_table_until_prose() {
        let mut rows = read_lines(
            "[표 1] 예산\n(단위: 억원)\n구분 2022 2023\n도서관  12  14\n본문이 이어진다.\n시설  1  2",
        );
        let tables = mark_tables(&mut rows);
        assert_eq!(tables.len(), 2);
        assert_eq!(
            (tables[1].headings.as_slice(), tables[1].money_scale.as_deref()),
            (&[0, 1, 2][..], Some("억"))
        );
        let marked: Vec<_> = rows.iter().map(|row| row.table).collect();
        assert_eq!(marked, [None, None, None, Some(1), None, None]);
    }

    #[test]
    fn outer_bars_do_not_make_columns() {
        assert_eq!(split_columns(" | 가 | 나  다\t라 | "), ["가", "나", "다", "라"]);
        assert_eq!(split_columns("||가"), ["", "가"]);
        assert_eq!(split_columns("|"), [""]);
    }

    #[test]
    fn a_value_follows_its_label_after_a_wide_gap() {
        for (text, expected) in [
            ("이용자  1,234", true),
            ("이용자 수\t△1.5%", true),
            ("이용자 1,234", false),
            ("12  1,234", false),
            ("이용자  12명", false),
            ("이용자\r  12", false),
        ] {
            assert_eq!(ends_in_value(text), expected, "{text}");
        }
    }

    #[test]
    fn a_date_heading_names_the_columns() {
        let mut rows = read_lines("연도 | 이용자 | 시설\n2023 | 140 | 35");
        let tables = mark_tables(&mut rows);
        assert_eq!(tables[0].metric_terms.as_deref(), Some(&["이용자".to_owned(), "시설".to_owned()][..]));
        assert_eq!(rows[0].column_names.as_deref().map(<[String]>::len), Some(3));
        assert_eq!(rows[1].table, Some(0));
    }
}
