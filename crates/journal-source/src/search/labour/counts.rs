//! The counts behind two annual employment rates.

use super::compact_labour;
use super::years::Years;
use crate::digest::sha256_text;
use crate::finder::source_rows;
use crate::js::trim;
use crate::re;
use crate::search::answer::{AnnualCounts, CountRow, YearCount};
use crate::source::Row;
use crate::trend::{AnnualRate, RateUnit, TrendRow, YearValue};

// Only this nested layout identifies fields 1, 3 and 7 in each annual row.
// The same years must also match the printed employed series and rate series.
const OVERVIEW_HEADERS: [&str; 7] = [
    "1.전체경제활동인구총괄",
    "(단위:천명)",
    "15세이상인구경제활동고용률",
    "1)",
    "실업률2)",
    "경제활동인구비경제참가율",
    "취업자실업자활동인구(%)(%)(%)",
];

// Cross-page count calculations are validated only for this complete release
// (2024 annual employment, Poppler -layout). A similar-looking table can be
// provisional, regional or from a later release with the same rounded rates.
const LABOUR_LAYOUT_SHA256: &str = "c49ed71c04e00adc0f3ecff89fe9a5fd646f403870b5e6eb0b18e0d2673ad53b";
const LABOUR_PDF_SHA256: &str = "69325b4d227fc0cbe62e1ff6e26d59eccbeb35cbd0d40a1b15f7b5bbe0ed1a93";

/// The counts of one release for the two rates of a passage.
pub(in crate::search) fn annual_counts<'t>(
    text: &'t str,
    passage: &TrendRow,
    pdf_sha256: Option<&str>,
) -> Option<AnnualCounts<'t>> {
    let rate = passage.annual_rate.as_ref()?;
    let is_validated = rate.requested_unit == RateUnit::Percent
        && rate.population == "15세이상"
        && rate.measure == "고용률"
        && text.contains('\u{c}')
        && pdf_sha256.is_none_or(|digest| digest.is_empty() || digest == LABOUR_PDF_SHA256)
        && layout_sha256(text) == LABOUR_LAYOUT_SHA256;
    if is_validated { overview_counts(text, &passage.years, rate) } else { None }
}

/// Whether a relative change comes from the PDF whose counts are accepted.
pub(in crate::search) fn is_from_accepted_pdf(passage: &TrendRow, pdf_sha256: Option<&str>) -> bool {
    pdf_sha256 == Some(LABOUR_PDF_SHA256)
        && passage.annual_rate.as_ref().is_some_and(|rate| rate.requested_unit == RateUnit::Percent)
}

/// The checksum of the `pdftotext` stream that the pages of a text came from.
fn layout_sha256(text: &str) -> String {
    // document-file joins the PDF page strings with LF+FF+LF. Its original
    // pdftotext stream has FF between pages and one final FF.
    if text.ends_with('\u{c}') {
        sha256_text(text)
    } else {
        sha256_text(&(text.replace("\n\u{c}\n", "\u{c}") + "\u{c}"))
    }
}

/// The counts in the overview if they agree with the employed series above the
/// rates and give the printed rates.
fn overview_counts<'t>(text: &'t str, years: &[i32], rate: &AnnualRate) -> Option<AnnualCounts<'t>> {
    let asked =
        Years { previous: rate.previous.year, current: rate.current.year, age: Some(&rate.population) };
    let overview = asked.find(text, true)??;
    let (headers, notes) = overview.context.split_at_checked(OVERVIEW_HEADERS.len())?;
    let [earlier, definition] = notes else {
        return None;
    };
    if !headers.iter().zip(OVERVIEW_HEADERS).all(|(row, header)| compact_labour(row.text) == header) {
        return None;
    }
    let source = source_rows(text);
    let employed = trim(source.get(rate.header_paragraph)?.row.text);
    let employed = re!(r"^취\s*업\s*자\s*\(천명\)\s+(.+)$").exec(employed)?;
    let employed = re!(r"\s+").split(employed.get(1)?);
    if employed.len() != years.len() || !employed.iter().all(|cell| is_count(cell)) {
        return None;
    }
    let count = |row: &Row, level: &YearValue| {
        let column = years.iter().position(|year| *year == level.year)?;
        year_count(row, level, employed[column])
    };
    let counts = vec![count(earlier, &rate.previous)?, count(&overview.row, &rate.current)?];
    let printed = headers.iter().chain([earlier]).copied().map(CountRow::Printed);
    let last = CountRow::Printed(*definition);
    let mut rows: Vec<_> = printed.collect();
    rows.extend([CountRow::Later(overview), last]);
    Some(AnnualCounts { counts, rows })
}

fn is_count(cell: &str) -> bool {
    re!(r"^(?:\d{1,3}(?:,\d{3})+|\d{1,3})$").test(cell)
}

/// The counts of an annual row that prints the employed count and the rate.
fn year_count(row: &Row, level: &YearValue, employed: &str) -> Option<YearCount> {
    let cells = re!(r"\s+").split(trim(row.text));
    let [_, counts @ .., _, rate, _] = cells.as_slice() else {
        return None;
    };
    let rates = &cells[cells.len() - 3..];
    if counts.len() != 5
        || !counts.iter().all(|cell| is_count(cell))
        || !rates.iter().all(|cell| re!(r"^\d{1,3}\.\d$").test(cell))
        || *rate != level.value
        || counts[2] != employed
    {
        return None;
    }
    // JavaScript numbers hold every integer up to this one.
    let number = |cell: &str| {
        cell.replace(',', "").parse::<u64>().ok().filter(|count| *count <= 9_007_199_254_740_991)
    };
    let (employed, population) = (number(counts[2])?, number(counts[0])?);
    let agrees = (1..population).contains(&employed) && rounded_rate(employed, population) == level.value;
    agrees.then_some(YearCount { year: level.year, employed, population })
}

/// `(100 * part / whole).toFixed(1)`: exact halves round up.
fn rounded_rate(part: u64, whole: u64) -> String {
    let rate = 100.0 * part as f64 / whole as f64;
    let quarter = rate * 4.0;
    // Of the numbers with an exact binary fraction only x.25 and x.75 are halves of 0.1.
    let half = quarter.fract() == 0.0 && quarter % 2.0 != 0.0;
    format!("{:.1}", if half { rate + 0.01 } else { rate })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trend;

    const RELEASE: &str = "2024년 연간 고용동향
가. 취업자 및 고용률
            ’20년  ’21년  ’22년  ’23년  ’24년
취 업 자 (천명)  26,904  27,273  28,089  28,416  28,576
 15세이상  고용률(%)    60.1    60.5    62.1    62.6    62.7
\u{c}1. 전체 경제활동인구 총괄
(단위: 천명)
15세이상인구 경제활동 고용률
1)
실업률 2)
경제활동인구 비경제 참가율
취업자 실업자 활동인구 (%) (%) (%)
2023 45,407 29,203 28,416 787 16,204 64.3 62.6 2.7
2024 45,573 29,399 28,576 823 16,174 64.5 62.7 2.8
2023. 1/4 45,337 28,672 27,747 925 16,665 63.2 61.2 3.2
주: 1) 취업자/15세이상인구×100";

    fn counts(text: &str) -> Option<Vec<(i32, u64, u64)>> {
        let query = "2024년 연간 15세 이상 고용률은 2023년보다 상대 0.1% 증가했다.";
        let row = trend::find(text, query, "").hits.into_iter().next()?;
        // The checksum allows one complete release only.
        assert_eq!(annual_counts(text, &row, None), None);
        let found = overview_counts(text, &row.years, row.annual_rate.as_ref()?)?;
        assert_eq!(found.rows.len(), 10);
        assert!(matches!(&found.rows[8], CountRow::Later(later) if later.context.len() == 9));
        Some(found.counts.iter().map(|count| (count.year, count.employed, count.population)).collect())
    }

    #[test]
    fn counts_must_give_the_printed_rates() {
        assert_eq!(counts(RELEASE), Some(vec![(2023, 28_416, 45_407), (2024, 28_576, 45_573)]));
        assert_eq!(counts(&RELEASE.replace("45,573", "46,573")), None);
        assert_eq!(counts(&RELEASE.replacen("28,576", "28,577", 1)), None);
        assert_eq!(counts(&RELEASE.replace("\u{c}", "\u{c}표지\n")), None);
    }

    #[test]
    fn exact_halves_round_up() {
        assert_eq!(rounded_rate(1, 8), "12.5");
        assert_eq!(rounded_rate(5, 80), "6.3");
        assert_eq!(rounded_rate(9, 16), "56.3");
        assert_eq!(rounded_rate(28_576, 45_573), "62.7");
    }

    #[test]
    fn page_strings_give_back_the_printed_stream() {
        assert_eq!(layout_sha256("가\n\u{c}\n나"), sha256_text("가\u{c}나\u{c}"));
        assert_eq!(layout_sha256("가\u{c}나\u{c}"), sha256_text("가\u{c}나\u{c}"));
    }
}
