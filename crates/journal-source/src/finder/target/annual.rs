//! Tables with one row for each year.

use super::super::question::Question;
use super::super::table::{Line, split_columns, unit_heading};
use super::super::units::{Unit, aggregate_name, measure_unit, physical_units, unit_in_header};
use super::{Target, TargetRow};
use crate::js::{self, Re, is_space, nfkc, trim};
use crate::re;

/// A complete excerpt: a header, one row for each year and rows of aggregates.
struct Chart {
    names: Vec<String>,
    years: Vec<(String, usize)>,
    aggregates: Vec<Aggregate>,
    /// By column.
    units: Vec<Option<Unit>>,
    unit_row: Option<usize>,
}

struct Aggregate {
    row: usize,
    kind: String,
    label: String,
}

pub(super) fn target(rows: &[Line], question: &Question) -> Target {
    let Some(chart) = Chart::read(rows) else {
        return Target::Open;
    };
    let relevant = chart.relevant_columns(&question.measures);
    if !question.asks_units && relevant.contains(&true) && chart.lacks_unit(question.text) {
        return Target::Unavailable;
    }
    chart.row(question, &relevant).map(|row| TargetRow { row, headings: None }).into()
}

impl Chart {
    // Only a complete rectangular, uniquely year-keyed excerpt qualifies for a
    // positional lookup. Do not transfer its column labels into unrelated prose
    // or guess a table when multiple tables, wrapping or duplicate keys exist.
    fn read(rows: &[Line]) -> Option<Self> {
        let (header, line) = js::only(rows.iter().enumerate().filter(|(_, r)| r.column_names.is_some()))?;
        let names = line.column_names.as_ref()?[1..].to_vec();
        let titled = |line: &Line| {
            let text = trim(line.row.text);
            re!(r"^(?:<.+>|〈.+〉|\[.+\])$").test(text) || unit_heading().test(text)
        };
        if rows.iter().any(|r| r.page != line.page) || !rows[..header].iter().all(titled) {
            return None;
        }
        let printed_unit = |name: &String| {
            unit_in_header().match_all(name).iter().find_map(|m| measure_unit(m.get(1).unwrap_or_default()))
        };
        let units: Vec<_> = names.iter().map(printed_unit).collect();
        let unit_row = units.iter().any(Option::is_some).then_some(header);
        let mut chart = Self { names, years: vec![], aggregates: vec![], units, unit_row };
        for (i, row) in rows.iter().enumerate().skip(header + 1) {
            chart.add(i, &split_columns(row.row.text))?;
        }
        (chart.years.len() >= 2).then_some(chart)
    }

    /// `None` when the row does not fit the chart.
    fn add(&mut self, row: usize, cells: &[String]) -> Option<()> {
        if self.years.is_empty()
            && self.unit_row.is_none()
            && let Some(units) = self.unit_cells(cells)
        {
            self.units = units;
            self.unit_row = Some(row);
            return Some(());
        }
        let number = re!(r"^(?:[+△−-]?\(?\d[\d,]*(?:\.\d+)?\)?%?|[-–—…])$");
        let (label, values) = cells.split_first()?;
        if values.len() != self.names.len() || !values.iter().all(|value| number.test(value)) {
            return None;
        }
        if let Some(year) = re!(r"^((?:19|20)\d{2})년?$").exec(label) {
            let year = year.get(1)?;
            if self.years.iter().any(|(earlier, _)| earlier == year) {
                return None;
            }
            self.years.push((year.to_owned(), row));
        } else {
            let kind = aggregate_name().exec(label)?.all().to_owned();
            self.aggregates.push(Aggregate { row, kind, label: label.replace(is_space, "") });
        }
        Some(())
    }

    /// The units of a row that holds nothing else.
    fn unit_cells(&self, cells: &[String]) -> Option<Vec<Option<Unit>>> {
        let labelled = cells.len() == self.names.len() + 1 && re!(r"^(?:단위|구분)$").test(&cells[0]);
        let cells = if labelled { &cells[1..] } else { cells };
        let unit = |cell: &String| measure_unit(&re!(r"^[（(]|[)）]$").remove_all(cell));
        let units: Vec<_> = cells.iter().map(unit).collect();
        (units.len() == self.names.len() && units.iter().all(Option::is_some)).then_some(units)
    }

    /// The columns that a measure of the question names.
    fn relevant_columns(&self, measures: &[&str]) -> Vec<bool> {
        let relevant = |name: &String| {
            let label = unit_in_header().remove_all(name).replace(is_space, "");
            measures.iter().any(|key| label.contains(key) || key.contains(label.as_str()))
        };
        self.names.iter().map(relevant).collect()
    }

    // A length, weight or area cannot be read from counts just because the
    // same year and a topic word occur. Check only an explicitly named unit.
    fn lacks_unit(&self, query: &str) -> bool {
        let asked = physical_units(&nfkc(query));
        self.units.iter().all(Option::is_some)
            && !asked.is_empty()
            && asked.iter().all(|unit| unit.is_some() && !self.units.contains(unit))
            && !re!(r"계산|구한|환산|곱|나누|산출|추정").test(query)
    }

    fn row(&self, question: &Question, relevant: &[bool]) -> Option<usize> {
        let any_measure = relevant.contains(&true);
        if question.asks_units {
            let covers =
                |(unit, relevant): (&Option<Unit>, &bool)| unit.is_some() || (any_measure && !relevant);
            let only_units = re!(
                r"^(?:(?:이|위|해당|각|두|각각의|쓰인|사용된|표|통계|지표|항목|열)(?:에서|에는|의|에|별)?\s*)*단위"
            );
            let covered = self.units.iter().zip(relevant).all(covers);
            return self
                .unit_row
                .filter(|_| covered && (any_measure || only_units.test(trim(question.text))));
        }
        if !any_measure {
            return None;
        }
        if let Some(kind) = aggregate_name().exec(question.text) {
            return self.aggregate_row(question, kind.all());
        }
        let period = question.period.as_ref().filter(|period| period.month.is_none())?;
        self.years.iter().find(|(year, _)| *year == period.year).map(|(_, row)| *row)
    }

    fn aggregate_row(&self, question: &Question, kind: &str) -> Option<usize> {
        // A date range can describe only part of a table's unqualified total.
        if question.period.is_some() || re!(r"(?:19|20)\d{2}").test(question.text) {
            return None;
        }
        let span = re!(r"(?<!\d)(\d{1,3})\s*(?:개\s*)?년(?:간|치)?").exec(question.text);
        let span = span.and_then(|span| span.get(1));
        let span = span.map(|span| Re::new(&format!(r"(?:^|\D){span}(?:개)?년"), "u"));
        let matches =
            |row: &&Aggregate| row.kind == kind && span.as_ref().is_none_or(|span| span.test(&row.label));
        js::only(self.aggregates.iter().filter(matches)).map(|row| row.row)
    }
}
