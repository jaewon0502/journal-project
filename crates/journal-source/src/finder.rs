//! Port of `tools/rust_parity/reference/evidence-finder.js`: locate candidate
//! passages in a local document. Word overlap gives no verdict.

use crate::columns::{MatrixCell, MatrixRowMatch};
use crate::fiscal::Stage;
use crate::js::{length, ln, trim, unique};
use crate::period::matches_table_period;
use crate::re;
use crate::source::Row;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

mod amounts;
mod captions;
mod opening;
mod publisher;
mod question;
mod table;
mod target;
mod units;
mod words;

pub use captions::{HeadingKind, TableAmbiguity, TableHeading, table_ambiguities};
pub use publisher::passage_query;
pub(crate) use publisher::phrase_without_publisher_tag;
pub use table::{SourceRow, source_rows};
pub(crate) use words::terms;

use amounts::{AmountMatch, prose_amount_match};
use opening::wrapped_rate_opening;
use question::Question;
use table::{Line, Table, contents_entry, mark_tables, read_lines, unit_heading};
use target::{Target, TargetRow, locate};
use words::{STATISTICAL_LABELS, Term, joined_labels};

/// A clause that states the budget stage a query asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiscalTarget {
    pub rank: usize,
    pub text: String,
    /// `None` when the clause does not cover the project and years asked for.
    pub stage: Option<Stage>,
}

/// What the caller knows beyond the query.
#[derive(Clone, Copy, Default)]
pub struct Options<'a> {
    pub include_context: bool,
    pub matrix_cell: Option<&'a MatrixCell>,
    pub matrix_navigation: Option<&'a MatrixRowMatch>,
    /// Budget clauses by paragraph.
    pub fiscal_targets: Option<&'a HashMap<usize, FiscalTarget>>,
    pub industry_context: &'a str,
    pub passage_filter: Option<&'a dyn Fn(&str) -> bool>,
    /// Keys of which a passage must have at least one.
    pub require_any_term: Option<&'a [String]>,
}

/// A candidate passage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit<'t> {
    #[serde(flatten, borrow)]
    pub row: Row<'t>,
    pub matched: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fiscal_stage: Option<Stage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix_cell: Option<MatrixCell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix_navigation: Option<MatrixRowMatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapped_opening: Option<Row<'t>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Vec<Row<'t>>>,
}

impl Hit<'_> {
    /// Whether the hit shows only words that match.
    pub(crate) fn is_plain(&self) -> bool {
        self.fiscal_stage.is_none()
            && self.matrix_cell.is_none()
            && self.matrix_navigation.is_none()
            && self.wrapped_opening.is_none()
    }
}

/// The three passages that share the rarest words with a query, best first.
/// A row that a table identifies as the one asked for comes before them.
pub fn find<'t>(document: &'t str, raw_query: &str, options: Options) -> Vec<Hit<'t>> {
    let query = passage_query(raw_query);
    let wanted = terms(query);
    if wanted.is_empty() {
        return vec![];
    }
    let mut rows = read_lines(document);
    let tables = mark_tables(&mut rows);
    let question = Question::new(query, &wanted);
    let target = locate(&rows, &question, &options);
    if matches!(target, Target::Unavailable) {
        return vec![];
    }
    let weights = match_words(&mut rows, &tables, &wanted);
    let search = Search { wanted: &wanted, rows, tables, question, target, weights, options };
    let mut scored: Vec<_> = (0..search.rows.len()).filter_map(|row| search.score(row)).collect();
    scored.sort_by(Scored::order);
    scored.iter().take(3).map(|found| search.hit(found)).collect()
}

/// Record which words each row contains. The result is the weight of each
/// word: the fewer rows contain it, the more it counts.
fn match_words(rows: &mut [Line], tables: &[Table], wanted: &[Term]) -> Vec<f64> {
    let mut frequencies = vec![0_u32; wanted.len()];
    for row in &mut *rows {
        let text = format!("{} {}", row.row.text, joined_labels(row.row.text));
        let mut forms: HashSet<String> = terms(&text).into_iter().flat_map(|term| term.forms).collect();
        // The same numeric value can be written with its scale in a sentence and
        // without a suffix in a table that declares one monetary unit for all cells.
        if let Some(scale) = row.table.and_then(|table| tables[table].money_scale.as_ref()) {
            let row_year = re!(r"^\s*((?:19|20)\d{2})(?:년)?\s").exec(row.row.text);
            let row_year = row_year.and_then(|year| year.get(1));
            let scaled: Vec<String> = forms
                .iter()
                .filter(|form| Some(form.as_str()) != row_year && re!(r"^-?\d+(?:\.\d+)?$").test(form))
                .map(|form| format!("{form}{scale}"))
                .collect();
            forms.extend(scaled);
        }
        for (term, wanted) in wanted.iter().enumerate() {
            if let Some(form) = wanted.forms.iter().position(|form| forms.contains(form)) {
                row.words.push(Word { term, form });
                frequencies[term] += 1;
            }
        }
    }
    let count = rows.len() as f64;
    frequencies.into_iter().map(|rows| 1.0 + ln(count / f64::from(rows.max(1)))).collect()
}

/// Indices of a wanted term and of its form in a row.
#[derive(Clone, Copy)]
struct Word {
    term: usize,
    form: usize,
}

/// How sure a table is about a row.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Locator {
    /// Shared words alone.
    Words,
    /// The date, unit, formula or group of the query in a table with its measure.
    Heading,
    /// The one row asked for.
    Target,
}

struct Scored<'a> {
    row: usize,
    locator: Locator,
    fiscal: Option<&'a FiscalTarget>,
    amount: Option<AmountMatch>,
    score: f64,
}

impl Scored<'_> {
    // A cited value can be the very error under investigation. A named metric
    // in its requested date row is a stronger locator than that number elsewhere.
    fn order(a: &Self, b: &Self) -> Ordering {
        let rank = |hit: &Self| hit.fiscal.map_or(0, |fiscal| fiscal.rank);
        (b.locator.cmp(&a.locator))
            .then(rank(b).cmp(&rank(a)))
            .then(b.amount.cmp(&a.amount))
            .then(b.score.total_cmp(&a.score))
            .then(a.row.cmp(&b.row))
    }
}

struct Search<'a, 't> {
    wanted: &'a [Term],
    rows: Vec<Line<'t>>,
    tables: Vec<Table>,
    question: Question<'a>,
    target: Target,
    /// By term.
    weights: Vec<f64>,
    options: Options<'a>,
}

impl<'t> Search<'_, 't> {
    fn score(&self, i: usize) -> Option<Scored<'_>> {
        let row = &self.rows[i];
        let keys = |keys: &[String]| row.words.iter().any(|word| keys.contains(&self.wanted[word.term].key));
        if self.options.passage_filter.is_some_and(|filter| !filter(row.row.text))
            || self.options.require_any_term.is_some_and(|required| !keys(required))
        {
            return None;
        }
        let names_measure = self.names_measure(row);
        let locator = self.locator(i, names_measure);
        let targets = self.options.fiscal_targets;
        let fiscal = targets.and_then(|targets| targets.get(&row.row.paragraph));
        let only_targets = targets.is_some_and(|targets| !targets.is_empty());
        if fiscal.is_none() && locator == Locator::Words && (only_targets || row.words.is_empty()) {
            return None;
        }
        let year = self.question.period.as_ref().map(|period| period.year.as_str());
        let amount = |text| prose_amount_match(text, self.question.amount.as_ref()?, year);
        let amount = match fiscal {
            Some(fiscal) => amount(&fiscal.text),
            None if row.table.is_some() => None,
            None => amount(row.row.text),
        };
        let score = self.word_score(i, names_measure);
        Some(Scored { row: i, locator, fiscal, amount, score })
    }

    /// Whether a column of the table of the row is a measure of the query.
    /// `None` for a row without named columns.
    fn names_measure(&self, row: &Line) -> Option<bool> {
        let columns = self.tables[row.table?].metric_terms.as_ref()?;
        Some(columns.iter().any(|column| {
            let measures = &self.question.measures;
            measures
                .iter()
                .any(|key| key == column || (length(column) >= 2 && key.ends_with(column.as_str())))
        }))
    }

    /// Whether the row contains a measure of the query.
    fn has_measure(&self, row: &Line) -> bool {
        row.words.iter().any(|word| self.question.measures.contains(&self.wanted[word.term].key.as_str()))
    }

    fn locator(&self, i: usize, names_measure: Option<bool>) -> Locator {
        let row = &self.rows[i];
        if matches!(&self.target, Target::Row(target) if target.row == i) {
            return Locator::Target;
        }
        let dated = || {
            let period = self.question.period.as_ref();
            names_measure == Some(true)
                && period.is_some_and(|asked| matches_table_period(asked, row.row.text))
        };
        if dated() || self.is_unit_row(i) || self.is_formula(row) || self.is_group_row(row) {
            Locator::Heading
        } else {
            Locator::Words
        }
    }

    /// A line of units below the measure whose unit is asked for.
    fn is_unit_row(&self, i: usize) -> bool {
        let row = &self.rows[i];
        let unit =
            re!(r"[(（]\s*(?:[%㎏㎡㎥]|[백천만억조]?(?:건|명|원|톤|개|가구|시간|일|km|kg|mm))\s*[)）]", "iu");
        let above = i.checked_sub(1).map(|i| &self.rows[i]);
        self.question.asks_units
            && (unit_heading().test(trim(row.row.text)) || unit.test(row.row.text))
            && above.is_some_and(|above| above.page == row.page && self.has_measure(above))
            && !re!(r"\d[\d,.]*\s*[%원명건]").test(row.row.text)
    }

    fn is_formula(&self, row: &Line) -> bool {
        self.question.asks_ratio && re!(r"[=＝].*[÷/／]").test(row.row.text) && self.has_measure(row)
    }

    /// A row of men or women in a table of a measure of the query.
    fn is_group_row(&self, row: &Line) -> bool {
        let Some(table) = row.table.map(|table| &self.tables[table]) else {
            return false;
        };
        let measures = &self.question.measures;
        STATISTICAL_LABELS.iter().any(|(term, label)| {
            (measures.contains(term) || measures.contains(label))
                && re!(r"\t+| {2,}|\s*\|\s*")
                    .split(row.row.text)
                    .into_iter()
                    .take(2)
                    .any(|cell| [*term, *label].contains(&trim(cell)))
        }) && table.headings.iter().any(|heading| self.has_measure(&self.rows[*heading]))
    }

    fn weight(&self, terms: impl IntoIterator<Item = usize>) -> f64 {
        terms.into_iter().fold(0.0, |sum, term| sum + self.weights[term])
    }

    fn word_score(&self, i: usize, names_measure: Option<bool>) -> f64 {
        let row = &self.rows[i];
        let own = || row.words.iter().map(|word| word.term);
        let mut score = self.weight(own());
        if let Some(table) = row.table {
            score += self.weight(self.nearby(i, table)) * 0.5;
        }
        if names_measure == Some(false)
            && !self.question.measures.is_empty()
            && !row.words.is_empty()
            && own().all(|term| self.question.is_date_part(&self.wanted[term].key))
        {
            // Year, month and day identify one date. On the wrong metric's table
            // these are not three independent reasons to prefer it over topical text.
            score = own().map(|term| self.weights[term]).fold(f64::NEG_INFINITY, f64::max);
        }
        if contents_entry().test(trim(row.row.text)) { score * 0.5 } else { score }
    }

    /// The other wanted terms in the headings of the table around a row.
    fn nearby(&self, i: usize, table: usize) -> Vec<usize> {
        let words = |row: usize| self.rows[row].words.iter().map(|word| word.term);
        let headings = self.tables[table].headings.iter().flat_map(|heading| words(*heading));
        // Merged years often print on an adjacent row. This provides a ranking
        // cue only; the exact source lines are always displayed separately.
        let adjacent = [i.checked_sub(1), Some(i + 1)].into_iter().flatten();
        let years = adjacent
            .filter(|row| self.rows.get(*row).is_some_and(|row| row.table == Some(table)))
            .flat_map(words)
            .filter(|term| re!(r"^(?:19|20)\d{2}$").test(&self.wanted[*term].key));
        let mut nearby = unique(headings.chain(years));
        nearby.retain(|term| !words(i).any(|own| own == *term));
        nearby
    }

    fn hit(&self, found: &Scored) -> Hit<'t> {
        let row = &self.rows[found.row];
        let paragraph = row.row.paragraph;
        let mut matched: Vec<String> =
            row.words.iter().map(|word| self.wanted[word.term].forms[word.form].clone()).collect();
        if let Some(fiscal) = found.fiscal {
            // The row can print the amounts of other years and stages too.
            let scoped = terms(&fiscal.text);
            matched.retain(|form| {
                !form.starts_with(|c: char| c.is_ascii_digit()) || scoped.iter().any(|term| term.key == *form)
            });
        }
        let matrix_cell = self.options.matrix_cell.filter(|cell| cell.row_paragraph == paragraph).cloned();
        let matrix_navigation = self
            .options
            .matrix_navigation
            .filter(|row| row.row_paragraph == paragraph && matrix_cell.is_none())
            .cloned();
        let above = found.row.checked_sub(1).map(|i| &self.rows[i]);
        let with_context = self.options.include_context;
        Hit {
            row: row.row,
            matched,
            fiscal_stage: found.fiscal.and_then(|fiscal| fiscal.stage),
            matrix_cell,
            matrix_navigation,
            wrapped_opening: above
                .filter(|_| with_context)
                .and_then(|above| wrapped_rate_opening(self.question.text, row, above)),
            context: with_context.then(|| self.context(found.row)),
        }
    }

    /// The headings of a row and the two rows on each side, on the same page.
    fn context(&self, i: usize) -> Vec<Row<'t>> {
        let headings = match &self.target {
            Target::Row(TargetRow { row, headings: Some(headings) }) if *row == i => headings.as_slice(),
            _ => self.rows[i].table.map_or(&[][..], |table| &self.tables[table].headings),
        };
        let adjacent = i.saturating_sub(2)..(i + 3).min(self.rows.len());
        let mut context: Vec<usize> = headings.iter().copied().chain(adjacent).collect();
        context.sort_unstable();
        context.dedup();
        context.retain(|other| *other != i && self.rows[*other].page == self.rows[i].page);
        context.into_iter().map(|i| self.rows[i].row).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VISITS: &str =
        "도서관 이용 현황\n도서관 이용자는 27만 명이다.\n시민 27억 원 지원\n박물관 이용자는 12만 명이다.";

    fn paragraphs(document: &str, query: &str) -> Vec<usize> {
        find(document, query, Options::default()).iter().map(|hit| hit.row.paragraph).collect()
    }

    #[test]
    fn rare_words_come_first_and_equal_rows_keep_their_order() {
        assert_eq!(paragraphs(VISITS, "박물관 이용자"), [4, 2]);
        assert_eq!(paragraphs("가격 표\n가격 표\n가격 표\n가격 표", "가격"), [1, 2, 3]);
        assert_eq!(paragraphs(VISITS, "그리고 하지만"), [0; 0]);
        assert_eq!(paragraphs("", "이용자"), [0; 0]);
    }

    #[test]
    fn a_number_keeps_its_magnitude() {
        let hits = find(VISITS, "27만 명", Options::default());
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].row.paragraph, hits[0].matched.as_slice()), (2, &["27만".to_owned()][..]));
    }

    #[test]
    fn an_amount_counts_with_its_subject_and_unit() {
        let document = "이용 시설 5곳, 사망 사고 12건\n사망자는 12명이다. 이용 시설 사고\n사고 사망자 12건";
        assert_eq!(paragraphs(document, "사고 사망자는 12명"), [2, 3, 1]);
    }

    #[test]
    fn context_stays_on_the_page() {
        let document = "가\n나\n도서관\n다\n\u{c}라\n마";
        let hits = find(document, "도서관", Options { include_context: true, ..Options::default() });
        let context: Vec<_> = hits[0].context.iter().flatten().map(|row| row.paragraph).collect();
        assert_eq!(context, [1, 2, 4]);
    }

    #[test]
    fn a_filter_and_a_required_word_limit_the_passages() {
        let only = |text: &str| text.contains("박물관");
        let filtered = Options { passage_filter: Some(&only), ..Options::default() };
        assert_eq!(find(VISITS, "이용자", filtered)[0].row.paragraph, 4);
        let required = ["지원".to_owned()];
        let required = Options { require_any_term: Some(&required), ..Options::default() };
        assert_eq!(find(VISITS, "이용자 지원", required)[0].row.paragraph, 3);
    }

    #[test]
    fn a_budget_clause_limits_the_passages_and_the_numbers_shown() {
        let target =
            FiscalTarget { rank: 2, text: "2024년 예산 30억 원".into(), stage: Some(Stage::Budget) };
        let targets = HashMap::from([(1, target)]);
        let options = Options { fiscal_targets: Some(&targets), ..Options::default() };
        let document = "2023년 결산 20억 원, 2024년 예산 30억 원\n2023년 결산";
        let hits = find(document, "2023년 결산 20억 2024년 30억", options);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].matched, ["결산", "2024", "30억"]);
        assert_eq!(hits[0].fiscal_stage, Some(Stage::Budget));
    }

    #[test]
    fn a_dated_row_of_the_named_measure_comes_first() {
        let document = "연도 | 생산량\n2022 | 100\n2023 | 140\n\n생산량 생산량 2023년 전망";
        assert_eq!(paragraphs(document, "2023년 생산량은 100톤이다")[0], 3);
    }
}
