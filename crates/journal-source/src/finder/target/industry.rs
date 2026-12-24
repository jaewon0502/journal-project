//! Tables with one row for each industry.

use super::super::question::Question;
use super::super::table::Line;
use super::{Target, TargetRow, column_years, is_grid_number, only};
use crate::js::{compact, nfkc, trim, unique};
use crate::re;

/// A claim or question about one industry, without spaces.
struct Claim<'q> {
    year: Option<&'q str>,
    body: &'q str,
}

// An industry table can locate the named subgroup even when the claim quotes
// its parent's figures. Never infer a cell from the merged year headings.
pub(super) fn target(rows: &[Line], question: &Question) -> Target {
    let text = compact(question.text);
    if !text.contains('업') {
        return Target::Open;
    }
    let year = re!(r"^((?:19|20)\d{2})년").exec(&text);
    let body = year.as_ref().map_or(text.as_str(), |year| year.rest());
    let claim = Claim { year: year.as_ref().and_then(|year| year.get(1)), body };
    let mut matches = vec![];
    for (caption, line) in rows.iter().enumerate() {
        let title = compact(line.row.text);
        let title = re!(r"^\[표\d+\](?:업종|산업)별([가-힣]+)$").exec(&title);
        let Some(title) = title.as_ref().and_then(|title| title.get(1)) else {
            continue;
        };
        let Some((industry, rest)) = claim.body.split_once(title) else {
            continue;
        };
        let Some(columns) = Columns::read(rows, caption, title) else {
            continue;
        };
        let industry = re!(r"(?:부문|분야)?(?:의|에서)?$").remove_first(industry);
        if !industry.ends_with('업') || !columns.answer(title, claim.year, rest) {
            continue;
        }
        let headings: Vec<usize> = (caption..=caption + columns.lines).collect();
        let named = industry_rows(rows, &headings, columns.fields.len(), &industry);
        matches.extend(named.into_iter().map(|row| TargetRow { row, headings: Some(headings.clone()) }));
    }
    only(matches)
}

/// The heading lines between a caption and the first industry.
struct Columns {
    units: Vec<String>,
    years: Vec<String>,
    fields: Vec<String>,
    lines: usize,
}

impl Columns {
    fn read(rows: &[Line], caption: usize, title: &str) -> Option<Self> {
        let (mut units, mut years, mut fields) = (None, None, None);
        let mut names_industry = false;
        let own = |cells: &[&str]| cells.iter().map(|cell| (*cell).to_owned()).collect::<Vec<_>>();
        for (i, line) in rows.iter().skip(caption + 1).take(4).enumerate() {
            if line.page != rows[caption].page {
                break;
            }
            let text = nfkc(line.row.text);
            let text = trim(&text);
            let packed = compact(text);
            let unit = re!(r"^\(?단위:([^()]+)\)?$").exec(&packed);
            let industry = re!(r"^(?:업\s*종|산\s*업)(?:\s+|$)").exec(text);
            let cells = re!(r"\s+").split(trim(industry.as_ref().map_or(text, |found| found.rest())));
            names_industry |= industry.is_some();
            let is_fields = || {
                cells.iter().all(|cell| re!(r"^[가-힣]+$").test(cell))
                    && cells.iter().any(|cell| title.ends_with(cell))
            };
            if let (Some(unit), None) = (&unit, &units) {
                units = Some(own(&unit.get(1)?.split(',').collect::<Vec<_>>()));
            } else if let (Some(printed), None) = (column_years(&cells), &years) {
                years = Some(own(&printed));
            } else if fields.is_none() && is_fields() {
                fields = Some(own(&cells));
            } else if industry.is_none() || !cells[0].is_empty() {
                break;
            }
            if names_industry && units.is_some() && years.is_some() && fields.is_some() {
                return Some(Self { units: units?, years: years?, fields: fields?, lines: i + 1 });
            }
        }
        None
    }

    // Only a plain amount or annual change qualifies. Additional periods,
    // regions, denominators and unsupported units leave a lexical search.
    fn answer(&self, title: &str, year: Option<&str>, asked: &str) -> bool {
        if unique(&self.years).len() != self.years.len()
            || year.is_some_and(|year| !self.years.iter().any(|printed| printed == year))
        {
            return false;
        }
        let asked = asked.strip_prefix(['은', '는', '이', '가']).unwrap_or(asked);
        let change = re!(r"전년|1년전|증가|감소|줄었|늘었").test(asked);
        if asked.contains('%') && !change && !re!(r"[율률비]$|비중$").test(title) {
            return false;
        }
        let prints_change = || self.fields.iter().any(|f| re!(r"^(?:증감률|증가율|감소율)$").test(f));
        let is_last = |year: &str| self.years.last().is_some_and(|last| last == year);
        if change && (!prints_change() || !year.is_none_or(is_last)) {
            return false;
        }
        let mut other_unit = false;
        let rest = re!(r"(?:1년전|전년)(?:보다|대비)?").remove_all(asked);
        let rest = re!(r"[-+]?\d[\d,]*(?:\.\d+)?[십백천만억조]?(%p?|톤|kg|g|원|명|개|건|달러)?", "giu")
            .replace_all(&rest, |amount| {
                other_unit |= amount.get(1).is_some_and(|unit| !self.units.iter().any(|u| u == unit));
                String::new()
            });
        let ending = re!(
            r"(?:증가|감소)(?:한|했다|했나|했는가)?|늘었다|줄었다|(?:으로|로)?(?:집계됐다|나타났다)|이었다|였다|얼마(?:인가|였나)?|인가"
        );
        !other_unit && !re!(r"[^().,?？。]").test(&ending.remove_all(&rest))
    }
}

/// The rows below the headings whose label is the industry.
fn industry_rows(rows: &[Line], headings: &[usize], width: usize, industry: &str) -> Vec<usize> {
    let (first, last) = (headings[0], headings[headings.len() - 1]);
    let mut found = vec![];
    for (i, row) in rows.iter().enumerate().skip(last + 1) {
        if row.page != rows[first].page {
            break;
        }
        let line = trim(row.row.text);
        // A detached interpunct occurs in some PDF category labels.
        if matches!(line, "․" | "·") {
            continue;
        }
        let cells = re!(r"\s+").split(line);
        let labels = cells.iter().position(|cell| is_grid_number(cell)).unwrap_or(0);
        let (label, values) = cells.split_at(labels);
        if label.is_empty() || values.len() != width || !values.iter().all(|cell| is_grid_number(cell)) {
            break;
        }
        if re!(r"\(\d+\)$").remove_first(&compact(&label.join(" "))) == industry {
            found.push(i);
        }
    }
    found
}
