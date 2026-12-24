//! Tables with one row for each measure and one column for each period.

use super::super::question::Question;
use super::super::table::{Line, unit_heading};
use super::super::units::{Unit, measure_unit, mentions_unit, physical_units};
use super::{Target, TargetRow, column_years, grid_cells, is_grid_number};
use crate::js::{self, is_space, nfkc, trim, unique};
use crate::re;

struct Grid {
    measures: Vec<Measure>,
    years: Vec<String>,
    months: Vec<String>,
    units: Vec<Option<Unit>>,
    notes: Vec<String>,
    headings: Vec<usize>,
}

struct Measure {
    row: usize,
    label: String,
    /// Rows of rates of change below it.
    changes: Vec<Change>,
}

struct Change {
    row: usize,
    label: String,
}

pub(super) fn target(rows: &[Line], question: &Question) -> Target {
    let query = nfkc(question.text);
    let years = re!(r"((?:19|20)\d{2})년").match_all(&query);
    let Some(year) = js::only(&years).and_then(|year| year.get(1)) else {
        return Target::Open;
    };
    if re!(r"\d\s*일|분기|상반기|하반기|계산|산출|환산|추정|분모|분자|단위|괄호|제외|빼고").test(&query)
    {
        return Target::Open;
    }
    let Some(grid) = Grid::read(rows).filter(|grid| grid.has_period(year, &query)) else {
        return Target::Open;
    };
    match grid.unit_of(&query) {
        AskedUnit::Printed => grid.row(question, &query).into(),
        AskedUnit::Unclear => Target::Open,
        AskedUnit::Missing => Target::Unavailable,
    }
}

/// How the unit that a query names relates to the units of the table.
enum AskedUnit {
    /// Printed, or not named by the query.
    Printed,
    Unclear,
    Missing,
}

impl Grid {
    // A unit declaration, period columns and unsplit numeric rows establish the
    // scope of a named measure. A following change row belongs only to that
    // measure. Preserve all header tiers for inspection; never infer a cell from
    // an unevenly spaced or merged year heading.
    fn read(rows: &[Line]) -> Option<Self> {
        let text = |i: usize| rows[i].row.text;
        let start = rows.iter().position(|row| unit_heading().test(trim(row.row.text)))?;
        if start > 1 || rows.len() <= start + 2 || rows.iter().any(|row| row.page != rows[start].page) {
            return None;
        }
        if start == 1 && re!(r"[.!?。]|\d[\d,.]*\s*%").test(text(0)) {
            return None;
        }
        let years = re!(r"^(?:구\s*분|항목|시점|기간)\s*\|?\s*").remove_first(trim(text(start + 1)));
        // The suffix goes before the check, so `2022년년` counts as a column of its own.
        let years = re!(r"[\s|]+").split(&years).into_iter();
        let years: Vec<&str> = years.map(|year| year.strip_suffix('년').unwrap_or(year)).collect();
        if years.len() < 2 || column_years(&years).is_none() || unique(&years).len() != years.len() {
            return None;
        }
        let month = re!(r"^(?:0?[1-9]|1[0-2])(?:월?[~∼〜–-](?:0?[1-9]|1[0-2]))?월$");
        let months =
            Some(grid_cells(text(start + 2))).filter(|cells| cells.iter().all(|cell| month.test(cell)));
        let months = months.unwrap_or_default();
        let own = |cells: &[&str]| cells.iter().map(|cell| (*cell).to_owned()).collect::<Vec<_>>();
        let mut grid = Self {
            measures: vec![],
            years: own(&years),
            months: own(&months),
            units: declared_units(text(start)),
            notes: vec![],
            headings: (start..start + if months.is_empty() { 2 } else { 3 }).collect(),
        };
        let width = if months.is_empty() { years.len() } else { months.len() };
        for (i, row) in rows.iter().enumerate().skip(start + grid.headings.len()) {
            grid.add(i, row.row.text, width)?;
        }
        (!grid.measures.is_empty()).then_some(grid)
    }

    /// `None` when the row does not fit the grid.
    fn add(&mut self, row: usize, text: &str, width: usize) -> Option<()> {
        if re!(r"^(?:주\s*\d*\s*[:)：)]|\d+\)\s)").test(trim(text)) {
            self.notes.push(text.to_owned());
            return Some(());
        }
        let is_change = |cell: &str| re!(r"^\([+△−-]?\d[\d,.]*%?\)$").test(cell);
        let cells = grid_cells(text);
        let labels = cells.len().checked_sub(width).filter(|labels| *labels >= 1 && self.notes.is_empty())?;
        let (names, values) = cells.split_at(labels);
        if !values.iter().all(|cell| is_grid_number(cell) || is_change(cell)) {
            return None;
        }
        let label = re!(r"\d+\)$").remove_first(&names.concat());
        let change = re!(r"^\((.+)\)$").replace_first(&label, |m| m.get(1).unwrap_or_default().to_owned());
        let names_change = re!(
            r"^(?:전년(?:도)?(?:동기|동월)?|전월|전분기|전기)(?:대비|비)(?:증감률|변화율)?$|^(?:증감률|변화율|증가율|감소율)$"
        );
        if !names_change.test(&change) {
            self.measures.push(Measure { row, label, changes: vec![] });
            return Some(());
        }
        let is_rate =
            re!(r"[률율]$").test(&change) || values.iter().all(|c| is_change(c) || c.ends_with('%'));
        if let Some(measure) = self.measures.last_mut().filter(|_| is_rate) {
            measure.changes.push(Change { row, label: change });
        }
        Some(())
    }

    /// Whether the table has the year and, if its columns are months, the one
    /// month of the query.
    fn has_period(&self, year: &str, query: &str) -> bool {
        let number = |digits: Option<&str>| digits.and_then(|digits| digits.parse::<u32>().ok());
        let asked = re!(r"(?<!\d)(\d{1,2})월").match_all(query);
        let printed = |month: Option<u32>| {
            let column = re!(r"^(\d{1,2})월$");
            self.months.iter().any(|cell| column.exec(cell).is_some_and(|cell| number(cell.get(1)) == month))
        };
        self.years.iter().any(|printed| printed == year)
            && asked.len() == usize::from(!self.months.is_empty())
            && asked.iter().all(|month| printed(number(month.get(1))))
    }

    fn unit_of(&self, query: &str) -> AskedUnit {
        let currency = re!(
            r"(?:몇|얼마|\d[\d,.]*)\s*[백천만억조\s]*(?:원|달러|유로|엔)(?=$|[\s?.,인였었로을를이가는은])"
        )
        .test(query);
        let mut asked = physical_units(query);
        asked.extend(currency.then_some(Some(Unit::Money)));
        if !asked.is_empty()
            && self.units.iter().all(Option::is_some)
            && asked.iter().all(|unit| !self.units.contains(unit))
        {
            // Notes may supply an alternative unit or conversion. Leave those
            // passages searchable even when the numeric block has no such column.
            let noted = self.notes.iter().any(|note| mentions_unit(note, &asked));
            return if noted { AskedUnit::Unclear } else { AskedUnit::Missing };
        }
        if currency && !self.units.contains(&Some(Unit::Money)) {
            AskedUnit::Unclear
        } else {
            AskedUnit::Printed
        }
    }

    fn row(self, question: &Question, query: &str) -> Option<TargetRow> {
        let is_money = self.units.contains(&Some(Unit::Money));
        let is_named = |measure: &&Measure| {
            question.measures.iter().any(|key| {
                measure.label == *key || (is_money && measure.label == re!(r"(?:금액|액)$").remove_first(key))
            })
        };
        let measure = js::only(self.measures.iter().filter(is_named))?;
        let query = query.replace(is_space, "");
        let basis = re!(r"전년(?:도)?(?:동기|동월)?|전월|전분기|전기").exec(&query).map(|basis| basis.all());
        let mut headings = self.headings;
        if basis.is_none() && !re!(r"증감률|변화율|증가율|감소율").test(&query) {
            let asks_rate = re!(r"%|퍼센트|[률율]|비중").test(&query);
            return (measure.changes.is_empty() || !asks_rate)
                .then_some(TargetRow { row: measure.row, headings: Some(headings) });
        }
        if !self.units.contains(&Some(Unit::Ratio))
            || !re!(r"%|퍼센트|[률율]").test(&query)
            || re!(r"(?:%|퍼센트)(?:p|포인트)", "iu").test(&query)
        {
            return None;
        }
        let changes = measure.changes.iter();
        let change = js::only(changes.filter(|c| basis.is_none_or(|basis| c.label.starts_with(basis))))?;
        headings.push(measure.row);
        Some(TargetRow { row: change.row, headings: Some(headings) })
    }
}

/// The units after `단위:`.
fn declared_units(heading: &str) -> Vec<Option<Unit>> {
    let units = unit_heading().remove_first(trim(heading));
    let units = re!(r"[)）\]］]\s*$").remove_first(&units);
    let unit = |unit: &str| {
        let parts = re!(r"[/／]").split(unit);
        let per_unit = parts.len() == 2 && parts.iter().all(|part| measure_unit(part).is_some());
        if per_unit { Some(Unit::Quotient) } else { measure_unit(unit) }
    };
    re!(r"[,，]").split(&units).into_iter().map(unit).collect()
}
