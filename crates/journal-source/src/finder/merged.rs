//! The labels of a row whose first cells are missing because a cell above spans several rows.
//!
//! A merged table prints such a label once: 나래 | 남성 | 41, then | 여성 | 29. The second row alone does
//! not say whose number it holds. A spreadsheet leaves an empty cell there, and a copy from a web page
//! leaves the cell out: 여성 | 29.

use super::table::Line;
use super::words::{Term, terms};
use super::{Form, Word};
use crate::js::{trim, trim_start, unique};
use crate::re;
use crate::source::Row;
use crate::study::is_measured;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// What stands above the missing first cells of a row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MergedLabels<'t> {
    pub labels: Vec<MergedLabel>,
    /// The rows that print the names of the columns and the labels.
    #[serde(borrow)]
    pub rows: Vec<Row<'t>>,
    /// Whether the row has fewer cells than its table, so that only their order tells the columns.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub short: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergedLabel {
    /// The name of the column, 지역. It can be empty.
    pub column: String,
    /// 나래
    pub label: String,
}

/// The tables among the lines of a text, and for every line the labels above it.
#[derive(Default)]
pub struct TableRows {
    lines: Vec<Option<TableRow>>,
    tables: Vec<Table>,
}

struct TableRow {
    table: usize,
    /// The column of its first cell.
    shift: usize,
    /// The lines that print its labels, one for each missing first cell.
    labels: Vec<usize>,
    /// 계 without the cells of its labels. It can be the one of the name above it or of the whole table.
    unnamed_total: bool,
}

struct Table {
    size: usize,
    headings: Range<usize>,
}

/// More columns than this hold no labels.
const COLUMNS: usize = 4;

impl TableRows {
    /// Read lines, each with whether it follows the one before it in the text.
    pub fn read<'a>(lines: impl Iterator<Item = (&'a str, bool)>) -> Self {
        let mut read = Self::default();
        // The last line that fills a column of the open table, and the kinds of cells in its last whole row.
        let mut filled: Vec<Option<usize>> = vec![];
        let mut whole: Vec<Kind> = vec![];
        let mut open = false;
        for (i, (text, follows)) in lines.enumerate() {
            let ranges = cells(text);
            if ranges.len() < 2 {
                // An excerpt marks the rows that it leaves out.
                open &= follows && trim(text) == "[…]";
                read.lines.push(None);
                continue;
            }
            let row: Vec<&str> = ranges.into_iter().map(|cell| &text[cell]).collect();
            let kinds: Vec<Kind> = row.iter().map(|cell| Kind::of(cell)).collect();
            open &= follows;
            let size = read.tables.last().map_or(0, |table| table.size);
            // 여성 | 29 | 27 below 나래 | 남성 | 41 | 33: the cells fit the last columns and not the first.
            let short = open && kinds.len() < size && whole.len() == size && {
                let fits = |cells: &[Kind]| kinds.iter().zip(cells).all(|(own, above)| own.fits(*above));
                fits(&whole[size - kinds.len()..]) && !fits(&whole)
            };
            if !open || size != row.len() && !short {
                read.tables.push(Table { size: row.len(), headings: i..i });
                (filled, whole, open) = (vec![None; COLUMNS], vec![], true);
            }
            let table = read.tables.len() - 1;
            let (size, headings) = (read.tables[table].size, &mut read.tables[table].headings);
            if headings.end == i && is_heading(&row, headings.start == headings.end) {
                headings.end = i + 1;
                read.lines.push(Some(TableRow { table, shift: 0, labels: vec![], unnamed_total: false }));
                continue;
            }
            let shift = size - row.len();
            let empty = shift + row.iter().take_while(|cell| cell.is_empty()).count();
            // 합계 can span the columns of the labels itself, and 소계 those after the first one.
            let total = short && re!(r"^(?:(?:총|합|누)?계|전체|합산)$").test(row[0]);
            let mut labels: Vec<usize> = if empty < size && !total {
                filled.iter().take(empty).copied().collect::<Option<_>>().unwrap_or_default()
            } else {
                vec![]
            };
            if short && row[0] == "소계" {
                labels.truncate(1);
            }
            if !total {
                for column in empty..size.min(COLUMNS) {
                    filled[column] = (!row[column - shift].is_empty()).then_some(i);
                }
            }
            if !short {
                whole = kinds;
            }
            read.lines.push(Some(TableRow { table, shift, labels, unnamed_total: total }));
        }
        read
    }

    /// The lines that print the labels of a line, by column.
    pub fn labels(&self, line: usize) -> &[usize] {
        self.lines[line].as_ref().map_or(&[], |row| &row.labels)
    }
    /// Whether a row stands or can stand under a merged cell.
    pub fn has_merged(&self) -> bool {
        self.lines.iter().flatten().any(|row| !row.labels.is_empty() || row.unnamed_total)
    }
    /// Whether a line is a total that does not say of what.
    pub fn is_unnamed_total(&self, line: usize) -> bool {
        self.lines[line].as_ref().is_some_and(|row| row.unnamed_total)
    }
    /// Whether a line is a row of a table and does not name its columns.
    pub fn is_below_heading(&self, line: usize) -> bool {
        self.lines[line].as_ref().is_some_and(|row| !self.tables[row.table].headings.contains(&line))
    }
    /// How many cells a line has less than its table.
    pub fn missing(&self, line: usize) -> usize {
        self.lines[line].as_ref().map_or(0, |row| row.shift)
    }
    /// Where a line prints a column.
    pub fn cell(&self, line: usize, text: &str, column: usize) -> Option<Range<usize>> {
        cells(text).into_iter().nth(column.checked_sub(self.missing(line))?)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Empty,
    Value,
    Words,
}

impl Kind {
    fn of(cell: &str) -> Self {
        match cell {
            "" => Self::Empty,
            _ if re!(r"^[(△▲▽▼+−-]?\s?\d[\d,.]*\s?[%명건원개]?\s?[)]?$|^[-–—]$").test(cell) => {
                Self::Value
            }
            _ => Self::Words,
        }
    }
    fn fits(self, other: Self) -> bool {
        self == other || self == Self::Empty || other == Self::Empty
    }
}

/// The trimmed cells of a line with tabs or bars. An empty cell between tabs counts, also at the start.
fn cells(text: &str) -> Vec<Range<usize>> {
    let bars = text.contains('|');
    if !bars && !text.contains('\t') {
        return vec![];
    }
    let inner = if bars { trim(text) } else { text };
    let inner = if bars { inner.strip_prefix('|').unwrap_or(inner) } else { inner };
    let start = inner.as_ptr() as usize - text.as_ptr() as usize;
    let inner = if bars { inner.strip_suffix('|').unwrap_or(inner) } else { inner };
    let mark = if bars { '|' } else { '\t' };
    let trimmed = |from: usize, cell: &str| {
        let first = from + cell.len() - trim_start(cell).len();
        first..first + trim(cell).len()
    };
    let cells = inner.split(mark).scan(start, |at, cell| {
        let from = *at;
        *at += cell.len() + 1;
        Some(trimmed(from, cell))
    });
    cells.collect()
}

/// Whether a row names columns: it holds words and years and no values. Below the first such row a
/// label alone, 가람 and empty cells, begins a group of rows.
fn is_heading(cells: &[&str], first: bool) -> bool {
    let year = re!(r"^(?:19|20)\d{2}$");
    let label_alone = !cells[0].is_empty() && cells[1..].iter().all(|cell| cell.is_empty());
    !cells.iter().any(|cell| Kind::of(cell) == Kind::Value && !year.test(cell)) && (first || !label_alone)
}

/// The rows of a document that stand under a merged cell.
pub(super) struct MergedCells {
    rows: TableRows,
    /// For every table whether the query names a label of a column.
    named: Vec<[bool; COLUMNS]>,
}

impl MergedCells {
    /// Find the labels once the words of the rows are known. The studies had none.
    pub fn read(rows: &[Line], wanted: &[Term]) -> Self {
        let follows = |i: usize| {
            i > 0 && rows[i - 1].page == rows[i].page && rows[i - 1].line_index + 1 == rows[i].line_index
        };
        let lines = rows.iter().enumerate().map(|(i, row)| {
            // A line without cells is no row.
            (if is_measured() { "" } else { row.row.text }, follows(i))
        });
        let mut merged = Self { rows: TableRows::read(lines), named: vec![] };
        merged.named = vec![[false; COLUMNS]; merged.rows.tables.len()];
        // Most rows hold no word of the query.
        let below = |i: &usize| !rows[*i].words.is_empty() && merged.rows.is_below_heading(*i);
        for i in (0..rows.len()).filter(below).collect::<Vec<_>>() {
            let Some(row) = &merged.rows.lines[i] else { continue };
            let columns = row.shift..merged.rows.tables[row.table].size.min(COLUMNS);
            let named = columns.filter(|column| merged.is_named(rows, i, *column, wanted));
            for column in named.collect::<Vec<_>>() {
                merged.named[row.table][column] = true;
            }
        }
        merged
    }

    /// The wanted words that the labels of a row print.
    pub fn words(&self, rows: &[Line], wanted: &[Term], i: usize) -> Vec<Word> {
        let labels = self.rows.labels(i).iter().enumerate();
        labels
            .flat_map(|(column, row)| words_of(&rows[*row], &self.cell(rows, *row, column), wanted))
            .collect()
    }

    /// Whether the query names another label of a column and not the one of this row.
    pub fn is_other(&self, rows: &[Line], wanted: &[Term], i: usize) -> bool {
        let Some(own) = &self.rows.lines[i] else { return false };
        own.labels
            .iter()
            .enumerate()
            .any(|(column, row)| self.named[own.table][column] && !self.is_named(rows, *row, column, wanted))
    }

    pub fn show<'t>(&self, rows: &[Line<'t>], i: usize) -> Option<MergedLabels<'t>> {
        let own = self.rows.lines[i].as_ref().filter(|row| !row.labels.is_empty())?;
        let headings = self.rows.tables[own.table].headings.clone();
        let label = |(column, row): (usize, &usize)| MergedLabel {
            column: headings.clone().next().map(|row| self.cell(rows, row, column)).unwrap_or_default(),
            label: self.cell(rows, *row, column),
        };
        Some(MergedLabels {
            labels: own.labels.iter().enumerate().map(label).collect(),
            rows: unique(headings.clone().chain(own.labels.iter().copied()))
                .into_iter()
                .map(|row| rows[row].row)
                .collect(),
            short: own.shift > 0,
        })
    }

    fn cell(&self, rows: &[Line], row: usize, column: usize) -> String {
        let text = rows[row].row.text;
        self.rows.cell(row, text, column).map_or(String::new(), |cell| text[cell].to_owned())
    }

    /// Whether the query has every word in a cell of a row.
    fn is_named(&self, rows: &[Line], row: usize, column: usize, wanted: &[Term]) -> bool {
        let label = self.cell(rows, row, column);
        let count = terms(&label).len();
        count > 0 && words_of(&rows[row], &label, wanted).len() >= count
    }
}

/// The wanted words in a cell of a row.
fn words_of(row: &Line, label: &str, wanted: &[Term]) -> Vec<Word> {
    let forms: Vec<String> = terms(label).into_iter().flat_map(|term| term.forms).collect();
    let in_label = |word: &&Word| match word.form {
        Form::Own(form) => forms.contains(&wanted[word.term].forms[form]),
        Form::Other { found, .. } => label.contains(found.text()),
    };
    row.words.iter().filter(in_label).copied().collect()
}

#[cfg(test)]
mod tests {
    use crate::finder::{Hit, Options, find};

    const PEOPLE: &str = "위원 현황\n지역\t성별\t2023년\t2024년\n가람\t남성\t50\t56\n\t여성\t60\t54\n나래\t남성\t41\t33\n\t여성\t29\t27";

    fn hits<'t>(document: &'t str, query: &str) -> Vec<Hit<'t>> {
        find(document, query, Options::default())
    }
    /// The labels above a hit as `지역 나래`, and the paragraphs that print them.
    fn above(hit: &Hit) -> Option<(String, Vec<usize>)> {
        let merged = hit.merged_labels.as_ref()?;
        let labels = merged.labels.iter().map(|label| format!("{} {}", label.column, label.label));
        Some((labels.collect::<Vec<_>>().join(", "), merged.rows.iter().map(|row| row.paragraph).collect()))
    }

    #[test]
    fn a_row_under_a_merged_cell_shows_its_label_and_is_no_first_answer_for_another_one() {
        // 27 is the number of 나래.
        let found = hits(PEOPLE, "가람 여성 위원은 2024년 27명이다.");
        assert_eq!((found[0].row.paragraph, above(&found[0])), (4, Some(("지역 가람".into(), vec![2, 3]))));
        assert_eq!((found[1].row.paragraph, above(&found[1])), (6, Some(("지역 나래".into(), vec![2, 5]))));
        let found = hits(PEOPLE, "나래 여성 위원은 2024년 27명이다.");
        assert_eq!((found[0].row.paragraph, above(&found[0])), (6, Some(("지역 나래".into(), vec![2, 5]))));
        // Without a region the figure leads, and the card says whose it is.
        assert_eq!(hits(PEOPLE, "여성 위원은 27명이다.")[0].row.paragraph, 6);
        let bars =
            PEOPLE.lines().map(|line| format!("| {} |", line.replace('\t', " | "))).collect::<Vec<_>>();
        assert_eq!(hits(&bars.join("\n"), "가람 여성 위원은 27명이다.")[0].row.paragraph, 4);
    }

    #[test]
    fn two_merged_columns_have_two_labels() {
        let table = "지역\t성별\t나이\t위원\n가람\t남성\t30대\t5\n\t\t40대\t7\n\t여성\t30대\t9\n\t\t40대\t8\n나래\t남성\t30대\t4\n\t\t40대\t6";
        let found = hits(table, "가람 여성 40대 위원은 6명이다.");
        let labels = Some(("지역 가람, 성별 여성".into(), vec![1, 2, 4]));
        assert_eq!((found[0].row.paragraph, above(&found[0])), (5, labels));
        let group = "지역\t2023년\t2024년\n가람\t\t\n\t50\t56";
        assert_eq!(above(&hits(group, "위원 56명")[0]), Some(("지역 가람".into(), vec![1, 2])));
    }

    #[test]
    fn a_web_page_leaves_a_merged_cell_out() {
        let copied = PEOPLE.replace("\n\t여성", "\n여성");
        let found = hits(&copied, "가람 여성 위원은 2024년 27명이다.");
        assert_eq!((found[0].row.paragraph, above(&found[0])), (4, Some(("지역 가람".into(), vec![2, 3]))));
        assert_eq!((found[1].row.paragraph, above(&found[1])), (6, Some(("지역 나래".into(), vec![2, 5]))));
        assert!(found[0].merged_labels.as_ref().is_some_and(|merged| merged.short));
        assert_eq!(hits(&copied, "나래 여성 위원은 2024년 27명이다.")[0].row.paragraph, 6);
        let two = "지역\t성별\t나이\t위원\n가람\t남성\t30대\t5\n40대\t7\n여성\t30대\t9\n40대\t8\n나래\t남성\t30대\t4\n40대\t6";
        let found = hits(two, "가람 여성 40대 위원은 6명이다.");
        let labels = Some(("지역 가람, 성별 여성".into(), vec![1, 2, 4]));
        assert_eq!((found[0].row.paragraph, above(&found[0])), (5, labels));
        // A total spans the labels itself, and a table can lack its last cell.
        for (table, query) in [
            ("지역\t성별\t위원\n가람\t남성\t5\n여성\t7\n합계\t12", "합계 12명"),
            ("지역\t위원\t비고\n가람\t5\t잠정\n나래\t7", "나래 위원은 7명이다."),
            ("지역\t2023년\t2024년\n가람\t5\t6\n나래\t7", "나래 위원은 7명이다."),
        ] {
            assert_eq!(above(&hits(table, query)[0]), None, "{table}");
        }
    }

    #[test]
    fn a_subtotal_from_a_web_page_is_the_one_of_the_name_above_it() {
        let table = "(단위: 억원)\n분야\t부문\t2026년\n복지\t노인\t450\n아동\t230\n소계\t680\n교통\t도로\t131\n철도\t91\n소계\t222\n합계\t902";
        let found = hits(table, "교통 예산은 222억 원이다.");
        let own = found.iter().find(|hit| hit.row.paragraph == 8).expect("the row of 222");
        assert_eq!(above(own), Some(("분야 교통".into(), vec![2, 6])));
        assert_eq!(above(&hits(table, "합계 902억 원")[0]), None);
        assert_eq!(above(&hits(&table.replace("소계", "계"), "계 222억 원")[0]), None);
        // It can span the second label, too, so only the first one is sure.
        let two = "지역\t성별\t나이\t위원\n가람\t남성\t30대\t5\n40대\t7\n소계\t12";
        assert_eq!(above(&hits(two, "소계 12명")[0]), Some(("지역 가람".into(), vec![1, 2])));
    }

    #[test]
    fn other_tables_stay_as_they_are() {
        let full =
            PEOPLE.replace("\n\t여성\t60", "\n가람\t여성\t60").replace("\n\t여성\t29", "\n나래\t여성\t29");
        let empty = "\t성별\t2023년\t2024년\n\t남성\t50\t56\n\t여성\t60\t54";
        let two_headings = "구분\t2023년\t\t2024년\t\n\t계\t여성\t계\t여성\n서울\t100\t50\t110\t54";
        for (table, first) in [(full.as_str(), 6), (empty, 3), (two_headings, 2)] {
            let found = hits(table, "나래 여성은 27명이다.");
            assert!(found.iter().all(|hit| above(hit).is_none()), "{table}");
            assert_eq!(found[0].row.paragraph, first, "{table}");
        }
    }
}
