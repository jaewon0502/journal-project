use crate::period::passage;
use journal_source::columns::{self, YearMatrix};
use serde_json::{Value, json};

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    let text = |i: usize| args.get(i)?.as_str();
    // JavaScript answers null when an argument has another type.
    let row = || Some((text(0)?, text(1)?, passage(args.get(2)?)?));
    let matrix = || serde_json::from_value::<YearMatrix>(args.first()?.clone()).ok();
    Some(match name {
        "forRow" => json!(row().and_then(|(d, q, p)| columns::for_row(d, q, p))),
        "inspectAnnualRow" => {
            json!(row().and_then(|(d, q, p)| columns::inspect_annual_row(d, q, p)))
        }
        "annualMetricCell" => {
            json!(row().and_then(|(d, q, p)| columns::annual_metric_cell(d, q, p)))
        }
        "changeNote" => json!(row().and_then(|(d, q, p)| columns::change_note(d, q, p))),
        "parseYearMatrix" => json!(text(0).and_then(columns::parse_year_matrix)),
        "findYearMatrixCell" => {
            // Only this function also reads the document itself.
            let matrix = text(0).map_or_else(matrix, columns::parse_year_matrix);
            json!(matrix.and_then(|m| columns::find_year_matrix_cell(&m, text(1)?)))
        }
        "findYearMatrixRow" => {
            json!(matrix().and_then(|m| columns::find_year_matrix_row(&m, text(1)?)))
        }
        _ => return None,
    })
}
